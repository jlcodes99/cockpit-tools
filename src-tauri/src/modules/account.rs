use crate::modules::antigravity_account_index_store::{
    AccountIndexStore, IndexDocument, IndexRead, IndexStore, LEGACY_FILE,
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use uuid::Uuid;

use crate::models::{Account, AccountIndex, AccountSummary, QuotaData, QuotaErrorInfo, TokenData};
use crate::models::quota::QuotaSummaryGroup;
use crate::modules;
use crate::modules::quota::{summary_bucket_family, SummaryBucketFamily};

#[path = "account_auto_switch_groups.rs"]
mod account_auto_switch_groups;
use account_auto_switch_groups::AutoSwitchGroups;

#[path = "antigravity_auto_switch_notify.rs"]
mod antigravity_auto_switch_notify;

#[path = "antigravity_account_recycle_bin.rs"]
pub(crate) mod recycle_bin;

// The desktop and IDE entry points share the current-account index and may
// target the same legacy client database.
pub(crate) static ANTIGRAVITY_SWITCH_GATE: std::sync::LazyLock<
    std::sync::Arc<tokio::sync::Semaphore>,
> = std::sync::LazyLock::new(|| std::sync::Arc::new(tokio::sync::Semaphore::new(1)));

pub(crate) fn try_begin_antigravity_switch(
    gate: &std::sync::Arc<tokio::sync::Semaphore>,
) -> Result<tokio::sync::OwnedSemaphorePermit, String> {
    gate.clone()
        .try_acquire_owned()
        .map_err(|_| "ANTIGRAVITY_SWITCH_BUSY".to_string())
}

static AUTO_SWITCH_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

struct AutoSwitchGuard<'a>(&'a AtomicBool);
impl<'a> AutoSwitchGuard<'a> {
    fn acquire(flag: &'a AtomicBool) -> Option<Self> {
        (!flag.swap(true, Ordering::SeqCst)).then(|| Self(flag))
    }
}
impl Drop for AutoSwitchGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}
static QUOTA_ALERT_LAST_SENT: std::sync::LazyLock<Mutex<HashMap<String, i64>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
static LIST_ACCOUNTS_CACHE: std::sync::LazyLock<Mutex<Option<ListAccountsCacheEntry>>> =
    std::sync::LazyLock::new(|| Mutex::new(None));
static LIST_ACCOUNTS_LOAD_LOCK: std::sync::LazyLock<Mutex<()>> =
    std::sync::LazyLock::new(|| Mutex::new(()));
static LIST_ACCOUNTS_CACHE_VERSION: AtomicU64 = AtomicU64::new(0);

const QUOTA_ALERT_COOLDOWN_SECONDS: i64 = 300;
const LIST_ACCOUNTS_CACHE_TTL_MS: u64 = 800;

const ACCOUNTS_DIR: &str = "accounts";

#[derive(Clone)]
struct ListAccountsCacheEntry {
    cached_at: Instant,
    accounts: Vec<Account>,
}

fn invalidate_list_accounts_cache() {
    if let Ok(mut cache) = LIST_ACCOUNTS_CACHE.lock() {
        LIST_ACCOUNTS_CACHE_VERSION.fetch_add(1, Ordering::Relaxed);
        *cache = None;
    }
}

fn read_list_accounts_cache() -> Option<Vec<Account>> {
    let Ok(cache) = LIST_ACCOUNTS_CACHE.lock() else {
        return None;
    };

    let Some(entry) = cache.as_ref() else {
        return None;
    };

    if entry.cached_at.elapsed() > Duration::from_millis(LIST_ACCOUNTS_CACHE_TTL_MS) {
        return None;
    }

    Some(entry.accounts.clone())
}

fn write_list_accounts_cache(accounts: &[Account], version: u64) {
    if let Ok(mut cache) = LIST_ACCOUNTS_CACHE.lock() {
        if LIST_ACCOUNTS_CACHE_VERSION.load(Ordering::Relaxed) == version {
            *cache = Some(ListAccountsCacheEntry {
                cached_at: Instant::now(),
                accounts: accounts.to_vec(),
            });
        }
    }
}

fn serialize_account_for_storage(account: &Account) -> Result<String, String> {
    crate::modules::secure_account_storage::serialize_account_file("antigravity", account)
}

fn deserialize_account_from_storage(
    account_path: &PathBuf,
    content: &str,
) -> Result<Account, String> {
    use sha2::{Digest, Sha256};

    let mut source_content = content.to_string();
    let (account, needs_rewrite) = match decode_account_storage_snapshot(content) {
        Ok(decoded) => decoded,
        Err(original_error) => {
            let backup_path = account_path.with_extension("json.bak");
            let backup = match fs::read_to_string(&backup_path) {
                Ok(backup) => backup,
                Err(_) => return Err(original_error),
            };
            // A JSON envelope alone is not a valid backup: decrypt and decode
            // it before touching either file, and reject another account's data.
            let decoded = match decode_account_storage_snapshot(&backup) {
                Ok(decoded)
                    if account_path.file_stem().and_then(|name| name.to_str())
                        == Some(decoded.0.id.as_str()) =>
                {
                    decoded
                }
                _ => return Err(original_error),
            };
            let restored = modules::atomic_write::restore_string_atomic_if_hash_matches(
                account_path,
                Sha256::digest(content.as_bytes()).into(),
                &backup,
            )?;
            if restored {
                modules::logger::log_warn(&format!(
                    "[Antigravity Account] 已从验证过的备份恢复账号: path={}",
                    account_path.display()
                ));
                source_content = backup;
                decoded
            } else {
                // A concurrent save won. Never replace that newer account with
                // our backup, and bound recovery to one attempt.
                source_content = fs::read_to_string(account_path)
                    .map_err(|error| format!("重新读取账号数据失败: {error}"))?;
                decode_account_storage_snapshot(&source_content)?
            }
        }
    };
    if needs_rewrite {
        let account_for_rewrite = account.clone();
        modules::deferred_account_rewrite::schedule_account_rewrite_if_unchanged(
            "antigravity",
            account_for_rewrite.id.clone(),
            account_path.clone(),
            source_content.as_bytes(),
            move || serialize_account_for_storage(&account_for_rewrite),
        );
    }
    Ok(account)
}

fn decode_account_storage_snapshot(content: &str) -> Result<(Account, bool), String> {
    // Windows editors / legacy exports may prepend a UTF-8 BOM. Normalize it
    // before classifying the format so a valid current account is never rolled
    // back to an older .bak just because serde_json rejected the prefix.
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut value = serde_json::from_str::<serde_json::Value>(content)
        .map_err(|e| format!("解析账号数据失败: {}", e))?;
    if value.get("ciphertext").is_some() {
        return modules::secure_account_storage::deserialize_encrypted_snapshot_with_rotation(
            content,
        );
    }
    // 兼容历史明文详情与仅 token 加密的详情；读取成功后后台迁移为整文件密文。
    modules::account_file_crypto::restore_legacy_antigravity_token(&get_data_dir()?, &mut value)?;

    let account =
        serde_json::from_value::<Account>(value).map_err(|e| format!("解析账号数据失败: {}", e))?;
    Ok((account, true))
}

/// 获取数据目录路径
pub fn is_dev_profile() -> bool {
    modules::data_paths::is_dev_profile()
}

pub fn resolve_data_dir() -> Result<PathBuf, String> {
    modules::data_paths::resolve_data_dir()
}

pub fn get_data_dir() -> Result<PathBuf, String> {
    // #816: tests can isolate storage via env without touching real user data.
    // Prefer COCKPIT_TOOLS_TEST_DATA_DIR (community PR name); keep COCKPIT_TEST_DATA_DIR alias.
    for key in [
        "COCKPIT_TOOLS_TEST_DATA_DIR",
        "COCKPIT_TEST_DATA_DIR",
        "COCKPIT_TOOLS_DATA_DIR",
    ] {
        if let Ok(override_dir) = std::env::var(key) {
            let override_dir = override_dir.trim();
            if !override_dir.is_empty() {
                let data_dir = PathBuf::from(override_dir);
                if !data_dir.exists() {
                    fs::create_dir_all(&data_dir)
                        .map_err(|e| format!("创建测试数据目录失败: {}", e))?;
                }
                return Ok(data_dir);
            }
        }
    }

    #[cfg(test)]
    let data_dir = if std::env::var_os("COCKPIT_TOOLS_TEST_ISOLATED_HOME")
        .map(PathBuf::from)
        .is_some_and(|home| dirs::home_dir().as_ref() == Some(&home))
    {
        // The restart regression runs in a child with its own home and preference file.
        resolve_data_dir()?
    } else {
        crate::modules::test_support::fallback_data_dir()
    };
    #[cfg(not(test))]
    let data_dir = resolve_data_dir()?;

    if !data_dir.exists() {
        fs::create_dir_all(&data_dir).map_err(|e| format!("创建数据目录失败: {}", e))?;
    }

    Ok(data_dir)
}

/// 获取账号目录路径
pub fn get_accounts_dir() -> Result<PathBuf, String> {
    let data_dir = get_data_dir()?;
    let accounts_dir = data_dir.join(ACCOUNTS_DIR);

    if !accounts_dir.exists() {
        fs::create_dir_all(&accounts_dir).map_err(|e| format!("创建账号目录失败: {}", e))?;
    }

    Ok(accounts_dir)
}

fn repair_account_index_from_details(reason: &str) -> Result<Option<AccountIndex>, String> {
    let accounts_dir = get_accounts_dir()?;
    let mut accounts = crate::modules::account_index_repair::load_accounts_from_details(
        &accounts_dir,
        |account_id| load_account(account_id).ok(),
    )?;

    if accounts.is_empty() {
        return Ok(None);
    }

    crate::modules::account_index_repair::sort_accounts_by_recency(
        &mut accounts,
        |account| account.last_used,
        |account| account.created_at,
        |account| account.id.as_str(),
    );

    let mut index = AccountIndex::new();
    index.accounts = accounts
        .iter()
        .map(|account| AccountSummary {
            id: account.id.clone(),
            email: account.email.clone(),
            name: account.name.clone(),
            created_at: account.created_at,
            last_used: account.last_used,
        })
        .collect();
    index.current_account_id = None;

    if let Err(err) = save_account_index_locked(&index) {
        modules::logger::log_warn(&format!(
            "自动修复账号索引保存失败，将以内存结果继续运行: reason={}, recovered_accounts={}, error={}",
            reason,
            index.accounts.len(),
            err
        ));
    }

    modules::logger::log_warn(&format!(
        "已根据账号详情重建索引并保留旧文件: reason={}, recovered_accounts={}",
        reason, index.accounts.len(),
    ));

    Ok(Some(index))
}

fn index_store() -> Result<AccountIndexStore, String> {
    Ok(AccountIndexStore::new(get_data_dir()?))
}

fn lock_account_index() -> Result<fs::File, String> {
    index_store()?.lock_writes()
}

pub fn load_account_index() -> Result<AccountIndex, String> {
    let store = index_store()?;
    match store.load()? {
        IndexRead::Active(index) => return Ok(index),
        IndexRead::Legacy(index) if !index.accounts.is_empty() => {
            schedule_index_store(store);
            return Ok(index);
        }
        _ => {}
    }
    let _lock = store.lock_writes()?;
    load_account_index_locked()
}

fn load_account_index_locked() -> Result<AccountIndex, String> {
    let store = index_store()?;
    match store.load()? {
        IndexRead::Active(index) => Ok(index),
        IndexRead::Legacy(index) if !index.accounts.is_empty() => {
            schedule_index_store(store);
            Ok(index)
        }
        IndexRead::Legacy(index) => Ok(
            repair_account_index_from_details("索引账号列表为空")?.unwrap_or(index),
        ),
        IndexRead::Missing => Ok(
            repair_account_index_from_details("旧索引缺失或为空")?.unwrap_or_default(),
        ),
        IndexRead::InvalidLegacy(error) => {
            if let Some(index) = repair_account_index_from_details("旧索引损坏")? {
                return Ok(index);
            }
            Err(crate::error::file_corrupted_error(
                LEGACY_FILE,
                &store.legacy_path().to_string_lossy(),
                &error,
            ))
        }
    }
}

fn save_account_index_locked(index: &AccountIndex) -> Result<(), String> {
    index_store()?.replace(index)?;
    invalidate_list_accounts_cache();
    Ok(())
}

#[cfg(test)]
fn save_account_index(index: &AccountIndex) -> Result<(), String> {
    let _lock = lock_account_index()?;
    save_account_index_locked(index)
}

pub(crate) fn schedule_index_store<T>(store: IndexStore<T>)
where
    T: IndexDocument + Send + 'static,
{
    modules::background_maintenance::schedule(store.migration_key(), move || store.migrate_batch());
}

pub fn schedule_index_migration() -> Result<(), String> {
    schedule_index_store(index_store()?);
    Ok(())
}

/// 加载账号数据
pub fn load_account(account_id: &str) -> Result<Account, String> {
    load_account_if_present(account_id)?.ok_or_else(|| format!("账号不存在: {}", account_id))
}

fn load_account_if_present(account_id: &str) -> Result<Option<Account>, String> {
    let accounts_dir = get_accounts_dir()?;
    let account_path = accounts_dir.join(format!("{}.json", account_id));
    let content = match fs::read_to_string(&account_path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("读取账号数据失败: {}", error)),
    };

    let mut account = deserialize_account_from_storage(&account_path, &content)
        .map_err(|error| format!("{error} (account file: {account_id}.json)"))?;
    if account.token.project_id.as_deref() == Some("aicode-consumers") {
        account.token.project_id = None;
    }
    if let Some(ref mut q) = account.quota {
        if q.project_id.as_deref() == Some("aicode-consumers") {
            q.project_id = None;
        }
    }
    // 若账号没有真实 project_id，清洗掉历史残留的 is_gcp_tos 假标记
    if account.token.project_id.is_none() {
        account.token.is_gcp_tos = None;
    }
    if let Some(ref mut q) = account.quota {
        if q.project_id.is_none() {
            q.is_gcp_tos = None;
        }
    }
    // 若账号已有可用模型配额，但残留了由 retrieveUserQuotaSummary 产生的假性 SUBSCRIPTION_REQUIRED 错误，自动修复
    if let Some(ref q) = account.quota {
        if !q.models.is_empty() {
            let is_spurious = account
                .quota_error
                .as_ref()
                .map(|e| {
                    e.reason.as_deref() == Some("SUBSCRIPTION_REQUIRED")
                        || e.message.contains("valid license")
                })
                .unwrap_or(false);
            if is_spurious {
                account.quota_error = None;
                if account.disabled_reason.as_deref() == Some("subscription_required") {
                    account.disabled_reason = None;
                    if account.disabled {
                        account.disabled = false;
                        account.disabled_at = None;
                    }
                }
            }
        }
    }
    // 同步：若 quota_error 明确要求网页验证，确保 disabled_reason 同步为 verification_required
    if account.disabled_reason.is_none() {
        if let Some(ref err) = account.quota_error {
            if err.reason.as_deref() == Some("VALIDATION_REQUIRED")
                || err.validation_url.is_some()
                || err.message.contains("Verify your account")
            {
                account.disabled_reason = Some("verification_required".to_string());
            }
        }
    }
    Ok(Some(account))
}

/// 保存账号数据
pub fn save_account(account: &Account) -> Result<(), String> {
    let accounts_dir = get_accounts_dir()?;
    let account_path = accounts_dir.join(format!("{}.json", account.id));

    modules::secure_account_storage::write_account_with_switch_time_check(
        &account_path,
        "antigravity",
        account,
        |current| {
            let current = current.ok_or_else(|| format!("账号不存在: {}", account.id))?;
            if current.get("storage_generation").and_then(serde_json::Value::as_str)
                != account.storage_generation.as_deref()
            {
                return Err(QUOTA_REFRESH_ACCOUNT_REIMPORTED.to_string());
            }
            Ok(())
        },
    )?;
    invalidate_list_accounts_cache();
    Ok(())
}

fn save_new_account(account: &Account) -> Result<(), String> {
    let path = get_accounts_dir()?.join(format!("{}.json", account.id));
    modules::secure_account_storage::write_account_preserving_switch_time(
        &path, "antigravity", account,
    )?;
    invalidate_list_accounts_cache();
    Ok(())
}

/// Reload and edit one account while holding the same lock as imports and quota saves.
/// The callback must not call another account mutation that acquires this lock.
pub(crate) fn update_account_fields(
    account_id: &str,
    update: impl FnOnce(&mut Account) -> Result<(), String>,
) -> Result<Account, String> {
    let _lock = lock_account_index()?;
    let mut latest = load_account(account_id)?;
    update(&mut latest)?;
    save_account(&latest)?;
    Ok(latest)
}

/// Merge an OAuth result into the latest record without saving the pre-request snapshot.
/// A newer login/refresh wins; callers must use the returned account's token.
pub(crate) fn save_refreshed_account_token(
    queried: &Account,
    token: TokenData,
) -> Result<Account, String> {
    let _lock = lock_account_index()?;
    let mut latest = load_account(&queried.id)?;
    if latest.created_at != queried.created_at
        || latest.storage_generation != queried.storage_generation
    {
        return Err(QUOTA_REFRESH_ACCOUNT_REIMPORTED.to_string());
    }
    if !same_oauth_credentials(&latest.token, &queried.token) {
        return Ok(latest);
    }
    let changed = !same_oauth_credentials(&token, &queried.token)
        || token.expires_in != queried.token.expires_in
        || token.granted_scopes != queried.token.granted_scopes
        || token.project_id != queried.token.project_id
        || token.is_gcp_tos != queried.token.is_gcp_tos;
    if !changed {
        return Ok(latest);
    }

    latest.token.access_token = token.access_token;
    latest.token.refresh_token = token.refresh_token;
    latest.token.expires_in = token.expires_in;
    latest.token.expiry_timestamp = token.expiry_timestamp;
    latest.token.oauth_client_key = token.oauth_client_key;
    latest.token.id_token = token.id_token;
    if latest.token.granted_scopes == queried.token.granted_scopes {
        latest.token.granted_scopes = token.granted_scopes;
    }
    if latest.token.project_id == queried.token.project_id {
        latest.token.project_id = token.project_id;
    }
    if latest.token.is_gcp_tos == queried.token.is_gcp_tos {
        latest.token.is_gcp_tos = token.is_gcp_tos;
    }
    save_account(&latest)?;
    Ok(latest)
}

fn normalize_tags(tags: Vec<String>) -> Result<Vec<String>, String> {
    let mut result: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for raw in tags {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("标签不能为空".to_string());
        }
        if trimmed.chars().count() > 20 {
            return Err("标签长度不能超过 20 个字符".to_string());
        }
        let normalized = trimmed.to_lowercase();
        if seen.insert(normalized.clone()) {
            result.push(normalized);
        }
    }

    if result.len() > 10 {
        return Err("标签数量不能超过 10 个".to_string());
    }

    Ok(result)
}

/// 更新账号标签
pub fn update_account_tags(account_id: &str, tags: Vec<String>) -> Result<Account, String> {
    let normalized = normalize_tags(tags)?;
    update_account_fields(account_id, |account| {
        account.tags = normalized;
        Ok(())
    })
}

fn normalize_optional_note_value(value: String) -> Option<String> {
    let trimmed = value.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

#[derive(Debug, Clone, Default)]
pub struct AccountNoteUpdate {
    pub note: Option<String>,
    pub two_factor_secret: Option<String>,
    pub account_password: Option<String>,
    pub phone_number: Option<String>,
    pub mail_url: Option<String>,
    pub aux_email: Option<String>,
}

impl AccountNoteUpdate {
    pub fn apply_to(self, account: &mut Account) {
        if let Some(value) = self.note {
            account.notes = normalize_optional_note_value(value);
        }
        if let Some(value) = self.two_factor_secret {
            account.two_factor_secret = normalize_optional_note_value(value);
        }
        if let Some(value) = self.account_password {
            account.account_password = normalize_optional_note_value(value);
        }
        if let Some(value) = self.phone_number {
            account.phone_number = normalize_optional_note_value(value);
        }
        if let Some(value) = self.mail_url {
            account.mail_url = normalize_optional_note_value(value);
        }
        if let Some(value) = self.aux_email {
            account.aux_email = normalize_optional_note_value(value);
        }
    }
}

pub fn update_account_note(account_id: &str, update: AccountNoteUpdate) -> Result<Account, String> {
    update_account_fields(account_id, |account| {
        update.apply_to(account);
        Ok(())
    })
}

pub fn update_account_notes(account_id: &str, notes: String) -> Result<Account, String> {
    update_account_note(
        account_id,
        AccountNoteUpdate {
            note: Some(notes),
            ..Default::default()
        },
    )
}

/// OAuth 完成后将授权前填写的备注组一次性写入刚保存的账号。
pub fn apply_account_note_after_oauth(
    account: &mut Account,
    update: AccountNoteUpdate,
) -> Result<(), String> {
    let latest = update_account_fields(&account.id, |latest| {
        if latest.created_at != account.created_at
            || latest.storage_generation != account.storage_generation
        {
            return Err(QUOTA_REFRESH_ACCOUNT_REIMPORTED.to_string());
        }
        update.apply_to(latest);
        Ok(())
    })?;
    *account = latest;
    Ok(())
}

#[cfg(test)]
#[path = "account_mutation_regression_tests.rs"]
mod account_mutation_regression_tests;

/// 列出所有账号
pub fn list_accounts() -> Result<Vec<Account>, String> {
    if let Some(accounts) = read_list_accounts_cache() {
        return Ok(accounts);
    }

    let _load_guard = LIST_ACCOUNTS_LOAD_LOCK
        .lock()
        .map_err(|e| format!("获取账号列表锁失败: {}", e))?;

    if let Some(accounts) = read_list_accounts_cache() {
        return Ok(accounts);
    }

    modules::logger::log_info("开始列出账号...");
    let version = LIST_ACCOUNTS_CACHE_VERSION.load(Ordering::Relaxed);
    let index = load_account_index()?;
    let mut accounts = Vec::new();

    for summary in &index.accounts {
        match load_account(&summary.id) {
            Ok(mut account) => {
                let _ = modules::quota_cache::apply_cached_quota(&mut account, "authorized");
                accounts.push(account);
            }
            Err(e) => {
                modules::logger::log_error(&format!("加载账号失败: {}", e));
            }
        }
    }

    if !index.accounts.is_empty() && accounts.is_empty() {
        return Err(format!(
            "账号索引中有 {} 个账号，但详情文件均无法读取；已保留前端缓存，请从账号备份或本地账号文件恢复。",
            index.accounts.len()
        ));
    }

    write_list_accounts_cache(&accounts, version);
    Ok(accounts)
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|v| !v.is_empty())
}

fn is_strict_account_identity_match(existing: &Account, email: &str, token: &TokenData) -> bool {
    if let Some(session_id) = non_empty(token.session_id.as_deref()) {
        if non_empty(existing.token.session_id.as_deref()) == Some(session_id) {
            return true;
        }
    }

    if let Some(refresh_token) = non_empty(Some(token.refresh_token.as_str())) {
        if non_empty(Some(existing.token.refresh_token.as_str())) == Some(refresh_token) {
            return true;
        }
    }

    if existing.email.eq_ignore_ascii_case(email) {
        if let Some(project_id) = non_empty(token.project_id.as_deref()) {
            if non_empty(existing.token.project_id.as_deref()) == Some(project_id) {
                return true;
            }
        }
    }

    false
}

/// 生成基于邮箱的确定性账号存储 ID（与 Codex 等平台对齐）
pub fn build_account_storage_id(email: &str) -> String {
    let seed = email.trim().to_lowercase();
    format!("antigravity_{:x}", md5::compute(seed.as_bytes()))
}

fn find_matching_account_id(
    index: &AccountIndex,
    email: &str,
    token: &TokenData,
) -> Result<Option<String>, String> {
    let normalized_email = email.trim();
    let generated_id = build_account_storage_id(normalized_email);
    let mut email_matches: Vec<Account> = Vec::new();

    for summary in &index.accounts {
        if summary.id == generated_id {
            return Ok(Some(summary.id.clone()));
        }

        let existing = match load_account(&summary.id) {
            Ok(account) => account,
            Err(err) => {
                modules::logger::log_warn(&format!(
                    "账号匹配时跳过损坏账号文件: id={}, error={}",
                    summary.id, err
                ));
                continue;
            }
        };

        if is_strict_account_identity_match(&existing, normalized_email, token) {
            return Ok(Some(existing.id));
        }

        if existing.email.trim().eq_ignore_ascii_case(normalized_email) {
            email_matches.push(existing);
        }
    }

    if email_matches.len() == 1 {
        modules::logger::log_info(&format!(
            "账号匹配走单邮箱覆盖路径: email={}, id={}",
            normalized_email, email_matches[0].id
        ));
        return Ok(Some(email_matches.remove(0).id));
    }

    if email_matches.len() > 1 {
        if let Some(target) = email_matches.iter().find(|acc| acc.pending_oauth) {
            return Ok(Some(target.id.clone()));
        }
        let target_pid = non_empty(token.project_id.as_deref());
        if let Some(pid) = target_pid {
            if let Some(target) = email_matches
                .iter()
                .find(|acc| non_empty(acc.token.project_id.as_deref()) == Some(pid))
            {
                return Ok(Some(target.id.clone()));
            }
        }
        let mut sorted = email_matches;
        sorted.sort_by_key(|acc| (acc.disabled, std::cmp::Reverse(acc.last_used)));
        if let Some(best) = sorted.first() {
            return Ok(Some(best.id.clone()));
        }
    }

    Ok(None)
}

/// 添加账号（若已存在同邮箱老账号则执行更新覆盖）
pub fn add_account(
    email: String,
    name: Option<String>,
    token: TokenData,
) -> Result<Account, String> {
    upsert_account(email, name, token)
}

pub fn is_pending_oauth_account(account: &Account) -> bool {
    account.pending_oauth
}

pub fn create_pending_oauth_account(
    email: String,
    update: AccountNoteUpdate,
) -> Result<Account, String> {
    create_pending_oauth_account_with_tags(email, update, Vec::new())
}

pub(super) fn create_pending_oauth_account_with_tags(
    email: String,
    update: AccountNoteUpdate,
    tags: Vec<String>,
) -> Result<Account, String> {
    let email = email.trim().to_string();
    if email.is_empty() || !email.contains('@') {
        return Err("账号邮箱不能为空或格式无效".to_string());
    }
    let tags = normalize_tags(tags)?;
    let _lock = lock_account_index()?;
    let mut index = load_account_index_locked()?;
    let target_id = build_account_storage_id(&email);
    let existing = index
        .accounts
        .iter()
        .find(|item| item.email.trim().eq_ignore_ascii_case(&email));
    let loaded = existing
        .map(|item| load_account_if_present(&item.id))
        .transpose()?
        .flatten();
    let is_new = loaded.is_none();
    let mut account = match loaded {
        Some(mut account) => {
            account.email = email.clone();
            account
        }
        None => {
            let mut account = Account::new(
                existing.map_or(target_id, |item| item.id.clone()),
                email.clone(),
                TokenData::new(String::new(), String::new(), 0, Some(email), None, None),
            );
            if let Some(item) = existing {
                account.name = item.name.clone();
                account.created_at = item.created_at;
            }
            account.pending_oauth = true;
            account
        }
    };

    update.apply_to(&mut account);
    if !tags.is_empty() {
        account.tags = tags;
    }
    account.update_last_used();

    if is_new {
        save_new_account(&account)?;
    } else {
        save_account(&account)?;
    }
    if let Some(item) = index.accounts.iter_mut().find(|item| item.id == account.id) {
        item.email = account.email.clone();
        item.name = account.name.clone();
        item.last_used = account.last_used;
    } else {
        index.accounts.push(AccountSummary {
            id: account.id.clone(),
            email: account.email.clone(),
            name: account.name.clone(),
            created_at: account.created_at,
            last_used: account.last_used,
        });
    }
    save_account_index_locked(&index)?;

    Ok(account)
}

/// 添加或更新账号
pub fn upsert_account(
    email: String,
    name: Option<String>,
    token: TokenData,
) -> Result<Account, String> {
    let email = email.trim().to_string();
    let _lock = lock_account_index()?;
    let mut index = load_account_index_locked()?;
    let existing_account_id = index
        .accounts
        .iter()
        .filter_map(|summary| load_account(&summary.id).ok())
        .find(|account| account.pending_oauth && account.email.trim().eq_ignore_ascii_case(&email))
        .map(|account| account.id)
        .or(find_matching_account_id(&index, &email, &token)?)
        .or_else(|| {
            index
                .accounts
                .iter()
                .find(|s| s.email.trim().eq_ignore_ascii_case(&email))
                .map(|s| s.id.clone())
        });

    // Existing IDs are referenced by instances, wakeup tasks and groups. Reimport
    // updates credentials in place; deterministic IDs apply only to new accounts.
    let mut is_new = false;
    let mut account = if let Some(account_id) = existing_account_id {
        let mut account = match load_account_if_present(&account_id)? {
            Some(account) => account,
            None => {
                is_new = true;
                let mut account = Account::new(account_id.clone(), email.clone(), token.clone());
                if let Some(item) = index.accounts.iter().find(|item| item.id == account_id) {
                    account.name = item.name.clone();
                    account.created_at = item.created_at;
                }
                account
            }
        };
        let mut next_token = token;
        if next_token.project_id.is_none() {
            next_token.project_id = account.token.project_id.clone();
        }
        if next_token.project_id == account.token.project_id && next_token.is_gcp_tos.is_none() {
            next_token.is_gcp_tos = account.token.is_gcp_tos;
        }
        if next_token.refresh_token == account.token.refresh_token && next_token.id_token.is_none()
        {
            next_token.id_token = account.token.id_token.clone();
        }
        if next_token.session_id.is_none() {
            next_token.session_id = account.token.session_id.clone();
        }
        account.token = next_token;
        account.email = email.clone();
        if account.disabled {
            account.disabled = false;
            account.disabled_reason = None;
            account.disabled_at = None;
        } else if account.disabled_reason.as_deref() == Some("verification_required") {
            account.disabled_reason = None;
        }
        account.quota_error = None;
        account.update_last_used();
        account
    } else {
        is_new = true;
        Account::new(build_account_storage_id(&email), email.clone(), token)
    };
    account.pending_oauth = false;
    if name.is_some() {
        account.name = name;
    }
    if is_new {
        save_new_account(&account)?;
    } else {
        save_account(&account)?;
    }
    if let Some(summary) = index.accounts.iter_mut().find(|item| item.id == account.id) {
        summary.email = account.email.clone();
        summary.name = account.name.clone();
        summary.last_used = account.last_used;
    } else {
        index.accounts.push(AccountSummary {
            id: account.id.clone(),
            email: account.email.clone(),
            name: account.name.clone(),
            created_at: account.created_at,
            last_used: account.last_used,
        });
    }
    if index.current_account_id.is_none() {
        index.current_account_id = Some(account.id.clone());
    }
    save_account_index_locked(&index)?;
    Ok(account)
}

/// 删除账号，先将账号详情移入回收站。
pub fn delete_account(account_id: &str) -> Result<(), String> {
    recycle_bin::move_account(account_id, true)
}

/// 批量移入回收站；每条记录独立提交，避免长时间占用账号索引。
pub fn delete_accounts(account_ids: &[String]) -> Result<(), String> {
    let mut first_error = None;
    for account_id in account_ids {
        if let Err(error) = recycle_bin::move_account(account_id, false) {
            first_error.get_or_insert(error);
        }
    }
    first_error.map_or(Ok(()), Err)
}

/// 重新排序账号列表
pub fn reorder_accounts(account_ids: &[String]) -> Result<(), String> {
    let _lock = lock_account_index()?;
    let mut index = load_account_index_locked()?;

    let id_to_summary: std::collections::HashMap<_, _> = index
        .accounts
        .iter()
        .map(|s| (s.id.clone(), s.clone()))
        .collect();

    let mut new_accounts = Vec::new();
    for id in account_ids {
        if let Some(summary) = id_to_summary.get(id) {
            new_accounts.push(summary.clone());
        }
    }

    for summary in &index.accounts {
        if !account_ids.contains(&summary.id) {
            new_accounts.push(summary.clone());
        }
    }

    index.accounts = new_accounts;

    save_account_index_locked(&index)
}

/// 获取当前账号 ID
pub fn get_current_account_id() -> Result<Option<String>, String> {
    if let Some(current) = index_store()?.active_current()? {
        return Ok(current);
    }
    Ok(load_account_index()?.current_account_id)
}

/// 获取当前激活账号
pub fn get_current_account() -> Result<Option<Account>, String> {
    if let Some(id) = get_current_account_id()? {
        let mut account = load_account(&id)?;
        let _ = modules::quota_cache::apply_cached_quota(&mut account, "authorized");
        Ok(Some(account))
    } else {
        Ok(None)
    }
}

/// 设置当前激活账号 ID
pub fn set_current_account_id(account_id: &str) -> Result<(), String> {
    let _lock = lock_account_index()?;
    if index_store()?.set_active_current(account_id)? {
        invalidate_list_accounts_cache();
    } else {
        let mut index = load_account_index_locked()?;
        if !index.accounts.iter().any(|account| account.id == account_id) {
            return Err(format!("找不到账号 ID: {account_id}"));
        }
        index.current_account_id = Some(account_id.to_string());
        save_account_index_locked(&index)?;
    }

    // 同时写入 current_account.json 供扩展读取
    if let Ok(account) = load_account(account_id) {
        let _ = save_current_account_file(&account.email);
    }

    Ok(())
}

/// 保存当前账号信息到共享文件（供扩展启动时读取）
fn save_current_account_file(email: &str) -> Result<(), String> {
    use std::fs;
    use std::io::Write;

    let data_dir = get_data_dir()?;
    let file_path = data_dir.join("current_account.json");

    let content = serde_json::json!({
        "email": email,
        "updated_at": chrono::Utc::now().timestamp()
    });

    let json = serde_json::to_string_pretty(&content).map_err(|e| format!("序列化失败: {}", e))?;

    let mut file = fs::File::create(&file_path).map_err(|e| format!("创建文件失败: {}", e))?;
    file.write_all(json.as_bytes())
        .map_err(|e| format!("写入文件失败: {}", e))?;

    modules::logger::log_info("已保存当前账号");
    Ok(())
}

const QUOTA_REFRESH_ACCOUNT_REIMPORTED: &str = "刷新期间账号已重新导入，请重试";

/// 更新账号配额
pub fn update_account_quota(queried: &Account, quota: QuotaData) -> Result<(), String> {
    let _lock = lock_account_index()?;
    let account = load_account(&queried.id)?;
    if account.created_at != queried.created_at
        || account.storage_generation != queried.storage_generation
    {
        return Err(QUOTA_REFRESH_ACCOUNT_REIMPORTED.to_string());
    }
    save_account_quota(account, quota)
}

fn save_account_quota(mut account: Account, mut quota: QuotaData) -> Result<(), String> {
    use modules::platform_quota_history::{self, Platform};

    let history = platform_quota_history::antigravity_metrics(&quota);
    let observed_at = quota.last_updated.saturating_mul(1000);
    modules::quota::preserve_failed_quota_summary(&mut quota, account.quota.as_ref());

    // 容错：如果新获取的 models 为空，但之前有数据，保留原来的 models
    if quota.models.is_empty() && quota.quota_summary_updated_at.is_none() {
        if let Some(ref existing_quota) = account.quota {
            if !existing_quota.models.is_empty()
                && !quota.is_forbidden
                && !existing_quota.is_forbidden
                && existing_quota.project_id == quota.project_id
                && existing_quota.subscription_tier == quota.subscription_tier
            {
                modules::logger::log_warn(&format!(
                    "⚠️ 新配额 models 为空，保留原有 {} 个模型数据",
                    existing_quota.models.len()
                ));
                // 只更新非 models 字段（subscription_tier, is_forbidden 等）
                let mut merged_quota = existing_quota.clone();
                merged_quota.subscription_tier = quota.subscription_tier.clone();
                merged_quota.is_forbidden = quota.is_forbidden;
                merged_quota.last_updated = quota.last_updated;
                merged_quota.quota_data_stale = true;
                merged_quota.quota_summary_stale = true;
                merged_quota.quota_summary_updated_at =
                    existing_quota.quota_summary_updated_at.or_else(|| {
                        (!existing_quota.quota_summary_stale).then_some(existing_quota.last_updated)
                    });
                account.update_quota(merged_quota);
                account.usage_updated_at = Some(chrono::Utc::now().timestamp());
                save_account(&account)?;
                return Ok(());
            }
        }
    }

    account.update_quota(quota);
    account.usage_updated_at = Some(chrono::Utc::now().timestamp());
    save_account(&account)?;
    platform_quota_history::record(
        Platform::Antigravity,
        &account.id,
        account.created_at,
        observed_at,
        &history,
    );
    if let Some(ref quota) = account.quota {
        let _ = modules::quota_cache::write_quota_cache("authorized", &account.email, quota);
    }
    Ok(())
}

pub(super) async fn refresh_account_quota_in_background(account_id: String) -> Result<(), String> {
    let mut account = tokio::task::spawn_blocking(move || load_account(&account_id))
        .await
        .map_err(|error| error.to_string())??;
    let quota = fetch_quota_with_fresh_token(&mut account, true)
        .await
        .map_err(|error| error.to_string())?;
    tokio::task::spawn_blocking(move || save_quota_after_wakeup(&account, quota))
        .await
        .map_err(|error| error.to_string())?
}

fn save_quota_after_wakeup(queried: &Account, quota: QuotaData) -> Result<(), String> {
    let _lock = lock_account_index()?;
    let latest = load_account(&queried.id)?;
    if latest.created_at != queried.created_at
        || latest.storage_generation != queried.storage_generation
        || !same_oauth_credentials(&latest.token, &queried.token)
        || latest.token.project_id != queried.token.project_id
        || latest.quota.as_ref().is_some_and(|stored| stored.last_updated > quota.last_updated)
    {
        return Ok(());
    }
    save_account_quota(latest, quota)
}

#[derive(Serialize)]
pub struct RefreshStats {
    pub total: usize,
    pub success: usize,
    pub failed: usize,
    pub details: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuotaRefreshTrigger {
    ManualBatch,
    Auto,
}

impl QuotaRefreshTrigger {
    fn skip_cache(self) -> bool {
        matches!(self, Self::ManualBatch)
    }
}

#[cfg(test)]
mod quota_refresh_cache_tests {
    use super::*;

    #[test]
    fn manual_batch_bypasses_cache_while_automatic_refresh_reuses_it() {
        assert!(QuotaRefreshTrigger::ManualBatch.skip_cache());
        assert!(!QuotaRefreshTrigger::Auto.skip_cache());
    }

    #[test]
    fn quota_refresh_keeps_the_last_known_subscription_tier() {
        let _lock = crate::modules::test_support::env_lock().lock().unwrap();
        let account = Account::new(
            "cached-tier-fixture".into(),
            "cached-tier@example.invalid".into(),
            TokenData::new("access".into(), "refresh".into(), 3600, None, None, None),
        );
        save_new_account(&account).unwrap();

        for (tier, expected, percentage) in [
            (Some("UNKNOWN"), None, 75),
            (Some("g1-ultra-tier"), Some("g1-ultra-tier"), 76),
            (None, Some("g1-ultra-tier"), 77),
            (Some("  unknown  "), Some("g1-ultra-tier"), 78),
            (Some(" "), Some("g1-ultra-tier"), 79),
            (Some("free-tier"), Some("free-tier"), 80),
        ] {
            let mut quota = QuotaData::new();
            quota.subscription_tier = tier.map(str::to_owned);
            quota.add_model("gemini-3-flash".into(), None, percentage, String::new());
            update_account_quota(&account, quota).unwrap();
            let stored = load_account(&account.id).unwrap().quota.unwrap();
            assert_eq!(stored.subscription_tier.as_deref(), expected);
            assert_eq!(stored.models[0].percentage, percentage);
        }
    }

    #[test]
    fn wakeup_quota_refresh_persists_reported_reset_and_preserves_newer_data() {
        let _lock = crate::modules::test_support::env_lock()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let dir = tempfile::tempdir().unwrap();
        const KEY: &str = "COCKPIT_TOOLS_TEST_DATA_DIR";
        struct Restore(Option<std::ffi::OsString>);
        impl Drop for Restore {
            fn drop(&mut self) {
                match &self.0 {
                    Some(value) => std::env::set_var(KEY, value),
                    None => std::env::remove_var(KEY),
                }
            }
        }
        let _restore = Restore(std::env::var_os(KEY));
        std::env::set_var(KEY, dir.path());
        let mut account = Account::new(
            "fixture".into(),
            "fixture@example.invalid".into(),
            TokenData::new("access".into(), "refresh".into(), 3600, None, None, None),
        );
        save_new_account(&account).unwrap();
        let snapshot = |last_updated, reset: &str| {
            let mut quota = QuotaData::new();
            quota.last_updated = last_updated;
            quota.add_model("gemini-3-flash".into(), None, 80, reset.into());
            quota
        };
        save_quota_after_wakeup(&account, snapshot(2, "2026-11-12T05:00:00Z")).unwrap();
        save_quota_after_wakeup(&account, snapshot(1, "2026-11-12T04:00:00Z")).unwrap();
        let current = load_account(&account.id).unwrap().quota.unwrap();
        assert_eq!(current.last_updated, 2);
        assert_eq!(current.models[0].reset_time, "2026-11-12T05:00:00Z");

        let previous = account.clone();
        account = load_account(&account.id).unwrap();
        account.token.access_token = "reauthorized".into();
        save_account(&account).unwrap();
        save_quota_after_wakeup(&previous, snapshot(3, "2026-11-12T06:00:00Z")).unwrap();
        let current = load_account(&account.id).unwrap();
        assert_eq!(current.token.access_token, "reauthorized");
        assert_eq!(current.quota.unwrap().last_updated, 2);

        let mut reimported = previous.clone();
        reimported.created_at += 1;
        assert!(reimported.quota.is_none());
        save_account(&reimported).unwrap();
        let mut stale_refresh = previous.clone();
        stale_refresh.disabled = true;
        assert!(merge_quota_refresh_state_blocking(&mut stale_refresh, &previous.token).is_err());
        assert!(!load_account(&reimported.id).unwrap().disabled);
        let error = update_account_quota(&previous, snapshot(4, "2026-11-12T07:00:00Z"))
            .unwrap_err();
        assert!(error.contains("重新导入"));
        save_quota_after_wakeup(&previous, snapshot(4, "2026-11-12T07:00:00Z")).unwrap();
        assert!(load_account(&reimported.id).unwrap().quota.is_none());
        update_account_quota(&reimported, snapshot(5, "2026-11-12T08:00:00Z")).unwrap();
        assert_eq!(load_account(&reimported.id).unwrap().quota.unwrap().last_updated, 5);
    }

    #[test]
    fn quota_refresh_keeps_failed_windows_but_a_confirmed_empty_response_removes_them() {
        let _lock = crate::modules::test_support::env_lock().lock().unwrap();
        let mut account = Account::new(
            "empty-summary-fixture".into(), "quota-empty@example.invalid".into(),
            TokenData::new("access".into(), "refresh".into(), 3600, None, None, None),
        );
        let mut previous = QuotaData::new();
        previous.quota_summary_updated_at = Some(previous.last_updated);
        previous.add_model("gemini-weekly".into(), None, 46, String::new());
        account.update_quota(previous);
        save_new_account(&account).unwrap();

        let mut failed = QuotaData::new();
        failed.quota_summary_stale = true;
        save_account_quota(account.clone(), failed).unwrap();
        let cached = load_account(&account.id).unwrap();
        assert_eq!(cached.quota.as_ref().unwrap().models[0].percentage, 46);
        assert!(cached.quota.as_ref().unwrap().quota_summary_stale);

        let mut empty = QuotaData::new();
        empty.quota_summary_updated_at = Some(empty.last_updated);
        save_account_quota(cached, empty).unwrap();
        let stored = load_account(&account.id).unwrap().quota.unwrap();
        assert!(stored.models.is_empty());
        assert!(!stored.quota_summary_stale);
        assert_eq!(stored.quota_summary_updated_at, Some(stored.last_updated));
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct QuotaAlertPayload {
    pub platform: String,
    pub current_account_id: String,
    pub current_email: String,
    pub threshold: i32,
    pub threshold_display: Option<String>,
    pub lowest_percentage: i32,
    pub low_models: Vec<String>,
    pub recommended_account_id: Option<String>,
    pub recommended_email: Option<String>,
    pub triggered_at: i64,
}

fn normalize_auto_switch_threshold(raw: i32) -> i32 {
    raw.clamp(0, 100)
}

fn normalize_auto_switch_credits_threshold(raw: i32) -> i32 {
    raw.max(0)
}

fn normalize_quota_alert_threshold(raw: i32) -> i32 {
    raw.clamp(0, 100)
}

const AUTO_SWITCH_SCOPE_ANY_GROUP: &str = "any_group";
const AUTO_SWITCH_SCOPE_SELECTED_GROUPS: &str = "selected_groups";
const AUTO_SWITCH_ACCOUNT_SCOPE_ALL: &str = "all_accounts";
const AUTO_SWITCH_ACCOUNT_SCOPE_SELECTED: &str = "selected_accounts";
const AUTO_SWITCH_POLICY_AVG_QUOTA_DESC_THEN_CREDITS_DESC_LAST_USED_ASC: &str =
    "avg_quota_desc_then_credits_desc_then_last_used_asc";
const AUTO_SWITCH_RULE_CURRENT_DISABLED: &str = "current_disabled";
const AUTO_SWITCH_RULE_CURRENT_QUOTA_FORBIDDEN: &str = "current_quota_forbidden";
const AUTO_SWITCH_RULE_GROUP_BELOW_THRESHOLD: &str = "group_below_threshold";
const AUTO_SWITCH_RULE_CREDITS_BELOW_THRESHOLD: &str = "credits_below_threshold";
const AUTO_SWITCH_RULE_GROUP_AND_CREDITS_BELOW_THRESHOLD: &str =
    "group_and_credits_below_threshold";

#[derive(Debug, Clone)]
struct AutoSwitchGroupDefinition {
    id: String,
    name: String,
    models: Vec<String>,
    summary_family: SummaryBucketFamily,
}

#[derive(Debug, Clone, Default)]
struct AutoSwitchGroupQuota {
    id: String,
    name: String,
    /// 综合值：min(5h, 周, 模型平均)，未启用分窗口阈值时使用
    percentage: i32,
    five_hour: Option<i32>,
    weekly: Option<i32>,
    other_window: Option<i32>,
    model_average: Option<i32>,
}

/// 分窗口阈值（类似 Codex 的 5h / 周 双阈值）；None 表示沿用单一阈值逻辑
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AutoSwitchWindowThresholds {
    five_hour: i32,
    weekly: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SummaryWindow {
    FiveHour,
    Weekly,
}

pub(super) fn summary_bucket_window(name: &str) -> Option<SummaryWindow> {
    let normalized = name.trim().to_lowercase();
    if normalized.ends_with("5h") {
        Some(SummaryWindow::FiveHour)
    } else if normalized.ends_with("weekly") {
        Some(SummaryWindow::Weekly)
    } else {
        None
    }
}

fn resolve_auto_switch_window_thresholds(
    cfg: &crate::modules::config::UserConfig,
) -> Option<AutoSwitchWindowThresholds> {
    cfg.auto_switch_window_thresholds_enabled
        .then(|| AutoSwitchWindowThresholds {
            five_hour: normalize_auto_switch_threshold(cfg.auto_switch_five_hour_threshold),
            weekly: normalize_auto_switch_threshold(cfg.auto_switch_weekly_threshold),
        })
}

/// 返回命中阈值的最低百分比；未命中返回 None
fn group_hit_percentage(
    group: &AutoSwitchGroupQuota,
    threshold: i32,
    windows: Option<AutoSwitchWindowThresholds>,
) -> Option<i32> {
    let Some(windows) = windows else {
        return (group.percentage <= threshold).then_some(group.percentage);
    };
    [
        group.five_hour.filter(|p| *p <= windows.five_hour),
        group.weekly.filter(|p| *p <= windows.weekly),
        group.other_window.filter(|p| *p <= threshold),
        group.model_average.filter(|p| *p <= threshold),
    ]
    .into_iter()
    .flatten()
    .min()
}

fn group_is_switch_ready(
    group: &AutoSwitchGroupQuota,
    threshold: i32,
    windows: Option<AutoSwitchWindowThresholds>,
) -> bool {
    // A candidate must be outside the trigger range to avoid switching back
    // and forth between accounts that sit exactly at the configured threshold.
    let Some(windows) = windows else {
        return group.percentage > 0 && group.percentage > threshold;
    };
    let ready = |value: Option<i32>, limit: i32| value.map_or(true, |p| p > 0 && p > limit);
    ready(group.five_hour, windows.five_hour)
        && ready(group.weekly, windows.weekly)
        && ready(group.other_window, threshold)
        && ready(group.model_average, threshold)
}

#[derive(Debug, Clone)]
struct AutoSwitchTriggerContext {
    rule: String,
    threshold: i32,
    scope_mode: String,
    selected_group_ids: Vec<String>,
    selected_group_names: Vec<String>,
    hit_groups: Vec<modules::antigravity_switch_history::AntigravityAutoSwitchHitGroup>,
    credits_enabled: bool,
    credits_triggered: bool,
    credits_threshold: Option<i32>,
    current_credits_remaining: Option<f64>,
}

fn parse_credit_amount(raw: &str) -> Option<f64> {
    let normalized = raw.trim().replace(',', "");
    if normalized.is_empty() {
        return None;
    }

    normalized
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .map(|value| value.max(0.0))
}

fn available_ai_credits(account: &Account) -> Option<f64> {
    let quota = account.quota.as_ref()?;
    let mut total = 0.0;
    let mut has_valid_amount = false;

    for credit in &quota.credits {
        let Some(raw_amount) = credit.credit_amount.as_deref() else {
            continue;
        };
        let Some(parsed) = parse_credit_amount(raw_amount) else {
            continue;
        };
        total += parsed;
        has_valid_amount = true;
    }

    has_valid_amount.then_some(total)
}

fn default_auto_switch_groups() -> Vec<AutoSwitchGroupDefinition> {
    vec![
        AutoSwitchGroupDefinition {
            id: "g4_carbon".into(),
            name: "Gemini 4 Carbon".into(),
            summary_family: SummaryBucketFamily::Carbon,
            models: vec![
                "gemini-4-carbon".into(),
                "gemini-4-carbon-low".into(),
                "gemini-4-carbon-medium".into(),
                "gemini-4-carbon-high".into(),
                "carbon:weekly".into(),
                "gemini-carbon-wtu-weekly".into(),
            ],
        },
        AutoSwitchGroupDefinition {
            id: "claude_45".to_string(),
            name: "Claude".to_string(),
            summary_family: SummaryBucketFamily::Claude,
            models: vec![
                "claude-opus-5-5".into(),
                "claude-opus-5-5-medium".into(),
                "claude-opus-5-5-high".into(),
                "claude-sonnet-5-5".into(),
                "claude-sonnet-5-5-medium".into(),
                "claude-sonnet-5-5-high".into(),
                "claude-opus-4-6-thinking".to_string(),
                "claude-opus-4-6".to_string(),
                "claude-opus-4-5-thinking".to_string(),
                "claude-sonnet-4-6".to_string(),
                "claude-sonnet-4-6-thinking".to_string(),
                "claude-sonnet-4-5".to_string(),
                "claude-sonnet-4-5-thinking".to_string(),
                "gpt-oss-120b-medium".to_string(),
                "MODEL_PLACEHOLDER_M12".to_string(),
                "MODEL_PLACEHOLDER_M26".to_string(),
                "MODEL_PLACEHOLDER_M35".to_string(),
                "MODEL_CLAUDE_4_5_SONNET".to_string(),
                "MODEL_CLAUDE_4_5_SONNET_THINKING".to_string(),
                "MODEL_OPENAI_GPT_OSS_120B_MEDIUM".to_string(),
            ],
        },
        AutoSwitchGroupDefinition {
            id: "g3_pro".to_string(),
            name: "Gemini Pro".to_string(),
            summary_family: SummaryBucketFamily::Gemini,
            models: vec![
                "gemini-3.1-pro-high".to_string(),
                "gemini-3.1-pro-low".to_string(),
                "gemini-3-pro-high".to_string(),
                "gemini-3-pro-low".to_string(),
                "gemini-3-pro-image".to_string(),
                "MODEL_PLACEHOLDER_M7".to_string(),
                "MODEL_PLACEHOLDER_M8".to_string(),
                "MODEL_PLACEHOLDER_M9".to_string(),
                "MODEL_PLACEHOLDER_M36".to_string(),
                "MODEL_PLACEHOLDER_M37".to_string(),
            ],
        },
        AutoSwitchGroupDefinition {
            id: "g3_flash".to_string(),
            name: "Gemini Flash".to_string(),
            summary_family: SummaryBucketFamily::Gemini,
            models: vec![
                "gemini-3.8-flash".into(),
                "gemini-3.8-flash-low".into(),
                "gemini-3.8-flash-medium".into(),
                "gemini-3.8-flash-high".into(),
                "MODEL_PLACEHOLDER_M318".into(),
                "gemini-4-hydrogen".into(),
                "gemini-4-hydrogen-low".into(),
                "gemini-4-hydrogen-medium".into(),
                "gemini-4-hydrogen-high".into(),
                "gemini-4-hydrogen-xhigh".into(),
                "MODEL_PLACEHOLDER_M525".into(),
                "MODEL_PLACEHOLDER_M526".into(),
                "MODEL_PLACEHOLDER_M527".into(),
                "MODEL_PLACEHOLDER_M528".into(),
                "gemini-3-flash".to_string(),
                "gemini-3.1-flash".to_string(),
                "gemini-3-flash-image".to_string(),
                "gemini-3.1-flash-image".to_string(),
                "gemini-3-flash-lite".to_string(),
                "gemini-3.1-flash-lite".to_string(),
                "MODEL_PLACEHOLDER_M18".to_string(),
            ],
        },
    ]
}

fn normalize_auto_switch_scope_mode(raw: &str) -> String {
    let normalized = raw.trim().to_lowercase();
    if normalized == AUTO_SWITCH_SCOPE_SELECTED_GROUPS {
        AUTO_SWITCH_SCOPE_SELECTED_GROUPS.to_string()
    } else {
        AUTO_SWITCH_SCOPE_ANY_GROUP.to_string()
    }
}

fn normalize_auto_switch_selected_group_ids(raw: &[String]) -> Vec<String> {
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    for item in raw {
        let normalized = item.trim().to_string();
        if normalized.is_empty() || !seen.insert(normalized.clone()) {
            continue;
        }
        result.push(normalized);
    }
    result
}

fn normalize_auto_switch_account_scope_mode(raw: &str) -> String {
    let normalized = raw.trim().to_lowercase();
    if normalized == AUTO_SWITCH_ACCOUNT_SCOPE_SELECTED {
        AUTO_SWITCH_ACCOUNT_SCOPE_SELECTED.to_string()
    } else {
        AUTO_SWITCH_ACCOUNT_SCOPE_ALL.to_string()
    }
}

fn normalize_auto_switch_selected_account_ids(raw: &[String]) -> Vec<String> {
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    for item in raw {
        let normalized = item.trim().to_string();
        if normalized.is_empty() || !seen.insert(normalized.clone()) {
            continue;
        }
        result.push(normalized);
    }
    result
}

fn resolve_monitored_auto_switch_account_ids(
    scope_mode: &str,
    selected_account_ids: &[String],
    accounts: &[Account],
) -> HashSet<String> {
    if scope_mode != AUTO_SWITCH_ACCOUNT_SCOPE_SELECTED {
        return accounts.iter().map(|account| account.id.clone()).collect();
    }

    let selected = normalize_auto_switch_selected_account_ids(selected_account_ids);
    if selected.is_empty() {
        return HashSet::new();
    }

    let existing: HashSet<&str> = accounts.iter().map(|account| account.id.as_str()).collect();
    selected
        .into_iter()
        .filter(|account_id| existing.contains(account_id.as_str()))
        .collect()
}

fn resolve_monitored_auto_switch_groups(
    scope_mode: &str,
    selected_group_ids: &[String],
    groups: &[AutoSwitchGroupDefinition],
) -> Vec<AutoSwitchGroupDefinition> {
    if groups.is_empty() {
        return Vec::new();
    }

    if scope_mode != AUTO_SWITCH_SCOPE_SELECTED_GROUPS {
        return groups.to_vec();
    }

    let selected = normalize_auto_switch_selected_group_ids(selected_group_ids);
    if selected.is_empty() {
        return groups.to_vec();
    }

    let selected_set: HashSet<&str> = selected.iter().map(String::as_str).collect();
    let resolved: Vec<AutoSwitchGroupDefinition> = groups
        .iter()
        .filter(|group| selected_set.contains(group.id.as_str()))
        .cloned()
        .collect();
    if resolved.is_empty() {
        groups.to_vec()
    } else {
        resolved
    }
}

fn normalize_model_for_group_match(value: &str) -> String {
    let normalized = value.trim().to_lowercase();
    if normalized.starts_with("gemini-4-carbon")
        || matches!(
            normalized.as_str(),
            "carbon:weekly" | "gemini-carbon-wtu-weekly"
        )
    {
        return "gemini-4-carbon".into();
    }
    if normalized.starts_with("gemini-4-argon") {
        return "gemini-4-argon".into();
    }
    if normalized.starts_with("gemini-3.8-flash") {
        return "gemini-3.8-flash".into();
    }
    if normalized.starts_with("gemini-4-hydrogen") {
        return "gemini-4-hydrogen".into();
    }
    if normalized.starts_with("claude-sonnet-5-5") {
        return "claude-sonnet-5-5".into();
    }
    if normalized.starts_with("claude-opus-5-5") {
        return "claude-opus-5-5".into();
    }
    if normalized.is_empty() {
        return normalized;
    }
    match normalized.as_str() {
        "gemini-3-pro-high" => "gemini-3.1-pro-high".to_string(),
        "gemini-3-pro-low" => "gemini-3.1-pro-low".to_string(),
        "claude-sonnet-4-5" => "claude-sonnet-4-6".to_string(),
        "claude-sonnet-4-5-thinking" => "claude-sonnet-4-6".to_string(),
        "claude-opus-4-5-thinking" => "claude-opus-4-6-thinking".to_string(),
        _ => normalized,
    }
}

fn model_matches_group_model(model_name: &str, group_model_id: &str) -> bool {
    let left = normalize_model_for_group_match(model_name);
    let right = normalize_model_for_group_match(group_model_id);
    if left.is_empty() || right.is_empty() {
        return false;
    }
    if left == right {
        return true;
    }
    left.starts_with(&(right.clone() + "-")) || right.starts_with(&(left + "-"))
}

pub(super) fn model_summary_family(model: &str) -> Option<SummaryBucketFamily> {
    default_auto_switch_groups()
        .into_iter()
        .find(|group| group.models.iter().any(|id| model_matches_group_model(model, id)))
        .map(|group| group.summary_family)
}

fn collect_group_quotas(
    account: &Account,
    groups: &[AutoSwitchGroupDefinition],
) -> Vec<AutoSwitchGroupQuota> {
    let Some(quota) = account.quota.as_ref() else {
        return Vec::new();
    };
    if quota.models.is_empty() {
        return Vec::new();
    }

    groups
        .iter()
        .filter_map(|group| {
            let mut sum = 0i32;
            let mut count = 0usize;
            let mut summary_min: Option<i32> = None;
            let mut five_hour: Option<i32> = None;
            let mut weekly: Option<i32> = None;
            let take_min = |slot: &mut Option<i32>, value: i32| {
                *slot = Some(slot.map_or(value, |current| current.min(value)));
            };
            for model in &quota.models {
                if let Some(family) = summary_bucket_family(&model.name) {
                    if family == group.summary_family && !quota.quota_summary_stale {
                        take_min(&mut summary_min, model.percentage);
                        match summary_bucket_window(&model.name) {
                            Some(SummaryWindow::FiveHour) => {
                                take_min(&mut five_hour, model.percentage)
                            }
                            Some(SummaryWindow::Weekly) => take_min(&mut weekly, model.percentage),
                            None => {}
                        }
                    }
                    continue;
                }
                if group
                    .models
                    .iter()
                    .any(|candidate| model_matches_group_model(&model.name, candidate))
                {
                    sum += model.percentage;
                    count += 1;
                }
            }
            let model_average = (count > 0).then(|| ((sum as f64) / (count as f64)).round() as i32);
            let percentage = summary_min.into_iter().chain(model_average).min()?;
            Some(AutoSwitchGroupQuota {
                id: group.id.clone(),
                name: group.name.clone(),
                percentage,
                five_hour,
                weekly,
                other_window: None,
                model_average,
            })
        })
        .collect()
}

// Newly added default groups must not exclude accounts whose current client
// does not report that model family. Explicit selected-group rules stay strict.
fn reported_auto_switch_groups(
    scope: &str,
    groups: Vec<AutoSwitchGroupDefinition>,
    reported: &[AutoSwitchGroupQuota],
) -> Vec<AutoSwitchGroupDefinition> {
    if scope != AUTO_SWITCH_SCOPE_ANY_GROUP || reported.is_empty() {
        return groups;
    }
    groups
        .into_iter()
        .filter(|group| reported.iter().any(|quota| quota.id == group.id))
        .collect()
}

fn evaluate_auto_switch_trigger(
    account: &Account,
    threshold: i32,
    scope_mode: &str,
    monitored_groups: &AutoSwitchGroups,
    credits_enabled: bool,
    credits_threshold: i32,
    windows: Option<AutoSwitchWindowThresholds>,
) -> Option<AutoSwitchTriggerContext> {
    let (selected_group_ids, selected_group_names) = monitored_groups.labels();

    if account.disabled {
        return Some(AutoSwitchTriggerContext {
            rule: AUTO_SWITCH_RULE_CURRENT_DISABLED.to_string(),
            threshold,
            scope_mode: scope_mode.to_string(),
            selected_group_ids,
            selected_group_names,
            hit_groups: Vec::new(),
            credits_enabled,
            credits_triggered: false,
            credits_threshold: credits_enabled.then_some(credits_threshold),
            current_credits_remaining: credits_enabled
                .then(|| available_ai_credits(account))
                .flatten(),
        });
    }

    let Some(quota) = account.quota.as_ref() else {
        return None;
    };

    if quota.is_forbidden {
        return Some(AutoSwitchTriggerContext {
            rule: AUTO_SWITCH_RULE_CURRENT_QUOTA_FORBIDDEN.to_string(),
            threshold,
            scope_mode: scope_mode.to_string(),
            selected_group_ids,
            selected_group_names,
            hit_groups: Vec::new(),
            credits_enabled,
            credits_triggered: false,
            credits_threshold: credits_enabled.then_some(credits_threshold),
            current_credits_remaining: credits_enabled
                .then(|| available_ai_credits(account))
                .flatten(),
        });
    }

    if quota.quota_data_stale {
        return None;
    }

    let group_quotas = monitored_groups.collect_quotas(account);
    let hit_groups: Vec<modules::antigravity_switch_history::AntigravityAutoSwitchHitGroup> =
        group_quotas
            .into_iter()
            .filter_map(|group| {
                let percentage = group_hit_percentage(&group, threshold, windows)?;
                Some(modules::antigravity_switch_history::AntigravityAutoSwitchHitGroup {
                    group_id: group.id,
                    group_name: group.name,
                    percentage,
                })
            })
            .collect();
    let current_credits_remaining = if credits_enabled {
        available_ai_credits(account)
    } else {
        None
    };
    let credits_triggered = current_credits_remaining
        .map(|remaining| remaining <= credits_threshold as f64)
        .unwrap_or(false);

    if hit_groups.is_empty() && !credits_triggered {
        return None;
    }

    let rule = if !hit_groups.is_empty() && credits_triggered {
        AUTO_SWITCH_RULE_GROUP_AND_CREDITS_BELOW_THRESHOLD.to_string()
    } else if !hit_groups.is_empty() {
        AUTO_SWITCH_RULE_GROUP_BELOW_THRESHOLD.to_string()
    } else {
        AUTO_SWITCH_RULE_CREDITS_BELOW_THRESHOLD.to_string()
    };

    Some(AutoSwitchTriggerContext {
        rule,
        threshold,
        scope_mode: scope_mode.to_string(),
        selected_group_ids,
        selected_group_names,
        hit_groups,
        credits_enabled,
        credits_triggered,
        credits_threshold: credits_enabled.then_some(credits_threshold),
        current_credits_remaining,
    })
}

fn can_be_auto_switch_candidate(
    account: &Account,
    current_id: &str,
    threshold: i32,
    monitored_groups: &AutoSwitchGroups,
    credits_enabled: bool,
    credits_threshold: i32,
    windows: Option<AutoSwitchWindowThresholds>,
) -> bool {
    if account.id == current_id || account.disabled {
        return false;
    }

    let Some(quota) = account.quota.as_ref() else {
        return false;
    };

    if quota.is_forbidden || quota.quota_data_stale || quota.models.is_empty() {
        return false;
    }

    let group_quotas = monitored_groups.collect_quotas(account);
    if group_quotas.len() < monitored_groups.len() {
        return false;
    }
    if !group_quotas
        .iter()
        .all(|group| group_is_switch_ready(group, threshold, windows))
    {
        return false;
    }

    if credits_enabled {
        let Some(remaining) = available_ai_credits(account) else {
            return false;
        };
        if remaining <= credits_threshold as f64 {
            return false;
        }
    }

    true
}

fn can_be_quota_alert_candidate(account: &Account, current_id: &str) -> bool {
    if account.id == current_id || account.disabled {
        return false;
    }

    let Some(quota) = account.quota.as_ref() else {
        return false;
    };

    if quota.is_forbidden || quota.models.is_empty() {
        return false;
    }

    true
}

fn average_quota_percentage(account: &Account) -> f64 {
    let Some(quota) = account.quota.as_ref() else {
        return 0.0;
    };
    if quota.models.is_empty() {
        return 0.0;
    }
    let sum: i32 = quota.models.iter().map(|m| m.percentage).sum();
    sum as f64 / quota.models.len() as f64
}

fn compare_auto_switch_candidates(a: &Account, b: &Account) -> std::cmp::Ordering {
    let avg_a = average_quota_percentage(a);
    let avg_b = average_quota_percentage(b);
    let credits_a = available_ai_credits(a).unwrap_or(-1.0);
    let credits_b = available_ai_credits(b).unwrap_or(-1.0);

    avg_b
        .partial_cmp(&avg_a)
        .unwrap_or(std::cmp::Ordering::Equal)
        .then_with(|| {
            credits_b
                .partial_cmp(&credits_a)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .then_with(|| a.last_used.cmp(&b.last_used))
}

fn build_auto_switch_reason(
    context: &AutoSwitchTriggerContext,
    candidate_count: usize,
) -> modules::antigravity_switch_history::AntigravityAutoSwitchReason {
    modules::antigravity_switch_history::AntigravityAutoSwitchReason {
        rule: context.rule.clone(),
        threshold: context.threshold,
        scope_mode: context.scope_mode.clone(),
        credits_enabled: context.credits_enabled,
        credits_threshold: context.credits_threshold,
        credits_triggered: context.credits_triggered,
        current_credits_remaining: context.current_credits_remaining,
        selected_group_ids: context.selected_group_ids.clone(),
        selected_group_names: context.selected_group_names.clone(),
        hit_groups: context.hit_groups.clone(),
        candidate_count,
        selected_policy: AUTO_SWITCH_POLICY_AVG_QUOTA_DESC_THEN_CREDITS_DESC_LAST_USED_ASC
            .to_string(),
    }
}

fn build_quota_alert_cooldown_key(account_id: &str, threshold: i32) -> String {
    format!("{}:{}", account_id, threshold)
}

fn should_emit_quota_alert(cooldown_key: &str, now: i64) -> bool {
    let Ok(mut state) = QUOTA_ALERT_LAST_SENT.lock() else {
        return true;
    };

    if let Some(last_sent) = state.get(cooldown_key) {
        if now - *last_sent < QUOTA_ALERT_COOLDOWN_SECONDS {
            return false;
        }
    }

    state.insert(cooldown_key.to_string(), now);
    true
}

fn clear_quota_alert_cooldown(account_id: &str, threshold: i32) {
    if let Ok(mut state) = QUOTA_ALERT_LAST_SENT.lock() {
        state.remove(&build_quota_alert_cooldown_key(account_id, threshold));
    }
}

pub(crate) fn pick_quota_alert_recommendation(
    accounts: &[Account],
    current_id: &str,
) -> Option<Account> {
    let mut candidates: Vec<Account> = accounts
        .iter()
        .filter(|a| can_be_quota_alert_candidate(a, current_id))
        .cloned()
        .collect();

    if candidates.is_empty() {
        return None;
    }

    candidates.sort_by(|a, b| {
        let avg_a = average_quota_percentage(a);
        let avg_b = average_quota_percentage(b);
        avg_b
            .partial_cmp(&avg_a)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.last_used.cmp(&b.last_used))
    });

    candidates.into_iter().next()
}

/// Display name of the platform a quota alert came from. Every platform that can
/// raise one needs its own arm: the fallback is Antigravity, and a Qoder alert
/// titled "Antigravity IDE" is worse than no title at all.
fn quota_alert_platform_label(platform: &str) -> &'static str {
    match platform {
        "codex" => "Codex",
        "github_copilot" => "GitHub Copilot",
        "windsurf" => "Windsurf",
        "kiro" => "Kiro",
        "cursor" => "Cursor",
        "grok" => "Grok CLI",
        "codebuddy" => "CodeBuddy",
        "codebuddy_cn" => "CodeBuddy CN",
        "qoder" => "Qoder",
        "qoder_cn" => "Qoder CN",
        "zcode" => "ZCode",
        "zed" => "Zed",
        _ => "Antigravity IDE",
    }
}

fn build_quota_alert_notification_text(payload: &QuotaAlertPayload) -> (String, String) {
    let locale = crate::modules::config::get_user_config().language;
    let threshold_text = payload.threshold.to_string();
    let lowest_text = payload.lowest_percentage.to_string();
    let model_text = if payload.low_models.is_empty() {
        modules::i18n::translate(&locale, "quotaAlert.modal.unknownModel", &[])
    } else {
        payload.low_models.join(", ")
    };

    let platform_label = quota_alert_platform_label(payload.platform.as_str());
    let title = format!(
        "{} {}",
        platform_label,
        modules::i18n::translate(&locale, "quotaAlert.modal.title", &[])
    );
    let mut body = modules::i18n::translate(
        &locale,
        "quotaAlert.bannerText",
        &[
            ("email", payload.current_email.as_str()),
            ("threshold", threshold_text.as_str()),
            ("lowest", lowest_text.as_str()),
            ("models", model_text.as_str()),
        ],
    );
    if let Some(email) = payload.recommended_email.as_ref() {
        let recommended_label =
            modules::i18n::translate(&locale, "quotaAlert.modal.recommended", &[]);
        body.push_str(" · ");
        body.push_str(&format!("{}: {}", recommended_label, email));
    }
    (title, body)
}

pub fn emit_quota_alert(app_handle: &tauri::AppHandle, payload: &QuotaAlertPayload) {
    use tauri::Emitter;
    let _ = app_handle.emit("quota:alert", payload);
}

#[cfg(not(target_os = "macos"))]
pub fn send_quota_alert_native_notification(payload: &QuotaAlertPayload) {
    let Some(app_handle) = crate::get_app_handle() else {
        return;
    };

    use tauri_plugin_notification::NotificationExt;

    let (title, body) = build_quota_alert_notification_text(payload);

    if let Err(e) = app_handle
        .notification()
        .builder()
        .title(&title)
        .body(body)
        .show()
    {
        modules::logger::log_warn(&format!("[QuotaAlert] 原生通知发送失败: {}", e));
    }
}

#[cfg(target_os = "macos")]
pub fn send_quota_alert_native_notification(payload: &QuotaAlertPayload) {
    let Some(app_handle) = crate::get_app_handle() else {
        return;
    };
    let bundle_identifier = app_handle.config().identifier.to_string();
    let (title, body) = build_quota_alert_notification_text(payload);

    std::thread::spawn(move || {
        let mut notification = mac_notification_sys::Notification::new();
        // Fire-and-forget on macOS. Waiting for clicks keeps a dedicated run loop alive
        // inside mac-notification-sys, which can cause persistent background energy usage.
        notification
            .title(title.as_str())
            .message(body.as_str())
            .wait_for_click(false)
            .asynchronous(true);

        if let Err(e) = mac_notification_sys::set_application(&bundle_identifier) {
            modules::logger::log_warn(&format!("[QuotaAlert] 设置通知应用标识失败: {}", e));
        }

        if let Err(e) = notification.send() {
            modules::logger::log_warn(&format!("[QuotaAlert] 原生通知发送失败: {}", e));
        }
    });
}

pub fn dispatch_quota_alert(payload: &QuotaAlertPayload) {
    modules::logger::log_warn(&format!(
        "[QuotaAlert] 触发配额预警: platform={}, current_id={}, threshold={}%, lowest={}%",
        payload.platform, payload.current_account_id, payload.threshold, payload.lowest_percentage
    ));

    if let Some(app_handle) = crate::get_app_handle() {
        emit_quota_alert(app_handle, payload);
    }
    send_quota_alert_native_notification(payload);
}

pub fn run_quota_alert_if_needed() -> Result<Option<QuotaAlertPayload>, String> {
    let cfg = crate::modules::config::get_user_config();
    if !cfg.quota_alert_enabled {
        return Ok(None);
    }

    let threshold = normalize_quota_alert_threshold(cfg.quota_alert_threshold);
    let current_id = match get_current_account_id()? {
        Some(id) => id,
        None => return Ok(None),
    };

    let accounts = list_accounts()?;
    let current = match accounts.iter().find(|a| a.id == current_id) {
        Some(acc) => acc,
        None => return Ok(None),
    };

    if current.disabled {
        clear_quota_alert_cooldown(&current_id, threshold);
        return Ok(None);
    }

    let Some(quota) = current.quota.as_ref() else {
        clear_quota_alert_cooldown(&current_id, threshold);
        return Ok(None);
    };

    let low_models: Vec<(String, i32)> = if quota.is_forbidden {
        vec![("all".to_string(), 0)]
    } else {
        quota
            .models
            .iter()
            .filter(|model| model.percentage <= threshold)
            .map(|model| (model.name.clone(), model.percentage))
            .collect()
    };

    if low_models.is_empty() {
        clear_quota_alert_cooldown(&current_id, threshold);
        return Ok(None);
    }

    let now = chrono::Utc::now().timestamp();
    let cooldown_key = build_quota_alert_cooldown_key(&current_id, threshold);
    if !should_emit_quota_alert(&cooldown_key, now) {
        return Ok(None);
    }

    let recommendation = pick_quota_alert_recommendation(&accounts, &current_id);
    let lowest_percentage = low_models.iter().map(|(_, pct)| *pct).min().unwrap_or(0);
    let payload = QuotaAlertPayload {
        platform: "antigravity".to_string(),
        current_account_id: current_id.clone(),
        current_email: current.email.clone(),
        threshold,
        threshold_display: None,
        lowest_percentage,
        low_models: low_models.into_iter().map(|(name, _)| name).collect(),
        recommended_account_id: recommendation.as_ref().map(|acc| acc.id.clone()),
        recommended_email: recommendation.as_ref().map(|acc| acc.email.clone()),
        triggered_at: now,
    };
    dispatch_quota_alert(&payload);
    Ok(Some(payload))
}

async fn run_auto_switch_if_needed_inner<F, Fut>(
    current_account_id: Option<String>,
    switch: F,
) -> Result<Option<Account>, String>
where
    F: FnOnce(String, modules::antigravity_switch_history::AntigravityAutoSwitchReason) -> Fut,
    Fut: std::future::Future<Output = Result<Account, String>>,
{
    let cfg = crate::modules::config::get_user_config();
    if !cfg.auto_switch_enabled {
        return Ok(None);
    }

    let threshold = normalize_auto_switch_threshold(cfg.auto_switch_threshold);
    let credits_enabled = cfg.auto_switch_credits_enabled;
    let credits_threshold =
        normalize_auto_switch_credits_threshold(cfg.auto_switch_credits_threshold);
    let windows = resolve_auto_switch_window_thresholds(&cfg);
    let scope_mode = normalize_auto_switch_scope_mode(&cfg.auto_switch_scope_mode);
    let account_scope_mode =
        normalize_auto_switch_account_scope_mode(&cfg.auto_switch_account_scope_mode);
    let all_groups = default_auto_switch_groups();
    let monitored_groups = resolve_monitored_auto_switch_groups(
        &scope_mode,
        &cfg.auto_switch_selected_group_ids,
        &all_groups,
    );
    if monitored_groups.is_empty() {
        modules::logger::log_warn("[AutoSwitch] 可监控模型分组为空，跳过自动切号");
        return Ok(None);
    }
    let current_id = match current_account_id {
        Some(id) => id,
        None => return Ok(None),
    };

    let accounts = list_accounts()?;
    let monitored_account_ids = resolve_monitored_auto_switch_account_ids(
        &account_scope_mode,
        &cfg.auto_switch_selected_account_ids,
        &accounts,
    );
    if monitored_account_ids.is_empty() {
        modules::logger::log_warn(&format!(
            "[AutoSwitch] 可监控账号范围为空(scope={})，跳过自动切号",
            account_scope_mode
        ));
        return Ok(None);
    }
    if !monitored_account_ids.contains(&current_id) {
        modules::logger::log_info(&format!(
            "[AutoSwitch] 当前账号不在监控范围内(current_id={}, scope={})，跳过自动切号",
            current_id, account_scope_mode
        ));
        return Ok(None);
    }

    let current = match accounts.iter().find(|a| a.id == current_id) {
        Some(acc) => acc,
        None => return Ok(None),
    };

    let monitored_groups = AutoSwitchGroups::resolve(&scope_mode, monitored_groups, current);

    let Some(trigger_context) = evaluate_auto_switch_trigger(
        current,
        threshold,
        &scope_mode,
        &monitored_groups,
        credits_enabled,
        credits_threshold,
        windows,
    ) else {
        return Ok(None);
    };

    let mut candidates: Vec<&Account> = accounts
        .iter()
        .filter(|a| monitored_account_ids.contains(&a.id))
        .filter(|a| {
            can_be_auto_switch_candidate(
                a,
                &current_id,
                threshold,
                &monitored_groups,
                credits_enabled,
                credits_threshold,
                windows,
            )
        })
        .collect();

    if candidates.is_empty() {
        modules::logger::log_warn(&format!(
            "[AutoSwitch] 命中自动切号条件(rule={}, threshold={}%, credits_enabled={}, credits_threshold={}, scope={})，但没有可切换候选账号",
            trigger_context.rule,
            threshold,
            credits_enabled,
            credits_threshold,
            trigger_context.scope_mode
        ));
        return Ok(None);
    }

    let reason_snapshot = build_auto_switch_reason(&trigger_context, candidates.len());

    candidates.sort_by(|a, b| compare_auto_switch_candidates(a, b));

    let target = &candidates[0];
    modules::logger::log_info(&format!(
        "[AutoSwitch] 触发自动切号: current_id={}, target_id={}, threshold={}%, windows={:?}, credits_enabled={}, credits_threshold={}, current_credits={:?}, scope={}, rule={}",
        current_id,
        target.id,
        threshold,
        windows,
        credits_enabled,
        credits_threshold,
        trigger_context.current_credits_remaining,
        scope_mode,
        trigger_context.rule
    ));

    let switched = switch(target.id.clone(), reason_snapshot).await?;
    modules::websocket::broadcast_data_changed("auto_switch");
    antigravity_auto_switch_notify::dispatch(
        &cfg.language,
        current,
        &switched,
        &monitored_groups,
        &trigger_context,
    );
    Ok(Some(switched))
}

pub(crate) async fn execute_ide_auto_switch(
    account_id: String,
    reason_snapshot: modules::antigravity_switch_history::AntigravityAutoSwitchReason,
) -> Result<Account, String> {
    let cfg = crate::modules::config::get_user_config();
    let switched =
        if cfg.antigravity_launch_on_switch && cfg.antigravity_dual_switch_no_restart_enabled {
            switch_account_dual_no_restart(
                &account_id,
                "auto",
                "tools.account.auto_switch",
                "auto_switch",
                Some(reason_snapshot),
            )
            .await?
        } else {
            let switched = switch_account_internal(&account_id).await?;
            modules::websocket::broadcast_account_switched(&switched.id, &switched.email);
            switched
        };
    Ok(switched)
}

pub(crate) async fn run_auto_switch_if_needed<F, Fut>(
    current_account_id: Option<String>,
    switch: F,
) -> Result<Option<Account>, String>
where
    F: FnOnce(String, modules::antigravity_switch_history::AntigravityAutoSwitchReason) -> Fut,
    Fut: std::future::Future<Output = Result<Account, String>>,
{
    let Some(_guard) = AutoSwitchGuard::acquire(&AUTO_SWITCH_IN_PROGRESS) else {
        modules::logger::log_info("[AutoSwitch] 自动切号进行中，跳过本次检查");
        return Ok(None);
    };

    // Cancellation must release single-flight ownership as well as success/error.
    run_auto_switch_if_needed_inner(current_account_id, switch).await
}

#[cfg(test)]
mod auto_switch_regression_tests {
    use super::*;

    fn account(id: &str, models: &[(&str, i32)], credits: Option<&str>) -> Account {
        let mut account = Account::new(
            id.into(),
            "fixture@example.test".into(),
            TokenData::new("access".into(), "refresh".into(), 3600, None, None, None),
        );
        let mut quota = QuotaData::new();
        for (name, percentage) in models {
            quota.add_model((*name).into(), None, *percentage, String::new());
        }
        if let Some(amount) = credits {
            quota.credits.push(crate::models::quota::CreditInfo {
                credit_type: "AI_CREDITS".into(),
                credit_amount: Some(amount.into()),
                minimum_credit_amount_for_usage: None,
            });
        }
        account.quota = Some(quota);
        account
    }

    fn flash_groups() -> AutoSwitchGroups {
        AutoSwitchGroups::Legacy(
            default_auto_switch_groups()
                .into_iter()
                .filter(|group| group.id == "g3_flash")
                .collect(),
        )
    }

    #[test]
    fn accounts_at_the_same_model_threshold_cannot_switch_back_and_forth() {
        let groups = flash_groups();
        for threshold in [0, 20, 100] {
            let first = account("first", &[("gemini-3-flash", threshold)], None);
            let second = account("second", &[("gemini-3-flash", threshold)], None);
            for (current, next) in [(&first, &second), (&second, &first)] {
                assert!(evaluate_auto_switch_trigger(
                    current,
                    threshold,
                    AUTO_SWITCH_SCOPE_SELECTED_GROUPS,
                    &groups,
                    false,
                    0,
                    None,
                )
                .is_some());
                assert!(
                    !can_be_auto_switch_candidate(
                        next,
                        &current.id,
                        threshold,
                        &groups,
                        false,
                        0,
                        None,
                    ),
                    "an account at {threshold}% must not be selected at the same threshold"
                );
            }
        }
    }

    #[test]
    fn model_quota_above_the_threshold_remains_a_candidate() {
        let groups = flash_groups();
        for (threshold, remaining) in [(0, 1), (20, 21), (99, 100)] {
            let next = account("next", &[("gemini-3-flash", remaining)], None);
            assert!(can_be_auto_switch_candidate(
                &next, "current", threshold, &groups, false, 0, None,
            ));
            assert!(evaluate_auto_switch_trigger(
                &next,
                threshold,
                AUTO_SWITCH_SCOPE_SELECTED_GROUPS,
                &groups,
                false,
                0,
                None,
            )
            .is_none());
        }
    }

    #[test]
    fn split_window_candidates_must_exceed_each_window_and_model_threshold() {
        let groups = flash_groups();
        let windows = Some(AutoSwitchWindowThresholds {
            five_hour: 30,
            weekly: 5,
        });
        for (models, expected) in [
            (vec![("gemini-5h", 30), ("gemini-weekly", 90)], false),
            (vec![("gemini-5h", 90), ("gemini-weekly", 5)], false),
            (vec![("gemini-3-flash", 20)], false),
            (vec![("gemini-5h", 31), ("gemini-weekly", 6)], true),
            (vec![("gemini-3-flash", 21)], true),
        ] {
            let next = account("next", &models, None);
            assert_eq!(
                can_be_auto_switch_candidate(&next, "current", 20, &groups, false, 0, windows),
                expected,
                "candidate quotas: {models:?}"
            );
            assert_eq!(
                evaluate_auto_switch_trigger(
                    &next,
                    20,
                    AUTO_SWITCH_SCOPE_SELECTED_GROUPS,
                    &groups,
                    false,
                    0,
                    windows,
                )
                .is_some(),
                !expected,
                "trigger quotas: {models:?}"
            );
        }
    }

    #[test]
    fn split_window_candidates_reject_exhausted_windows_at_zero_threshold() {
        let groups = flash_groups();
        let windows = Some(AutoSwitchWindowThresholds {
            five_hour: 0,
            weekly: 0,
        });
        for models in [
            vec![("gemini-5h", 0), ("gemini-weekly", 90)],
            vec![("gemini-5h", 90), ("gemini-weekly", 0)],
            vec![("gemini-3-flash", 0)],
        ] {
            let next = account("next", &models, None);
            assert!(!can_be_auto_switch_candidate(
                &next, "current", 0, &groups, false, 0, windows,
            ));
            assert!(evaluate_auto_switch_trigger(
                &next,
                0,
                AUTO_SWITCH_SCOPE_SELECTED_GROUPS,
                &groups,
                false,
                0,
                windows,
            )
            .is_some());
        }
    }

    #[test]
    fn credit_candidates_must_exceed_the_trigger_including_zero() {
        let groups = flash_groups();
        for (threshold, remaining, expected) in [
            (0, "0", false),
            (0, "0.01", true),
            (10, "10", false),
            (10, "10.01", true),
        ] {
            let next = account("next", &[("gemini-3-flash", 90)], Some(remaining));
            assert_eq!(
                can_be_auto_switch_candidate(&next, "current", 20, &groups, true, threshold, None),
                expected,
                "credits {remaining}, threshold {threshold}"
            );
            let trigger = evaluate_auto_switch_trigger(
                &next,
                20,
                AUTO_SWITCH_SCOPE_SELECTED_GROUPS,
                &groups,
                true,
                threshold,
                None,
            );
            assert_eq!(trigger.is_some(), !expected);
            if let Some(trigger) = trigger {
                assert!(trigger.credits_triggered);
                assert!(trigger.hit_groups.is_empty());
            }
            assert!(can_be_auto_switch_candidate(
                &next, "current", 20, &groups, false, threshold, None,
            ));
        }
    }

    #[test]
    fn empty_refresh_cannot_route_using_retained_models_or_credits() {
        let _lock = crate::modules::test_support::env_lock()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let dir = tempfile::tempdir().unwrap();
        const KEY: &str = "COCKPIT_TOOLS_TEST_DATA_DIR";
        struct Restore(Option<std::ffi::OsString>);
        impl Drop for Restore {
            fn drop(&mut self) {
                match &self.0 {
                    Some(value) => std::env::set_var(KEY, value),
                    None => std::env::remove_var(KEY),
                }
            }
        }
        let _restore = Restore(std::env::var_os(KEY));
        std::env::set_var(KEY, dir.path());
        let groups = flash_groups();
        for (id, percentage, credits) in [
            ("stale-high-quota-fixture", 80, "90"),
            ("stale-low-quota-fixture", 0, "0"),
        ] {
            let previous = account(id, &[("gemini-3-flash", percentage)], Some(credits));
            save_new_account(&previous).unwrap();
            let mut failed = QuotaData::new();
            failed.quota_summary_stale = true;
            save_account_quota(previous, failed).unwrap();
            let cached = load_account(id).unwrap();
            assert_eq!(
                cached.quota.as_ref().unwrap().models[0].percentage,
                percentage
            );
            assert!(!can_be_auto_switch_candidate(
                &cached, "current", 20, &groups, true, 10, None,
            ));
            assert!(evaluate_auto_switch_trigger(
                &cached,
                20,
                AUTO_SWITCH_SCOPE_SELECTED_GROUPS,
                &groups,
                true,
                10,
                None,
            )
            .is_none());

            // Model-level data is usable again even if the summary endpoint fails.
            let mut fresh = account(id, &[("gemini-3-flash", 80)], Some("90"))
                .quota
                .unwrap();
            fresh.quota_summary_stale = true;
            save_account_quota(cached, fresh).unwrap();
            let recovered = load_account(id).unwrap();
            assert!(can_be_auto_switch_candidate(
                &recovered, "current", 20, &groups, true, 10, None,
            ));
        }
    }

    #[test]
    fn retained_low_snapshot_cannot_trigger_a_quota_or_credit_switch() {
        let groups = flash_groups();
        let mut encoded =
            serde_json::to_value(account("current", &[("gemini-3-flash", 0)], Some("0"))).unwrap();
        encoded["quota"]["quota_data_stale"] = serde_json::json!(true);
        let current: Account = serde_json::from_value(encoded).unwrap();
        assert!(evaluate_auto_switch_trigger(
            &current,
            20,
            AUTO_SWITCH_SCOPE_SELECTED_GROUPS,
            &groups,
            true,
            10,
            None,
        )
        .is_none());
    }

    #[test]
    fn stale_snapshot_does_not_suppress_disabled_or_forbidden_switches() {
        let groups = flash_groups();
        for disabled in [false, true] {
            let mut encoded =
                serde_json::to_value(account("current", &[("gemini-3-flash", 80)], None)).unwrap();
            encoded["quota"]["quota_data_stale"] = serde_json::json!(true);
            let mut current: Account = serde_json::from_value(encoded).unwrap();
            current.disabled = disabled;
            current.quota.as_mut().unwrap().is_forbidden = !disabled;
            let trigger = evaluate_auto_switch_trigger(
                &current,
                20,
                AUTO_SWITCH_SCOPE_SELECTED_GROUPS,
                &groups,
                false,
                0,
                None,
            )
            .unwrap();
            assert_eq!(
                trigger.rule,
                if disabled {
                    AUTO_SWITCH_RULE_CURRENT_DISABLED
                } else {
                    AUTO_SWITCH_RULE_CURRENT_QUOTA_FORBIDDEN
                }
            );
        }
    }
}

#[cfg(test)]
mod auto_switch_guard_tests {
    use super::*;
    #[test]
    fn single_flight_releases_on_completion_or_cancellation() {
        let flag = AtomicBool::new(false);
        let guard = AutoSwitchGuard::acquire(&flag).unwrap();
        assert!(AutoSwitchGuard::acquire(&flag).is_none());
        assert!(flag.load(Ordering::SeqCst));
        drop(guard);
        assert!(!flag.load(Ordering::SeqCst));
        assert!(AutoSwitchGuard::acquire(&flag).is_some());
    }
}

/// 批量刷新所有账号配额
pub async fn refresh_all_quotas_logic(
    trigger: QuotaRefreshTrigger,
) -> Result<RefreshStats, String> {
    use futures::future::join_all;
    use std::sync::Arc;
    use tokio::sync::Semaphore;

    // 自动刷新与手动单账号刷新保持相同的请求节奏，避免多个账号同时触发
    // loadCodeAssist/fetchAvailableModels/retrieveUserQuotaSummary，导致服务端
    // 短时限流或网络连接争用。手动批量刷新仍保留较高并发，避免改变用户主动
    // 操作的响应速度。
    const MANUAL_MAX_CONCURRENT: usize = 5;
    const AUTO_MAX_CONCURRENT: usize = 1;
    let start = std::time::Instant::now();
    let trigger_label = match trigger {
        QuotaRefreshTrigger::ManualBatch => "manual_batch",
        QuotaRefreshTrigger::Auto => "auto",
    };

    let max_concurrent = match trigger {
        QuotaRefreshTrigger::ManualBatch => MANUAL_MAX_CONCURRENT,
        QuotaRefreshTrigger::Auto => AUTO_MAX_CONCURRENT,
    };
    modules::logger::log_info(&format!(
        "开始批量刷新所有账号配额 (trigger={}, 并发模式, 最大并发: {})",
        trigger_label, max_concurrent
    ));
    let accounts = list_accounts()?;

    let semaphore = Arc::new(Semaphore::new(max_concurrent));

    let tasks: Vec<_> = accounts
        .into_iter()
        .filter(|account| {
            if trigger == QuotaRefreshTrigger::Auto {
                if account.disabled {
                    modules::logger::log_info("  - Skipping Disabled account (auto)");
                    return false;
                }
                if let Some(ref q) = account.quota {
                    if q.is_forbidden
                        && account.quota_error.as_ref().is_some_and(|error| {
                            modules::quota::is_explicit_quota_denial(
                                error.reason.as_deref(),
                                error.validation_url.as_deref(),
                            )
                        })
                    {
                        modules::logger::log_info("  - Skipping Forbidden account (auto)");
                        return false;
                    }
                }
            }
            true
        })
        .map(|mut account| {
            let email = account.email.clone();
            let permit = semaphore.clone();
            async move {
                let _guard = permit.acquire().await.unwrap();
                match fetch_quota_with_fresh_token(&mut account, trigger.skip_cache()).await {
                    Ok(quota) => {
                        let unresolved_forbidden = account.quota_error.as_ref().filter(|error| {
                            error.code == Some(403) && !quota.is_forbidden && quota.models.is_empty()
                        });
                        if let Err(e) = update_account_quota(&account, quota) {
                            let msg = format!("Account {}: Save quota failed - {}", email, e);
                            Err(msg)
                        } else if let Some(error) = unresolved_forbidden {
                            Err(format!("Account {}: Fetch quota failed - {}", email, error.message))
                        } else {
                            Ok(())
                        }
                    }
                    Err(e) => {
                        let msg = format!("Account {}: Fetch quota failed - {}", email, e);
                        Err(msg)
                    }
                }
            }
        })
        .collect();

    let total = tasks.len();
    let results = join_all(tasks).await;

    let mut success = 0;
    let mut failed = 0;
    let mut details = Vec::new();

    for result in results {
        match result {
            Ok(()) => success += 1,
            Err(msg) => {
                failed += 1;
                details.push(msg);
            }
        }
    }

    let elapsed = start.elapsed();
    modules::logger::log_info(&format!(
        "批量刷新完成: {} 成功, {} 失败, 耗时: {}ms",
        success,
        failed,
        elapsed.as_millis()
    ));

    Ok(RefreshStats {
        total,
        success,
        failed,
        details,
    })
}

fn same_oauth_credentials(left: &TokenData, right: &TokenData) -> bool {
    left.access_token == right.access_token
        && left.refresh_token == right.refresh_token
        && left.expiry_timestamp == right.expiry_timestamp
        && left.id_token == right.id_token
        && left.oauth_client_key == right.oauth_client_key
}

async fn merge_quota_refresh_state(
    account: &mut Account,
    expected_token: &TokenData,
) -> crate::error::AppResult<()> {
    let mut pending = account.clone();
    let expected = expected_token.clone();
    *account = tokio::task::spawn_blocking(move || {
        merge_quota_refresh_state_blocking(&mut pending, &expected)?;
        Ok::<_, crate::error::AppError>(pending)
    })
    .await
    .map_err(|error| crate::error::AppError::Account(error.to_string()))??;
    Ok(())
}

fn merge_quota_refresh_state_blocking(
    account: &mut Account,
    expected_token: &TokenData,
) -> crate::error::AppResult<()> {
    use crate::error::AppError;

    let _lock = lock_account_index().map_err(AppError::Account)?;
    let mut latest = load_account(&account.id).map_err(AppError::Account)?;
    if latest.created_at != account.created_at
        || latest.storage_generation != account.storage_generation
    {
        return Err(AppError::Account(QUOTA_REFRESH_ACCOUNT_REIMPORTED.to_string()));
    }
    if !same_oauth_credentials(&latest.token, expected_token) {
        return Err(AppError::Account(
            "Antigravity OAuth credentials changed during quota refresh".to_owned(),
        ));
    }
    if latest.token.project_id != expected_token.project_id {
        account.token.project_id = latest.token.project_id.clone();
    }
    if latest.token.is_gcp_tos != expected_token.is_gcp_tos {
        account.token.is_gcp_tos = latest.token.is_gcp_tos;
    }
    latest.token = account.token.clone();
    latest.quota_error = account.quota_error.clone();
    latest.disabled = account.disabled;
    latest.disabled_at = account.disabled_at;
    latest.disabled_reason = account.disabled_reason.clone();
    save_account(&latest).map_err(AppError::Account)?;
    *account = latest;
    Ok(())
}

/// 配额查询，并在查询前确保 Token 有效
/// skip_cache: 是否跳过缓存，单个账号刷新应传 true
pub async fn fetch_quota_with_fresh_token(
    account: &mut Account,
    skip_cache: bool,
) -> crate::error::AppResult<QuotaData> {
    use crate::error::AppError;
    use crate::modules::oauth;

    let mut expected_token = account.token.clone();
    let token = match oauth::ensure_fresh_token(&expected_token).await {
        Ok(t) => t,
        Err(e) => {
            if e.contains("invalid_grant") {
                account.disabled = true;
                account.disabled_at = Some(chrono::Utc::now().timestamp());
                account.disabled_reason = Some(format!("invalid_grant: {}", e));
            }
            account.quota_error = Some(QuotaErrorInfo {
                code: None,
                message: format!("OAuth error: {}", e),
                reason: if e.contains("invalid_grant") {
                    Some("invalid_grant".to_string())
                } else {
                    None
                },
                validation_url: None,
                timestamp: chrono::Utc::now().timestamp(),
            });
            merge_quota_refresh_state(account, &expected_token).await?;
            return Err(AppError::OAuth(e));
        }
    };

    if !same_oauth_credentials(&token, &expected_token) {
        account.token = token;
        merge_quota_refresh_state(account, &expected_token).await?;
        expected_token = account.token.clone();
    }

    let verification_pending = account.quota_error.as_ref().is_some_and(|error| {
        error.reason.as_deref() == Some("VALIDATION_REQUIRED") || error.validation_url.is_some()
    });
    let (metadata, result) = modules::quota::fetch_quota_for_token(
        &account.token, &account.email, skip_cache || verification_pending,
    ).await;
    // loadCodeAssist and the quota endpoints are separate requests. Persist any
    // project data it returned even if fetching model quotas subsequently failed.
    apply_project_metadata(&mut account.token, &metadata);
    match result {
        Ok(payload) => {
            // 配额获取成功，Token 有效
            // 只解除 invalid_grant 类禁用，其他（verification_required / tos_violation / unknown）不解除
            if account.is_invalid_grant_disabled()
                && !payload.quota.is_forbidden
                && (payload.error.is_none() || !payload.quota.models.is_empty())
            {
                modules::logger::log_info(&format!(
                    "账号配额获取成功，自动解除禁用状态: {}",
                    account.email
                ));
                account.clear_disabled();
            }
            let is_stale = payload.quota.quota_summary_stale;
            if let Some(ref err) = payload.error {
                account.quota_error = Some(QuotaErrorInfo {
                    code: err.code,
                    message: err.message.clone(),
                    reason: err.reason.clone(),
                    validation_url: err.validation_url.as_deref().map(|u| {
                        crate::modules::quota::format_google_validation_url(u, &account.email)
                    }),
                    timestamp: chrono::Utc::now().timestamp(),
                });

                if err.reason.as_deref() == Some("VALIDATION_REQUIRED")
                    || err.message.contains("Verify your account")
                {
                    modules::logger::log_warn(&format!(
                        "账号需要重新授权/验证 (VALIDATION_REQUIRED): {}",
                        account.email
                    ));
                    account.disabled_reason = Some("verification_required".to_string());
                } else if err.reason.as_deref() == Some("SUBSCRIPTION_REQUIRED") {
                    modules::logger::log_warn(&format!(
                        "账号需要有效订阅 (SUBSCRIPTION_REQUIRED): {}",
                        account.email
                    ));
                    account.disabled_reason = Some("subscription_required".to_string());
                }
            } else if !is_stale {
                account.quota_error = None;
                // 配额获取成功且无部分错误，且非历史缓存兜底，如果之前是 verification_required / subscription_required，自动解除
                if account.disabled_reason.as_deref() == Some("verification_required")
                    || account.disabled_reason.as_deref() == Some("subscription_required")
                {
                    modules::logger::log_info(&format!(
                        "账号配额获取成功，自动解除状态: email={}, reason={:?}",
                        account.email, account.disabled_reason
                    ));
                    account.disabled_reason = None;
                    if account.disabled {
                        account.disabled = false;
                        account.disabled_at = None;
                    }
                }
            }

            merge_quota_refresh_state(account, &expected_token).await?;
            Ok(payload.quota)
        }
        Err(err) => {
            let err_msg = err.to_string();
            let mut reason: Option<String> = None;
            if err_msg.contains("Verify your account") {
                reason = Some("VALIDATION_REQUIRED".to_string());
                account.disabled_reason = Some("verification_required".to_string());
            } else if err_msg.contains("invalid_grant") {
                reason = Some("invalid_grant".to_string());
            }
            account.quota_error = Some(QuotaErrorInfo {
                code: None,
                message: err_msg,
                reason,
                validation_url: None,
                timestamp: chrono::Utc::now().timestamp(),
            });
            merge_quota_refresh_state(account, &expected_token).await?;
            Err(err)
        }
    }
}

/// 内部切换账号函数（供 WebSocket 调用）
/// 完整流程：Token刷新 + 关闭程序 + 注入 + 重启
pub async fn switch_account_internal(account_id: &str) -> Result<Account, String> {
    modules::logger::log_info("[Switch] 开始切换账号");

    if !modules::config::get_user_config().antigravity_launch_on_switch {
        modules::logger::log_info(
            "[Switch] 切号启动 Antigravity IDE 已关闭，改为仅写入默认账号数据",
        );
        return switch_account_local_no_restart(account_id).await;
    }

    let result = perform_ide_switch(account_id, true, false).await?;
    let IdeSwitchResult {
        account,
        launch_error,
        shared,
        ..
    } = result;
    if let Some(error) = launch_error {
        if shared {
            modules::websocket::broadcast_account_switched(&account.id, &account.email);
            return Err(format!("账号已切换，但启动 Antigravity IDE 失败: {error}"));
        }
        modules::logger::log_warn(&format!("[Switch] Antigravity IDE 启动失败: {error}"));
    }
    Ok(account)
}

fn persist_switch_history(item: modules::antigravity_switch_history::AntigravitySwitchHistoryItem) {
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = modules::antigravity_switch_history::add_history_item(item) {
            modules::logger::log_warn(&format!("保存 Antigravity 切号记录失败: {error}"));
        }
    });
}

fn ensure_antigravity_running_for_no_restart_switch(
    egress_proxy_url: Option<&str>,
) -> Result<bool, String> {
    let default_settings = modules::instance::load_default_settings()?;
    let resolved_pid = modules::process::resolve_antigravity_pid(default_settings.last_pid, None);
    if let Some(pid) = resolved_pid {
        if default_settings.last_pid != Some(pid) {
            let _ = modules::instance::update_default_pid(Some(pid));
        }
        modules::logger::log_info(&format!(
            "[Switch][NoRestart] 检测到 Antigravity IDE 已运行: pid={}",
            pid
        ));
        return Ok(false);
    }

    modules::logger::log_info("[Switch][NoRestart] Antigravity IDE 未运行，尝试自动启动");
    let extra_args = modules::process::parse_extra_args(&default_settings.extra_args);
    let launch_result =
        modules::process::start_antigravity_with_args_proxy("", &extra_args, egress_proxy_url);
    match launch_result {
        Ok(pid) => {
            if let Err(err) = modules::instance::update_default_pid(Some(pid)) {
                modules::logger::log_warn(&format!(
                    "[Switch][NoRestart] 更新默认实例 PID 失败: {}",
                    err
                ));
            }
            modules::logger::log_info(&format!(
                "[Switch][NoRestart] Antigravity IDE 自动启动成功: pid={}",
                pid
            ));
            Ok(true)
        }
        Err(err) => Err(err),
    }
}

pub async fn switch_account_dual_no_restart(
    account_id: &str,
    trigger_type: &str,
    trigger_source: &str,
    reason: &str,
    auto_switch_reason: Option<modules::antigravity_switch_history::AntigravityAutoSwitchReason>,
) -> Result<Account, String> {
    let started = Instant::now();
    let history_id = Uuid::new_v4().to_string();
    let timestamp = chrono::Utc::now().timestamp_millis();
    let trigger_type = if trigger_type.trim().is_empty() {
        "manual".to_string()
    } else {
        trigger_type.trim().to_string()
    };
    let trigger_source = if trigger_source.trim().is_empty() {
        "tools.account.switch".to_string()
    } else {
        trigger_source.trim().to_string()
    };
    let target_email_fallback = load_account(account_id)
        .map(|account| account.email)
        .unwrap_or_else(|_| account_id.to_string());

    let local_started = Instant::now();
    let local_result = perform_ide_switch(account_id, false, true).await;
    let local_duration_ms = local_started.elapsed().as_millis() as u64;

    let (account, _permit) = match local_result {
        Ok(IdeSwitchResult {
            account,
            launch_error,
            shared: true,
            ..
        }) => {
            modules::websocket::broadcast_account_switched(&account.id, &account.email);
            if let Some(error) = launch_error {
                return Err(format!("账号已切换，但启动 Antigravity IDE 失败: {error}"));
            }
            return Ok(account);
        }
        Ok(result) => (result.account, result.permit),
        Err(error) => {
            persist_switch_history(
                modules::antigravity_switch_history::AntigravitySwitchHistoryItem {
                    id: history_id,
                    timestamp,
                    account_id: account_id.to_string(),
                    target_email: target_email_fallback,
                    trigger_type: trigger_type.clone(),
                    trigger_source: trigger_source.clone(),
                    local_ok: false,
                    seamless_ok: false,
                    success: false,
                    local_duration_ms,
                    seamless_duration_ms: None,
                    total_duration_ms: started.elapsed().as_millis() as u64,
                    error_stage: Some("local".to_string()),
                    error_code: None,
                    error_message: Some(error.clone()),
                    seamless_effective_mode: None,
                    seamless_from_email: None,
                    seamless_to_email: None,
                    seamless_execution_id: None,
                    seamless_finished_at: None,
                    auto_switch_reason: auto_switch_reason.clone(),
                },
            );
            return Err(error);
        }
    };

    let egress_proxy_url = modules::antigravity_proxy::launch_url(&account.id).await?;
    let was_started =
        match ensure_antigravity_running_for_no_restart_switch(egress_proxy_url.as_deref())
        {
        Ok(started_now) => started_now,
        Err(error) => {
            modules::websocket::broadcast_account_switched(&account.id, &account.email);
            persist_switch_history(
                modules::antigravity_switch_history::AntigravitySwitchHistoryItem {
                    id: history_id,
                    timestamp,
                    account_id: account.id.clone(),
                    target_email: account.email.clone(),
                    trigger_type: trigger_type.clone(),
                    trigger_source: trigger_source.clone(),
                    local_ok: true,
                    seamless_ok: false,
                    success: false,
                    local_duration_ms,
                    seamless_duration_ms: None,
                    total_duration_ms: started.elapsed().as_millis() as u64,
                    error_stage: Some("client_start".to_string()),
                    error_code: None,
                    error_message: Some(error.clone()),
                    seamless_effective_mode: None,
                    seamless_from_email: None,
                    seamless_to_email: None,
                    seamless_execution_id: None,
                    seamless_finished_at: None,
                    auto_switch_reason: auto_switch_reason.clone(),
                },
            );
            if error.starts_with("APP_PATH_NOT_FOUND:") {
                return Err(error);
            }
            return Err(format!("本地切换已完成，但客户端启动失败: {}", error));
        }
    };

    let wait_timeout_ms = if was_started { 12_000 } else { 1_500 };
    if let Err(wait_error) = modules::websocket::wait_for_connected_clients(wait_timeout_ms).await {
        modules::logger::log_warn(&format!(
            "[Switch][NoRestart] 扩展连接等待结束: {}",
            wait_error
        ));
    }

    let seamless_started = Instant::now();
    let seamless_result = modules::websocket::request_plugin_switch_account(
        &account.email,
        "seamless",
        &trigger_type,
        &trigger_source,
        reason,
        12_000,
    )
    .await;
    let seamless_duration_ms = seamless_started.elapsed().as_millis() as u64;

    match seamless_result {
        Ok(response) if response.success => {
            modules::websocket::broadcast_account_switched(&account.id, &account.email);
            persist_switch_history(
                modules::antigravity_switch_history::AntigravitySwitchHistoryItem {
                    id: history_id,
                    timestamp,
                    account_id: account.id.clone(),
                    target_email: account.email.clone(),
                    trigger_type: trigger_type.clone(),
                    trigger_source: trigger_source.clone(),
                    local_ok: true,
                    seamless_ok: true,
                    success: true,
                    local_duration_ms,
                    seamless_duration_ms: Some(seamless_duration_ms),
                    total_duration_ms: started.elapsed().as_millis() as u64,
                    error_stage: None,
                    error_code: None,
                    error_message: None,
                    seamless_effective_mode: Some(response.effective_mode),
                    seamless_from_email: response.from_email,
                    seamless_to_email: Some(response.to_email),
                    seamless_execution_id: Some(response.execution_id),
                    seamless_finished_at: Some(response.finished_at),
                    auto_switch_reason: auto_switch_reason.clone(),
                },
            );
            Ok(account)
        }
        Ok(response) => {
            modules::websocket::broadcast_account_switched(&account.id, &account.email);
            persist_switch_history(
                modules::antigravity_switch_history::AntigravitySwitchHistoryItem {
                    id: history_id,
                    timestamp,
                    account_id: account.id.clone(),
                    target_email: account.email.clone(),
                    trigger_type: trigger_type.clone(),
                    trigger_source: trigger_source.clone(),
                    local_ok: true,
                    seamless_ok: false,
                    success: false,
                    local_duration_ms,
                    seamless_duration_ms: Some(seamless_duration_ms),
                    total_duration_ms: started.elapsed().as_millis() as u64,
                    error_stage: Some("seamless".to_string()),
                    error_code: response.error_code.clone(),
                    error_message: response.error_message.clone(),
                    seamless_effective_mode: Some(response.effective_mode),
                    seamless_from_email: response.from_email,
                    seamless_to_email: Some(response.to_email),
                    seamless_execution_id: Some(response.execution_id),
                    seamless_finished_at: Some(response.finished_at),
                    auto_switch_reason: auto_switch_reason.clone(),
                },
            );
            Err(format!(
                "本地切换已完成，但扩展无感切号失败: {}",
                response
                    .error_message
                    .unwrap_or_else(|| "扩展未返回具体原因".to_string())
            ))
        }
        Err(error) => {
            modules::websocket::broadcast_account_switched(&account.id, &account.email);
            persist_switch_history(
                modules::antigravity_switch_history::AntigravitySwitchHistoryItem {
                    id: history_id,
                    timestamp,
                    account_id: account.id.clone(),
                    target_email: account.email.clone(),
                    trigger_type,
                    trigger_source,
                    local_ok: true,
                    seamless_ok: false,
                    success: false,
                    local_duration_ms,
                    seamless_duration_ms: Some(seamless_duration_ms),
                    total_duration_ms: started.elapsed().as_millis() as u64,
                    error_stage: Some("seamless".to_string()),
                    error_code: None,
                    error_message: Some(error.clone()),
                    seamless_effective_mode: None,
                    seamless_from_email: None,
                    seamless_to_email: None,
                    seamless_execution_id: None,
                    seamless_finished_at: None,
                    auto_switch_reason,
                },
            );
            Err(format!("本地切换已完成，但扩展无感切号失败: {}", error))
        }
    }
}

/// A running process keeps the entry inherited at startup. A seamless account
/// switch cannot safely adopt another account's managed route without a restart.
fn antigravity_proxy_restart_required(
    current_id: Option<&str>,
    target_id: &str,
    current_managed: bool,
    target_managed: bool,
) -> bool {
    current_id != Some(target_id) && (current_managed || target_managed)
}

pub(crate) async fn ensure_antigravity_proxy_no_restart_switch(
    target_id: &str,
) -> Result<(), String> {
    let current_id = tokio::task::spawn_blocking(get_current_account_id)
        .await
        .map_err(|error| error.to_string())??;
    if current_id.as_deref() == Some(target_id) {
        return Ok(());
    }
    let target_managed = modules::antigravity_proxy::has_managed_binding(target_id).await?;
    let current_managed = match current_id.as_deref() {
        Some(id) => modules::antigravity_proxy::has_managed_binding(id).await?,
        None => false,
    };
    if antigravity_proxy_restart_required(current_id.as_deref(), target_id, current_managed, target_managed) {
        return Err("ANTIGRAVITY_PROXY_RESTART_REQUIRED".into());
    }
    Ok(())
}

#[cfg(test)]
mod antigravity_proxy_switch_tests {
    use super::antigravity_proxy_restart_required;

    #[test]
    fn managed_routes_require_restart_only_when_account_changes() {
        assert!(!antigravity_proxy_restart_required(Some("same"), "same", true, true));
        assert!(!antigravity_proxy_restart_required(Some("old"), "new", false, false));
        assert!(antigravity_proxy_restart_required(Some("old"), "new", true, false));
        assert!(antigravity_proxy_restart_required(Some("old"), "new", false, true));
        assert!(antigravity_proxy_restart_required(None, "new", false, true));
        assert!(!antigravity_proxy_restart_required(None, "new", false, false));
    }
}

/// 本地切号（不关闭/不重启 Antigravity IDE）
pub async fn switch_account_local_no_restart(account_id: &str) -> Result<Account, String> {
    switch_account_ide(account_id, false)
        .await
        .map(|(account, _)| account)
}

pub async fn switch_account_ide(
    account_id: &str,
    launch: bool,
) -> Result<(Account, Option<String>), String> {
    perform_ide_switch(account_id, launch, false)
        .await
        .map(|result| (result.account, result.launch_error))
}

struct IdeSwitchResult {
    account: Account,
    launch_error: Option<String>,
    permit: tokio::sync::OwnedSemaphorePermit,
    shared: bool,
}

async fn perform_ide_switch(
    account_id: &str,
    launch: bool,
    dual_no_restart: bool,
) -> Result<IdeSwitchResult, String> {
    let permit = try_begin_antigravity_switch(&ANTIGRAVITY_SWITCH_GATE)?;
    if !launch {
        ensure_antigravity_proxy_no_restart_switch(account_id).await?;
    }
    // Prepare the account route before initialization can launch a client, or any
    // credentials are injected. Never block_on an async engine from this worker.
    let egress_proxy_url = modules::antigravity_proxy::launch_url(account_id).await?;
    let initialization_proxy_url = egress_proxy_url.clone();
    let (local_profile, initialization) = tokio::task::spawn_blocking(move || {
        if crate::commands::system::antigravity_ide_uses_shared_credentials() {
            return Ok((None, None));
        }
        let profile = modules::instance::get_default_user_data_dir()?;
        let initialization = if launch {
            let settings = modules::instance::load_default_settings()?;
            modules::client_initialization::prepare(
                "antigravity_ide", "__default__",
                || modules::client_initialization::state_db_ready(&profile),
                || {
                    if modules::process::resolve_antigravity_pid(settings.last_pid, None).is_none() {
                        let args = modules::process::parse_extra_args(&settings.extra_args);
                        modules::process::start_antigravity_with_args_proxy(
                            "", &args, initialization_proxy_url.as_deref(),
                        )?;
                    }
                    Ok(())
                },
            )?
        } else {
            modules::instance::require_ide_switch_database(&profile, None)?;
            None
        };
        Ok::<_, String>((Some(profile), initialization))
    })
    .await
    .map_err(|error| error.to_string())??;
    let account = tokio::time::timeout(
        std::time::Duration::from_secs(60),
        prepare_account_for_injection(account_id),
    )
    .await
    .map_err(|_| "ANTIGRAVITY_SWITCH_PREPARATION_TIMEOUT".to_string())??;

    tokio::task::spawn_blocking(move || {
        let _initialization = initialization;
        let Some(default_dir) = local_profile else {
            let (account, launch_error) = modules::antigravity_shared_switch::switch(
                &account,
                modules::antigravity_shared_switch::SwitchTarget::Ide,
                launch || dual_no_restart,
                true,
                egress_proxy_url.as_deref(),
            )?;
            return Ok(IdeSwitchResult {
                account,
                launch_error,
                permit,
                shared: true,
            });
        };
        if launch {
            modules::process::ensure_antigravity_launch_path_configured()?;
            let default_dir_str = default_dir.to_string_lossy().into_owned();
            modules::process::close_antigravity_instances(
                &[default_dir_str],
                20,
                modules::process::AntigravityCloseMode::Restart,
            )?;
            let _ = modules::instance::update_default_pid(None);
        }
        modules::instance::inject_account_to_profile_with_account(&default_dir, &account)?;
        for target_dir in modules::instance::get_all_antigravity_user_data_dirs() {
            if target_dir != default_dir {
                if let Err(error) =
                    modules::instance::inject_account_to_profile_with_account(&target_dir, &account)
                {
                    modules::logger::log_warn(&format!(
                        "[Switch] 注入目录 {} 失败: {error}",
                        target_dir.display()
                    ));
                }
            }
        }

        let account = commit_switched_account(&account.id)
            .map_err(|error| format!("ANTIGRAVITY_SWITCH_STATE_SAVE_FAILED: {error}"))?;
        if let Err(error) = modules::instance::update_default_settings(
            Some(Some(account.id.clone())),
            None,
            Some(false),
        ) {
            modules::logger::log_warn(&format!("[Switch] 更新默认实例绑定账号失败: {error}"));
        }

        let launch_error = if launch {
            let result = modules::instance::load_default_settings().and_then(|settings| {
                let args = modules::process::parse_extra_args(&settings.extra_args);
                modules::process::start_antigravity_with_args_proxy("", &args, egress_proxy_url.as_deref())
            });
            match result {
                Ok(pid) => {
                    if let Err(error) = modules::instance::update_default_pid(Some(pid)) {
                        modules::logger::log_warn(&format!("[Switch] 更新 IDE PID 失败: {error}"));
                    }
                    None
                }
                Err(error) => Some(error),
            }
        } else {
            None
        };
        Ok(IdeSwitchResult {
            account,
            launch_error,
            permit,
            shared: false,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

pub(crate) fn commit_switched_account(account_id: &str) -> Result<Account, String> {
    let _lock = lock_account_index()?;
    let mut index = load_account_index_locked()?;
    if !index.accounts.iter().any(|account| account.id == account_id) {
        return Err(format!("找不到账号 ID: {account_id}"));
    }
    let mut account = load_account(account_id)?;
    account.update_last_used();
    account.last_switched_at = Some(account.last_used);
    save_account(&account)?;
    index.current_account_id = Some(account_id.to_string());
    save_account_index_locked(&index)?;
    let _ = save_current_account_file(&account.email);
    Ok(account)
}

/// 准备账号注入：确保 Token 新鲜并补齐必要元数据后落盘
pub async fn prepare_account_for_injection(account_id: &str) -> Result<Account, String> {
    let account_id = account_id.to_owned();
    let mut account = {
        let account_id = account_id.clone();
        tokio::task::spawn_blocking(move || load_account(&account_id))
            .await
            .map_err(|error| error.to_string())??
    };
    let original_token = account.token.clone();
    let fresh_token = modules::oauth::ensure_fresh_token(&original_token)
        .await
        .map_err(|e| format!("Token 刷新失败: {}", e))?;
    let refreshed = !same_oauth_credentials(&fresh_token, &original_token)
        || fresh_token.granted_scopes != original_token.granted_scopes;
    account.token = fresh_token;
    if account.token.lacks_aicode_scope() {
        modules::logger::log_warn(&format!(
            "[Account] 账号 {} 的 refresh_token 缺少 https://www.googleapis.com/auth/aicode 权限，Antigravity 2.35+ 桌面端启动后可能会自动登出，请使用 OAuth 重新授权该账号",
            account.email
        ));
    }
    let mut token_changed = refreshed;

    // 全链路确保 is_gcp_tos 与 project_id 已被探测和沉淀
    let needs_probe = account.token.is_gcp_tos.is_none()
        || (account.token.is_gcp_tos == Some(true) && account.token.project_id.is_none());
    if needs_probe {
        modules::logger::log_info(&format!(
            "[Account] 准备注入时发现缺少 GCP ToS 或 ProjectId 元数据，执行自动探测: {}",
            account.email
        ));
        let meta =
            modules::quota::fetch_project_metadata_for_token(&account.token, &account.email).await;
        token_changed |= apply_project_metadata(&mut account.token, &meta);
    }

    tokio::task::spawn_blocking(move || {
        let _lock = lock_account_index()?;
        let mut latest = load_account(&account_id)?;
        if latest.storage_generation != account.storage_generation {
            return Err(QUOTA_REFRESH_ACCOUNT_REIMPORTED.to_string());
        }
        if token_changed && same_oauth_credentials(&latest.token, &original_token) {
            if refreshed {
                latest.token.access_token = account.token.access_token;
                latest.token.refresh_token = account.token.refresh_token;
                latest.token.expires_in = account.token.expires_in;
                latest.token.expiry_timestamp = account.token.expiry_timestamp;
                latest.token.oauth_client_key = account.token.oauth_client_key;
                latest.token.id_token = account.token.id_token;
                latest.token.granted_scopes = account.token.granted_scopes;
            }
            if latest.token.project_id == original_token.project_id {
                latest.token.project_id = account.token.project_id;
            }
            if latest.token.is_gcp_tos == original_token.is_gcp_tos {
                latest.token.is_gcp_tos = account.token.is_gcp_tos;
            }
            save_account(&latest)?;
        }
        Ok(latest)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn apply_project_metadata(
    token: &mut TokenData,
    metadata: &modules::quota::ProjectMetadataResult,
) -> bool {
    let mut changed = false;
    if let Some(project_id) = metadata.project_id.as_deref().map(str::trim) {
        if !project_id.is_empty()
            && project_id != "aicode-consumers"
            && token.project_id.as_deref() != Some(project_id)
        {
            token.project_id = Some(project_id.to_owned());
            changed = true;
        }
    }
    if let Some(is_gcp_tos) = metadata.is_gcp_tos {
        if token.is_gcp_tos != Some(is_gcp_tos) {
            token.is_gcp_tos = Some(is_gcp_tos);
            changed = true;
        }
    }
    changed
}

#[cfg(test)]
mod note_tests {
    use super::*;
    use std::fs;

    #[test]
    fn missing_project_metadata_keeps_saved_values() {
        let mut token = TokenData::new(
            "access".into(),
            "refresh".into(),
            3600,
            None,
            Some("saved-project".into()),
            None,
        );
        token.is_gcp_tos = Some(true);
        let mut metadata = modules::quota::ProjectMetadataResult {
            project_id: None,
            subscription_tier: None,
            credits: vec![],
            is_gcp_tos: None,
        };

        assert!(!apply_project_metadata(&mut token, &metadata));
        assert_eq!(token.project_id.as_deref(), Some("saved-project"));
        assert_eq!(token.is_gcp_tos, Some(true));

        metadata.project_id = Some(" new-project ".into());
        metadata.is_gcp_tos = Some(false);
        assert!(apply_project_metadata(&mut token, &metadata));
        assert_eq!(token.project_id.as_deref(), Some("new-project"));
        assert_eq!(token.is_gcp_tos, Some(false));
    }

    #[test]
    fn account_note_fields_roundtrip_encrypted_and_clear() {
        let _lock = crate::modules::test_support::env_lock()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let data_dir = std::env::temp_dir().join(format!(
            "antigravity-account-note-test-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&data_dir);
        fs::create_dir_all(&data_dir).expect("create test data dir");
        std::env::set_var("COCKPIT_TOOLS_TEST_DATA_DIR", &data_dir);

        let token = TokenData::new(
            "access-token".to_string(),
            "refresh-token".to_string(),
            3600,
            Some("note@example.com".to_string()),
            None,
            None,
        );
        let mut account = Account::new(
            "note-account".to_string(),
            "note@example.com".to_string(),
            token,
        );
        account.notes = Some("Main account".to_string());
        account.two_factor_secret = Some("JBSWY3DPEHPK3PXP".to_string());
        account.account_password = Some("password-1".to_string());
        account.phone_number = Some("13800000000".to_string());
        account.mail_url = Some("https://mail.example.test/inbox".to_string());
        account.aux_email = Some("backup@example.test".to_string());
        save_new_account(&account).expect("save encrypted account");

        let account_path = get_accounts_dir()
            .expect("account dir")
            .join("note-account.json");
        let stored = fs::read_to_string(&account_path).expect("read stored account");
        assert!(stored.contains("AES-256-GCM"));
        assert!(!stored.contains("password-1"));
        assert!(!stored.contains("JBSWY3DPEHPK3PXP"));

        let loaded = load_account("note-account").expect("load account");
        assert_eq!(loaded.notes.as_deref(), Some("Main account"));
        assert_eq!(loaded.account_password.as_deref(), Some("password-1"));
        assert_eq!(loaded.phone_number.as_deref(), Some("13800000000"));
        assert_eq!(loaded.aux_email.as_deref(), Some("backup@example.test"));

        let cleared = update_account_note(
            "note-account",
            AccountNoteUpdate {
                note: Some(" ".to_string()),
                two_factor_secret: Some(String::new()),
                account_password: Some(String::new()),
                phone_number: Some(String::new()),
                mail_url: Some(String::new()),
                aux_email: Some(String::new()),
            },
        )
        .expect("clear account note");
        assert!(cleared.notes.is_none());
        assert!(cleared.two_factor_secret.is_none());
        assert!(cleared.account_password.is_none());
        assert!(cleared.phone_number.is_none());
        assert!(cleared.mail_url.is_none());
        assert!(cleared.aux_email.is_none());

        std::env::remove_var("COCKPIT_TOOLS_TEST_DATA_DIR");
        let _ = fs::remove_dir_all(&data_dir);
    }

    #[test]
    fn pending_oauth_account_is_reused_and_keeps_sensitive_notes() {
        let _lock = crate::modules::test_support::env_lock()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let data_dir = std::env::temp_dir().join(format!(
            "antigravity-pending-oauth-test-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&data_dir);
        fs::create_dir_all(&data_dir).expect("create test data dir");
        std::env::set_var("COCKPIT_TOOLS_TEST_DATA_DIR", &data_dir);

        let pending = create_pending_oauth_account(
            "pending@example.com".to_string(),
            AccountNoteUpdate {
                note: Some("delivery note".to_string()),
                two_factor_secret: Some("JBSWY3DPEHPK3PXP".to_string()),
                account_password: Some("password-1".to_string()),
                phone_number: Some("13800000000".to_string()),
                mail_url: Some("https://mail.example.test/inbox".to_string()),
                aux_email: Some("backup@example.test".to_string()),
            },
        )
        .expect("create pending account");
        assert!(pending.pending_oauth);
        assert!(pending.token.refresh_token.is_empty());

        let token = TokenData::new(
            "access-token".to_string(),
            "refresh-token".to_string(),
            3600,
            Some("pending@example.com".to_string()),
            None,
            None,
        );
        let authorized = upsert_account(
            "pending@example.com".to_string(),
            Some("Pending User".to_string()),
            token,
        )
        .expect("authorize pending account");

        assert_eq!(authorized.id, pending.id);
        assert!(!authorized.pending_oauth);
        assert_eq!(authorized.notes.as_deref(), Some("delivery note"));
        assert_eq!(authorized.account_password.as_deref(), Some("password-1"));
        assert_eq!(
            authorized.two_factor_secret.as_deref(),
            Some("JBSWY3DPEHPK3PXP")
        );
        assert_eq!(authorized.phone_number.as_deref(), Some("13800000000"));
        assert_eq!(
            authorized.mail_url.as_deref(),
            Some("https://mail.example.test/inbox")
        );
        assert_eq!(authorized.aux_email.as_deref(), Some("backup@example.test"));

        std::env::remove_var("COCKPIT_TOOLS_TEST_DATA_DIR");
        let _ = fs::remove_dir_all(&data_dir);
    }

    #[test]
    fn pending_oauth_recovers_missing_details_without_overwriting_corrupt_records() {
        let _lock = crate::modules::test_support::env_lock()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let data_dir = std::env::temp_dir().join(format!(
            "antigravity-pending-missing-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::env::set_var("COCKPIT_TOOLS_TEST_DATA_DIR", &data_dir);
        let email = "missing@example.test";
        let pending = create_pending_oauth_account(email.into(), AccountNoteUpdate::default())
            .expect("create pending account");
        let detail = get_accounts_dir().unwrap().join(format!("{}.json", pending.id));

        fs::remove_file(&detail).unwrap();
        let recreated = create_pending_oauth_account(email.into(), AccountNoteUpdate::default())
            .expect("recreate the missing pending account");
        assert_eq!(recreated.id, pending.id);
        assert_eq!(recreated.created_at, pending.created_at);

        let token = TokenData::new("access".into(), "refresh".into(), 3600, None, None, None);
        fs::remove_file(&detail).unwrap();
        let authorized = upsert_account(email.into(), None, token.clone()).unwrap();
        assert_eq!(authorized.id, pending.id);
        assert!(!authorized.pending_oauth);
        assert_eq!(load_account_index().unwrap().accounts.len(), 1);

        fs::write(&detail, "invalid json").unwrap();
        assert!(create_pending_oauth_account(email.into(), AccountNoteUpdate::default()).is_err());
        assert!(upsert_account(email.into(), None, token).is_err());
        assert_eq!(fs::read_to_string(detail).unwrap(), "invalid json");
        std::env::remove_var("COCKPIT_TOOLS_TEST_DATA_DIR");
        let _ = fs::remove_dir_all(&data_dir);
    }

    #[test]
    fn reimport_same_email_updates_existing_account_and_does_not_duplicate() {
        let _lock = crate::modules::test_support::env_lock()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let data_dir = std::env::temp_dir().join(format!(
            "antigravity-reimport-test-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&data_dir);
        fs::create_dir_all(&data_dir).expect("create test data dir");
        std::env::set_var("COCKPIT_TOOLS_TEST_DATA_DIR", &data_dir);

        let token1 = TokenData::new(
            "access-token-1".to_string(),
            "refresh-token-1".to_string(),
            3600,
            Some("user@example.com".to_string()),
            Some("proj-1".to_string()),
            Some("session-1".to_string()),
        );
        let first = upsert_account(
            "user@example.com".to_string(),
            Some("Original Name".to_string()),
            token1,
        )
        .expect("first add");
        assert_eq!(load_account_index().unwrap().accounts.len(), 1);

        // 重新导入同一邮箱：新 refresh_token，无 project_id，无 session_id，邮箱大小写不同
        let token2 = TokenData::new(
            "access-token-2".to_string(),
            "refresh-token-2".to_string(),
            3600,
            Some("User@Example.com".to_string()),
            None,
            None,
        );
        let second =
            upsert_account("User@Example.com".to_string(), None, token2).expect("second upsert");

        // 验证：ID 必须保持一致，卡片数量不能增加
        assert_eq!(second.id, first.id);
        let index = load_account_index().unwrap();
        assert_eq!(index.accounts.len(), 1);

        // 验证：token 已被更新，老授权被覆盖
        let loaded = load_account(&first.id).expect("load updated account");
        assert_eq!(loaded.token.refresh_token, "refresh-token-2");
        assert_eq!(loaded.token.access_token, "access-token-2");
        // 验证：老账号原有的 project_id 和 session_id 被继承保留，原有名称保留
        assert_eq!(loaded.token.project_id.as_deref(), Some("proj-1"));
        assert_eq!(loaded.token.session_id.as_deref(), Some("session-1"));
        assert_eq!(loaded.name.as_deref(), Some("Original Name"));

        std::env::remove_var("COCKPIT_TOOLS_TEST_DATA_DIR");
        let _ = fs::remove_dir_all(&data_dir);
    }
}

#[cfg(test)]
#[path = "account_id_regression_tests.rs"]
mod account_id_regression_tests;

#[cfg(test)]
#[path = "account_storage_regression_tests.rs"]
mod account_storage_regression_tests;

#[cfg(test)]
mod new_antigravity_model_tests {
    use super::*;

    #[test]
    fn carbon_and_shared_gemini_quota_windows_stay_separate() {
        let mut account = Account::new(
            "carbon-fixture".into(),
            "fixture@example.test".into(),
            TokenData::new("access".into(), "refresh".into(), 3600, None, None, None),
        );
        let mut quota = QuotaData::new();
        quota.add_model("gemini-carbon-wtu-weekly".into(), None, 21, String::new());
        quota.add_model("gemini-4-hydrogen-high".into(), None, 39, String::new());
        account.quota = Some(quota);
        let groups = collect_group_quotas(&account, &default_auto_switch_groups());
        let carbon = groups.iter().find(|group| group.id == "g4_carbon").unwrap();
        let flash = groups.iter().find(|group| group.id == "g3_flash").unwrap();
        assert_eq!(carbon.weekly, Some(21));
        assert_eq!(flash.weekly, None);
        assert_eq!(flash.model_average, Some(39));
    }

    #[test]
    fn antigravity_quota_windows_trigger_switch_and_filter_candidates() {
        let account = |id: &str, windows: &[(&str, i32)], stale| {
            let mut account = Account::new(
                id.into(), "fixture@example.test".into(),
                TokenData::new("access".into(), "refresh".into(), 3600, None, None, None),
            );
            let mut quota = QuotaData::new();
            quota.quota_summary_stale = stale;
            for (name, percentage) in windows {
                quota.add_model((*name).into(), None, *percentage, String::new());
            }
            account.quota = Some(quota);
            account
        };
        let groups = default_auto_switch_groups();
        let current = account("current", &[("gemini:5h", 78), ("gemini-weekly", 0)], false);
        let reported = collect_group_quotas(&current, &groups);
        let groups = reported_auto_switch_groups(AUTO_SWITCH_SCOPE_ANY_GROUP, groups, &reported);
        let groups = AutoSwitchGroups::Legacy(groups);
        let trigger = evaluate_auto_switch_trigger(&current, 0, AUTO_SWITCH_SCOPE_ANY_GROUP, &groups, false, 0, None).unwrap();
        assert_eq!(trigger.hit_groups.len(), 2);
        assert!(trigger.hit_groups.iter().all(|group| group.percentage == 0));

        let ready = account("ready", &[("gemini-5h", 80), ("gemini:weekly", 57), ("3p-5h", 0)], false);
        assert!(can_be_auto_switch_candidate(&ready, "current", 0, &groups, false, 0, None));
        for rejected in [
            account("exhausted", &[("gemini-weekly", 0)], false),
            account("stale", &[("gemini-weekly", 90)], true),
            account("other-pool", &[("gemini-carbon-wtu-weekly", 90)], false),
            account("legacy-argon-pool", &[("gemini-argon-wtu-weekly", 90)], false),
        ] {
            assert!(!can_be_auto_switch_candidate(&rejected, "current", 0, &groups, false, 0, None));
        }

        let legacy = account("legacy", &[("gemini-3.1-pro-high", 85), ("gemini-3-flash", 67)], true);
        assert!(can_be_auto_switch_candidate(&legacy, "current", 0, &groups, false, 0, None));
        let stale_current = account("current", &[("gemini-weekly", 0), ("gemini-3.1-pro-high", 81)], true);
        assert!(evaluate_auto_switch_trigger(&stale_current, 0, AUTO_SWITCH_SCOPE_ANY_GROUP, &groups, false, 0, None).is_none());
    }

    #[test]
    fn antigravity_split_window_thresholds_apply_per_window() {
        let account = |id: &str, windows: &[(&str, i32)]| {
            let mut account = Account::new(
                id.into(), "fixture@example.test".into(),
                TokenData::new("access".into(), "refresh".into(), 3600, None, None, None),
            );
            let mut quota = QuotaData::new();
            for (name, percentage) in windows {
                quota.add_model((*name).into(), None, *percentage, String::new());
            }
            account.quota = Some(quota);
            account
        };
        let groups = AutoSwitchGroups::Legacy(default_auto_switch_groups()
            .into_iter()
            .filter(|group| group.id == "g3_flash")
            .collect());
        let split = Some(AutoSwitchWindowThresholds { five_hour: 30, weekly: 5 });
        let scope = AUTO_SWITCH_SCOPE_SELECTED_GROUPS;

        // 5h 低于 5h 阈值即触发，即使周额度充足
        let low_5h = account("current", &[("gemini-5h", 25), ("gemini-weekly", 90)]);
        let trigger = evaluate_auto_switch_trigger(&low_5h, 0, scope, &groups, false, 0, split).unwrap();
        assert_eq!(trigger.hit_groups[0].percentage, 25);
        // 单阈值模式（threshold=10）下同一账号不触发
        assert!(evaluate_auto_switch_trigger(&low_5h, 10, scope, &groups, false, 0, None).is_none());

        // 周额度 8% 高于周阈值 5%，5h 充足：不触发
        let ok = account("current", &[("gemini-5h", 80), ("gemini-weekly", 8)]);
        assert!(evaluate_auto_switch_trigger(&ok, 0, scope, &groups, false, 0, split).is_none());
        let low_weekly = account("current", &[("gemini-5h", 80), ("gemini-weekly", 4)]);
        assert!(evaluate_auto_switch_trigger(&low_weekly, 0, scope, &groups, false, 0, split).is_some());

        // 候选账号需各窗口都满足各自阈值
        assert!(can_be_auto_switch_candidate(&ok, "x", 0, &groups, false, 0, split));
        assert!(!can_be_auto_switch_candidate(&low_5h, "x", 0, &groups, false, 0, split));
        let exhausted_weekly = account("c", &[("gemini-5h", 100), ("gemini-weekly", 0)]);
        assert!(!can_be_auto_switch_candidate(&exhausted_weekly, "x", 0, &groups, false, 0, split));
    }

    #[test]
    fn new_default_families_do_not_block_legacy_auto_switch_candidates() {
        let reported = vec![AutoSwitchGroupQuota {
            id: "claude_45".into(),
            name: "Claude".into(),
            percentage: 10,
            ..Default::default()
        }];
        let groups = reported_auto_switch_groups(
            AUTO_SWITCH_SCOPE_ANY_GROUP,
            default_auto_switch_groups(),
            &reported,
        );
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].id, "claude_45");
        let explicit = reported_auto_switch_groups(
            AUTO_SWITCH_SCOPE_SELECTED_GROUPS,
            default_auto_switch_groups(),
            &reported,
        );
        assert!(explicit.iter().any(|group| group.id == "g4_carbon"));
        assert!(!explicit.iter().any(|group| group.id == "g4_argon"));
    }

    #[test]
    fn new_groups_keep_legacy_models_and_separate_new_versions() {
        let groups = default_auto_switch_groups();
        assert!(groups.iter().any(|group| group.id == "g3_pro"));
        let carbon = groups.iter().find(|group| group.id == "g4_carbon").unwrap();
        assert!(carbon.models.contains(&"gemini-4-carbon-high".into()));
        assert_eq!(
            normalize_model_for_group_match("gemini-4-carbon-high"),
            "gemini-4-carbon"
        );
        assert!(!groups.iter().any(|group| group.id == "g4_argon"));
        assert_eq!(
            normalize_model_for_group_match("gemini-4-argon-high"),
            "gemini-4-argon"
        );
        assert_ne!(
            normalize_model_for_group_match("claude-sonnet-4-6"),
            normalize_model_for_group_match("claude-sonnet-5-5-high")
        );
        let flash = groups.iter().find(|group| group.id == "g3_flash").unwrap();
        assert!(flash.models.contains(&"gemini-4-hydrogen-xhigh".into()));
        assert_eq!(
            normalize_model_for_group_match("gemini-4-hydrogen-xhigh"),
            "gemini-4-hydrogen"
        );
        assert_ne!(
            normalize_model_for_group_match("gemini-3-flash"),
            normalize_model_for_group_match("gemini-3.8-flash-high")
        );
        assert_ne!(
            normalize_model_for_group_match("gemini-3.8-flash-high"),
            normalize_model_for_group_match("gemini-4-hydrogen-xhigh")
        );
    }
}

#[cfg(test)]
mod quota_alert_label_tests {
    use super::quota_alert_platform_label;

    /// Both Qoder realms raise alerts now; before this arm existed the title fell
    /// through to "Antigravity IDE" in the OS notification.
    #[test]
    fn qoder_realms_are_not_labelled_as_antigravity() {
        assert_eq!(quota_alert_platform_label("qoder"), "Qoder");
        assert_eq!(quota_alert_platform_label("qoder_cn"), "Qoder CN");
        assert_eq!(quota_alert_platform_label("antigravity"), "Antigravity IDE");
        // Only the unknown case may fall back to the default platform.
        assert_eq!(quota_alert_platform_label("qoder-typo"), "Antigravity IDE");
    }
}
