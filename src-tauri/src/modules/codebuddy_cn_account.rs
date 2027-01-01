use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;
use tauri::Emitter;

use crate::models::codebuddy::{
    CodebuddyAccount, CodebuddyAccountIndex, CodebuddyOAuthCompletePayload,
};
use crate::modules::{account, codebuddy_cn_oauth, logger};

const ACCOUNTS_INDEX_FILE: &str = "codebuddy_cn_accounts.json";
const ACCOUNTS_DIR: &str = "codebuddy_cn_accounts";
const CODEBUDDY_QUOTA_ALERT_COOLDOWN_SECONDS: i64 = 10 * 60;
const CODEBUDDY_SECRET_EXTENSION_ID: &str = "tencent-cloud.coding-copilot";
const CODEBUDDY_SECRET_KEY: &str = "planning-genie.new.accessTokencn";

lazy_static::lazy_static! {
    static ref CODEBUDDY_ACCOUNT_INDEX_LOCK: Mutex<()> = Mutex::new(());
    static ref CODEBUDDY_QUOTA_ALERT_LAST_SENT: Mutex<HashMap<String, i64>> = Mutex::new(HashMap::new());
}

fn now_ts() -> i64 {
    chrono::Utc::now().timestamp()
}

fn get_data_dir() -> Result<PathBuf, String> {
    account::get_data_dir()
}

fn get_accounts_dir() -> Result<PathBuf, String> {
    let base = get_data_dir()?;
    let dir = base.join(ACCOUNTS_DIR);
    if !dir.exists() {
        fs::create_dir_all(&dir).map_err(|e| format!("创建 CodeBuddy 账号目录失败: {}", e))?;
    }
    Ok(dir)
}

fn get_accounts_index_path() -> Result<PathBuf, String> {
    Ok(get_data_dir()?.join(ACCOUNTS_INDEX_FILE))
}

pub fn accounts_index_path_string() -> Result<String, String> {
    Ok(crate::modules::provider_account_index::storage_path::<CodebuddyAccountIndex>(&get_accounts_index_path()?)?
        .to_string_lossy().into_owned())
}

fn normalize_account_id(account_id: &str) -> Result<String, String> {
    let trimmed = account_id.trim();
    if trimmed.is_empty() {
        return Err("账号 ID 不能为空".to_string());
    }
    if trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains("..") {
        return Err("账号 ID 非法，包含路径字符".to_string());
    }
    let valid = trimmed
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == '.');
    if !valid {
        return Err("账号 ID 非法，仅允许字母/数字/._-".to_string());
    }
    Ok(trimmed.to_string())
}

fn resolve_account_file_path(account_id: &str) -> Result<PathBuf, String> {
    let normalized = normalize_account_id(account_id)?;
    Ok(get_accounts_dir()?.join(format!("{}.json", normalized)))
}

pub fn load_account(account_id: &str) -> Option<CodebuddyAccount> {
    let account_path = resolve_account_file_path(account_id).ok()?;
    if !account_path.exists() {
        return None;
    }
    let content = fs::read_to_string(&account_path).ok()?;
    match crate::modules::secure_account_storage::deserialize_account_file::<CodebuddyAccount>(
        &account_path,
        &content,
    ) {
        Ok((account, needs_rotation)) => {
            if needs_rotation {
                let account_for_rewrite = account.clone();
                crate::modules::deferred_account_rewrite::schedule_account_rewrite_if_unchanged(
                    "codebuddy_cn",
                    account_for_rewrite.id.clone(),
                    account_path.clone(),
                    content.as_bytes(),
                    move || {
                        crate::modules::secure_account_storage::serialize_account_file(
                            "codebuddy_cn",
                            &account_for_rewrite,
                        )
                    },
                );
            }
            Some(account)
        }
        Err(_) => None,
    }
}

fn load_account_for_list(account_id: &str) -> Option<CodebuddyAccount> {
    let root = get_data_dir().ok()?;
    let id = normalize_account_id(account_id).ok()?;
    let path = root.join(ACCOUNTS_DIR).join(format!("{id}.json"));
    crate::modules::secure_account_storage::read_for_account_list(&root, &path, &id)
}

fn save_account_file(account: &CodebuddyAccount) -> Result<(), String> {
    let path = resolve_account_file_path(account.id.as_str())?;
    crate::modules::secure_account_storage::write_account_preserving_switch_time(&path, "codebuddy_cn", account)
        .map_err(|e| format!("保存账号失败: {}", e))
}

// Records the last switch time for a CodeBuddy CN account (used by the
// inject/switch command). ponytail: O(n) load+save of a single account file.
pub fn touch_last_used(account_id: &str) -> Result<(), String> {
    let _guard = CODEBUDDY_ACCOUNT_INDEX_LOCK
        .lock()
        .map_err(|e| e.to_string())?;
    let _writer = index_store()?.lock_writes()?;
    let mut account = load_account(account_id)
        .ok_or_else(|| format!("CodeBuddy CN account not found: {}", account_id))?;
    account.last_switched_at = Some(now_ts());
    save_account_file(&account)?;
    logger::log_info(&format!(
        "[CN DIAG] touch_last_used: account_id={} -> last_used={}",
        account_id, account.last_used
    ));
    Ok(())
}

fn load_account_index_checked() -> Result<CodebuddyAccountIndex, String> {
    crate::modules::provider_account_index::checked(
        &get_accounts_index_path()?,
        crate::modules::provider_index_maintenance::schedule,
        repair_account_index_from_details,
        |index| index.accounts.is_empty(),
    )
}

fn save_account_index(index: &CodebuddyAccountIndex) -> Result<(), String> {
    crate::modules::provider_account_index::save(&get_accounts_index_path()?, index)
}

fn repair_account_index_from_details(reason: &str) -> Option<CodebuddyAccountIndex> {
    let accounts_dir = get_data_dir().ok()?.join(ACCOUNTS_DIR);
    let mut accounts = crate::modules::account_index_repair::load_accounts_from_details(
        &accounts_dir,
        load_account_for_list,
    )
    .ok()?;

    if accounts.is_empty() {
        return None;
    }

    crate::modules::account_index_repair::sort_accounts_by_recency(
        &mut accounts,
        |account| account.last_used,
        |account| account.created_at,
        |account| account.id.as_str(),
    );

    let mut index = CodebuddyAccountIndex::new();
    index.accounts = accounts.iter().map(|account| account.summary()).collect();

    logger::log_warn(&format!(
        "账号索引不可用，使用详情恢复列表: reason={reason}, accounts={}",
        index.accounts.len()
    ));
    Some(index)
}

fn index_store() -> Result<
    crate::modules::antigravity_account_index_store::IndexStore<CodebuddyAccountIndex>,
    String,
> {
    crate::modules::provider_account_index::store(&get_accounts_index_path()?)
}

crate::modules::provider_identity::account_writes!(
    CodebuddyAccountIndex,
    CodebuddyAccount,
    CODEBUDDY_ACCOUNT_INDEX_LOCK
);

fn normalize_non_empty(value: Option<&str>) -> Option<String> {
    value.and_then(|raw| {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

fn normalize_identity(value: Option<&str>) -> Option<String> {
    normalize_non_empty(value).map(|v| v.to_lowercase())
}

fn normalize_email_identity(value: Option<&str>) -> Option<String> {
    normalize_non_empty(value).and_then(|raw| {
        let lowered = raw.to_lowercase();
        if lowered.contains('@') {
            Some(lowered)
        } else {
            None
        }
    })
}

fn merge_string_list(
    primary: Option<Vec<String>>,
    secondary: Option<Vec<String>>,
) -> Option<Vec<String>> {
    let mut merged = Vec::new();
    let mut seen = HashSet::new();
    for source in [primary, secondary] {
        if let Some(values) = source {
            for value in values {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let key = trimmed.to_lowercase();
                if seen.insert(key) {
                    merged.push(trimmed.to_string());
                }
            }
        }
    }
    if merged.is_empty() {
        None
    } else {
        Some(merged)
    }
}

fn fill_if_none<T: Clone>(target: &mut Option<T>, source: &Option<T>) {
    if target.is_none() {
        *target = source.clone();
    }
}

fn merge_duplicate_account(primary: &mut CodebuddyAccount, dup: &CodebuddyAccount) {
    if primary.email.trim().is_empty() && !dup.email.trim().is_empty() {
        primary.email = dup.email.clone();
    }
    if primary.access_token.trim().is_empty() && !dup.access_token.trim().is_empty() {
        primary.access_token = dup.access_token.clone();
    }
    fill_if_none(&mut primary.uid, &dup.uid);
    fill_if_none(&mut primary.nickname, &dup.nickname);
    fill_if_none(&mut primary.enterprise_id, &dup.enterprise_id);
    fill_if_none(&mut primary.enterprise_name, &dup.enterprise_name);
    fill_if_none(&mut primary.refresh_token, &dup.refresh_token);
    fill_if_none(&mut primary.token_type, &dup.token_type);
    fill_if_none(&mut primary.expires_at, &dup.expires_at);
    fill_if_none(&mut primary.domain, &dup.domain);
    fill_if_none(&mut primary.plan_type, &dup.plan_type);
    fill_if_none(&mut primary.dosage_notify_code, &dup.dosage_notify_code);
    fill_if_none(&mut primary.payment_type, &dup.payment_type);
    fill_if_none(&mut primary.quota_raw, &dup.quota_raw);
    fill_if_none(&mut primary.auth_raw, &dup.auth_raw);
    fill_if_none(&mut primary.profile_raw, &dup.profile_raw);
    fill_if_none(&mut primary.usage_raw, &dup.usage_raw);
    fill_if_none(&mut primary.status, &dup.status);
    fill_if_none(
        &mut primary.quota_query_last_error,
        &dup.quota_query_last_error,
    );
    fill_if_none(
        &mut primary.quota_query_last_error_at,
        &dup.quota_query_last_error_at,
    );
    // 签到字段合并：保留最新的签到时间，累加连续签到天数（如果两者都已签到）
    if let (Some(primary_time), Some(dup_time)) = (primary.last_checkin_time, dup.last_checkin_time)
    {
        if dup_time > primary_time {
            primary.last_checkin_time = Some(dup_time);
        }
    } else if primary.last_checkin_time.is_none() {
        primary.last_checkin_time = dup.last_checkin_time;
    }
    // 连续签到天数取最大值（合并时保守处理）
    if dup.checkin_streak > primary.checkin_streak {
        primary.checkin_streak = dup.checkin_streak;
    }
    if primary.checkin_rewards.is_none() {
        primary.checkin_rewards = dup.checkin_rewards.clone();
    }

    primary.tags = merge_string_list(primary.tags.clone(), dup.tags.clone());
    primary.created_at = primary.created_at.min(dup.created_at);
    primary.last_used = primary.last_used.max(dup.last_used);
    primary.last_switched_at = primary.last_switched_at.max(dup.last_switched_at);
}

pub(super) fn identity_maintenance() -> crate::modules::provider_identity_maintenance::Batch {
    crate::modules::provider_identity_maintenance::batch::<CodebuddyAccountIndex, CodebuddyAccount, _>(
        "codebuddy_cn",
        get_accounts_index_path,
        &CODEBUDDY_ACCOUNT_INDEX_LOCK,
        resolve_account_file_path,
        CodebuddyAccount::summary,
        merge_duplicate_account,
        crate::modules::codebuddy_cn_instance::load_instance_store,
    )
}

pub fn list_accounts() -> Vec<CodebuddyAccount> {
    list_accounts_checked().unwrap_or_else(|error| {
        logger::log_warn(&format!("[CodeBuddy CN Account] {error}"));
        Vec::new()
    })
}

pub fn list_accounts_checked() -> Result<Vec<CodebuddyAccount>, String> {
    let index = load_account_index_checked()?;
    let accounts = crate::modules::provider_account_index::load_indexed_details(
        index.accounts.iter().map(|summary| summary.id.as_str()),
        load_account_for_list,
    )
    .0;
    if !index.accounts.is_empty() && accounts.is_empty() {
        return Err("CodeBuddy CN 账号索引中存在账号，但详情文件均无法读取；已保留前端缓存，请从账号备份或本地账号文件恢复。".to_string());
    }
    Ok(accounts)
}

fn apply_payload(account: &mut CodebuddyAccount, payload: CodebuddyOAuthCompletePayload) {
    let incoming_email = payload.email.trim().to_string();
    if !incoming_email.is_empty() {
        account.email = incoming_email;
    }
    if payload
        .uid
        .as_deref()
        .is_some_and(|uid| !uid.trim().is_empty())
    {
        account.uid = payload.uid;
    }
    account.nickname = payload.nickname;
    if payload.enterprise_id.is_some() {
        account.enterprise_id = payload.enterprise_id;
    }
    account.enterprise_name = payload.enterprise_name;
    account.access_token = payload.access_token;
    account.refresh_token = payload.refresh_token;
    account.token_type = payload.token_type;
    account.expires_at = payload.expires_at;
    account.domain = payload.domain;
    if payload.plan_type.is_some() {
        account.plan_type = payload.plan_type;
    }
    if payload.dosage_notify_code.is_some() {
        account.dosage_notify_code = payload.dosage_notify_code;
    }
    if payload.dosage_notify_zh.is_some() {
        account.dosage_notify_zh = payload.dosage_notify_zh;
    }
    if payload.dosage_notify_en.is_some() {
        account.dosage_notify_en = payload.dosage_notify_en;
    }
    if payload.payment_type.is_some() {
        account.payment_type = payload.payment_type;
    }
    if payload.quota_raw.is_some() {
        account.quota_raw = payload.quota_raw;
    }
    account.auth_raw = payload.auth_raw;
    if payload.profile_raw.is_some() {
        account.profile_raw = payload.profile_raw;
    }
    if payload.usage_raw.is_some() {
        account.usage_raw = payload.usage_raw;
    }
    account.status = payload.status;
    account.status_reason = payload.status_reason;

    // 更新签到信息（如果提供）
    if payload.last_checkin_time.is_some() {
        account.last_checkin_time = payload.last_checkin_time;
    }
    // OAuth returns zero for the streak when no check-in data was sent.
    if payload.last_checkin_time.is_some() || payload.checkin_rewards.is_some() || payload.checkin_streak > 0 {
        account.checkin_streak = payload.checkin_streak;
    }
    if payload.checkin_rewards.is_some() {
        account.checkin_rewards = payload.checkin_rewards.clone();
    }

    account.last_used = now_ts();
}

const REAUTH_ACCOUNT_MISMATCH: &str = "CODEBUDDY_CN_REAUTH_ACCOUNT_MISMATCH";

fn matches_reauthorization_target(
    account: &CodebuddyAccount,
    payload: &CodebuddyOAuthCompletePayload,
) -> bool {
    let incoming_uid = normalize_identity(payload.uid.as_deref());
    let incoming_email = normalize_email_identity(Some(payload.email.as_str()));
    super::workbuddy_account::account_matches_payload_identity(
        normalize_identity(account.uid.as_deref()).as_ref(),
        normalize_email_identity(Some(account.email.as_str())).as_ref(),
        incoming_uid.as_ref(),
        incoming_email.as_ref(),
    ) && normalize_non_empty(account.enterprise_id.as_deref())
        == normalize_non_empty(payload.enterprise_id.as_deref())
}

fn checked_reauthorization_target(
    id: &str,
    account: Option<CodebuddyAccount>,
    payload: &CodebuddyOAuthCompletePayload,
) -> Result<CodebuddyAccount, String> {
    let account = account.ok_or("无法读取已有账号详情，请重试")?;
    if account.id != id || !matches_reauthorization_target(&account, payload) {
        return Err(REAUTH_ACCOUNT_MISMATCH.into());
    }
    Ok(account)
}

pub fn upsert_account(payload: CodebuddyOAuthCompletePayload) -> Result<CodebuddyAccount, String> {
    upsert_account_with_target(payload, None)
}

pub fn upsert_account_with_target(
    payload: CodebuddyOAuthCompletePayload,
    reauth_account_id: Option<&str>,
) -> Result<CodebuddyAccount, String> {
    let _lock = CODEBUDDY_ACCOUNT_INDEX_LOCK
        .lock()
        .map_err(|_| "获取 CodeBuddy 账号锁失败".to_string())?;
    let now = now_ts();
    let _writer = index_store()?.lock_writes()?;

    let incoming_uid = normalize_identity(payload.uid.as_deref());
    let incoming_email = normalize_email_identity(Some(payload.email.as_str()));

    let generated_id = incoming_uid
        .or(incoming_email)
        .map(|seed| {
            format!(
                "codebuddy_cn_{:x}",
                md5::compute(seed.to_lowercase().as_bytes())
            )
        })
        .unwrap_or_else(|| {
            crate::modules::provider_identity::unidentified_id(
                "codebuddy_cn",
                payload.enterprise_id.as_deref(),
                &payload.access_token,
            )
        });
    let incoming = crate::modules::provider_identity::identity(
        "codebuddy",
        payload.uid.as_deref(),
        &payload.email,
        payload.enterprise_id.as_deref(),
    );
    let mut index = crate::modules::provider_identity::matching_index(
        &index_store()?,
        &incoming,
        reauth_account_id.unwrap_or(&generated_id),
        load_account_index_checked,
    )?;

    let (account_id, existing) = if let Some(id) = reauth_account_id {
        let account = checked_reauthorization_target(id, load_account(id), &payload)?;
        (id.to_owned(), Some(account))
    } else {
        resolve_account(&index, &incoming, generated_id)?
    };
    let tags = existing.as_ref().and_then(|a| a.tags.clone());
    let created_at = existing.as_ref().map(|a| a.created_at).unwrap_or(now);

    let mut account = existing.unwrap_or(CodebuddyAccount {
        last_switched_at: None,
        id: account_id.clone(),
        email: payload.email.clone(),
        uid: payload.uid.clone(),
        nickname: payload.nickname.clone(),
        enterprise_id: payload.enterprise_id.clone(),
        enterprise_name: payload.enterprise_name.clone(),
        tags,
        access_token: payload.access_token.clone(),
        refresh_token: payload.refresh_token.clone(),
        token_type: payload.token_type.clone(),
        expires_at: payload.expires_at,
        domain: payload.domain.clone(),
        plan_type: payload.plan_type.clone(),
        dosage_notify_code: payload.dosage_notify_code.clone(),
        dosage_notify_zh: payload.dosage_notify_zh.clone(),
        dosage_notify_en: payload.dosage_notify_en.clone(),
        payment_type: payload.payment_type.clone(),
        quota_raw: payload.quota_raw.clone(),
        auth_raw: payload.auth_raw.clone(),
        profile_raw: payload.profile_raw.clone(),
        usage_raw: payload.usage_raw.clone(),
        status: payload.status.clone(),
        status_reason: payload.status_reason.clone(),

        // 签到字段默认值
        last_checkin_time: None,
        checkin_streak: 0,
        checkin_rewards: None,

        quota_query_last_error: None,
        quota_query_last_error_at: None,
        usage_updated_at: None,
        created_at,
        last_used: now,
    });

    if reauth_account_id.is_some() {
        account.record_quota_refresh_result(None);
    }
    apply_payload(&mut account, payload);
    account.id = account_id;
    account.created_at = created_at;
    account.last_used = now;

    save_indexed_account(&mut index, &account)?;

    logger::log_info(&format!(
        "CodeBuddy 账号已保存: id={}, email={}",
        account.id, account.email
    ));
    Ok(account)
}

// The desktop can rotate its login independently. Only take a complete, newer
// grant for the same CN user and tenant. Never merge the account metadata.
fn adopt_newer_login(account: &mut CodebuddyAccount, local: CodebuddyOAuthCompletePayload) -> bool {
    let Some(uid) = account
        .uid
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    else {
        return false;
    };
    let Some(expiry) = local.expires_at.map(expiry_millis) else {
        return false;
    };
    let refreshed_at = |raw: Option<&Value>| {
        let raw = raw?;
        let auth = raw.get("auth").unwrap_or(raw);
        json_object_i64_field(auth.as_object()?, &["lastRefreshTime"]).filter(|v| *v > 0).map(expiry_millis)
    };
    let newer = match (refreshed_at(account.auth_raw.as_ref()), refreshed_at(local.auth_raw.as_ref())) {
        (Some(previous), Some(updated)) => updated > previous,
        _ => account.expires_at.map(expiry_millis).is_some_and(|old| expiry > old),
    };
    if !newer || local.uid.as_deref().map(str::trim) != Some(uid)
        || !super::provider_token_keeper::same_buddy_owner(
            account.uid.as_deref(),
            account.enterprise_id.as_deref(),
            local.uid.as_deref(),
            local.enterprise_id.as_deref(),
        )
        || expiry <= chrono::Utc::now().timestamp_millis()
        || local.access_token.is_empty()
        || (account.access_token == local.access_token && account.refresh_token == local.refresh_token)
        || local
            .refresh_token
            .as_deref()
            .is_none_or(|value| value.is_empty())
    {
        return false;
    }
    account.access_token = local.access_token;
    account.refresh_token = local.refresh_token;
    account.expires_at = Some(expiry);
    account.auth_raw = local.auth_raw;
    account.token_type = local.token_type;
    account.domain = local.domain.or_else(|| account.domain.take());
    true
}

fn refresh_source(
    account: &CodebuddyAccount,
    desktop: Option<(CodebuddyOAuthCompletePayload, bool)>,
) -> (CodebuddyAccount, bool) {
    let mut source = account.clone();
    // The IDE may rotate a grant before the saved access token expires.
    // Check the current account's complete login before the first quota request.
    if let Some((local, running)) = desktop {
        let owned = running && source.uid.is_some() && local.uid.is_some()
            && super::provider_token_keeper::same_buddy_owner(
                source.uid.as_deref(), source.enterprise_id.as_deref(),
                local.uid.as_deref(), local.enterprise_id.as_deref(),
            ) && super::provider_token_keeper::same_session(
                &source.access_token, source.refresh_token.as_deref(),
                &local.access_token, local.refresh_token.as_deref(),
            );
        if owned || adopt_newer_login(&mut source, local) {
            return (source, false);
        }
    }
    let renew = super::provider_token_keeper::codebuddy_cn_due(account.expires_at)
        || account.status.as_deref() == Some("expired");
    (source, renew)
}

async fn current_desktop_login(
    account: &CodebuddyAccount,
) -> Option<(CodebuddyOAuthCompletePayload, bool)> {
    let id = account.id.clone();
    let need_process_check = super::provider_token_keeper::codebuddy_cn_due(account.expires_at)
        || account.status.as_deref() == Some("expired");
    let read = tokio::task::spawn_blocking(move || {
        if super::provider_current_state::get_current_account_id("codebuddy_cn")?.as_deref()
            != Some(&id)
        {
            return Ok(None);
        }
        let local = import_payload_from_local()?;
        let running = need_process_check && local.is_some() && super::process::resolve_codebuddy_cn_pid(None, None).is_some();
        Ok::<_, String>(local.map(|local| (local, running)))
    });
    match tokio::time::timeout(std::time::Duration::from_secs(10), read).await {
        Ok(Ok(Ok(login))) => return login,
        Ok(Ok(Err(error))) => {
            logger::log_warn(&format!("[CodeBuddy CN] 读取当前登录失败: {error}"))
        }
        Ok(Err(error)) => {
            logger::log_warn(&format!("[CodeBuddy CN] 读取当前登录任务失败: {error}"))
        }
        Err(_) => logger::log_warn("[CodeBuddy CN] 读取当前登录超时"),
    }
    None
}

async fn refresh_account_token_once(account_id: &str) -> Result<CodebuddyAccount, String> {
    crate::modules::platform_account_proxy::with_route("codebuddy_cn", account_id, async {
        let started_at = Instant::now();
        let id = account_id.to_owned();
        let original = tokio::task::spawn_blocking(move || load_account(&id))
            .await
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "账号不存在".to_string())?;
        logger::log_info(&format!(
            "[CodeBuddy Refresh] 开始刷新账号: id={}, email={}",
            original.id, original.email
        ));

        let (mut source, renew) = refresh_source(&original, current_desktop_login(&original).await);
        let (mut payload, mut quota_refresh_error) =
            codebuddy_cn_oauth::refresh_payload_for_account(&source, renew).await?;
        // An unexpired access token can already be obsolete when the running
        // IDE rotates it. Retry only the quota read with a verified newer
        // login, never a refresh grant or an unrelated transport failure.
        if !renew && quota_refresh_error.as_deref().is_some_and(CodebuddyAccount::quota_auth_failed) {
            if let Some((local, _)) = current_desktop_login(&source).await {
                if adopt_newer_login(&mut source, local) {
                    (payload, quota_refresh_error) =
                        codebuddy_cn_oauth::refresh_payload_for_account(&source, false).await?;
                }
            }
        }
        tokio::task::spawn_blocking(move || {
            let _lock = CODEBUDDY_ACCOUNT_INDEX_LOCK
                .lock()
                .map_err(|_| "获取 CodeBuddy 账号锁失败")?;
            let _writer = index_store()?.lock_writes()?;
            let mut account = load_account(&original.id).ok_or_else(|| "账号不存在".to_string())?;
            if account.access_token != original.access_token
                || account.refresh_token != original.refresh_token
                || account.expires_at != original.expires_at
                || account.uid != original.uid
                || account.enterprise_id != original.enterprise_id
            {
                return Ok(account);
            }
            let usage_refreshed = quota_refresh_error.is_none()
                && (payload.quota_raw.is_some() || payload.usage_raw.is_some());
            let tags = account.tags.clone();
            let created_at = account.created_at;
            apply_payload(&mut account, payload);
            account.record_quota_refresh_result(quota_refresh_error);
            account.tags = tags;
            account.created_at = created_at;
            let refreshed_at = now_ts();
            if usage_refreshed {
                account.usage_updated_at = Some(refreshed_at);
            }
            account.last_used = refreshed_at;

            let mut index = load_account_index_checked()?;
            save_indexed_account(&mut index, &account)?;
            logger::log_info(&format!(
                "[CodeBuddy Refresh] 刷新完成: id={}, email={}, elapsed={}ms",
                account.id,
                account.email,
                started_at.elapsed().as_millis()
            ));
            Ok(account)
        })
        .await
        .map_err(|error| error.to_string())?
    })
    .await
}

fn share_refresh(
    id: &str,
    request: impl std::future::Future<Output = Result<CodebuddyAccount, String>> + Send + 'static,
) -> impl std::future::Future<Output = Result<CodebuddyAccount, String>> {
    use futures_util::future::{BoxFuture, FutureExt, WeakShared};
    use std::sync::LazyLock;
    type Flight = WeakShared<BoxFuture<'static, Result<CodebuddyAccount, String>>>;
    static ACTIVE: LazyLock<Mutex<HashMap<String, Flight>>> = LazyLock::new(Default::default);
    let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(pending) = active.get(id).and_then(WeakShared::upgrade) {
        return pending;
    }
    active.retain(|_, pending| pending.upgrade().is_some());
    let pending = request.boxed().shared();
    if let Some(weak) = pending.downgrade() {
        active.insert(id.to_owned(), weak);
    }
    pending
}

pub async fn refresh_account_token(account_id: &str) -> Result<CodebuddyAccount, String> {
    let id = account_id.to_owned();
    share_refresh(
        account_id,
        async move { refresh_account_token_once(&id).await },
    )
    .await
}

pub async fn refresh_all_tokens(
    automatic: bool,
    account_id: Option<&str>,
) -> Result<Vec<(String, Result<CodebuddyAccount, String>)>, String> {
    use futures::future::join_all;
    use std::sync::Arc;
    use tokio::sync::Semaphore;

    const MAX_CONCURRENT: usize = 5;
    let accounts = match account_id {
        Some(id) => vec![load_account(id).ok_or("账号不存在")?],
        None => list_accounts(),
    };
    let now = chrono::Utc::now();
    let semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT));
    let tasks: Vec<_> = accounts
        .into_iter()
        .filter(|account| account.allows_refresh(automatic, now))
        .map(|account| {
            let id = account.id;
            let semaphore = semaphore.clone();
            async move {
                let _permit = semaphore
                    .acquire_owned()
                    .await
                    .map_err(|e| format!("获取并发许可失败: {}", e))?;
                let result = refresh_account_token(&id).await;
                Ok::<(String, Result<CodebuddyAccount, String>), String>((id, result))
            }
        })
        .collect();

    let mut results = Vec::with_capacity(tasks.len());
    for task in join_all(tasks).await {
        match task {
            Ok(item) => results.push(item),
            Err(err) => return Err(err),
        }
    }
    Ok(results)
}

pub fn remove_account(account_id: &str) -> Result<(), String> {
    remove_accounts(&[account_id.to_string()])
}

pub fn remove_accounts(account_ids: &[String]) -> Result<(), String> {
    let account_ids = account_ids
        .iter()
        .map(|id| normalize_account_id(id))
        .collect::<Result<Vec<_>, _>>()?;
    crate::modules::provider_account_deletion::remove(
        &CODEBUDDY_ACCOUNT_INDEX_LOCK,
        index_store()?,
        &account_ids,
        |ids| {
            let mut index = load_account_index_checked()?;
            index
                .accounts
                .retain(|item| !ids.contains(item.id.as_str()));
            index.identity_revision = index.identity_revision.wrapping_add(1);
            index.identity_maintenance_version = 0;
            Ok(index)
        },
    )
}

pub fn update_account_tags(
    account_id: &str,
    tags: Vec<String>,
) -> Result<CodebuddyAccount, String> {
    let _guard = CODEBUDDY_ACCOUNT_INDEX_LOCK
        .lock()
        .map_err(|e| e.to_string())?;
    let _writer = index_store()?.lock_writes()?;
    let mut account = load_account(account_id).ok_or_else(|| "账号不存在".to_string())?;
    account.tags = Some(tags);
    account.last_used = now_ts();
    save_indexed_account(&mut load_account_index_checked()?, &account)?;
    Ok(account)
}

pub async fn import_from_json(
    content: String,
    progress: Option<tauri::ipc::Channel<crate::modules::provider_json_import::Progress>>,
) -> Result<Vec<CodebuddyAccount>, String> {
    crate::modules::provider_json_import::run(
        content,
        progress,
        upsert_account_record,
        import_payload_saver(),
    )
    .await
}

fn payload_from_import_value(raw: Value) -> Result<CodebuddyOAuthCompletePayload, String> {
    let obj = raw
        .as_object()
        .ok_or_else(|| "导入条目必须是对象".to_string())?;

    let access_token = obj
        .get("access_token")
        .or_else(|| obj.get("accessToken"))
        .or_else(|| obj.get("token"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    if access_token.is_empty() {
        return Err("缺少 access_token".to_string());
    }

    let email = obj
        .get("email")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let uid = obj
        .get("uid")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let nickname = obj
        .get("nickname")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let enterprise_id = obj
        .get("enterprise_id")
        .or_else(|| obj.get("enterpriseId"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let enterprise_name = obj
        .get("enterprise_name")
        .or_else(|| obj.get("enterpriseName"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let refresh_token = obj
        .get("refresh_token")
        .or_else(|| obj.get("refreshToken"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let domain = obj
        .get("domain")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let expires_at = json_object_i64_field(obj, &["expires_at", "expiresAt"]);

    Ok(CodebuddyOAuthCompletePayload {
        email,
        uid,
        nickname,
        enterprise_id,
        enterprise_name,
        access_token,
        refresh_token,
        token_type: Some("Bearer".to_string()),
        expires_at,
        domain,
        plan_type: None,
        dosage_notify_code: None,
        dosage_notify_zh: None,
        dosage_notify_en: None,
        payment_type: None,
        quota_raw: None,
        auth_raw: obj.get("auth_raw").cloned(),
        profile_raw: obj.get("profile_raw").cloned(),
        usage_raw: obj.get("usage_raw").cloned(),
        status: Some("normal".to_string()),
        status_reason: None,
        last_checkin_time: None,
        checkin_streak: 0,
        checkin_rewards: None,
    })
}

pub fn export_accounts(
    account_ids: &[String],
) -> Result<crate::modules::account_export::Report, String> {
    crate::modules::account_export::collect(account_ids, load_account, |account| {
        (&account.id, true)
    })
}

pub fn get_default_codebuddy_cn_data_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let home = dirs::home_dir()?;
        Some(home.join("Library/Application Support/CodeBuddy CN"))
    }

    #[cfg(target_os = "windows")]
    {
        dirs::data_dir().map(|d| d.join("CodeBuddy CN"))
    }

    #[cfg(target_os = "linux")]
    {
        dirs::config_dir().map(|d| d.join("CodeBuddy CN"))
    }
}

pub fn get_default_codebuddy_cn_state_db_path() -> Option<PathBuf> {
    get_default_codebuddy_cn_data_dir()
        .map(|d| d.join("User").join("globalStorage").join("state.vscdb"))
}

use super::buddy_desktop_session::{parse_local_access_token, DesktopFields};

fn extract_local_codebuddy_cn_token_parts(token: &str) -> Option<(Option<String>, String)> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((prefix, suffix)) = trimmed.split_once('+') {
        let uid = prefix.trim();
        let token_value = suffix.trim();
        if token_value.is_empty() {
            return None;
        }
        let uid_opt = if uid.is_empty() {
            None
        } else {
            Some(uid.to_string())
        };
        return Some((uid_opt, token_value.to_string()));
    }
    Some((None, trimmed.to_string()))
}

fn json_object_i64_field(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<i64> {
    for key in keys {
        let Some(raw) = obj.get(*key) else {
            continue;
        };
        if let Some(v) = raw.as_i64() {
            return Some(v);
        }
        if let Some(v) = raw.as_u64() {
            if let Ok(parsed) = i64::try_from(v) {
                return Some(parsed);
            }
        }
        if let Some(v) = raw.as_str() {
            if let Ok(parsed) = v.trim().parse::<i64>() {
                return Some(parsed);
            }
        }
    }
    None
}

fn build_local_import_payload(
    access_token: String,
    parsed_json: Option<Value>,
    uid_from_token: Option<String>,
) -> CodebuddyOAuthCompletePayload {
    let DesktopFields { email, uid, nickname, enterprise_id, enterprise_name, refresh_token,
        token_type, expires_at, domain } =
        super::buddy_desktop_session::fields(parsed_json.as_ref(), uid_from_token);
    let profile_raw = parsed_json.as_ref().and_then(|v| v.get("account")).cloned();

    CodebuddyOAuthCompletePayload {
        email,
        uid,
        nickname,
        enterprise_id,
        enterprise_name,
        access_token,
        refresh_token,
        token_type,
        expires_at,
        domain,
        plan_type: None,
        dosage_notify_code: None,
        dosage_notify_zh: None,
        dosage_notify_en: None,
        payment_type: None,
        quota_raw: None,
        auth_raw: parsed_json,
        profile_raw,
        usage_raw: None,
        status: Some("normal".to_string()),
        status_reason: None,
        last_checkin_time: None,
        checkin_streak: 0,
        checkin_rewards: None,
    }
}

pub fn import_payload_from_local() -> Result<Option<CodebuddyOAuthCompletePayload>, String> {
    let data_root = match get_default_codebuddy_cn_data_dir() {
        Some(path) => path,
        None => return Ok(None),
    };

    let state_db = match get_default_codebuddy_cn_state_db_path() {
        Some(path) => path,
        None => return Ok(None),
    };
    if !state_db.exists() {
        return Ok(None);
    }

    let raw_secret = crate::modules::vscode_inject::read_codebuddy_cn_secret_storage_value(
        CODEBUDDY_SECRET_EXTENSION_ID,
        CODEBUDDY_SECRET_KEY,
        Some(data_root.to_string_lossy().as_ref()),
    )?;

    let Some(secret) = raw_secret else {
        return Ok(None);
    };

    parse_client_session(&secret).map(Some)
}

fn parse_client_session(secret: &str) -> Result<CodebuddyOAuthCompletePayload, String> {
    let parsed_json = serde_json::from_str::<Value>(secret).ok();
    let token_candidate = parsed_json
        .as_ref()
        .and_then(parse_local_access_token)
        .or_else(|| {
            let raw = secret.trim();
            if parsed_json.is_some() || raw.is_empty() {
                None
            } else {
                Some(raw.to_string())
            }
        });

    let Some(raw_token) = token_candidate else {
        return Err("本地 CodeBuddy 登录信息解析失败: 未找到 access token".to_string());
    };

    // The nested grant is opaque. Only legacy sessions encode a UID in
    // front of the token, and the token itself can contain more '+' signs.
    let (uid_from_token, access_token) = if parsed_json
        .as_ref()
        .and_then(super::buddy_desktop_session::nested_access)
        .is_some()
    {
        (None, raw_token)
    } else {
        extract_local_codebuddy_cn_token_parts(&raw_token)
            .ok_or_else(|| "本地 CodeBuddy 登录信息解析失败：access token 无效".to_string())?
    };

    let payload = build_local_import_payload(access_token, parsed_json, uid_from_token);
    Ok(payload)
}

pub(super) fn expiry_millis(value: i64) -> i64 {
    if (1..100_000_000_000).contains(&value) {
        value * 1000
    } else {
        value
    }
}

pub(crate) fn build_default_client_session_json(account: &CodebuddyAccount) -> String {
    let uid = account.uid.as_deref().unwrap_or("");
    let nickname = account.nickname.as_deref().unwrap_or("");
    let enterprise_id = account.enterprise_id.as_deref().unwrap_or("");
    let enterprise_name = account.enterprise_name.as_deref().unwrap_or("");
    let refresh_token = account.refresh_token.as_deref().unwrap_or("");
    let expires_at = account.expires_at.map(expiry_millis).unwrap_or(0);
    let now = chrono::Utc::now().timestamp_millis();
    let expires_in = expires_at.saturating_sub(now).max(0) / 1000;

    // A nested login belongs to its selected profile, never another member
    // of the accounts list. Flat exports only supply their old lifetime hints.
    let target = serde_json::json!({"uid": uid, "enterpriseId": enterprise_id});
    let matches_target = |profile: &Value| super::buddy_desktop_session::same_profile(profile, &target);
    let raw = account.auth_raw.as_ref().filter(|raw| {
        if let Some(profile) = raw.get("account") {
            matches_target(profile)
        } else if raw.get("uid").is_some() || raw.get("enterpriseId").is_some() || raw.get("enterprise_id").is_some() {
            matches_target(raw)
        } else {
            raw.get("auth").is_none()
        }
    });
    let native = raw.filter(|raw| {
        raw["converted"] != true && raw["account"].is_object() && raw["auth"].is_object()
    });
    let source = raw.and_then(|v| v.get("auth")).or(raw);
    let last_refresh = source.and_then(|v| v.get("lastRefreshTime")).and_then(Value::as_i64)
        .filter(|v| *v > 0).map(expiry_millis);
    let refresh_until = source.and_then(|v| v.get("refreshExpiresAt")).and_then(Value::as_i64)
        .filter(|v| *v > 0).map(expiry_millis);
    let domain = account.domain.as_deref()
        .or_else(|| native.and_then(|raw| raw["auth"]["domain"].as_str()))
        .unwrap_or("");
    let token_type = account.token_type.as_deref()
        .or_else(|| native.and_then(|raw| raw["auth"]["tokenType"].as_str()))
        .unwrap_or("Bearer");

    // WorkBuddy Code CN 5.1 stores {account, auth, accounts}. Keep actual
    // grant fields such as scope, replacing every token and lifetime alias.
    let mut auth = native.map(|raw| raw["auth"].clone()).unwrap_or_else(|| serde_json::json!({}));
    if let Some(fields) = auth.as_object_mut() {
        for key in [
            "token", "access_token", "refresh_token", "token_type", "expires_at", "expires_in",
            "refreshExpiresAt", "refreshExpiresIn", "refresh_expires_at", "refresh_expires_in",
            "lastRefreshTime", "last_refresh_time",
        ] {
            fields.remove(key);
        }
    }
    auth["accessToken"] = Value::from(account.access_token.clone());
    auth["refreshToken"] = Value::from(refresh_token);
    auth["tokenType"] = Value::from(token_type);
    auth["domain"] = Value::from(domain);
    auth["expiresAt"] = Value::from(expires_at);
    auth["expiresIn"] = Value::from(expires_in);
    if let Some(end) = refresh_until {
        auth["refreshExpiresAt"] = Value::from(end);
        auth["refreshExpiresIn"] = Value::from(end.saturating_sub(now).max(0) / 1000);
    }
    if let Some(last) = last_refresh {
        auth["lastRefreshTime"] = Value::from(last);
    }

    let mut session = if let Some(raw) = native {
        let mut profile = raw["account"].clone();
        if let Some(name) = account.nickname.as_deref() {
            profile["nickname"] = Value::from(name);
        }
        if let Some(name) = account.enterprise_name.as_deref() {
            profile["enterpriseName"] = Value::from(name);
        }
        serde_json::json!({"account": profile, "auth": auth})
    } else {
        // Earlier IDE exports use the converted envelope and a UID-prefixed token.
        let mut profile = account.profile_raw.as_ref().filter(|p| matches_target(p))
            .cloned().unwrap_or_else(|| serde_json::json!({}));
        let enabled = profile["pluginEnabled"] != false;
        profile["id"] = Value::from(uid);
        profile["uid"] = Value::from(uid);
        profile["label"] = Value::from(nickname);
        profile["nickname"] = Value::from(nickname);
        profile["enterpriseId"] = Value::from(enterprise_id);
        profile["enterpriseName"] = Value::from(enterprise_name);
        profile["pluginEnabled"] = Value::Bool(enabled);
        profile["lastLogin"] = Value::Bool(true);
        serde_json::json!({
            "id": "Tencent-Cloud.genie-ide-cn",
            "token": account.access_token,
            "refreshToken": refresh_token,
            "expiresAt": expires_at,
            "domain": domain,
            "accessToken": format!("{}+{}", uid, account.access_token),
            "converted": true, "account": profile, "auth": auth
        })
    };
    session["accounts"] = Value::Array(super::buddy_desktop_session::profiles(raw, "accounts", &session["account"]));
    session.to_string()
}

pub(crate) fn preserve_before_switch(secret: &str) -> Result<(), String> {
    let local = parse_client_session(secret)?;
    let Some(uid) = local.uid.as_deref().filter(|v| !v.trim().is_empty()) else { return Ok(()) };
    let identity = crate::modules::provider_identity::identity(
        "codebuddy", Some(uid), "", local.enterprise_id.as_deref(),
    );
    let _lock = CODEBUDDY_ACCOUNT_INDEX_LOCK.lock().map_err(|e| e.to_string())?;
    let _writer = index_store()?.lock_writes()?;
    let rows = crate::modules::provider_identity::matching_index(
        &index_store()?, &identity, "", load_account_index_checked,
    )?;
    let mut owners = rows.accounts.iter().filter(|row| {
        row.query_identity.as_ref().is_some_and(|key| {
            key.subject == identity.subject && key.tenant == identity.tenant
        })
    });
    let Some(row) = owners.next() else { return Ok(()) };
    if owners.next().is_some() { return Ok(()) }
    if let Some(mut account) = load_account(&row.id) {
        if adopt_newer_login(&mut account, local) {
            save_account_file(&account)?;
        }
    }
    Ok(())
}

pub(super) fn login_changed(previous: &CodebuddyAccount, next: &CodebuddyAccount) -> bool {
    previous.id == next.id
        && previous.uid == next.uid
        && previous.enterprise_id == next.enterprise_id
        && (previous.access_token != next.access_token
            || previous.refresh_token != next.refresh_token
            || previous.expires_at.map(expiry_millis) != next.expires_at.map(expiry_millis))
}

pub(super) fn sync_account_to_default_client(previous: &CodebuddyAccount) -> Result<(), String> {
    let account_id = &previous.id;
    let account = load_account(account_id)
        .ok_or_else(|| format!("CodeBuddy CN 账号不存在: {}", account_id))?;
    if !login_changed(previous, &account) {
        return Ok(());
    }
    let state_db = get_default_codebuddy_cn_state_db_path()
        .ok_or_else(|| "无法定位默认 CodeBuddy CN state.vscdb 路径".to_string())?;
    if !state_db.exists() {
        return Err(format!(
            "未找到默认 CodeBuddy CN state.vscdb: {}",
            state_db.display()
        ));
    }

    crate::modules::vscode_inject::refresh_codebuddy_session(
        &state_db,
        CODEBUDDY_SECRET_EXTENSION_ID,
        CODEBUDDY_SECRET_KEY,
        true,
        &build_default_client_session_json(&account),
        |secret| {
            let local = parse_client_session(secret)?;
            Ok(super::provider_token_keeper::same_session(
                &previous.access_token,
                previous.refresh_token.as_deref(),
                &local.access_token,
                local.refresh_token.as_deref(),
            ) && super::provider_token_keeper::same_buddy_owner(
                previous.uid.as_deref(),
                previous.enterprise_id.as_deref(),
                local.uid.as_deref(),
                local.enterprise_id.as_deref(),
            ))
        },
    )
}

pub(crate) fn resolve_current_account_id(accounts: &[CodebuddyAccount]) -> Option<String> {
    // Read-only resolution: the terminal-follow pointer is only written by
    // explicit switch sites (inject_codebuddy_cn_to_vscode) and deletion of
    // the pointer-selected account.
    crate::modules::provider_current_state::resolve_existing_current_account_id(
        "codebuddy_cn",
        accounts.iter().map(|account| account.id.as_str()),
    )
}

pub fn run_quota_alert_if_needed() -> Result<(), String> {
    let config = crate::modules::config::get_user_config();
    if !config.codebuddy_cn_quota_alert_enabled {
        return Ok(());
    }
    let threshold = config.codebuddy_cn_quota_alert_threshold;
    if threshold <= 0 {
        return Ok(());
    }

    let accounts = list_accounts();
    let now = now_ts();
    let mut last_sent = CODEBUDDY_QUOTA_ALERT_LAST_SENT
        .lock()
        .map_err(|_| "获取预警锁失败".to_string())?;

    for account in &accounts {
        let cooldown_key = account.id.clone();
        if let Some(last) = last_sent.get(&cooldown_key) {
            if now - last < CODEBUDDY_QUOTA_ALERT_COOLDOWN_SECONDS {
                continue;
            }
        }

        let should_alert = match account.dosage_notify_code.as_deref() {
            Some(code) if code != "USAGE_NORMAL" && !code.is_empty() => true,
            _ => false,
        };

        if should_alert {
            last_sent.insert(cooldown_key, now);
            if let Some(app) = crate::get_app_handle() {
                let msg = account
                    .dosage_notify_zh
                    .as_deref()
                    .or(account.dosage_notify_en.as_deref())
                    .unwrap_or("配额即将耗尽");

                let _ = app.emit(
                    "quota:alert",
                    serde_json::json!({
                        "platform": "codebuddy_cn",
                        "accountId": account.id,
                        "email": account.email,
                        "message": msg,
                    }),
                );
            }
        }
    }

    Ok(())
}

/// 将 CodeBuddy CN 账号同步到 WorkBuddy
pub fn sync_accounts_to_workbuddy() -> Result<usize, String> {
    use crate::models::workbuddy::WorkbuddyOAuthCompletePayload;
    use crate::modules::workbuddy_account;

    let codebuddy_accounts = list_accounts();
    if codebuddy_accounts.is_empty() {
        return Ok(0);
    }

    let mut synced_count = 0;
    for cn_account in codebuddy_accounts {
        // 将 CodeBuddy CN 账号转换为 WorkBuddy payload
        let payload = WorkbuddyOAuthCompletePayload {
            email: cn_account.email.clone(),
            uid: cn_account.uid.clone(),
            nickname: cn_account.nickname.clone(),
            enterprise_id: cn_account.enterprise_id.clone(),
            enterprise_name: cn_account.enterprise_name.clone(),
            access_token: cn_account.access_token.clone(),
            refresh_token: cn_account.refresh_token.clone(),
            token_type: cn_account.token_type.clone(),
            expires_at: cn_account.expires_at,
            domain: cn_account.domain.clone(),
            plan_type: cn_account.plan_type.clone(),
            dosage_notify_code: cn_account.dosage_notify_code.clone(),
            dosage_notify_zh: cn_account.dosage_notify_zh.clone(),
            dosage_notify_en: cn_account.dosage_notify_en.clone(),
            payment_type: cn_account.payment_type.clone(),
            quota_raw: cn_account.quota_raw.clone(),
            auth_raw: cn_account.auth_raw.clone(),
            profile_raw: cn_account.profile_raw.clone(),
            usage_raw: cn_account.usage_raw.clone(),
            status: cn_account.status.clone(),
            status_reason: cn_account.status_reason.clone(),
        };

        // 使用 WorkBuddy 的 upsert 函数保存账号
        match workbuddy_account::upsert_account(payload) {
            Ok(_) => {
                synced_count += 1;
                logger::log_info(&format!(
                    "[CodeBuddy CN -> WorkBuddy] 同步账号成功: email={}",
                    cn_account.email
                ));
            }
            Err(e) => {
                logger::log_warn(&format!(
                    "[CodeBuddy CN -> WorkBuddy] 同步账号失败: email={}, error={}",
                    cn_account.email, e
                ));
            }
        }
    }

    Ok(synced_count)
}

#[cfg(test)]
mod cn_session_tests {
    use super::*;

    fn fixture() -> CodebuddyAccount {
        serde_json::from_value(serde_json::json!({
            "id":"cn-fixture", "uid":"user", "enterprise_id":"team", "email":"cn@example.invalid",
            "access_token":"saved", "refresh_token":"saved-refresh",
            "expires_at":chrono::Utc::now().timestamp_millis()+3_600_000,
            "created_at":1, "last_used":1
        }))
        .unwrap()
    }

    fn payload(uid: Option<&str>, email: &str, enterprise_id: Option<&str>) -> CodebuddyOAuthCompletePayload {
        CodebuddyOAuthCompletePayload {
            email: email.into(),
            uid: uid.map(str::to_owned),
            nickname: None,
            enterprise_id: enterprise_id.map(str::to_owned),
            enterprise_name: None,
            access_token: "fresh".into(),
            refresh_token: Some("fresh-refresh".into()),
            token_type: Some("Bearer".into()),
            expires_at: None,
            domain: None,
            plan_type: None,
            dosage_notify_code: None,
            dosage_notify_zh: None,
            dosage_notify_en: None,
            payment_type: None,
            quota_raw: None,
            auth_raw: None,
            profile_raw: None,
            usage_raw: None,
            status: None,
            status_reason: None,
            last_checkin_time: None,
            checkin_streak: 0,
            checkin_rewards: None,
        }
    }

    #[test]
    fn cn_reauthorization_keeps_checkin_history_when_oauth_omits_it() {
        let mut existing = fixture();
        existing.checkin_streak = 7;
        existing.last_checkin_time = Some(123);
        apply_payload(&mut existing, payload(Some("user"), "cn@example.invalid", Some("team")));
        assert_eq!(existing.checkin_streak, 7);
        assert_eq!(existing.last_checkin_time, Some(123));
        assert_eq!(existing.access_token, "fresh");
    }

    #[test]
    fn cn_reauthorization_checks_the_requested_record_before_writing() {
        let login = payload(Some("user"), "cn@example.invalid", Some("team"));
        assert_eq!(checked_reauthorization_target("wrong", Some(fixture()), &login)
            .unwrap_err(), REAUTH_ACCOUNT_MISMATCH);
        assert_ne!(checked_reauthorization_target("cn-fixture", None, &login)
            .unwrap_err(), REAUTH_ACCOUNT_MISMATCH);
        assert_eq!(checked_reauthorization_target("cn-fixture", Some(fixture()), &login)
            .unwrap().id, "cn-fixture");
    }

    #[test]
    fn cn_reauthorization_requires_same_identity_and_tenant() {
        let account = fixture();
        assert!(matches_reauthorization_target(
            &account,
            &payload(Some("user"), "cn@example.invalid", Some("team")),
        ));
        assert!(matches_reauthorization_target(
            &account,
            &payload(Some("user"), "CN@Example.invalid", Some("team")),
        ));
        assert!(!matches_reauthorization_target(
            &account,
            &payload(Some("other"), "cn@example.invalid", Some("team")),
        ));
        assert!(!matches_reauthorization_target(
            &account,
            &payload(Some("user"), "cn@example.invalid", None),
        ));
    }

    #[test]
    fn cn_round_trip_preserves_plus_signs_in_native_and_converted_grants() {
        for raw in [
            None,
            Some(serde_json::json!({
                "account":{"uid":"user","enterpriseId":"team"},
                "auth":{"accessToken":"old","refreshToken":"old-refresh"}
            })),
        ] {
            let mut account = fixture();
            account.auth_raw = raw;
            account.access_token = "part+middle+end".into();
            let session = parse_client_session(&build_default_client_session_json(&account)).unwrap();
            assert_eq!(session.uid, account.uid);
            assert_eq!(session.enterprise_id, account.enterprise_id);
            assert_eq!(session.access_token, account.access_token);
            assert_eq!(session.refresh_token, account.refresh_token);
        }
    }

    #[test]
    fn cn_legacy_uid_prefix_is_removed_only_once() {
        for secret in ["user+part+middle+end", r#"{"accessToken":"user+part+middle+end"}"#] {
            let session = parse_client_session(secret).unwrap();
            assert_eq!(session.uid.as_deref(), Some("user"));
            assert_eq!(session.access_token, "part+middle+end");
        }
        assert!(parse_client_session("user+").is_err());
    }

    #[test]
    fn cn_native_login_preserves_the_selected_profile_and_only_current_credentials() {
        let mut account = fixture();
        let now = chrono::Utc::now().timestamp_millis();
        account.domain = Some("copilot.tencent.com".into());
        account.auth_raw = Some(serde_json::json!({
            "account": {"uid":"user","enterpriseId":"team","type":"enterprise","nickname":"Member"},
            "auth": {
                "accessToken":"old","refreshToken":"old-refresh","tokenType":"Bearer",
                "access_token":"old-alias","refresh_token":"old-refresh-alias",
                "scope":"profile","sessionState":"login-state","domain":"old.invalid",
                "expiresAt":now-5000,"expiresIn":5,"lastRefreshTime":now-30000,
                "refreshExpiresAt":now+7200000,"refreshExpiresIn":30
            },
            "accounts":[{"uid":"user","enterpriseId":"team","type":"enterprise","pluginEnabled":true}]
        }));
        let text = build_default_client_session_json(&account);
        let session: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(session.as_object().unwrap().len(), 3);
        assert_eq!(session["account"]["nickname"], "Member");
        assert_eq!(session["accounts"][0]["enterpriseId"], "team");
        assert_eq!(session["auth"]["scope"], "profile");
        assert_eq!(session["auth"]["sessionState"], "login-state");
        assert_eq!(session["auth"]["domain"], "copilot.tencent.com");
        assert_eq!(session["auth"]["lastRefreshTime"], now-30000);
        assert_eq!(session["auth"]["refreshExpiresAt"], now+7200000);
        assert!((7190..=7200).contains(&session["auth"]["refreshExpiresIn"].as_i64().unwrap()));
        assert!(!text.contains("old"));
        let imported = parse_client_session(&text).unwrap();
        assert_eq!(imported.uid, account.uid);
        assert_eq!(imported.enterprise_id, account.enterprise_id);
        assert_eq!(imported.access_token, account.access_token);
        assert_eq!(imported.refresh_token, account.refresh_token);
        assert_eq!(imported.expires_at, account.expires_at);
    }

    #[test]
    fn cn_rejects_unrelated_snapshot_fields_even_if_the_target_is_listed() {
        for profile in [
            serde_json::json!({"uid":"other","enterpriseId":"team"}),
            serde_json::json!({"uid":"user","enterpriseId":"other"}),
            serde_json::json!({"uid":"user","enterprise_id":"other"}),
            serde_json::json!({"uid":"user"}),
            serde_json::json!({"enterpriseId":"team"}),
        ] {
            let mut account = fixture();
            account.auth_raw = Some(serde_json::json!({
                "account":profile,
                "auth":{"accessToken":"foreign","scope":"foreign","lastRefreshTime":12345},
                "accounts":[{"uid":"user","enterpriseId":"team","nickname":"foreign"},
                            {"uid":"foreign","enterpriseId":"foreign"}]
            }));
            account.profile_raw = Some(profile);
            let text = build_default_client_session_json(&account);
            let session: Value = serde_json::from_str(&text).unwrap();
            assert!(!text.contains("foreign"));
            assert!(session["auth"].get("lastRefreshTime").is_none());
            assert!(session["auth"].get("scope").is_none());
            assert_eq!(session["account"]["uid"], "user");
            assert_eq!(session["account"]["enterpriseId"], "team");
            assert_eq!(parse_client_session(&text).unwrap().access_token, "saved");
        }
    }

    #[test]
    fn cn_empty_enterprise_alias_never_makes_a_team_snapshot_personal() {
        let mut account = fixture();
        let profile = serde_json::json!({
            "uid":"user", "enterpriseId":"  ", "enterprise_id":" team ", "type":"enterprise"
        });
        account.auth_raw = Some(serde_json::json!({
            "account": profile,
            "auth": {"accessToken":"saved", "scope":"team-only", "lastRefreshTime":12345}
        }));
        account.profile_raw = Some(profile);
        let matching = build_default_client_session_json(&account);
        assert!(matching.contains("team-only"));
        assert_eq!(parse_client_session(&matching).unwrap().enterprise_id.as_deref(), Some("team"));

        account.enterprise_id = None;
        let personal = build_default_client_session_json(&account);
        let session: Value = serde_json::from_str(&personal).unwrap();
        assert!(!personal.contains("team"));
        assert!(session["account"].get("type").is_none());
        assert!(session["auth"].get("lastRefreshTime").is_none());
        assert!(parse_client_session(&personal).unwrap().enterprise_id.is_none());
    }

    #[test]
    fn cn_personal_login_neither_invents_scope_nor_adds_tenant_headers() {
        let mut account = fixture();
        account.enterprise_id = None;
        account.auth_raw = Some(serde_json::json!({
            "account":{"uid":"user","type":"personal"},
            "auth":{"accessToken":"saved"}
        }));
        let session: Value = serde_json::from_str(&build_default_client_session_json(&account)).unwrap();
        assert!(session["auth"].get("scope").is_none());
        assert!(session.get("converted").is_none());
        assert_eq!(session["account"]["type"], "personal");
        let client = reqwest::Client::new();
        for (enterprise, expected) in [(None, None), (Some(" "), None), (Some(" team "), Some("team"))] {
            let request = codebuddy_cn_oauth::with_enterprise_headers(
                client.get("https://copilot.tencent.com/v2/plugin/accounts"), enterprise,
            ).build().unwrap();
            for key in ["X-Enterprise-Id", "X-Tenant-Id"] {
                assert_eq!(request.headers().get(key).and_then(|v| v.to_str().ok()), expected);
            }
        }
    }

    #[test]
    fn cn_quota_only_changes_do_not_rewrite_client_credentials() {
        let mut before = fixture();
        before.expires_at = Some(1_800_000_000);
        let mut next = before.clone();
        next.expires_at = Some(1_800_000_000_000);
        next.usage_raw = Some(serde_json::json!({"used":42}));
        assert!(!login_changed(&before, &next));
        next.refresh_token = Some("rotated".into());
        assert!(login_changed(&before, &next));
        next.enterprise_id = None;
        assert!(!login_changed(&before, &next));
    }

    #[test]
    fn rotated_desktop_session_reads_one_complete_generation() {
        let raw = serde_json::json!({
            "accessToken":"old","token":"old","refreshToken":"old-refresh","expiresAt":1000,
            "uid":"old-owner","enterpriseId":"old-team","domain":"old.invalid",
            "account":{"uid":"current","enterpriseId":"team","email":"current@example.invalid"},
            "auth":{"accessToken":"updated","refreshToken":"updated-refresh","expiresAt":2000,
                    "lastRefreshTime":1500,"domain":"current.invalid"}
        }).to_string();
        let session = parse_client_session(&raw).unwrap();
        assert_eq!(session.access_token, "updated");
        assert_eq!(session.refresh_token.as_deref(), Some("updated-refresh"));
        assert_eq!(session.uid.as_deref(), Some("current"));
        assert_eq!(session.enterprise_id.as_deref(), Some("team"));
        assert_eq!(session.expires_at, Some(2000));
        assert_eq!(session.domain.as_deref(), Some("current.invalid"));
    }

    #[test]
    fn desktop_session_injection_preserves_refresh_lifetime_and_profile() {
        let mut account = fixture();
        let now = chrono::Utc::now().timestamp_millis();
        account.auth_raw = Some(serde_json::json!({"refreshExpiresAt":now+7200000,"lastRefreshTime":now-60000}));
        account.profile_raw = Some(serde_json::json!({"uid":"user","enterpriseId":"team","type":"enterprise"}));
        let session: Value = serde_json::from_str(&build_default_client_session_json(&account)).unwrap();
        assert_eq!(session["converted"], true);
        assert_eq!(session["accessToken"], "user+saved");
        assert_eq!(session["token"], "saved");
        assert_eq!(session["auth"]["refreshExpiresAt"], now+7200000);
        assert_eq!(session["auth"]["lastRefreshTime"], now-60000);
        assert_eq!(session["account"]["type"], "enterprise");
        assert_eq!(session["accounts"][0]["uid"], "user");
        assert!(parse_client_session(r#"{"account":{"uid":"user"}}"#).is_err());
    }

    #[test]
    fn cn_quota_check_does_not_rotate_a_healthy_session() {
        let account = fixture();
        let (source, renew) = refresh_source(&account, None);
        assert!(!renew);
        assert_eq!(source.access_token, account.access_token);
        let mut legacy = account;
        legacy.expires_at = legacy.expires_at.map(|value| value / 1000);
        let json = build_default_client_session_json(&legacy);
        let session: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            session["auth"]["expiresAt"],
            legacy.expires_at.unwrap() * 1000
        );
        assert!((3590..=3600).contains(&session["auth"]["expiresIn"].as_i64().unwrap()));
        assert_eq!(parse_client_session(&json).unwrap().access_token, "saved");
    }

    #[test]
    fn cn_adopts_only_a_newer_complete_session_for_the_same_user_and_tenant() {
        let mut account = fixture();
        let mut newer = account.clone();
        newer.expires_at = newer.expires_at.map(|t| t + 120_000);
        newer.access_token = "new".into();
        newer.refresh_token = Some("new-refresh".into());
        let read = |a: &CodebuddyAccount| {
            parse_client_session(&build_default_client_session_json(a)).unwrap()
        };
        for case in 0..4 {
            let mut other = newer.clone();
            match case {
                0 => other.uid = Some("someone-else".into()),
                1 => other.enterprise_id = None,
                2 => other.expires_at = account.expires_at,
                _ => other.refresh_token = None,
            }
            let (source, renew) = refresh_source(&account, Some((read(&other), true)));
            assert_eq!(source.access_token, "saved");
            assert!(!renew);
            assert!(!adopt_newer_login(&mut account, read(&other)));
            assert_eq!(account.access_token, "saved");
        }
        let (source, renew) = refresh_source(&account, Some((read(&newer), true)));
        assert_eq!(source.access_token, "new");
        assert_eq!(source.refresh_token, newer.refresh_token);
        assert!(!renew);
        assert!(adopt_newer_login(&mut account, read(&newer)));
        assert_eq!(account.access_token, "new");
        assert_eq!(account.refresh_token, newer.refresh_token);
        assert_eq!(account.email, "cn@example.invalid");
    }

    #[tokio::test]
    async fn cn_concurrent_refresh_is_shared_only_within_an_account_and_can_retry() {
        let a = share_refresh("cn-a", async { Err("offline".into()) });
        let b = share_refresh("cn-a", async { panic!("duplicate refresh") });
        let c = share_refresh("cn-b", async { Ok(fixture()) });
        let (a, b, c) = tokio::join!(a, b, c);
        assert_eq!(a.unwrap_err(), "offline");
        assert_eq!(b.unwrap_err(), "offline");
        assert!(c.is_ok());
        assert!(share_refresh("cn-a", async { Ok(fixture()) }).await.is_ok());
    }
}
