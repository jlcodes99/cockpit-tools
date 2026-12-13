use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;
#[cfg(feature = "desktop")]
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
    crate::modules::secure_account_storage::read_account_file(&account_path).ok()
}

fn save_account_file(account: &CodebuddyAccount) -> Result<(), String> {
    let path = resolve_account_file_path(account.id.as_str())?;
    crate::modules::secure_account_storage::write_account_file(&path, "codebuddy_cn", account)
        .map_err(|e| format!("保存账号失败: {}", e))
}

fn delete_account_file(account_id: &str) -> Result<(), String> {
    let path = resolve_account_file_path(account_id)?;
    if path.exists() {
        fs::remove_file(path).map_err(|e| format!("删除账号文件失败: {}", e))?;
    }
    Ok(())
}

fn load_account_index_checked() -> Result<CodebuddyAccountIndex, String> {
    crate::modules::provider_account_index::checked(
        &get_accounts_index_path()?,
        crate::modules::account::schedule_index_store,
        repair_account_index_from_details,
        |index| index.accounts.is_empty(),
    )
}

fn save_account_index(index: &CodebuddyAccountIndex) -> Result<(), String> {
    crate::modules::provider_account_index::save(&get_accounts_index_path()?, index)
}

fn repair_account_index_from_details(reason: &str) -> Option<CodebuddyAccountIndex> {
    let accounts_dir = get_accounts_dir().ok()?;
    let mut accounts = crate::modules::account_index_repair::load_accounts_from_details(
        &accounts_dir,
        |account_id| load_account(account_id),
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
        load_account,
    )
    .0;
    if !index.accounts.is_empty() && accounts.is_empty() {
        return Err(
            "CodeBuddy CN 账号索引中存在账号，但详情文件均无法读取；已保留原索引。".to_string(),
        );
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
    account.checkin_streak = payload.checkin_streak;
    if payload.checkin_rewards.is_some() {
        account.checkin_rewards = payload.checkin_rewards.clone();
    }

    account.last_used = now_ts();
}

pub fn upsert_account(payload: CodebuddyOAuthCompletePayload) -> Result<CodebuddyAccount, String> {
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
        &generated_id,
        load_account_index_checked,
    )?;

    let (account_id, existing) = resolve_account(&index, &incoming, generated_id)?;
    let tags = existing.as_ref().and_then(|a| a.tags.clone());
    let created_at = existing.as_ref().map(|a| a.created_at).unwrap_or(now);

    let mut account = existing.unwrap_or(CodebuddyAccount {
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


/// 判断配额/刷新错误是否属于「鉴权失败」（需要重新登录）。
///
/// 只认明确的失效信号；500、超时、网络抖动等可重试错误不算，
/// 避免把暂时失败误标成账号失效。
pub(crate) fn quota_error_is_auth_failure(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    [
        "http=401",
        "invalid_grant",
        "refresh token revoked",
        "code=12153",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}
async fn refresh_account_token_once(account_id: &str) -> Result<CodebuddyAccount, String> {
    let started_at = Instant::now();
    let account = load_account(account_id).ok_or_else(|| "账号不存在".to_string())?;
    logger::log_info(&format!(
        "[CodeBuddy Refresh] 开始刷新账号: id={}, email={}",
        account.id, account.email
    ));

    let (payload, quota_refresh_error) =
        codebuddy_cn_oauth::refresh_payload_for_account(&account).await?;
    let original = account;
    let _guard = CODEBUDDY_ACCOUNT_INDEX_LOCK
        .lock()
        .map_err(|e| e.to_string())?;
    let _writer = index_store()?.lock_writes()?;
    let mut account = load_account(account_id).ok_or_else(|| "账号不存在".to_string())?;
    if account.access_token != original.access_token
        || account.refresh_token != original.refresh_token
    {
        return Ok(account);
    }
    let usage_refreshed = quota_refresh_error.is_none()
        && (payload.quota_raw.is_some() || payload.usage_raw.is_some());
    let tags = account.tags.clone();
    let created_at = account.created_at;
    apply_payload(&mut account, payload);
    if let Some(err) = quota_refresh_error {
        // 鉴权失败（token/refresh 被吊销）与「服务端偶发错误」要区分：
        // 前者账号已不可用，卡片不能继续显示「用量状态 正常」。
        if quota_error_is_auth_failure(&err) {
            account.status = Some("expired".to_string());
            account.status_reason = Some(
                "登录态已失效（refresh token 被吊销），需要在 CodeBuddy 中重新登录该账号".to_string(),
            );
        }
        account.quota_query_last_error = Some(err);
        account.quota_query_last_error_at = Some(chrono::Utc::now().timestamp_millis());
    } else {
        account.quota_query_last_error = None;
        account.quota_query_last_error_at = None;
        // 刷新成功后清掉之前标记的失效状态（其余状态由服务端 payload 决定，不覆盖）。
        if account.status.as_deref() == Some("expired") {
            account.status = Some("normal".to_string());
            account.status_reason = None;
        }
    }
    account.tags = tags;
    account.created_at = created_at;
    let refreshed_at = now_ts();
    if usage_refreshed {
        account.usage_updated_at = Some(refreshed_at);
    }
    account.last_used = refreshed_at;

    save_indexed_account(&mut load_account_index_checked()?, &account)?;
    let updated = account;
    logger::log_info(&format!(
        "[CodeBuddy Refresh] 刷新完成: id={}, email={}, elapsed={}ms",
        updated.id,
        updated.email,
        started_at.elapsed().as_millis()
    ));
    Ok(updated)
}

pub async fn refresh_account_token(account_id: &str) -> Result<CodebuddyAccount, String> {
    refresh_account_token_once(account_id).await
}

pub async fn refresh_all_tokens() -> Result<Vec<(String, Result<CodebuddyAccount, String>)>, String>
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
    let _lock = CODEBUDDY_ACCOUNT_INDEX_LOCK
        .lock()
        .map_err(|_| "获取 CodeBuddy 账号锁失败".to_string())?;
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

pub fn import_from_json(json_content: &str) -> Result<Vec<CodebuddyAccount>, String> {
    crate::modules::provider_json_import::save_rows(
        json_content,
        |_| {},
        upsert_account_record,
        import_payload_saver(),
    )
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

pub fn export_accounts(account_ids: &[String]) -> Result<String, String> {
    let accounts: Vec<CodebuddyAccount> = account_ids
        .iter()
        .filter_map(|id| load_account(id))
        .collect();
    serde_json::to_string_pretty(&accounts).map_err(|e| format!("导出失败: {}", e))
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

fn normalize_local_codebuddy_cn_token(token: &str) -> Option<String> {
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

fn build_local_import_payload(
    access_token: String,
    parsed_json: Option<Value>,
    uid_from_token: Option<String>,
) -> CodebuddyOAuthCompletePayload {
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
        auth_raw: parsed_json.clone(),
        profile_raw: account_obj.map(|obj| Value::Object(obj.clone())),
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

    let parsed_json = serde_json::from_str::<Value>(&secret).ok();
    let token_candidate = parsed_json
        .as_ref()
        .and_then(parse_local_access_token)
        .or_else(|| {
            let raw = secret.trim();
            if raw.is_empty() {
                None
            } else {
                Some(raw.to_string())
            }
        });

    let Some(raw_token) = token_candidate else {
        return Err("本地 CodeBuddy 登录信息解析失败: 未找到 access token".to_string());
    };

    let Some((uid_from_token, normalized_token)) =
        extract_local_codebuddy_cn_token_parts(&raw_token)
    else {
        return Err("本地 CodeBuddy 登录信息解析失败：access token 无效".to_string());
    };
    let Some(access_token) = normalize_local_codebuddy_cn_token(&normalized_token) else {
        return Err("本地 CodeBuddy 登录信息解析失败: access token 为空".to_string());
    };

    let payload = build_local_import_payload(access_token, parsed_json, uid_from_token);
    Ok(Some(payload))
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
            #[cfg(feature = "desktop")]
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
mod auth_failure_tests {
    use super::quota_error_is_auth_failure;

    #[test]
    fn detects_revoked_refresh_token() {
        // 真实日志里的两种形态
        assert!(quota_error_is_auth_failure(
            "刷新 token 失败 (code=12153): 12153:refresh token failed:idsvc token: invalid_grant: refresh token revoked (http 401)"
        ));
        assert!(quota_error_is_auth_failure(
            "请求 user resource（Token）失败: error decoding response body (http=401, url=https://www.codebuddy.cn/v2/billing/meter/get-user-resource)"
        ));
    }

    #[test]
    fn ignores_transient_errors() {
        // 500、超时、空串都不应把账号标成登录态失效
        for message in [
            "请求 user resource（Token）失败: API request failed with status code: 500",
            "请求 user resource（Token）失败: error sending request for url: operation timed out",
            "some unrelated failure",
            "",
        ] {
            assert!(
                !quota_error_is_auth_failure(message),
                "不应判为鉴权失败: {message}"
            );
        }
    }
}
