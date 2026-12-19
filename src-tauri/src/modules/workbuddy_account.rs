use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;
use tauri::Emitter;

use crate::models::workbuddy::{
    WorkbuddyAccount, WorkbuddyAccountIndex, WorkbuddyOAuthCompletePayload,
};
use crate::modules::{account, logger, workbuddy_auth_crypto, workbuddy_oauth};

const ACCOUNTS_INDEX_FILE: &str = "workbuddy_accounts.json";
const ACCOUNTS_DIR: &str = "workbuddy_accounts";
const WORKBUDDY_QUOTA_ALERT_COOLDOWN_SECONDS: i64 = 10 * 60;
const WORKBUDDY_AUTH_FILE_NAME: &str = "workbuddy-desktop.info";

lazy_static::lazy_static! {
    static ref WORKBUDDY_ACCOUNT_INDEX_LOCK: Mutex<()> = Mutex::new(());
    static ref WORKBUDDY_QUOTA_ALERT_LAST_SENT: Mutex<HashMap<String, i64>> = Mutex::new(HashMap::new());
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
        fs::create_dir_all(&dir).map_err(|e| format!("创建 WorkBuddy 账号目录失败:{}", e))?;
    }
    Ok(dir)
}

fn get_accounts_index_path() -> Result<PathBuf, String> {
    Ok(get_data_dir()?.join(ACCOUNTS_INDEX_FILE))
}

pub fn accounts_index_path_string() -> Result<String, String> {
    Ok(crate::modules::provider_account_index::storage_path::<WorkbuddyAccountIndex>(&get_accounts_index_path()?)?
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

pub(crate) fn resolve_account_file_path(account_id: &str) -> Result<PathBuf, String> {
    let normalized = normalize_account_id(account_id)?;
    Ok(get_accounts_dir()?.join(format!("{}.json", normalized)))
}

pub(crate) fn with_locked_account<T>(
    account_id: &str,
    action: impl FnOnce(Option<WorkbuddyAccount>) -> Result<T, String>,
) -> Result<T, String> {
    let path = resolve_account_file_path(account_id)?;
    crate::modules::atomic_write::with_path_write_lock(&path, || action(load_account(account_id)))
}

pub fn load_account(account_id: &str) -> Option<WorkbuddyAccount> {
    let account_path = resolve_account_file_path(account_id).ok()?;
    if !account_path.exists() {
        return None;
    }
    let content = fs::read_to_string(&account_path).ok()?;
    match crate::modules::secure_account_storage::deserialize_account_file::<WorkbuddyAccount>(
        &account_path,
        &content,
    ) {
        Ok((account, needs_rotation)) => {
            if needs_rotation {
                let account_for_rewrite = account.clone();
                crate::modules::deferred_account_rewrite::schedule_account_rewrite_if_unchanged(
                    "workbuddy",
                    account_for_rewrite.id.clone(),
                    account_path.clone(),
                    content.as_bytes(),
                    move || {
                        crate::modules::secure_account_storage::serialize_account_file(
                            "workbuddy",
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

fn load_account_for_list(account_id: &str) -> Option<WorkbuddyAccount> {
    let root = get_data_dir().ok()?;
    let id = normalize_account_id(account_id).ok()?;
    let path = root.join(ACCOUNTS_DIR).join(format!("{id}.json"));
    crate::modules::secure_account_storage::read_for_account_list(&root, &path, &id)
}

fn save_account_file(account: &WorkbuddyAccount) -> Result<(), String> {
    let path = resolve_account_file_path(account.id.as_str())?;
    crate::modules::secure_account_storage::write_account_preserving_switch_time(&path, "workbuddy", account)
        .map_err(|e| format!("保存账号失败:{}", e))
}

// Record credential-switch success separately from refresh activity.
pub fn touch_last_used(account_id: &str) -> Result<(), String> {
    let _guard = WORKBUDDY_ACCOUNT_INDEX_LOCK
        .lock()
        .map_err(|e| e.to_string())?;
    let _writer = index_store()?.lock_writes()?;
    let mut account = load_account(account_id)
        .ok_or_else(|| format!("WorkBuddy account not found: {}", account_id))?;
    account.last_switched_at = Some(now_ts());
    save_account_file(&account)?;
    Ok(())
}

fn delete_account_file(account_id: &str) -> Result<(), String> {
    let path = resolve_account_file_path(account_id)?;
    if path.exists() {
        crate::modules::atomic_write::remove_file_locked(&path)
            .map_err(|e| format!("删除账号文件失败:{}", e))?;
    }
    Ok(())
}

fn load_account_index_checked() -> Result<WorkbuddyAccountIndex, String> {
    crate::modules::provider_account_index::checked(
        &get_accounts_index_path()?,
        crate::modules::provider_index_maintenance::schedule,
        repair_account_index_from_details,
        |index| index.accounts.is_empty(),
    )
}

fn save_account_index(index: &WorkbuddyAccountIndex) -> Result<(), String> {
    crate::modules::provider_account_index::save(&get_accounts_index_path()?, index)
}

fn repair_account_index_from_details(reason: &str) -> Option<WorkbuddyAccountIndex> {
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

    let mut index = WorkbuddyAccountIndex::new();
    index.accounts = accounts.iter().map(|account| account.summary()).collect();

    logger::log_warn(&format!(
        "账号索引不可用，使用详情恢复列表: reason={reason}, accounts={}",
        index.accounts.len()
    ));
    Some(index)
}

fn index_store() -> Result<
    crate::modules::antigravity_account_index_store::IndexStore<WorkbuddyAccountIndex>,
    String,
> {
    crate::modules::provider_account_index::store(&get_accounts_index_path()?)
}

crate::modules::provider_identity::account_writes!(
    WorkbuddyAccountIndex,
    WorkbuddyAccount,
    WORKBUDDY_ACCOUNT_INDEX_LOCK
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

fn account_matches_payload_identity(
    existing_uid: Option<&String>,
    existing_email: Option<&String>,
    incoming_uid: Option<&String>,
    incoming_email: Option<&String>,
) -> bool {
    if let (Some(existing), Some(incoming)) = (existing_uid, incoming_uid) {
        if existing == incoming {
            return true;
        }
    }
    if let (Some(existing), Some(incoming)) = (existing_email, incoming_email) {
        if existing == incoming {
            if let (Some(eu), Some(iu)) = (existing_uid, incoming_uid) {
                if eu != iu {
                    return false;
                }
            }
            return true;
        }
    }
    false
}

fn matches_workbuddy_identity(
    account: &WorkbuddyAccount,
    incoming_uid: Option<&String>,
    incoming_email: Option<&String>,
) -> bool {
    let existing_uid = normalize_identity(account.uid.as_deref());
    let existing_email = normalize_email_identity(Some(account.email.as_str()));
    account_matches_payload_identity(
        existing_uid.as_ref(),
        existing_email.as_ref(),
        incoming_uid,
        incoming_email,
    )
}

fn matches_reauthorization_target(
    account: &WorkbuddyAccount,
    payload: &WorkbuddyOAuthCompletePayload,
) -> bool {
    let incoming_uid = normalize_identity(payload.uid.as_deref());
    let incoming_email = normalize_email_identity(Some(&payload.email));
    matches_workbuddy_identity(account, incoming_uid.as_ref(), incoming_email.as_ref())
        && normalize_non_empty(account.enterprise_id.as_deref())
            == normalize_non_empty(payload.enterprise_id.as_deref())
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

fn merge_duplicate_account(primary: &mut WorkbuddyAccount, dup: &WorkbuddyAccount) {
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
    primary.tags = merge_string_list(primary.tags.clone(), dup.tags.clone());
    primary.created_at = primary.created_at.min(dup.created_at);
    primary.last_used = primary.last_used.max(dup.last_used);
    primary.last_switched_at = primary.last_switched_at.max(dup.last_switched_at);
}

pub(super) fn identity_maintenance() -> crate::modules::provider_identity_maintenance::Batch {
    crate::modules::provider_identity_maintenance::batch::<WorkbuddyAccountIndex, WorkbuddyAccount, _>(
        "workbuddy",
        get_accounts_index_path,
        &WORKBUDDY_ACCOUNT_INDEX_LOCK,
        resolve_account_file_path,
        WorkbuddyAccount::summary,
        merge_duplicate_account,
        crate::modules::workbuddy_instance::load_instance_store,
    )
}

pub fn list_accounts() -> Vec<WorkbuddyAccount> {
    list_accounts_checked().unwrap_or_else(|error| {
        logger::log_warn(&format!("[WorkBuddy Account] {error}"));
        Vec::new()
    })
}

pub fn list_accounts_checked() -> Result<Vec<WorkbuddyAccount>, String> {
    let index = load_account_index_checked()?;
    let accounts = crate::modules::provider_account_index::load_indexed_details(
        index.accounts.iter().map(|summary| summary.id.as_str()),
        load_account_for_list,
    )
    .0;
    if !index.accounts.is_empty() && accounts.is_empty() {
        return Err("WorkBuddy 账号索引中存在账号，但详情文件均无法读取；已保留前端缓存，请从账号备份或本地账号文件恢复。".to_string());
    }
    Ok(accounts)
}

fn apply_payload(account: &mut WorkbuddyAccount, payload: WorkbuddyOAuthCompletePayload) {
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
    account.last_used = now_ts();
}

pub fn upsert_account(payload: WorkbuddyOAuthCompletePayload) -> Result<WorkbuddyAccount, String> {
    upsert_account_with_target(payload, None)
}

const REAUTH_ACCOUNT_MISMATCH: &str = "WORKBUDDY_REAUTH_ACCOUNT_MISMATCH";

pub(crate) fn upsert_account_with_target(
    payload: WorkbuddyOAuthCompletePayload,
    reauth_account_id: Option<&str>,
) -> Result<WorkbuddyAccount, String> {
    let _lock = WORKBUDDY_ACCOUNT_INDEX_LOCK
        .lock()
        .map_err(|_| "获取 WorkBuddy 账号锁失败".to_string())?;
    let now = now_ts();
    let _writer = index_store()?.lock_writes()?;

    let incoming_uid = normalize_identity(payload.uid.as_deref());
    let incoming_email = normalize_email_identity(Some(payload.email.as_str()));

    let generated_id = incoming_uid
        .or(incoming_email)
        .map(|seed| {
            format!(
                "workbuddy_{:x}",
                md5::compute(seed.to_lowercase().as_bytes())
            )
        })
        .unwrap_or_else(|| {
            crate::modules::provider_identity::unidentified_id(
                "workbuddy",
                payload.enterprise_id.as_deref(),
                &payload.access_token,
            )
        });
    let incoming = crate::modules::provider_identity::identity(
        "workbuddy",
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
        let account = load_account(id).ok_or(REAUTH_ACCOUNT_MISMATCH)?;
        if !matches_reauthorization_target(&account, &payload) {
            return Err(REAUTH_ACCOUNT_MISMATCH.into());
        }
        (account.id.clone(), Some(account))
    } else {
        resolve_account(&index, &incoming, generated_id)?
    };
    let tags = existing.as_ref().and_then(|a| a.tags.clone());
    let created_at = existing.as_ref().map(|a| a.created_at).unwrap_or(now);

    let mut account = existing.unwrap_or(WorkbuddyAccount {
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
        quota_query_last_error: None,
        quota_query_last_error_at: None,
        usage_updated_at: None,
        last_checkin_time: None,
        checkin_streak: None,
        checkin_rewards: None,
        created_at,
        last_used: now,
        web_session_enabled: None,
    });

    if account.quota_query_last_error.as_deref() == Some(workbuddy_oauth::REAUTH_REQUIRED)
        && (account.access_token != payload.access_token
            || account.refresh_token != payload.refresh_token)
    {
        account.quota_query_last_error = None;
        account.quota_query_last_error_at = None;
    }
    apply_payload(&mut account, payload);
    account.id = account_id;
    account.created_at = created_at;
    account.last_used = now;

    save_indexed_account(&mut index, &account)?;

    logger::log_info(&format!(
        "WorkBuddy 账号已保存:id={}, email={}",
        account.id, account.email
    ));
    Ok(account)
}

fn apply_refresh_result(
    account: &mut WorkbuddyAccount,
    payload: WorkbuddyOAuthCompletePayload,
    quota_error: Option<String>,
) -> bool {
    let Some(error) = quota_error else {
        let usage_refreshed = payload.quota_raw.is_some() || payload.usage_raw.is_some();
        apply_payload(account, payload);
        account.quota_query_last_error = None;
        account.quota_query_last_error_at = None;
        if usage_refreshed {
            account.usage_updated_at = Some(now_ts());
        }
        return false;
    };

    let reauth_required = error == workbuddy_oauth::REAUTH_REQUIRED
        || (account.quota_query_last_error.as_deref() == Some(workbuddy_oauth::REAUTH_REQUIRED)
            && account.access_token == payload.access_token
            && account.refresh_token == payload.refresh_token);
    if reauth_required {
        account.quota_query_last_error = Some(workbuddy_oauth::REAUTH_REQUIRED.into());
    } else {
        apply_payload(account, payload);
        account.quota_query_last_error = Some(error);
    }
    account.quota_query_last_error_at = Some(chrono::Utc::now().timestamp_millis());
    reauth_required
}

#[cfg(test)]
mod quota_refresh_tests {
    use super::*;

    #[test]
    fn switch_syncs_top_level_token_with_nested_auth() {
        // 5.12.1 回归：切号时顶层 accessToken 必须跟随 auth 子对象切换到目标账号，
        // 否则客户端仍以来源 uid 过滤会话，表现为工作空间与最近对话消失。
        let account: WorkbuddyAccount = serde_json::from_value(serde_json::json!({
            "id": "workbuddy-target",
            "email": "target@example.test",
            "uid": "target-uid",
            "access_token": "target-token",
            "refresh_token": "target-refresh",
            "token_type": "Bearer",
            "domain": "target.example",
            "created_at": 1,
            "last_used": 1
        }))
        .unwrap();
        let base_session = serde_json::json!({
            "accessToken": "source-token",
            "access_token": "source-uid+source-legacy-token",
            "refreshToken": "source-refresh",
            "tokenType": "Bearer",
            "domain": "source.example",
            "uid": "source-uid",
            "email": "source@example.test",
            "expires_at": 42,
            "sessionState": "source-session",
            "account": {"uid": "source-uid"},
            "auth": {"accessToken": "source-token", "sessionState": "source-session"}
        });
        let session = build_default_client_auth_session_from_base(&account, Some(&base_session));

        assert_eq!(
            session.get("accessToken").and_then(Value::as_str),
            Some("target-token"),
            "顶层 accessToken 必须是目标账号，5.12.1 按它判定身份"
        );
        assert_eq!(
            session.get("refreshToken").and_then(Value::as_str),
            Some("target-refresh")
        );
        assert_eq!(
            session.get("domain").and_then(Value::as_str),
            Some("target.example")
        );
        assert_eq!(
            session.get("auth").unwrap().get("accessToken").and_then(Value::as_str),
            Some("target-token")
        );
        assert_eq!(
            session.get("account").unwrap().get("uid").and_then(Value::as_str),
            Some("target-uid")
        );
        assert!(session.get("sessionState").is_none());
        let access_token = parse_local_access_token(&session).unwrap();
        assert_eq!(access_token, "target-uid+target-token");
        let (uid, token) = extract_local_workbuddy_token_parts(&access_token).unwrap();
        let imported = build_local_import_payload(token, Some(session), uid);
        assert_eq!(imported.access_token, "target-token");
        assert_eq!(imported.uid.as_deref(), Some("target-uid"));
        assert_eq!(imported.email, "target@example.test");
        assert_eq!(imported.expires_at, None);
    }

    #[test]
    fn switch_does_not_add_top_level_tokens_to_nested_session() {
        let (account, _) = fixture();
        let base_session = serde_json::json!({
            "token": null,
            "accessToken": "",
            "refreshToken": null,
            "auth": {"accessToken": "source-token", "refreshToken": "source-refresh"},
            "account": {"uid": "source-uid"}
        });
        let session = build_default_client_auth_session_from_base(&account, Some(&base_session));
        assert!(session.get("token").is_none());
        assert!(session.get("accessToken").is_none());
        assert!(session.get("refreshToken").is_none());
        assert_eq!(parse_local_access_token(&session).as_deref(), Some("fixture"));
    }

    fn fixture() -> (WorkbuddyAccount, WorkbuddyOAuthCompletePayload) {
        let account: WorkbuddyAccount = serde_json::from_value(serde_json::json!({
            "id": "workbuddy-fixture",
            "email": "workbuddy@example.test",
            "uid": "uid-1",
            "access_token": "fixture",
            "created_at": 1,
            "last_used": 1,
            "usage_updated_at": 1,
            "quota_raw": {"cached": 500},
            "usage_raw": {"cached": 500}
        }))
        .unwrap();
        let payload = WorkbuddyOAuthCompletePayload {
            email: account.email.clone(),
            uid: account.uid.clone(),
            nickname: None,
            enterprise_id: None,
            enterprise_name: None,
            access_token: account.access_token.clone(),
            refresh_token: None,
            token_type: None,
            expires_at: None,
            domain: None,
            plan_type: None,
            dosage_notify_code: None,
            dosage_notify_zh: None,
            dosage_notify_en: None,
            payment_type: None,
            quota_raw: account.quota_raw.clone(),
            auth_raw: None,
            profile_raw: None,
            usage_raw: account.usage_raw.clone(),
            status: None,
            status_reason: None,
        };
        (account, payload)
    }

    #[test]
    fn revoked_credentials_keep_cached_usage_until_a_successful_refresh() {
        let (mut account, payload) = fixture();
        let mut rejected_payload = payload.clone();
        rejected_payload.quota_raw = Some(serde_json::json!({"cached": 0}));

        assert!(apply_refresh_result(
            &mut account,
            rejected_payload,
            Some(workbuddy_oauth::REAUTH_REQUIRED.into()),
        ));
        assert_eq!(account.quota_raw, payload.quota_raw);
        assert_eq!(account.usage_updated_at, Some(1));
        assert!(apply_refresh_result(
            &mut account,
            payload.clone(),
            Some("BUDDY_RESOURCE_TIMEOUT".into()),
        ));
        assert_eq!(
            account.quota_query_last_error.as_deref(),
            Some(workbuddy_oauth::REAUTH_REQUIRED)
        );

        assert!(!apply_refresh_result(&mut account, payload, None));
        assert_eq!(account.quota_query_last_error, None);
        assert!(account.usage_updated_at.is_some_and(|time| time > 1));
    }

    #[test]
    fn reauthorization_requires_the_same_account_and_enterprise() {
        let (mut account, mut payload) = fixture();
        assert!(matches_reauthorization_target(&account, &payload));

        account.enterprise_id = Some("tenant-1".into());
        payload.enterprise_id = Some("tenant-2".into());
        assert!(!matches_reauthorization_target(&account, &payload));

        payload.enterprise_id = account.enterprise_id.clone();
        payload.uid = Some("uid-2".into());
        assert!(!matches_reauthorization_target(&account, &payload));

        payload.uid = account.uid.clone();
        assert!(matches_reauthorization_target(&account, &payload));
    }
}

#[cfg(test)]
mod switch_source_tests {
    use super::*;
    use base64::Engine;

    fn login(dir: &Path, uid: &str) -> PathBuf {
        let path = dir.join(WORKBUDDY_AUTH_FILE_NAME);
        fs::create_dir_all(dir).unwrap();
        let session = serde_json::json!({
            "account": {"uid": uid},
            "auth": {"accessToken": format!("test-{uid}")}
        });
        fs::write(&path, session.to_string()).unwrap();
        path
    }

    fn target() -> WorkbuddyAccount {
        serde_json::from_value(serde_json::json!({
            "id": "target", "uid": "target", "email": "target@example.test",
            "access_token": "test-target", "created_at": 1, "last_used": 1
        }))
        .unwrap()
    }

    #[test]
    fn keeper_refresh_does_not_reactivate_logout_or_overwrite_another_login() {
        let tmp = tempfile::tempdir().unwrap();
        let before = target();
        let mut refreshed = before.clone();
        refreshed.access_token = "rotated".into();
        let path = login(tmp.path(), "target");
        let marker = workbuddy_logout_marker_path(&path);
        fs::write(&marker, b"logout").unwrap();
        let original = fs::read(&path).unwrap();
        write_auth_if_current(&refreshed, &path, Some(&before)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), original);
        assert!(marker.exists());
        fs::remove_file(&marker).unwrap();
        login(tmp.path(), "other");
        let switched = fs::read(&path).unwrap();
        write_auth_if_current(&refreshed, &path, Some(&before)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), switched);
        fs::remove_file(&path).unwrap();
        write_auth_if_current(&refreshed, &path, Some(&before)).unwrap();
        assert!(!path.exists());
        login(tmp.path(), "target");
        let mut other_org = before.clone();
        other_org.enterprise_id = Some("other-org".into());
        write_auth_if_current(&refreshed, &path, Some(&other_org)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), original);
        write_auth_if_current(&refreshed, &path, Some(&before)).unwrap();
        assert_eq!(
            import_payload_from_auth_file(&path, false)
                .unwrap()
                .unwrap()
                .access_token,
            "rotated"
        );
    }

    #[test]
    fn switch_follows_migration_even_when_the_shared_copy_still_exists() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join(".workbuddy");
        let shared = tmp.path().join("shared");
        let old = login(&shared, "old");
        let resolve = || resolve_auth_file(&root, &root, &shared).unwrap();
        assert_eq!(resolve(), old);
        let mut legacy_target = target();
        legacy_target.uid = Some("legacy-target".into());
        write_account_to_auth_file(&legacy_target, &resolve()).unwrap();
        assert!(!root.join("auth").exists());
        let legacy = fs::read(&old).unwrap();

        let live = login(&root.join("auth"), "current");
        let selected = resolve();
        let imported = import_payload_from_auth_file(&selected, true)
            .unwrap()
            .unwrap();
        assert_eq!(imported.uid.as_deref(), Some("current"));
        write_account_to_auth_file(&target(), &selected).unwrap();
        let current = import_payload_from_auth_file(&live, false)
            .unwrap()
            .unwrap();
        assert_eq!(current.uid.as_deref(), Some("target"));
        assert_eq!(current.access_token, "test-target");
        assert_eq!(fs::read(old).unwrap(), legacy);
    }

    #[test]
    fn migration_and_logout_markers_prevent_reviving_a_stale_shared_login() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join(".workbuddy");
        let shared = tmp.path().join("shared");
        let old = login(&shared, "old");
        let legacy = fs::read(&old).unwrap();
        let dir = root.join("auth");
        fs::create_dir_all(&dir).unwrap();
        let migrated = dir.join("workbuddy-desktop.info.migrated");
        let logout = dir.join("workbuddy-desktop.info.logged-out");
        let live = dir.join(WORKBUDDY_AUTH_FILE_NAME);

        for marker in [&migrated, &logout] {
            fs::write(marker, "{}").unwrap();
            let selected = resolve_auth_file(&root, &root, &shared).unwrap();
            assert_eq!(selected, live);
            assert!(import_payload_from_auth_file(&selected, true)
                .unwrap()
                .is_none());
            if marker == &migrated {
                fs::remove_file(marker).unwrap();
            }
        }
        write_account_to_auth_file(&target(), &live).unwrap();
        assert!(!logout.exists());
        assert_eq!(fs::read(old).unwrap(), legacy);
    }

    #[test]
    fn managed_instances_use_their_own_auth_even_on_first_launch_after_migration() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join(".workbuddy");
        let shared = tmp.path().join("shared");
        let old = login(&shared, "legacy");
        let instance = tmp.path().join("instance");
        let resolve = || resolve_auth_file(&instance, &root, &shared).unwrap();
        assert_eq!(resolve(), old);
        let default_file = login(&root.join("auth"), "default");
        let initial = fs::read(&default_file).unwrap();
        let live = instance.join("auth").join(WORKBUDDY_AUTH_FILE_NAME);
        assert_eq!(resolve(), live);
        assert!(import_switch_source_from_auth_file(&live)
            .unwrap()
            .is_none());
        write_account_to_auth_file(&target(), &resolve()).unwrap();
        assert_eq!(fs::read(&default_file).unwrap(), initial);
        fs::remove_file(default_file).unwrap();
        assert_eq!(resolve(), live);
        let source = import_switch_source_from_auth_file(&resolve())
            .unwrap()
            .unwrap();
        assert_eq!(source.uid.as_deref(), Some("target"));
        assert_eq!(resolve_auth_file(&root, &root, &shared).unwrap(), old);
    }

    #[test]
    fn invalid_instance_login_does_not_redirect_a_switch_to_the_shared_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let shared = tmp.path().join("shared");
        let old = login(&shared, "old");
        let initial = fs::read(&old).unwrap();
        let live = login(&tmp.path().join("auth"), "current");
        fs::write(&live, "{").unwrap();
        let selected = resolve_auth_file(tmp.path(), tmp.path(), &shared).unwrap();
        assert!(write_account_to_auth_file(&target(), &selected).is_err());
        assert_eq!(fs::read_to_string(live).unwrap(), "{");
        assert_eq!(fs::read(old).unwrap(), initial);
    }

    #[test]
    fn reads_kicked_account_identity_from_official_backup_auth_file() {
        // 回归：被踢号切走后主认证文件已是新账号，官方 .bak 仍保存被踢号 uid，
        // 迁移源必须能从备份中取回，才能把被踢号数据转到本次切号目标。
        let dir = std::env::temp_dir().join(format!(
            "cockpit-workbuddy-bak-source-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let auth_file = dir.join(WORKBUDDY_AUTH_FILE_NAME);
        // 主文件：已是新账号（切号目标）。
        let live_session = serde_json::json!({
            "account": {"uid": "new-account"},
            "auth": {"accessToken": "test-new"}
        });
        fs::write(&auth_file, live_session.to_string()).unwrap();
        // 官方切号前备份：仍是上一账号（被踢号）。
        let backup_file = auth_file.with_extension("info.bak");
        let claims = serde_json::json!({ "sub": "kicked-uid" });
        let encoded = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claims).unwrap());
        let token = format!("eyJhbGciOiJSUzI1NiJ9.{}.c2lnbmF0dXJl", encoded);
        let bak_session = serde_json::json!({
            "accessToken": token,
            "account": {"uid": "kicked-uid"}
        });
        fs::write(&backup_file, bak_session.to_string()).unwrap();

        // 常规读取只拿到新账号。
        let live = import_payload_from_auth_file(&auth_file, false)
            .unwrap()
            .unwrap();
        assert_eq!(live.uid.as_deref(), Some("new-account"));
        // 备份读取拿到被踢号。
        let kicked = import_switch_source_from_backup_auth_file(&auth_file)
            .unwrap()
            .expect("切号前备份必须可作为迁移源");
        assert_eq!(kicked.uid.as_deref(), Some("kicked-uid"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_previous_identity_even_with_logout_marker() {
        // 回归：401 掉线留下 .logged-out 标记后，切号仍要能拿到上一账号 uid，
        // 否则本地会话迁移会被整段跳过，表现为对话与工作空间消失。
        let dir = std::env::temp_dir().join(format!(
            "cockpit-workbuddy-switch-source-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let auth_file = dir.join("workbuddy-desktop.info");
        let claims = serde_json::json!({ "sub": "previous-uid" });
        let encoded = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claims).unwrap());
        let token = format!("eyJhbGciOiJSUzI1NiJ9.{}.c2lnbmF0dXJl", encoded);
        let session = serde_json::json!({
            "accessToken": token,
            "account": { "uid": "previous-uid" }
        });
        fs::write(&auth_file, serde_json::to_string(&session).unwrap()).unwrap();
        fs::write(dir.join("workbuddy-desktop.info.logged-out"), b"logged out").unwrap();

        assert!(import_payload_from_auth_file(&auth_file, true)
            .unwrap()
            .is_none());
        let imported = import_switch_source_from_auth_file(&auth_file)
            .unwrap()
            .expect("登出标记不应阻止读取迁移源");
        assert_eq!(imported.uid.as_deref(), Some("previous-uid"));

        let _ = fs::remove_dir_all(&dir);
    }
}

async fn refresh_account_token_once(account_id: &str) -> Result<WorkbuddyAccount, String> {
    crate::modules::platform_account_proxy::with_route("workbuddy", account_id, async {
        let started_at = Instant::now();
        let original = load_account(account_id).ok_or_else(|| "账号不存在".to_string())?;
        logger::log_info(&format!(
            "[WorkBuddy Refresh] 开始刷新账号:id={}, email={}",
            original.id, original.email
        ));

        let (payload, quota_refresh_error) =
            workbuddy_oauth::refresh_payload_for_account(&original).await?;
        let _lock = WORKBUDDY_ACCOUNT_INDEX_LOCK
            .lock()
            .map_err(|_| "获取 WorkBuddy 账号锁失败".to_string())?;
        let _writer = index_store()?.lock_writes()?;
        let mut account = load_account(account_id).ok_or_else(|| "账号不存在".to_string())?;
        // A refresh started before reauthorization must not overwrite the new credentials.
        if account.access_token != original.access_token
            || account.refresh_token != original.refresh_token
        {
            return if account.quota_query_last_error.as_deref() == Some(workbuddy_oauth::REAUTH_REQUIRED) {
                Err(workbuddy_oauth::REAUTH_REQUIRED.into())
            } else {
                Ok(account)
            };
        }
        let reauth_required = apply_refresh_result(&mut account, payload, quota_refresh_error);

        let mut index = load_account_index_checked()?;
        save_indexed_account(&mut index, &account)?;
        if reauth_required {
            return Err(workbuddy_oauth::REAUTH_REQUIRED.into());
        }
        logger::log_info(&format!(
            "[WorkBuddy Refresh] 刷新完成:id={}, email={}, elapsed={}ms",
            account.id,
            account.email,
            started_at.elapsed().as_millis()
        ));
        Ok(account)
    }).await
}

pub async fn refresh_account_token(account_id: &str) -> Result<WorkbuddyAccount, String> {
    refresh_account_token_once(account_id).await
}

pub async fn refresh_all_tokens() -> Result<Vec<(String, Result<WorkbuddyAccount, String>)>, String>
{
    use futures::future::join_all;
    use std::sync::Arc;
    use tokio::sync::Semaphore;

    const MAX_CONCURRENT: usize = 5;
    let accounts = list_accounts();
    let semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT));
    let tasks: Vec<_> = accounts
        .into_iter()
        .map(|account| {
            let id = account.id;
            let semaphore = semaphore.clone();
            async move {
                let _permit = semaphore
                    .acquire_owned()
                    .await
                    .map_err(|e| format!("获取并发许可失败:{}", e))?;
                let result = refresh_account_token(&id).await;
                Ok::<(String, Result<WorkbuddyAccount, String>), String>((id, result))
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
    let _lock = WORKBUDDY_ACCOUNT_INDEX_LOCK
        .lock()
        .map_err(|_| "获取 WorkBuddy 账号锁失败".to_string())?;
    let _writer = index_store()?.lock_writes()?;
    let mut index = load_account_index_checked()?;
    index.accounts.retain(|item| item.id != account_id);
    index.identity_revision = index.identity_revision.wrapping_add(1);
    index.identity_maintenance_version = 0;
    save_account_index(&index)?;
    delete_account_file(account_id)?;
    Ok(())
}

pub fn remove_accounts(account_ids: &[String]) -> Result<(), String> {
    for id in account_ids {
        remove_account(id)?;
    }
    Ok(())
}

pub fn update_account_tags(
    account_id: &str,
    tags: Vec<String>,
) -> Result<WorkbuddyAccount, String> {
    let _guard = WORKBUDDY_ACCOUNT_INDEX_LOCK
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
) -> Result<Vec<WorkbuddyAccount>, String> {
    crate::modules::provider_json_import::run(
        content,
        progress,
        upsert_account_record,
        import_payload_saver(),
    )
    .await
}

fn payload_from_import_value(raw: Value) -> Result<WorkbuddyOAuthCompletePayload, String> {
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

    Ok(WorkbuddyOAuthCompletePayload {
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
    })
}

pub fn export_accounts(account_ids: &[String]) -> Result<String, String> {
    let accounts: Vec<WorkbuddyAccount> = account_ids
        .iter()
        .filter_map(|id| load_account(id))
        .collect();
    serde_json::to_string_pretty(&accounts).map_err(|e| format!("导出失败:{}", e))
}

pub fn get_default_workbuddy_data_dir() -> Option<PathBuf> {
    dirs::home_dir().map(|home| home.join(".workbuddy").join("app"))
}

pub(super) fn get_workbuddy_shared_auth_dir() -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    #[cfg(target_os = "macos")]
    {
        return Some(
            home.join("Library")
                .join("Application Support")
                .join("CodeBuddyExtension")
                .join("Data")
                .join("Public")
                .join("auth"),
        );
    }

    #[cfg(target_os = "windows")]
    {
        return Some(
            home.join("AppData")
                .join("Local")
                .join("CodeBuddyExtension")
                .join("Data")
                .join("Public")
                .join("auth"),
        );
    }

    #[cfg(target_os = "linux")]
    {
        return Some(
            home.join(".local")
                .join("share")
                .join("CodeBuddyExtension")
                .join("Data")
                .join("Public")
                .join("auth"),
        );
    }

    #[allow(unreachable_code)]
    None
}

fn auth_path_exists(path: &Path) -> Result<bool, String> {
    path.try_exists()
        .map_err(|error| format!("读取本机 WorkBuddy 登录信息失败: {error}"))
}

// 5.13 迁移时会保留共享目录里的旧副本。退出登录后也不能再从该副本恢复身份。
fn uses_instance_auth(path: &Path) -> Result<bool, String> {
    Ok(auth_path_exists(path)?
        || auth_path_exists(&path.with_extension("info.migrated"))?
        || auth_path_exists(&workbuddy_logout_marker_path(path))?)
}

fn resolve_auth_file(
    config_dir: &Path,
    default_config_dir: &Path,
    shared_dir: &Path,
) -> Result<PathBuf, String> {
    let local = config_dir.join("auth").join(WORKBUDDY_AUTH_FILE_NAME);
    // 新建空白实例尚无登录文件。默认实例已迁移时，只在目标实例中创建文件。
    if uses_instance_auth(&local)?
        || (config_dir != default_config_dir
            && uses_instance_auth(
                &default_config_dir
                    .join("auth")
                    .join(WORKBUDDY_AUTH_FILE_NAME),
            )?)
    {
        return Ok(local);
    }
    Ok(shared_dir.join(WORKBUDDY_AUTH_FILE_NAME))
}

pub(super) fn workbuddy_auth_file(config_dir: Option<&Path>) -> Result<PathBuf, String> {
    let default_dir = crate::modules::workbuddy_instance::get_default_workbuddy_config_dir()?;
    let shared = get_workbuddy_shared_auth_dir()
        .ok_or_else(|| "无法定位默认 WorkBuddy 登录信息路径".to_string())?;
    resolve_auth_file(config_dir.unwrap_or(&default_dir), &default_dir, &shared)
}

pub(super) fn workbuddy_logout_marker_path(auth_file: &Path) -> PathBuf {
    PathBuf::from(format!("{}.logged-out", auth_file.to_string_lossy()))
}

fn parse_local_access_token(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Value::Array(arr) => arr.iter().find_map(parse_local_access_token),
        Value::Object(obj) => {
            let direct = obj
                .get("token")
                .or_else(|| obj.get("access_token"))
                .or_else(|| obj.get("accessToken"))
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            if let Some(token) = direct {
                return Some(token);
            }

            let auth_token = obj
                .get("auth")
                .and_then(|v| v.as_object())
                .and_then(|auth| {
                    auth.get("accessToken")
                        .or_else(|| auth.get("access_token"))
                        .and_then(|v| v.as_str())
                })
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            if let Some(token) = auth_token {
                return Some(token);
            }

            let encoded = obj
                .get("session")
                .or_else(|| obj.get("data"))
                .and_then(parse_local_access_token);
            if encoded.is_some() {
                return encoded;
            }

            None
        }
        _ => None,
    }
}

fn normalize_local_workbuddy_token(token: &str) -> Option<String> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((_, suffix)) = trimmed.split_once('+') {
        let suffix = suffix.trim();
        if !suffix.is_empty() {
            return Some(suffix.to_string());
        }
    }
    Some(trimmed.to_string())
}

fn extract_local_workbuddy_token_parts(token: &str) -> Option<(Option<String>, String)> {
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

// 新版 WorkBuddy 本机登录态使用标准 JWT 作为 access token，其 payload 的 `sub`
// 字段即为客户端账号 uid（与 CodeBuddyExtension/Data/{uid} 目录名一致）。
// 当 token 前缀/账号字段都无法取出 uid 时，回退到解析 JWT 的 `sub`。
fn extract_uid_from_jwt(token: &str) -> Option<String> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() < 2 {
        return None;
    }
    let decoded = URL_SAFE_NO_PAD
        .decode(parts[1])
        .or_else(|_| base64::engine::general_purpose::STANDARD.decode(parts[1]))
        .ok()?;
    let value: Value = serde_json::from_slice(&decoded).ok()?;
    value
        .get("sub")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn json_object_string_field(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    for key in keys {
        let value = obj
            .get(*key)
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty());
        if let Some(found) = value {
            return Some(found.to_string());
        }
    }
    None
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

pub(super) fn build_local_import_payload(
    access_token: String,
    parsed_json: Option<Value>,
    uid_from_token: Option<String>,
) -> WorkbuddyOAuthCompletePayload {
    let root_obj = parsed_json.as_ref().and_then(|v| v.as_object());
    let account_obj = root_obj.and_then(|obj| obj.get("account").and_then(|v| v.as_object()));
    let auth_obj = root_obj.and_then(|obj| obj.get("auth").and_then(|v| v.as_object()));

    let uid = root_obj
        .and_then(|obj| json_object_string_field(obj, &["uid"]))
        .or_else(|| account_obj.and_then(|obj| json_object_string_field(obj, &["uid", "id"])))
        .or(uid_from_token);

    let nickname = root_obj
        .and_then(|obj| json_object_string_field(obj, &["nickname", "name"]))
        .or_else(|| {
            account_obj.and_then(|obj| json_object_string_field(obj, &["nickname", "label"]))
        });

    let email = root_obj
        .and_then(|obj| json_object_string_field(obj, &["email"]))
        .or_else(|| account_obj.and_then(|obj| json_object_string_field(obj, &["email"])))
        .or_else(|| auth_obj.and_then(|obj| json_object_string_field(obj, &["email"])))
        .or_else(|| nickname.clone())
        .or_else(|| uid.clone())
        .unwrap_or_else(|| "unknown".to_string());

    let enterprise_id = root_obj
        .and_then(|obj| json_object_string_field(obj, &["enterpriseId", "enterprise_id"]))
        .or_else(|| {
            account_obj
                .and_then(|obj| json_object_string_field(obj, &["enterpriseId", "enterprise_id"]))
        });
    let enterprise_name = root_obj
        .and_then(|obj| json_object_string_field(obj, &["enterpriseName", "enterprise_name"]))
        .or_else(|| {
            account_obj.and_then(|obj| {
                json_object_string_field(obj, &["enterpriseName", "enterprise_name"])
            })
        });

    let refresh_token = root_obj
        .and_then(|obj| json_object_string_field(obj, &["refreshToken", "refresh_token"]))
        .or_else(|| {
            auth_obj
                .and_then(|obj| json_object_string_field(obj, &["refreshToken", "refresh_token"]))
        });
    let token_type = root_obj
        .and_then(|obj| json_object_string_field(obj, &["tokenType", "token_type"]))
        .or_else(|| {
            auth_obj.and_then(|obj| json_object_string_field(obj, &["tokenType", "token_type"]))
        })
        .or_else(|| Some("Bearer".to_string()));
    let domain = root_obj
        .and_then(|obj| json_object_string_field(obj, &["domain"]))
        .or_else(|| auth_obj.and_then(|obj| json_object_string_field(obj, &["domain"])));
    let expires_at = root_obj
        .and_then(|obj| json_object_i64_field(obj, &["expiresAt", "expires_at"]))
        .or_else(|| {
            auth_obj.and_then(|obj| json_object_i64_field(obj, &["expiresAt", "expires_at"]))
        });

    WorkbuddyOAuthCompletePayload {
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
        auth_raw: parsed_json.clone(),
        profile_raw: account_obj.map(|obj| Value::Object(obj.clone())),
        usage_raw: None,
        status: Some("normal".to_string()),
        status_reason: None,
    }
}

fn build_default_auth_account_value(account: &WorkbuddyAccount) -> Value {
    let mut account_obj = account
        .profile_raw
        .as_ref()
        .and_then(|value| value.as_object())
        .cloned()
        .or_else(|| {
            account
                .auth_raw
                .as_ref()
                .and_then(|value| value.as_object())
                .and_then(|obj| obj.get("account").and_then(|value| value.as_object()))
                .cloned()
        })
        .unwrap_or_else(serde_json::Map::new);

    if let Some(uid) = account
        .uid
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        account_obj.insert("uid".to_string(), Value::String(uid.to_string()));
    }
    if let Some(nickname) = account
        .nickname
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        account_obj.insert("nickname".to_string(), Value::String(nickname.to_string()));
    }
    if let Some(enterprise_id) = account
        .enterprise_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        account_obj.insert(
            "enterpriseId".to_string(),
            Value::String(enterprise_id.to_string()),
        );
    }
    if let Some(enterprise_name) = account
        .enterprise_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        account_obj.insert(
            "enterpriseName".to_string(),
            Value::String(enterprise_name.to_string()),
        );
    }

    account_obj
        .entry("type".to_string())
        .or_insert_with(|| Value::String("personal".to_string()));
    account_obj
        .entry("accountType".to_string())
        .or_insert_with(|| Value::String(String::new()));
    account_obj
        .entry("idp".to_string())
        .or_insert_with(|| Value::String(String::new()));
    account_obj
        .entry("oneidAccountId".to_string())
        .or_insert_with(|| Value::String(String::new()));
    account_obj
        .entry("areaInfoComplete".to_string())
        .or_insert_with(|| Value::Bool(false));
    account_obj
        .entry("isCurrentOneIdEnterprise".to_string())
        .or_insert_with(|| Value::Bool(false));
    account_obj
        .entry("isFirstLogin".to_string())
        .or_insert_with(|| Value::Bool(false));
    account_obj.insert("lastLogin".to_string(), Value::Bool(true));
    account_obj.insert("pluginEnabled".to_string(), Value::Bool(true));
    account_obj
        .entry("deployStatus".to_string())
        .or_insert_with(|| {
            serde_json::json!({
                "statusCode": 0,
                "statusMsg": "",
                "detailMsg": ""
            })
        });
    account_obj.entry("sso".to_string()).or_insert_with(|| {
        serde_json::json!({
            "domain": "",
            "domainModifiedTimes": 0
        })
    });

    Value::Object(account_obj)
}

fn seconds_until_ms(timestamp_ms: i64, now_ms: i64) -> i64 {
    if timestamp_ms > now_ms {
        (timestamp_ms - now_ms) / 1000
    } else {
        0
    }
}

fn build_default_auth_value(account: &WorkbuddyAccount) -> Value {
    let root_obj = account
        .auth_raw
        .as_ref()
        .and_then(|value| value.as_object());
    let raw_auth_obj = root_obj.and_then(|obj| obj.get("auth").and_then(|value| value.as_object()));
    let mut auth_obj = raw_auth_obj
        .cloned()
        .or_else(|| {
            root_obj
                .filter(|obj| obj.contains_key("accessToken") || obj.contains_key("refreshToken"))
                .cloned()
        })
        .unwrap_or_else(serde_json::Map::new);

    let now_ms = chrono::Utc::now().timestamp_millis();
    let refresh_token = account.refresh_token.as_deref().unwrap_or("");
    let token_type = account.token_type.as_deref().unwrap_or("Bearer");
    let domain = account.domain.as_deref().unwrap_or("");

    auth_obj.insert(
        "accessToken".to_string(),
        Value::String(account.access_token.clone()),
    );
    auth_obj.insert(
        "refreshToken".to_string(),
        Value::String(refresh_token.to_string()),
    );
    auth_obj.insert(
        "tokenType".to_string(),
        Value::String(token_type.to_string()),
    );
    auth_obj.insert("domain".to_string(), Value::String(domain.to_string()));
    auth_obj.insert(
        "lastRefreshTime".to_string(),
        Value::Number(serde_json::Number::from(now_ms)),
    );

    if let Some(expires_at) = account.expires_at {
        auth_obj.insert(
            "expiresAt".to_string(),
            Value::Number(serde_json::Number::from(expires_at)),
        );
        auth_obj.insert(
            "expiresIn".to_string(),
            Value::Number(serde_json::Number::from(seconds_until_ms(
                expires_at, now_ms,
            ))),
        );

        let refresh_expires_at = raw_auth_obj
            .and_then(|obj| json_object_i64_field(obj, &["refreshExpiresAt", "refresh_expires_at"]))
            .unwrap_or(expires_at);
        auth_obj.insert(
            "refreshExpiresAt".to_string(),
            Value::Number(serde_json::Number::from(refresh_expires_at)),
        );
        auth_obj.insert(
            "refreshExpiresIn".to_string(),
            Value::Number(serde_json::Number::from(seconds_until_ms(
                refresh_expires_at,
                now_ms,
            ))),
        );
    } else {
        auth_obj
            .entry("expiresIn".to_string())
            .or_insert_with(|| Value::Number(serde_json::Number::from(0)));
        auth_obj
            .entry("refreshExpiresIn".to_string())
            .or_insert_with(|| Value::Number(serde_json::Number::from(0)));
    }

    auth_obj
        .entry("scope".to_string())
        .or_insert_with(|| Value::String("openid profile offline_access email".to_string()));

    Value::Object(auth_obj)
}

fn build_default_client_auth_session_from_base(
    account: &WorkbuddyAccount,
    base_session: Option<&Value>,
) -> Value {
    let account_value = build_default_auth_account_value(account);
    let root_obj = base_session
        .and_then(Value::as_object)
        .or_else(|| account.auth_raw.as_ref().and_then(Value::as_object));
    let existing_accounts = root_obj
        .and_then(|obj| obj.get("accounts"))
        .and_then(Value::as_array)
        .cloned();
    let existing_all_accounts = root_obj
        .and_then(|obj| obj.get("allAccounts"))
        .and_then(Value::as_array)
        .cloned();
    let merge_current = |items: Option<Vec<Value>>| {
        let target_uid = account_value.get("uid").and_then(Value::as_str);
        let mut found = false;
        let mut merged = items
            .unwrap_or_default()
            .into_iter()
            .map(|mut item| {
                let matches =
                    target_uid.is_some() && item.get("uid").and_then(Value::as_str) == target_uid;
                if matches {
                    found = true;
                    return account_value.clone();
                }
                if let Some(obj) = item.as_object_mut() {
                    obj.insert("lastLogin".to_string(), Value::Bool(false));
                }
                item
            })
            .collect::<Vec<_>>();
        if !found {
            merged.push(account_value.clone());
        }
        merged
    };
    let accounts = merge_current(existing_accounts);
    let all_accounts = merge_current(existing_all_accounts);
    let auth_value = build_default_auth_value(account);
    let mut session = root_obj.cloned().unwrap_or_default();
    // Existing desktop files can expose identity fields at the root as well
    // as under auth. Keep that file layout without introducing new token copies.
    for (key, field) in [
        ("accessToken", "accessToken"),
        ("access_token", "accessToken"),
        ("token", "accessToken"),
        ("refreshToken", "refreshToken"),
        ("refresh_token", "refreshToken"),
        ("tokenType", "tokenType"),
        ("token_type", "tokenType"),
        ("domain", "domain"),
        ("sessionState", "sessionState"),
        ("scope", "scope"),
        ("expiresAt", "expiresAt"),
        ("expires_at", "expiresAt"),
        ("refreshExpiresAt", "refreshExpiresAt"),
        ("expiresIn", "expiresIn"),
        ("refreshExpiresIn", "refreshExpiresIn"),
        ("lastRefreshTime", "lastRefreshTime"),
    ] {
        let Some(previous) = session.remove(key) else {
            continue;
        };
        if matches!(field, "accessToken" | "refreshToken")
            && previous.as_str().is_none_or(|token| token.trim().is_empty())
        {
            continue;
        }
        let value = auth_value
            .get(field)
            .or_else(|| account.auth_raw.as_ref().and_then(|raw| raw.get(key)));
        if let Some(value) = value {
            let legacy_prefix = field == "accessToken"
                && previous.as_str().is_some_and(|token| token.contains('+'));
            let value = match (legacy_prefix, account_value["uid"].as_str(), value.as_str()) {
                (true, Some(uid), Some(token)) => Value::String(format!("{uid}+{token}")),
                _ => value.clone(),
            };
            session.insert(key.to_string(), value);
        }
    }
    for (key, field) in [
        ("uid", "uid"),
        ("nickname", "nickname"),
        ("name", "nickname"),
        ("enterpriseId", "enterpriseId"),
        ("enterprise_id", "enterpriseId"),
        ("enterpriseName", "enterpriseName"),
        ("enterprise_name", "enterpriseName"),
    ] {
        if session.remove(key).is_some() {
            if let Some(value) = account_value.get(field) {
                session.insert(key.to_string(), value.clone());
            }
        }
    }
    if session.remove("email").is_some() {
        if let Some(email) = account_value["email"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| normalize_email_identity(Some(&account.email)))
        {
            session.insert("email".to_string(), Value::String(email));
        }
    }
    session.insert("account".to_string(), account_value);
    session.insert("auth".to_string(), auth_value);
    session.insert("accounts".to_string(), Value::Array(accounts));
    session.insert("allAccounts".to_string(), Value::Array(all_accounts));
    Value::Object(session)
}

fn build_default_client_auth_session(account: &WorkbuddyAccount) -> Value {
    build_default_client_auth_session_from_base(account, None)
}

pub fn import_payload_from_local() -> Result<Option<WorkbuddyOAuthCompletePayload>, String> {
    import_payload_from_auth_file(&workbuddy_auth_file(None)?, false)
}

/// 显式导入使用后台线程等待有界密钥准备；托盘等读取入口仅使用内存缓存。
pub fn import_payload_from_local_prepared() -> Result<Option<WorkbuddyOAuthCompletePayload>, String>
{
    import_payload_from_auth_file(&workbuddy_auth_file(None)?, true)
}

/// 切号迁移专用：忽略 `.logged-out` 标记，从旧认证文件读取上一账号身份。
///
/// `read_local_auth_secret` 在检测到登出标记时会直接返回 None。客户端因 401
/// 掉线后标记仍在，而旧认证文件里仍保留着上一账号的 uid；若此时切号拿不到
/// source uid，迁移会被整段跳过，上一账号的本地对话与工作空间就会“消失”。
/// 登出只代表凭据失效，不代表本地会话数据失效，因此迁移场景允许读取旧身份。
pub(super) fn import_switch_source_from_auth_file(
    auth_file: &Path,
) -> Result<Option<WorkbuddyOAuthCompletePayload>, String> {
    if !auth_path_exists(auth_file)? {
        return Ok(None);
    }
    let secret = fs::read_to_string(auth_file)
        .map_err(|error| format!("读取本机 WorkBuddy 登录信息失败: {}", error))?;
    parse_local_auth_secret(&secret, true).map(Some)
}

/// 官方客户端在切号时会把切号前的登录态留存为 `workbuddy-desktop.info.bak`。
///
/// 当账号被踢下线（token revoked）后又经历了切号，主认证文件里已经是新账号或
/// 带着登出标记，上一账号的 uid 只能从这份备份里取回。迁移场景允许读取它，
/// 以便把被踢账号名下的本地会话与工作空间一并转到本次切号的目标账号。
/// 与 `import_switch_source_from_auth_file` 一样只读身份字段，不信任/回写凭据。
pub(super) fn import_switch_source_from_backup_auth_file(
    auth_file: &Path,
) -> Result<Option<WorkbuddyOAuthCompletePayload>, String> {
    let backup = auth_file.with_extension("info.bak");
    if !auth_path_exists(&backup)? {
        return Ok(None);
    }
    let secret = fs::read_to_string(&backup)
        .map_err(|error| format!("读取本机 WorkBuddy 登录备份失败: {}", error))?;
    parse_local_auth_secret(&secret, true).map(Some)
}

pub(super) fn import_payload_from_auth_file(
    auth_file: &Path,
    prepare_key: bool,
) -> Result<Option<WorkbuddyOAuthCompletePayload>, String> {
    read_local_auth_secret(auth_file)?
        .map(|secret| parse_local_auth_secret(&secret, prepare_key))
        .transpose()
}

/// Call on a blocking worker before an explicit desktop-backed catalog probe.
pub(super) fn prepare_local_auth_key() -> Result<(), String> {
    if let Some(secret) = read_local_auth_secret(&workbuddy_auth_file(None)?)? {
        if serde_json::from_str::<Value>(&secret)
            .is_ok_and(|value| workbuddy_auth_crypto::contains_encrypted_wrapper(&value))
        {
            workbuddy_auth_crypto::prepare()?;
        }
    }
    Ok(())
}

fn read_local_auth_secret(auth_file: &Path) -> Result<Option<String>, String> {
    if !auth_path_exists(auth_file)? || auth_path_exists(&workbuddy_logout_marker_path(auth_file))?
    {
        return Ok(None);
    }

    fs::read_to_string(&auth_file)
        .map(Some)
        .map_err(|e| format!("读取本机 WorkBuddy 登录信息失败: {}", e))
}

fn parse_local_auth_secret(
    secret: &str,
    prepare_key: bool,
) -> Result<WorkbuddyOAuthCompletePayload, String> {
    let mut parsed_json = serde_json::from_str::<Value>(secret).ok();
    if let Some(raw) = parsed_json.as_ref() {
        if workbuddy_auth_crypto::contains_encrypted_wrapper(raw) {
            if prepare_key {
                workbuddy_auth_crypto::prepare()?;
            }
            parsed_json = Some(workbuddy_auth_crypto::decode_session(raw)?);
        }
    }
    let token_candidate = parsed_json
        .as_ref()
        .and_then(parse_local_access_token)
        .or_else(|| {
            let raw = secret.trim();
            // JSON 登录文件缺少 token 时必须报错，不能把整个 JSON 当作凭据。
            if parsed_json.is_some() || raw.is_empty() {
                None
            } else {
                Some(raw.to_string())
            }
        });

    let Some(raw_token) = token_candidate else {
        return Err("本地 WorkBuddy 登录信息解析失败: 未找到 access token".to_string());
    };

    let Some((uid_from_token, normalized_token)) = extract_local_workbuddy_token_parts(&raw_token)
    else {
        return Err("本地 WorkBuddy 登录信息解析失败: access token 无效".to_string());
    };
    // 回退：新版 JWT token 无法从前缀得到 uid，改从 sub 声明提取。
    let uid_from_token = uid_from_token.or_else(|| extract_uid_from_jwt(&raw_token));
    let Some(access_token) = normalize_local_workbuddy_token(&normalized_token) else {
        return Err("本地 WorkBuddy 登录信息解析失败: access token 为空".to_string());
    };

    let payload = build_local_import_payload(access_token, parsed_json, uid_from_token);
    Ok(payload)
}

pub fn write_account_to_default_client(account: &WorkbuddyAccount) -> Result<(), String> {
    write_account_to_auth_file(account, &workbuddy_auth_file(None)?)
}

pub(super) fn write_account_to_auth_file(
    account: &WorkbuddyAccount,
    auth_file: &Path,
) -> Result<(), String> {
    write_auth_if_current(account, auth_file, None)
}

// Explicit switches may create a session and clear a logout marker. A keeper
// refresh can only replace the login that was active before the request.
fn write_auth_if_current(
    account: &WorkbuddyAccount,
    auth_file: &Path,
    before: Option<&WorkbuddyAccount>,
) -> Result<(), String> {
    let marker_path = workbuddy_logout_marker_path(auth_file);
    let marker_hash_before: Option<[u8; 32]> = fs::read(&marker_path)
        .ok()
        .map(|bytes| Sha256::digest(&bytes).into());
    let existing = if auth_path_exists(auth_file)? {
        Some(fs::read(auth_file).map_err(|e| format!("读取现有 WorkBuddy 登录信息失败: {}", e))?)
    } else {
        None
    };
    if let Some(previous) = before {
        if auth_path_exists(&marker_path)? {
            return Ok(());
        }
        let Some(bytes) = existing.as_deref() else {
            return Ok(());
        };
        let local =
            parse_local_auth_secret(std::str::from_utf8(bytes).map_err(|e| e.to_string())?, true)?;
        if !super::provider_token_keeper::same_session(
            &previous.access_token,
            previous.refresh_token.as_deref(),
            &local.access_token,
            local.refresh_token.as_deref(),
        ) || !super::provider_token_keeper::same_buddy_owner(
            previous.uid.as_deref(),
            previous.enterprise_id.as_deref(),
            local.uid.as_deref(),
            local.enterprise_id.as_deref(),
        ) {
            return Ok(());
        }
    }
    let existing_json = existing
        .as_deref()
        .map(serde_json::from_slice::<Value>)
        .transpose()
        .map_err(|e| format!("现有 WorkBuddy 登录信息不是有效 JSON，已停止覆盖: {}", e))?;
    let encrypt = existing_json
        .as_ref()
        .is_some_and(workbuddy_auth_crypto::contains_encrypted_wrapper)
        || account
            .auth_raw
            .as_ref()
            .is_some_and(workbuddy_auth_crypto::contains_encrypted_wrapper)
        || account
            .profile_raw
            .as_ref()
            .is_some_and(workbuddy_auth_crypto::contains_encrypted_wrapper);
    let mut decoded_account = account.clone();
    let decoded_existing;
    let base_session = if encrypt {
        workbuddy_auth_crypto::prepare()?;
        decoded_account.auth_raw = account
            .auth_raw
            .as_ref()
            .map(workbuddy_auth_crypto::decode_session)
            .transpose()?;
        // 历史导入会将 account 单独保存到 profile_raw；构造登录态时它的
        // 优先级高于 auth_raw.account，必须按同一官方字段规则解密。
        decoded_account.profile_raw = account
            .profile_raw
            .as_ref()
            .map(|profile| {
                let session = serde_json::json!({ "account": profile });
                workbuddy_auth_crypto::decode_session(&session)
                    .map(|decoded| decoded["account"].clone())
            })
            .transpose()?;
        decoded_existing = existing_json
            .as_ref()
            .map(workbuddy_auth_crypto::decode_session)
            .transpose()?;
        decoded_existing.as_ref()
    } else {
        existing_json.as_ref()
    };
    let session = match base_session {
        Some(existing) => {
            build_default_client_auth_session_from_base(&decoded_account, Some(existing))
        }
        None => build_default_client_auth_session(&decoded_account),
    };
    let session = if encrypt {
        let template = existing_json.as_ref().or(account.auth_raw.as_ref());
        workbuddy_auth_crypto::encode_session(&session, template)?
    } else {
        session
    };
    let content =
        serde_json::to_string_pretty(&session).map_err(|e| format!("序列化登录信息失败: {}", e))?;
    if before.is_some() && auth_path_exists(&marker_path)? {
        return Ok(());
    }
    if let Some(existing) = existing {
        let expected_hash: [u8; 32] = Sha256::digest(&existing).into();
        let written = crate::modules::atomic_write::write_string_atomic_if_hash_matches(
            auth_file,
            expected_hash,
            || Ok(content),
        )
        .map_err(|e| format!("写入 WorkBuddy 登录信息失败: {}", e))?;
        if !written {
            return Err(
                "WorkBuddy 登录信息在切号期间被官方客户端更新，已停止覆盖，请重试".to_string(),
            );
        }
    } else {
        crate::modules::atomic_write::write_string_atomic(auth_file, &content)
            .map_err(|e| format!("写入 WorkBuddy 登录信息失败: {}", e))?;
    }

    if let Some(expected_hash) = marker_hash_before.filter(|_| before.is_none()) {
        let _ =
            crate::modules::atomic_write::remove_file_if_hash_matches(&marker_path, expected_hash)
                .map_err(|e| format!("清理 WorkBuddy 登出标记失败: {}", e))?;
    }

    let written = fs::read_to_string(&auth_file)
        .map_err(|e| format!("校验 WorkBuddy 登录信息失败: {}", e))?;
    let written_json: Value = serde_json::from_str(&written)
        .map_err(|e| format!("校验 WorkBuddy 登录信息 JSON 失败: {}", e))?;
    let written_json = workbuddy_auth_crypto::decode_session(&written_json)?;
    let written_token = written_json
        .get("auth")
        .and_then(|auth| auth.get("accessToken"))
        .and_then(|value| value.as_str());
    let root_tokens_match = ["accessToken", "access_token", "token"].into_iter().all(|field| {
        written_json.get(field).is_none_or(|token| {
            token.as_str().and_then(normalize_local_workbuddy_token).as_deref()
                == Some(account.access_token.as_str())
        })
    });
    if written_token != Some(account.access_token.as_str()) || !root_tokens_match {
        return Err(format!(
            "校验 WorkBuddy 登录信息失败，未写入目标账号: {}",
            auth_file.display()
        ));
    }
    for key in ["account", "auth", "accounts", "allAccounts"] {
        if written_json.get(key).is_none() {
            return Err(format!("校验 WorkBuddy 登录信息失败，缺少官方字段 {}", key));
        }
    }

    Ok(())
}

pub(super) fn sync_account_to_default_client(before: &WorkbuddyAccount) -> Result<(), String> {
    let account =
        load_account(&before.id).ok_or_else(|| format!("WorkBuddy 账号不存在: {}", before.id))?;
    write_auth_if_current(&account, &workbuddy_auth_file(None)?, Some(before))
}

pub(crate) fn resolve_current_account_id(accounts: &[WorkbuddyAccount]) -> Option<String> {
    match import_payload_from_local() {
        Ok(Some(payload)) => {
            return accounts
                .iter()
                .find(|account| {
                    account.access_token == payload.access_token
                        && super::provider_token_keeper::same_buddy_owner(
                            account.uid.as_deref(),
                            account.enterprise_id.as_deref(),
                            payload.uid.as_deref(),
                            payload.enterprise_id.as_deref(),
                        )
                })
                .or_else(|| {
                    accounts
                        .iter()
                        .find(|account| matches_reauthorization_target(account, &payload))
                })
                .map(|account| account.id.clone());
        }
        Ok(None) => {}
        Err(err) => logger::log_warn(&format!(
            "[WorkBuddy Account] 读取默认客户端当前账号失败，回退内部当前账号: {}",
            err
        )),
    }

    crate::modules::provider_current_state::resolve_existing_current_account_id(
        "workbuddy",
        accounts.iter().map(|account| account.id.as_str()),
    )
}

pub fn run_quota_alert_if_needed() -> Result<(), String> {
    let config = crate::modules::config::get_user_config();
    if !config.workbuddy_quota_alert_enabled {
        return Ok(());
    }
    let threshold = config.workbuddy_quota_alert_threshold;
    if threshold <= 0 {
        return Ok(());
    }

    let accounts = list_accounts();
    let now = now_ts();
    let mut last_sent = WORKBUDDY_QUOTA_ALERT_LAST_SENT
        .lock()
        .map_err(|_| "获取预警锁失败".to_string())?;

    for account in &accounts {
        let cooldown_key = account.id.clone();
        if let Some(last) = last_sent.get(&cooldown_key) {
            if now - last < WORKBUDDY_QUOTA_ALERT_COOLDOWN_SECONDS {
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
                        "platform": "workbuddy",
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

/// 将 WorkBuddy 账号同步到 CodeBuddy CN
pub fn sync_accounts_to_codebuddy_cn() -> Result<usize, String> {
    use crate::models::codebuddy::CodebuddyOAuthCompletePayload;
    use crate::modules::codebuddy_cn_account;

    let workbuddy_accounts = list_accounts();
    if workbuddy_accounts.is_empty() {
        return Ok(0);
    }

    let mut synced_count = 0;
    for wb_account in workbuddy_accounts {
        // 将 WorkBuddy 账号转换为 CodeBuddy CN payload
        let payload = CodebuddyOAuthCompletePayload {
            email: wb_account.email.clone(),
            uid: wb_account.uid.clone(),
            nickname: wb_account.nickname.clone(),
            enterprise_id: wb_account.enterprise_id.clone(),
            enterprise_name: wb_account.enterprise_name.clone(),
            access_token: wb_account.access_token.clone(),
            refresh_token: wb_account.refresh_token.clone(),
            token_type: wb_account.token_type.clone(),
            expires_at: wb_account.expires_at,
            domain: wb_account.domain.clone(),
            plan_type: wb_account.plan_type.clone(),
            dosage_notify_code: wb_account.dosage_notify_code.clone(),
            dosage_notify_zh: wb_account.dosage_notify_zh.clone(),
            dosage_notify_en: wb_account.dosage_notify_en.clone(),
            payment_type: wb_account.payment_type.clone(),
            quota_raw: wb_account.quota_raw.clone(),
            auth_raw: wb_account.auth_raw.clone(),
            profile_raw: wb_account.profile_raw.clone(),
            usage_raw: wb_account.usage_raw.clone(),
            status: wb_account.status.clone(),
            status_reason: wb_account.status_reason.clone(),
            last_checkin_time: None,
            checkin_streak: 0,
            checkin_rewards: None,
        };

        // 使用 CodeBuddy CN 的 upsert 函数保存账号
        match codebuddy_cn_account::upsert_account(payload) {
            Ok(_) => {
                synced_count += 1;
                logger::log_info(&format!(
                    "[WorkBuddy -> CodeBuddy CN] 同步账号成功: email={}",
                    wb_account.email
                ));
            }
            Err(e) => {
                logger::log_warn(&format!(
                    "[WorkBuddy -> CodeBuddy CN] 同步账号失败: email={}, error={}",
                    wb_account.email, e
                ));
            }
        }
    }

    Ok(synced_count)
}

pub fn update_checkin_info(
    account_id: &str,
    last_checkin_time: Option<i64>,
    streak: i32,
    rewards: Option<serde_json::Value>,
) -> Result<WorkbuddyAccount, String> {
    let _guard = WORKBUDDY_ACCOUNT_INDEX_LOCK
        .lock()
        .map_err(|e| e.to_string())?;
    let _writer = index_store()?.lock_writes()?;
    let mut account = load_account(account_id).ok_or_else(|| "账号不存在".to_string())?;

    if let Some(time) = last_checkin_time {
        account.last_checkin_time = Some(time);
    }
    account.checkin_streak = Some(streak);
    account.checkin_rewards = rewards;

    account.last_used = now_ts();
    let updated = account.clone();
    save_account_file(&account)?;

    logger::log_info(&format!(
        "[WorkBuddy Checkin] 签到信息已更新: account_id={}, streak={}",
        updated.id, streak
    ));

    Ok(updated)
}
