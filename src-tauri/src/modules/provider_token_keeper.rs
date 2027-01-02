use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::Value;
use tauri::AppHandle;
use tokio::sync::Notify;

use crate::modules::{
    codebuddy_account, codebuddy_cn_account, codex_account, config, cursor_account,
    github_copilot_account, grok_account, kiro_account, kiro_instance, logger,
    minimax_code_account, process, trae_account, workbuddy_account,
};

const TOKEN_KEEPER_TICK_SECONDS: u64 = 60;
const TOKEN_KEEPER_STARTUP_DELAY_SECONDS: u64 = 5 * 60;
const TOKEN_KEEPER_MAX_REFRESHES_PER_PLATFORM: usize = 3;
const TOKEN_KEEPER_IDLE_SCAN_SECONDS: i64 = 10 * 60;
const TOKEN_KEEPER_ACTIVE_SCAN_SECONDS: i64 = 60;
const TOKEN_REFRESH_LEAD_SECONDS: i64 = 15 * 60;
const TOKEN_REFRESH_LEAD_MILLISECONDS: i64 = TOKEN_REFRESH_LEAD_SECONDS * 1000;
const REFRESH_FAILURE_BACKOFF_SECONDS: i64 = 15 * 60;
/// Trae session-expired / mutual-refresh failures need a longer cool-down so we do not
/// keep hammering ExchangeToken with a rotated-away refresh token.
const TRAE_SESSION_EXPIRED_BACKOFF_SECONDS: i64 = 60 * 60;
const TRAE_STRICT_CHECK_INTERVAL_SECONDS: i64 = 10 * 60;
const TOKEN_KEEPER_LIST_TIMEOUT: Duration = Duration::from_secs(15);

static TOKEN_KEEPER_STARTED: AtomicBool = AtomicBool::new(false);
static TOKEN_KEEPER_CONFIG_CHANGED: LazyLock<Notify> = LazyLock::new(Notify::new);
static NEXT_ALLOWED_ATTEMPT_AT: LazyLock<Mutex<HashMap<String, i64>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static NEXT_PLATFORM_SCAN_AT: LazyLock<Mutex<HashMap<&'static str, i64>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static NEXT_TRAE_STRICT_CHECK_AT: LazyLock<Mutex<HashMap<String, i64>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static ACCOUNT_LIST_IN_FLIGHT: LazyLock<Mutex<HashSet<&'static str>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

struct AccountListInFlightGuard(&'static str);

impl Drop for AccountListInFlightGuard {
    fn drop(&mut self) {
        if let Ok(mut in_flight) = ACCOUNT_LIST_IN_FLIGHT.lock() {
            in_flight.remove(self.0);
        }
    }
}

pub fn ensure_started(app_handle: AppHandle) {
    if TOKEN_KEEPER_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }

    logger::log_info("[TokenKeeper] 后端 OAuth token 保活已启动");
    tauri::async_runtime::spawn(async move {
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(TOKEN_KEEPER_STARTUP_DELAY_SECONDS)) => {}
            _ = TOKEN_KEEPER_CONFIG_CHANGED.notified() => {}
        }

        loop {
            run_refresh_cycle(&app_handle).await;
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(TOKEN_KEEPER_TICK_SECONDS)) => {}
                _ = TOKEN_KEEPER_CONFIG_CHANGED.notified() => {}
            }
        }
    });
}

pub fn notify_config_changed(app_handle: AppHandle, enabled: bool) {
    ensure_started(app_handle);
    reset_platform_scan_schedule();
    logger::log_info(&format!(
        "[TokenKeeper] 后台 OAuth token 保活设置已{}，已同步运行时状态",
        if enabled { "启用" } else { "停用" }
    ));
    TOKEN_KEEPER_CONFIG_CHANGED.notify_one();
}

async fn list_accounts_blocking<T, F>(platform: &'static str, list: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    {
        let mut in_flight = ACCOUNT_LIST_IN_FLIGHT
            .lock()
            .map_err(|_| format!("[TokenKeeper][{platform}] 账号列表单飞锁已损坏"))?;
        if !in_flight.insert(platform) {
            return Err(format!(
                "[TokenKeeper][{platform}] 上一次账号列表读取仍在运行，跳过本轮"
            ));
        }
    }

    let task = tauri::async_runtime::spawn_blocking(move || {
        let _in_flight_guard = AccountListInFlightGuard(platform);
        list()
    });
    tokio::time::timeout(TOKEN_KEEPER_LIST_TIMEOUT, task)
        .await
        .map_err(|_| {
            format!(
                "[TokenKeeper][{platform}] 账号列表读取超时({:?})，后台任务完成前不再重复启动",
                TOKEN_KEEPER_LIST_TIMEOUT
            )
        })?
        .map_err(|e| format!("[TokenKeeper][{platform}] 后台读取账号列表失败: {e}"))?
}

// An account selected before a network refresh may no longer own the
// client session. The client writers also compare the disk snapshot at commit.
pub(super) fn same_session(
    old_access: &str,
    old_refresh: Option<&str>,
    live_access: &str,
    live_refresh: Option<&str>,
) -> bool {
    let old_refresh = old_refresh.filter(|s| !s.is_empty());
    let live_refresh = live_refresh.filter(|s| !s.is_empty());
    if old_access.is_empty() || live_access.is_empty() {
        return old_access == live_access && old_refresh.is_some() && old_refresh == live_refresh;
    }
    old_access == live_access
        && match (old_refresh, live_refresh) {
            (Some(previous), Some(current)) => previous == current,
            _ => true,
        }
}

pub(super) fn same_buddy_owner(
    uid: Option<&str>,
    enterprise: Option<&str>,
    live_uid: Option<&str>,
    live_enterprise: Option<&str>,
) -> bool {
    fn non_empty(value: Option<&str>) -> Option<&str> {
        value.map(str::trim).filter(|v| !v.is_empty())
    }
    non_empty(enterprise) == non_empty(live_enterprise)
        && non_empty(uid)
            .zip(non_empty(live_uid))
            .is_none_or(|(a, b)| a.eq_ignore_ascii_case(b))
}

#[test]
fn keeper_refresh_requires_same_session() {
    assert!(same_buddy_owner(Some("user"), None, Some("user"), Some("")));
    assert!(!same_buddy_owner(
        Some("user"),
        Some("one"),
        Some("user"),
        Some("two")
    ));
    assert!(!same_buddy_owner(Some("one"), None, Some("two"), None));
    assert!(same_session("a", Some("r"), "a", Some("r")));
    assert!(same_session("a", Some("r"), "a", None));
    assert!(same_session("", Some("r"), "", Some("r")));
    assert!(!same_session("", None, "", None));
    assert!(!same_session("a", None, "b", None));
    assert!(!same_session("a", Some("r"), "a", Some("rotated")));
    assert!(!same_session("a", Some("r"), "", None));
}

async fn sync_client(
    platform: &'static str,
    write: impl FnOnce() -> Result<(), String> + Send + 'static,
) {
    let result = tauri::async_runtime::spawn_blocking(write)
        .await
        .map_err(|error| error.to_string())
        .and_then(|result| result);
    if let Err(error) = result {
        logger::log_warn(&format!(
            "[TokenKeeper][{platform}] 当前本地登录回写失败: {error}"
        ));
    }
}

async fn run_refresh_cycle(app_handle: &AppHandle) {
    if !config::get_user_config().token_keeper_enabled {
        return;
    }

    let mut refreshed_any = false;

    refreshed_any |= refresh_platform_if_due("codex", refresh_due_codex_accounts).await;
    refreshed_any |= refresh_platform_if_due("cursor", refresh_due_cursor_accounts).await;
    refreshed_any |= refresh_platform_if_due("grok", refresh_due_grok_accounts).await;
    refreshed_any |=
        refresh_platform_if_due("github_copilot", refresh_due_github_copilot_accounts).await;
    refreshed_any |= refresh_platform_if_due("kiro", refresh_due_kiro_accounts).await;
    refreshed_any |= refresh_platform_if_due("codebuddy", refresh_due_codebuddy_accounts).await;
    refreshed_any |=
        refresh_platform_if_due("codebuddy_cn", refresh_due_codebuddy_cn_accounts).await;
    refreshed_any |= refresh_platform_if_due("workbuddy", refresh_due_workbuddy_accounts).await;
    refreshed_any |=
        refresh_platform_if_due("minimaxcode", refresh_due_minimax_code_accounts).await;
    refreshed_any |= refresh_platform_if_due("trae", refresh_due_trae_accounts).await;

    if refreshed_any {
        let _ = crate::modules::tray::update_tray_menu(app_handle);
    }
}

fn now_ts() -> i64 {
    chrono::Utc::now().timestamp()
}

fn now_ts_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn allow_platform_scan(platform: &'static str) -> bool {
    let now = now_ts();
    let Ok(state) = NEXT_PLATFORM_SCAN_AT.lock() else {
        return true;
    };
    state.get(platform).map(|next| *next <= now).unwrap_or(true)
}

fn mark_platform_scan(platform: &'static str, refreshed_any: bool) {
    let next_delay = if refreshed_any {
        TOKEN_KEEPER_ACTIVE_SCAN_SECONDS
    } else if platform == "workbuddy" {
        5 * 60
    } else {
        TOKEN_KEEPER_IDLE_SCAN_SECONDS
    };
    if let Ok(mut state) = NEXT_PLATFORM_SCAN_AT.lock() {
        state.insert(platform, now_ts() + next_delay);
    }
}

fn reset_platform_scan_schedule() {
    if let Ok(mut state) = NEXT_PLATFORM_SCAN_AT.lock() {
        state.clear();
    }
}

async fn refresh_platform_if_due<F, Fut>(platform: &'static str, refresh: F) -> bool
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = bool>,
{
    // 平台在「平台布局」中被禁用时不参与任何 token 保活活动
    if !crate::modules::tray_layout::is_platform_enabled(platform) {
        return false;
    }

    if !allow_platform_scan(platform) {
        return false;
    }

    let refreshed_any = refresh().await;
    mark_platform_scan(platform, refreshed_any);
    refreshed_any
}

fn reached_platform_refresh_limit(attempted_refreshes: usize) -> bool {
    attempted_refreshes >= TOKEN_KEEPER_MAX_REFRESHES_PER_PLATFORM
}

fn decode_jwt_exp(token: &str) -> Option<i64> {
    let payload_base64 = token.split('.').nth(1)?;
    let payload_bytes = URL_SAFE_NO_PAD.decode(payload_base64).ok()?;
    let payload: Value = serde_json::from_slice(&payload_bytes).ok()?;
    payload.get("exp").and_then(Value::as_i64)
}

fn jwt_token_expires_soon(token: &str, skew_seconds: i64) -> bool {
    decode_jwt_exp(token)
        .map(|exp| exp <= now_ts() + skew_seconds)
        .unwrap_or(true)
}

fn expires_at_seconds_due(expires_at: Option<i64>) -> bool {
    expires_at
        .map(|value| value <= now_ts() + TOKEN_REFRESH_LEAD_SECONDS)
        .unwrap_or(true)
}

fn expires_at_milliseconds_due(expires_at: Option<i64>) -> bool {
    expires_at
        .map(|value| value <= now_ts_ms() + TOKEN_REFRESH_LEAD_MILLISECONDS)
        .unwrap_or(true)
}

fn allow_attempt(key: &str) -> bool {
    let now = now_ts();
    let Ok(state) = NEXT_ALLOWED_ATTEMPT_AT.lock() else {
        return true;
    };
    state.get(key).map(|next| *next <= now).unwrap_or(true)
}

fn clear_attempt_backoff(key: &str) {
    if let Ok(mut state) = NEXT_ALLOWED_ATTEMPT_AT.lock() {
        state.remove(key);
    }
}

fn mark_attempt_failure(key: &str) {
    mark_attempt_failure_with_backoff(key, REFRESH_FAILURE_BACKOFF_SECONDS);
}

fn mark_attempt_failure_with_backoff(key: &str, backoff_seconds: i64) {
    if let Ok(mut state) = NEXT_ALLOWED_ATTEMPT_AT.lock() {
        state.insert(key.to_string(), now_ts() + backoff_seconds);
    }
}

fn trae_refresh_failure_backoff_seconds(err: &str) -> i64 {
    let lower = err.to_ascii_lowercase();
    let transient_http = lower.match_indices("http ").any(|(index, prefix)| {
        lower[index + prefix.len()..]
            .split(|ch: char| !ch.is_ascii_digit())
            .next()
            .and_then(|code| code.parse().ok())
            .is_some_and(super::oauth::is_transient_http_status)
    });
    if transient_http
        || super::oauth::is_transient_http_error(&lower)
        || super::oauth::is_transient_network_message(&lower)
    {
        return REFRESH_FAILURE_BACKOFF_SECONDS;
    }
    if err.contains("会话已过期")
        || err.contains("未认证")
        || err.contains("设备密钥缺失")
        || err.contains("互刷")
        || err.contains("ExchangeToken")
    {
        TRAE_SESSION_EXPIRED_BACKOFF_SECONDS
    } else {
        REFRESH_FAILURE_BACKOFF_SECONDS
    }
}

fn should_run_trae_strict_check(account_id: &str) -> bool {
    let now = now_ts();
    let Ok(state) = NEXT_TRAE_STRICT_CHECK_AT.lock() else {
        return true;
    };
    state
        .get(account_id)
        .map(|next| *next <= now)
        .unwrap_or(true)
}

fn mark_trae_strict_check_done(account_id: &str) {
    if let Ok(mut state) = NEXT_TRAE_STRICT_CHECK_AT.lock() {
        state.insert(
            account_id.to_string(),
            now_ts() + TRAE_STRICT_CHECK_INTERVAL_SECONDS,
        );
    }
}

fn should_attempt_codex_keepalive(account: &crate::models::codex::CodexAccount) -> bool {
    !account.is_api_key_auth()
        && !account.frozen
        && !codex_account::is_account_background_auth_blocked(account)
        && codex_account::is_managed_auth_refresh_due(account)
}

#[test]
fn codex_keepalive_skips_frozen_and_recovers_on_unfreeze() {
    let make_due_account = |id: &str, email: &str, frozen: bool| {
        let mut account = crate::models::codex::CodexAccount::new(
            id.into(),
            email.into(),
            crate::models::codex::CodexTokens {
                id_token: "fixture-id".into(),
                access_token: "fixture-access".into(),
                refresh_token: Some("fixture-refresh".into()),
            },
        );
        account.token_updated_at = Some(0);
        account.frozen = frozen;
        account
    };

    let active = make_due_account("fixture-active", "active@example.invalid", false);
    let mut frozen = make_due_account("fixture-frozen", "frozen@example.invalid", true);
    let mut frozen_reauth = make_due_account("fixture-reauth", "reauth@example.invalid", true);
    frozen_reauth.requires_reauth = true;
    let mut api_key = make_due_account("fixture-api", "api@example.invalid", false);
    api_key.auth_mode = crate::models::codex::CodexAuthMode::Apikey;

    assert!(should_attempt_codex_keepalive(&active));
    assert!(!should_attempt_codex_keepalive(&frozen));
    assert!(!should_attempt_codex_keepalive(&frozen_reauth));
    assert!(!should_attempt_codex_keepalive(&api_key));

    let mixed = [&frozen, &frozen_reauth, &active, &api_key];
    let selected: Vec<_> = mixed
        .into_iter()
        .filter(|account| should_attempt_codex_keepalive(account))
        .map(|account| account.id.as_str())
        .collect();
    assert_eq!(selected, vec!["fixture-active"]);

    frozen.frozen = false;
    assert!(should_attempt_codex_keepalive(&frozen));
    assert!(!frozen.requires_reauth);
}

async fn refresh_due_codex_accounts_with<F, Fut>(
    accounts: Vec<crate::models::codex::CodexAccount>,
    mut keepalive: F,
) -> bool
where
    F: FnMut(String) -> Fut,
    Fut: Future<Output = Result<codex_account::CodexKeepaliveOutcome, String>>,
{
    let mut refreshed_any = false;
    let mut attempted_refreshes = 0usize;
    for account in accounts.into_iter().filter(should_attempt_codex_keepalive) {
        if reached_platform_refresh_limit(attempted_refreshes) {
            break;
        }

        let key = format!("codex:{}", account.id);
        if !allow_attempt(&key) {
            continue;
        }

        match keepalive(account.id.clone()).await {
            Ok(codex_account::CodexKeepaliveOutcome::Updated(updated)) => {
                attempted_refreshes += 1;
                clear_attempt_backoff(&key);
                refreshed_any = true;
                logger::log_info(&format!(
                    "[TokenKeeper][Codex] Token 保活成功: account_id={}, email={}",
                    updated.id, updated.email
                ));
            }
            Ok(codex_account::CodexKeepaliveOutcome::Unchanged) => {
                attempted_refreshes += 1;
                clear_attempt_backoff(&key);
            }
            Ok(codex_account::CodexKeepaliveOutcome::DeferredToDefaultProfile) => {
                clear_attempt_backoff(&key);
                logger::log_info(&format!(
                    "[TokenKeeper][Codex] 默认客户端持有同一刷新令牌，由官方客户端续期: account_id={}",
                    account.id
                ));
            }
            Err(err) => {
                attempted_refreshes += 1;
                mark_attempt_failure(&key);
                logger::log_warn(&format!(
                    "[TokenKeeper][Codex] Token 保活失败，进入退避: account_id={}, error={}",
                    account.id, err
                ));
            }
        }
    }

    refreshed_any
}

async fn refresh_due_codex_accounts() -> bool {
    let accounts = match list_accounts_blocking("codex", codex_account::list_accounts_checked).await
    {
        Ok(accounts) => accounts,
        Err(err) => {
            logger::log_warn(&format!(
                "[TokenKeeper][Codex] 读取账号列表失败，跳过本轮保活: {}",
                err
            ));
            return false;
        }
    };

    refresh_due_codex_accounts_with(accounts, |account_id| async move {
        // 二次核验落盘状态，避免在列表读取后至实际续期前刚被用户静置。
        let frozen_now = tauri::async_runtime::spawn_blocking({
            let id = account_id.clone();
            move || codex_account::is_account_frozen(&id)
        })
        .await
        .unwrap_or(false);
        if frozen_now {
            return Ok(codex_account::CodexKeepaliveOutcome::Unchanged);
        }
        codex_account::keepalive_managed_account(&account_id, "TokenKeeper 授权保活").await
    })
    .await
}

#[tokio::test]
async fn codex_keepalive_skips_three_revoked_accounts_and_renews_fourth_healthy_account() {
    use crate::models::codex::{CodexAccount, CodexQuotaErrorInfo, CodexTokens};

    assert_eq!(TOKEN_KEEPER_MAX_REFRESHES_PER_PLATFORM, 3);
    let make_due = |id: &str| {
        let mut account = CodexAccount::new(
            id.into(),
            format!("{id}@example.invalid"),
            CodexTokens {
                id_token: "fixture-id".into(),
                access_token: "fixture-access".into(),
                refresh_token: Some("fixture-refresh".into()),
            },
        );
        account.token_updated_at = Some(0);
        account
    };

    let mut reauth_1 = make_due("revoked-reauth-1");
    reauth_1.requires_reauth = true;
    reauth_1.reauth_reason = Some("Token 刷新失败: error_code=invalid_grant".into());

    let mut revoked_2 = make_due("revoked-token-2");
    revoked_2.quota_error = Some(CodexQuotaErrorInfo {
        code: Some("token_revoked".into()),
        message: "API 返回错误 401 Unauthorized [error_code:token_revoked]".into(),
        timestamp: 1,
    });

    let mut deactivated_3 = make_due("deactivated-3");
    deactivated_3.quota_error = Some(CodexQuotaErrorInfo {
        code: Some("account_deactivated".into()),
        message: "API 返回错误 403 Forbidden [error_code:account_deactivated]".into(),
        timestamp: 1,
    });

    let healthy_4 = make_due("healthy-4");
    let mut retryable_5 = make_due("retryable-401-5");
    retryable_5.quota_error = Some(CodexQuotaErrorInfo {
        code: Some("token_expired".into()),
        message: "API 返回错误 401 Unauthorized [error_code:token_expired]".into(),
        timestamp: 1,
    });
    let mut retryable_cf_6 = make_due("retryable-403-6");
    retryable_cf_6.quota_error = Some(CodexQuotaErrorInfo {
        code: None,
        message: "API 返回错误 403 Forbidden [cf-ray:fixture]".into(),
        timestamp: 1,
    });
    let mut api_key_7 = make_due("api-key-7");
    api_key_7.auth_mode = crate::models::codex::CodexAuthMode::Apikey;
    api_key_7.quota_error = Some(CodexQuotaErrorInfo {
        code: None,
        message: "API 返回错误 401 Unauthorized".into(),
        timestamp: 1,
    });

    assert!(should_attempt_codex_keepalive(&retryable_5));
    assert!(should_attempt_codex_keepalive(&retryable_cf_6));
    assert!(!should_attempt_codex_keepalive(&api_key_7));

    let accounts_for_update = vec![
        healthy_4.clone(),
        retryable_5.clone(),
        retryable_cf_6.clone(),
    ];
    let mut called = Vec::new();
    let refreshed_any = refresh_due_codex_accounts_with(
        vec![
            reauth_1,
            revoked_2,
            deactivated_3,
            healthy_4,
            retryable_5,
            retryable_cf_6,
            api_key_7,
        ],
        |id| {
            let updated = accounts_for_update
                .iter()
                .find(|account| account.id == id)
                .cloned()
                .expect("expected eligible keepalive account");
            called.push(id);
            async move { Ok(codex_account::CodexKeepaliveOutcome::Updated(updated)) }
        },
    )
    .await;

    clear_attempt_backoff("codex:healthy-4");
    clear_attempt_backoff("codex:retryable-401-5");
    clear_attempt_backoff("codex:retryable-403-6");
    assert!(refreshed_any);
    assert_eq!(
        called,
        vec!["healthy-4", "retryable-401-5", "retryable-403-6"]
    );
}

async fn refresh_due_cursor_accounts() -> bool {
    let (accounts, current_id) = match list_accounts_blocking("cursor", || {
        let accounts = cursor_account::list_accounts_checked()?;
        let current_id = cursor_account::resolve_current_account_id(&accounts);
        Ok((accounts, current_id))
    })
    .await
    {
        Ok(accounts) => accounts,
        Err(err) => {
            logger::log_warn(&format!(
                "[TokenKeeper][Cursor] 读取账号列表失败，跳过本轮保活: {}",
                err
            ));
            return false;
        }
    };

    let mut refreshed_any = false;
    let mut attempted_refreshes = 0usize;

    for account in accounts {
        if reached_platform_refresh_limit(attempted_refreshes) {
            break;
        }
        if !jwt_token_expires_soon(&account.access_token, TOKEN_REFRESH_LEAD_SECONDS) {
            continue;
        }

        let key = format!("cursor:{}", account.id);
        if !allow_attempt(&key) {
            continue;
        }

        attempted_refreshes += 1;
        match cursor_account::refresh_account_async(&account.id).await {
            Ok(updated) => {
                clear_attempt_backoff(&key);
                refreshed_any = true;
                if current_id.as_deref() == Some(updated.id.as_str()) {
                    sync_client("cursor", move || {
                        cursor_account::sync_refreshed_session(&account)
                    })
                    .await;
                }
                logger::log_info(&format!(
                    "[TokenKeeper][Cursor] Token 保活成功: account_id={}, email={}",
                    updated.id, updated.email
                ));
            }
            Err(err) => {
                mark_attempt_failure(&key);
                logger::log_warn(&format!(
                    "[TokenKeeper][Cursor] Token 保活失败，进入退避: account_id={}, error={}",
                    account.id, err
                ));
            }
        }
    }

    refreshed_any
}

async fn refresh_due_grok_accounts() -> bool {
    let accounts = match list_accounts_blocking("grok", grok_account::list_accounts_checked).await {
        Ok(accounts) => accounts,
        Err(error) => {
            logger::log_warn(&format!(
                "[TokenKeeper][Grok] 读取账号列表失败，跳过本轮保活: {}",
                error
            ));
            return false;
        }
    };

    let mut refreshed_any = false;
    let mut attempted_refreshes = 0usize;
    for account in accounts {
        if reached_platform_refresh_limit(attempted_refreshes) {
            break;
        }
        if account.auth_mode == crate::models::grok::GrokAuthMode::Cursor
            || account.status.as_deref() == Some("reauth_required")
            || !expires_at_seconds_due(account.expires_at)
        {
            continue;
        }

        let key = format!("grok:{}", account.id);
        if !allow_attempt(&key) {
            continue;
        }
        attempted_refreshes += 1;
        // 软刷新：未临近过期不轮换单次 refresh_token，并在刷新前吸收 CLI 已写回的 auth.json，避免互抢
        match grok_account::refresh_account(&account.id).await {
            Ok(updated) => {
                clear_attempt_backoff(&key);
                refreshed_any = true;
                // Grok 供应商账号（Codex 侧）用同一份 OAuth 令牌：刷新后写穿到运行中的 sidecar。
                crate::modules::codex_local_access::sync_grok_upstream_auth_files_in_background(
                    updated.id.clone(),
                );
                logger::log_info(&format!(
                    "[TokenKeeper][Grok] Token 保活成功: account_id={}, email={}",
                    updated.id, updated.email
                ));
            }
            Err(error) => {
                mark_attempt_failure(&key);
                logger::log_warn(&format!(
                    "[TokenKeeper][Grok] Token 保活失败，进入退避: account_id={}, error={}",
                    account.id, error
                ));
            }
        }
    }
    refreshed_any
}

async fn refresh_due_github_copilot_accounts() -> bool {
    let accounts = match list_accounts_blocking(
        "github_copilot",
        github_copilot_account::list_accounts_checked,
    )
    .await
    {
        Ok(accounts) => accounts,
        Err(err) => {
            logger::log_warn(&format!(
                "[TokenKeeper][GitHubCopilot] 读取账号列表失败，跳过本轮保活: {}",
                err
            ));
            return false;
        }
    };

    let mut refreshed_any = false;
    let mut attempted_refreshes = 0usize;
    for account in accounts {
        if reached_platform_refresh_limit(attempted_refreshes) {
            break;
        }
        if !expires_at_seconds_due(account.copilot_expires_at) {
            continue;
        }

        let key = format!("github_copilot:{}", account.id);
        if !allow_attempt(&key) {
            continue;
        }

        attempted_refreshes += 1;
        match github_copilot_account::refresh_account_token(&account.id).await {
            Ok(updated) => {
                clear_attempt_backoff(&key);
                refreshed_any = true;
                logger::log_info(&format!(
                    "[TokenKeeper][GitHubCopilot] Token 保活成功: account_id={}, login={}",
                    updated.id, updated.github_login
                ));
            }
            Err(err) => {
                mark_attempt_failure(&key);
                logger::log_warn(&format!(
                    "[TokenKeeper][GitHubCopilot] Token 保活失败，进入退避: account_id={}, error={}",
                    account.id, err
                ));
            }
        }
    }

    refreshed_any
}

async fn refresh_due_kiro_accounts() -> bool {
    let (accounts, current_id) = match list_accounts_blocking("kiro", || {
        let accounts = kiro_account::list_accounts_checked()?;
        let current_id = kiro_account::resolve_current_account_id(&accounts);
        Ok((accounts, current_id))
    })
    .await
    {
        Ok(accounts) => accounts,
        Err(err) => {
            logger::log_warn(&format!(
                "[TokenKeeper][Kiro] 读取账号列表失败，跳过本轮保活: {}",
                err
            ));
            return false;
        }
    };

    let mut refreshed_any = false;
    let mut attempted_refreshes = 0usize;

    for account in accounts {
        if reached_platform_refresh_limit(attempted_refreshes) {
            break;
        }
        if !expires_at_seconds_due(account.expires_at) {
            continue;
        }

        let key = format!("kiro:{}", account.id);
        if !allow_attempt(&key) {
            continue;
        }

        attempted_refreshes += 1;
        match kiro_account::refresh_account_token(&account.id).await {
            Ok(updated) => {
                clear_attempt_backoff(&key);
                refreshed_any = true;
                if current_id.as_deref() == Some(updated.id.as_str()) {
                    sync_client("kiro", move || {
                        kiro_instance::sync_refreshed_session(&account)
                    })
                    .await;
                }
                logger::log_info(&format!(
                    "[TokenKeeper][Kiro] Token 保活成功: account_id={}, email={}",
                    updated.id, updated.email
                ));
            }
            Err(err) => {
                mark_attempt_failure(&key);
                logger::log_warn(&format!(
                    "[TokenKeeper][Kiro] Token 保活失败，进入退避: account_id={}, error={}",
                    account.id, err
                ));
            }
        }
    }

    refreshed_any
}

async fn refresh_due_codebuddy_accounts() -> bool {
    let (accounts, current_id) = match list_accounts_blocking("codebuddy", || {
        let accounts = codebuddy_account::list_accounts_checked()?;
        let current_id = codebuddy_account::resolve_current_account_id(&accounts);
        Ok((accounts, current_id))
    })
    .await
    {
        Ok(accounts) => accounts,
        Err(err) => {
            logger::log_warn(&format!(
                "[TokenKeeper][CodeBuddy] 读取账号列表失败，跳过本轮保活: {}",
                err
            ));
            return false;
        }
    };

    let mut refreshed_any = false;
    let mut attempted_refreshes = 0usize;

    for account in accounts {
        if reached_platform_refresh_limit(attempted_refreshes) {
            break;
        }
        if !expires_at_seconds_due(account.expires_at) {
            continue;
        }

        let key = format!("codebuddy:{}", account.id);
        if !allow_attempt(&key) {
            continue;
        }

        attempted_refreshes += 1;
        match codebuddy_account::refresh_account_token(&account.id).await {
            Ok(updated) => {
                clear_attempt_backoff(&key);
                refreshed_any = true;
                if current_id.as_deref() == Some(updated.id.as_str()) {
                    sync_client("codebuddy", move || {
                        codebuddy_account::sync_account_to_default_client(&account)
                    })
                    .await;
                }
                // 刷新的 token 可能已轮换；只有该账号仍是终端跟随指针记录的最后一次
                // 显式选择时才回写全局 CLI 登录态，避免另一地区的保活覆盖当前选择。
                if crate::modules::codebuddy_terminal_follow::pointer_points_to(
                    crate::modules::codebuddy_cli::Region::International,
                    &updated.id,
                ) {
                    if let Err(err) = crate::modules::codebuddy_cli::refresh_selected_cli_account(
                        &updated,
                        crate::modules::codebuddy_cli::Region::International,
                    ) {
                        logger::log_warn(&format!(
                            "[TokenKeeper][CodeBuddy] CLI 默认登录态回写失败: error={}",
                            err
                        ));
                    }
                }
                logger::log_info(&format!(
                    "[TokenKeeper][CodeBuddy] Token 保活成功: account_id={}, email={}",
                    updated.id, updated.email
                ));
            }
            Err(err) => {
                mark_attempt_failure(&key);
                logger::log_warn(&format!(
                    "[TokenKeeper][CodeBuddy] Token 保活失败，进入退避: account_id={}, error={}",
                    account.id, err
                ));
            }
        }
    }

    refreshed_any
}

#[test]
fn codebuddy_cn_renewal_accepts_desktop_milliseconds_and_legacy_seconds() {
    let now = now_ts_ms();
    for divisor in [1, 1000] {
        assert!(codebuddy_cn_due(Some((now + 600_000) / divisor)));
        assert!(codebuddy_cn_due(Some((now - 60_000) / divisor)));
        assert!(!codebuddy_cn_due(Some((now + 3_600_000) / divisor)));
    }
}

pub(super) fn codebuddy_cn_due(expires_at: Option<i64>) -> bool {
    expires_at_milliseconds_due(expires_at.map(codebuddy_cn_account::expiry_millis))
}

async fn refresh_due_codebuddy_cn_accounts() -> bool {
    let (accounts, current_id) = match list_accounts_blocking("codebuddy_cn", || {
        let accounts = codebuddy_cn_account::list_accounts_checked()?;
        let current_id = codebuddy_cn_account::resolve_current_account_id(&accounts);
        Ok((accounts, current_id))
    })
    .await
    {
        Ok(accounts) => accounts,
        Err(err) => {
            logger::log_warn(&format!(
                "[TokenKeeper][CodeBuddyCN] 读取账号列表失败，跳过本轮保活: {}",
                err
            ));
            return false;
        }
    };

    let mut refreshed_any = false;
    let mut attempted_refreshes = 0usize;

    for account in accounts {
        if reached_platform_refresh_limit(attempted_refreshes) {
            break;
        }
        if !codebuddy_cn_due(account.expires_at) {
            continue;
        }

        let key = format!("codebuddy_cn:{}", account.id);
        if !allow_attempt(&key) {
            continue;
        }

        attempted_refreshes += 1;
        match codebuddy_cn_account::refresh_account_token(&account.id).await {
            Ok(updated) if !codebuddy_cn_account::login_changed(&account, &updated) => {
                // A live desktop may own renewal. A quota read alone never
                // authorizes rewriting its login or the selected terminal.
                clear_attempt_backoff(&key);
                refreshed_any = true;
                logger::log_info("[TokenKeeper][CodeBuddyCN] 登录凭据未变，跳过客户端写入");
            }
            Ok(updated) => {
                clear_attempt_backoff(&key);
                refreshed_any = true;
                if current_id.as_deref() == Some(updated.id.as_str()) {
                    sync_client("codebuddy_cn", move || {
                        codebuddy_cn_account::sync_account_to_default_client(&account)
                    })
                    .await;
                }
                // 同国际版：仅当该账号仍是最后一次显式选择时回写全局 CLI 登录态。
                if crate::modules::codebuddy_terminal_follow::pointer_points_to(
                    crate::modules::codebuddy_cli::Region::China,
                    &updated.id,
                ) {
                    if let Err(err) = crate::modules::codebuddy_cli::refresh_selected_cli_account(
                        &updated,
                        crate::modules::codebuddy_cli::Region::China,
                    ) {
                        logger::log_warn(&format!(
                            "[TokenKeeper][CodeBuddyCN] CLI 默认登录态回写失败: error={}",
                            err
                        ));
                    }
                }
                logger::log_info(&format!(
                    "[TokenKeeper][CodeBuddyCN] Token 保活成功: account_id={}, email={}",
                    updated.id, updated.email
                ));
            }
            Err(err) => {
                mark_attempt_failure(&key);
                logger::log_warn(&format!(
                    "[TokenKeeper][CodeBuddyCN] Token 保活失败，进入退避: account_id={}, error={}",
                    account.id, err
                ));
            }
        }
    }

    refreshed_any
}

fn workbuddy_due(account: &crate::models::workbuddy::WorkbuddyAccount) -> bool {
    workbuddy_account::renewal::due(account, now_ts_ms())
}

#[test]
fn workbuddy_renewal_uses_desktop_milliseconds() {
    let now = now_ts_ms();
    let mut account: crate::models::workbuddy::WorkbuddyAccount = serde_json::from_value(serde_json::json!({
        "id":"wb-test", "email":"test@example.test", "created_at":1, "last_used":1,
        "access_token":"fixture", "refresh_token":"refresh",
        "auth_raw":{"auth":{"lastRefreshTime":now-600_000}}
    })).unwrap();
    for remaining in [-60_000, 600_000] {
        account.expires_at = Some(now + remaining);
        assert!(workbuddy_due(&account), "remaining={remaining}");
    }
    account.expires_at = Some(now + 172_800_000);
    assert!(!workbuddy_due(&account));
}

async fn refresh_due_workbuddy_accounts() -> bool {
    let (accounts, mut refreshed_any) = match list_accounts_blocking("workbuddy", workbuddy_account::renewal::keeper_accounts).await {
        Ok(accounts) => accounts,
        Err(err) => {
            logger::log_warn(&format!(
                "[TokenKeeper][WorkBuddy] 读取账号列表失败，跳过本轮保活: {}",
                err
            ));
            return false;
        }
    };

    let mut attempted_refreshes = 0usize;

    for account in accounts {
        if reached_platform_refresh_limit(attempted_refreshes) {
            break;
        }
        if !workbuddy_due(&account) {
            continue;
        }

        if account.quota_query_last_error.as_deref()
            == Some(super::workbuddy_oauth::REAUTH_REQUIRED)
        {
            continue;
        }
        let key = format!("workbuddy:{}", account.id);
        if !allow_attempt(&key) {
            continue;
        }

        attempted_refreshes += 1;
        match workbuddy_account::maintain_session(&account.id).await {
            Ok(updated) if workbuddy_due(&updated) => {
                mark_attempt_failure(&key);
                logger::log_warn("[TokenKeeper][WorkBuddy] 凭据未续期，进入退避");
            }
            Ok(_) => {
                clear_attempt_backoff(&key);
                refreshed_any = true;
                logger::log_info("[TokenKeeper][WorkBuddy] stage=keeper result=ok");
            }
            Err(err) => {
                mark_attempt_failure(&key);
                logger::log_warn(if err == super::workbuddy_oauth::REAUTH_REQUIRED {
                    "[TokenKeeper][WorkBuddy] stage=keeper result=reauth_required"
                } else {
                    "[TokenKeeper][WorkBuddy] stage=keeper result=backoff"
                });
            }
        }
    }

    refreshed_any
}

async fn refresh_due_minimax_code_accounts() -> bool {
    let accounts = match list_accounts_blocking(
        "minimaxcode",
        minimax_code_account::list_accounts_checked,
    )
    .await
    {
        Ok(accounts) => accounts,
        Err(err) => {
            logger::log_warn(&format!(
                "[TokenKeeper][MiniMax Code] 读取账号列表失败，跳过本轮保活: {}",
                err
            ));
            return false;
        }
    };

    let mut refreshed_any = false;
    let mut attempted_refreshes = 0usize;

    for account in accounts {
        if reached_platform_refresh_limit(attempted_refreshes) {
            break;
        }
        // MiniMax stores `expires_at` in epoch milliseconds (see `expiresAtMs`).
        if !expires_at_milliseconds_due(account.expires_at) {
            continue;
        }

        let key = format!("minimaxcode:{}", account.id);
        if !allow_attempt(&key) {
            continue;
        }

        attempted_refreshes += 1;
        match minimax_code_account::refresh_account_token(&account.id).await {
            Ok(updated) => {
                clear_attempt_backoff(&key);
                refreshed_any = true;
                logger::log_info(&format!(
                    "[TokenKeeper][MiniMax Code] Token 保活成功: account_id={}, email={}",
                    updated.id, updated.email
                ));
            }
            Err(err) => {
                mark_attempt_failure(&key);
                logger::log_warn(&format!(
                    "[TokenKeeper][MiniMax Code] Token 保活失败，进入退避: account_id={}, error={}",
                    account.id, err
                ));
            }
        }
    }

    refreshed_any
}

async fn refresh_due_trae_accounts() -> bool {
    let (accounts, current_id, protection_map) = match list_accounts_blocking("trae", || {
        let accounts = trae_account::list_accounts_checked()?;
        let current_id = trae_account::resolve_current_account_id(&accounts);
        let protection_map =
            trae_account::resolve_running_account_refresh_protection_map(&accounts);
        Ok((accounts, current_id, protection_map))
    })
    .await
    {
        Ok(accounts) => accounts,
        Err(err) => {
            logger::log_warn(&format!(
                "[TokenKeeper][Trae] 读取账号列表失败，跳过本轮保活: {}",
                err
            ));
            return false;
        }
    };

    let mut refreshed_any = false;
    let mut attempted_refreshes = 0usize;

    for account in accounts {
        if reached_platform_refresh_limit(attempted_refreshes) {
            break;
        }
        let refresh_due = trae_account::should_refresh_token_by_official_window(&account);

        if refresh_due {
            let key = format!("trae_refresh:{}", account.id);
            if !allow_attempt(&key) {
                continue;
            }

            attempted_refreshes += 1;
            if let Some(storage_path) = protection_map.get(account.id.as_str()) {
                logger::log_info(&format!(
                    "[TokenKeeper][Trae] 账号正在运行中的 Trae 客户端实例中使用，改为仅额度刷新: account_id={}, storage_path={}",
                    account.id,
                    storage_path
                        .as_ref()
                        .map(|path| path.display().to_string())
                        .unwrap_or_else(|| "-".to_string())
                ));
                match trae_account::refresh_account_usage_only_async(
                    &account.id,
                    storage_path.as_deref(),
                )
                .await
                {
                    Ok(updated) => {
                        clear_attempt_backoff(&key);
                        mark_trae_strict_check_done(updated.id.as_str());
                        refreshed_any = true;
                        logger::log_info(&format!(
                            "[TokenKeeper][Trae] 仅额度刷新成功: account_id={}, email={}",
                            updated.id, updated.email
                        ));
                    }
                    Err(err) => {
                        let backoff = trae_refresh_failure_backoff_seconds(err.as_str());
                        mark_attempt_failure_with_backoff(&key, backoff);
                        logger::log_warn(&format!(
                            "[TokenKeeper][Trae] 仅额度刷新失败，进入退避 {}s: account_id={}, error={}",
                            backoff, account.id, err
                        ));
                    }
                }
                continue;
            }

            match trae_account::refresh_account_async(&account.id).await {
                Ok(updated) => {
                    clear_attempt_backoff(&key);
                    mark_trae_strict_check_done(updated.id.as_str());
                    refreshed_any = true;
                    // Never inject while this account is live in a Trae process; inject itself
                    // also refuses live storage, but skip early for clearer logs.
                    if current_id.as_deref() == Some(updated.id.as_str()) {
                        if protection_map.contains_key(updated.id.as_str()) {
                            logger::log_info(&format!(
                                "[TokenKeeper][Trae] 账号受运行中保护，跳过本地回写: account_id={}",
                                updated.id
                            ));
                        } else {
                            sync_client("trae", move || {
                                let platform = trae_account::resolve_account_platform_kind(&account);
                                if process::is_trae_running_for_platform(platform) {
                                    logger::log_info(&format!(
                                        "[TokenKeeper][Trae] {} 运行中，跳过当前账号本地回写: account_id={}",
                                        platform.display_name(), account.id
                                    ));
                                    return Ok(());
                                }
                                trae_account::sync_refreshed_session(&account)
                            }).await;
                        }
                    }
                    logger::log_info(&format!(
                        "[TokenKeeper][Trae] Token 保活成功: account_id={}, email={}",
                        updated.id, updated.email
                    ));
                }
                Err(err) => {
                    let backoff = trae_refresh_failure_backoff_seconds(err.as_str());
                    mark_attempt_failure_with_backoff(&key, backoff);
                    logger::log_warn(&format!(
                        "[TokenKeeper][Trae] Token 保活失败，进入退避 {}s: account_id={}, error={}",
                        backoff, account.id, err
                    ));
                }
            }
            continue;
        }

        if current_id.as_deref() != Some(account.id.as_str()) {
            continue;
        }
        if !should_run_trae_strict_check(account.id.as_str()) {
            continue;
        }

        let strict_key = format!("trae_strict:{}", account.id);
        if !allow_attempt(&strict_key) {
            continue;
        }

        match trae_account::check_login_token(&account.id).await {
            Ok(verdict) => {
                clear_attempt_backoff(&strict_key);
                mark_trae_strict_check_done(account.id.as_str());
                if verdict.is_valid {
                    logger::log_info(&format!(
                        "[TokenKeeper][Trae] 严格校验通过: account_id={}",
                        account.id
                    ));
                } else {
                    logger::log_warn(&format!(
                        "[TokenKeeper][Trae] 严格校验未通过: account_id={}, error_code={}, is_login={}",
                        account.id,
                        verdict.error_code.as_deref().unwrap_or("-"),
                        verdict
                            .is_login
                            .map(|value| if value { "true" } else { "false" })
                            .unwrap_or("-")
                    ));
                }
            }
            Err(err) => {
                mark_attempt_failure(&strict_key);
                logger::log_warn(&format!(
                    "[TokenKeeper][Trae] 严格校验失败，进入退避: account_id={}, error={}",
                    account.id, err
                ));
            }
        }
    }

    refreshed_any
}
