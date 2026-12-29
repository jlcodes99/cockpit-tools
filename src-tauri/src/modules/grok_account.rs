use crate::models::grok::{
    GrokAccount, GrokAccountIndex, GrokAccountView, GrokAuthMode, GrokOAuthCompletePayload, GrokQuota,
};
use crate::modules::{account, config, grok_oauth, i18n, logger, provider_current_state};
use chrono::{DateTime, Utc};
use reqwest::header::{ACCEPT, AUTHORIZATION, USER_AGENT};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use toml_edit::{table, value, Document};
use uuid::Uuid;

#[path = "grok_account_quota.rs"]
mod quota;
use quota::{quota_from_payload, user_payload, user_subscription};

const CURSOR_SESSION: &str = "cursor::session";
const INDEX_FILE: &str = "grok_accounts.json";
const ACCOUNTS_DIR: &str = "grok_accounts";
const PROFILES_DIR: &str = "grok_profiles";
const DEFAULT_HOME_DIR: &str = ".grok";
const AUTH_FILE: &str = "auth.json";
const CONFIG_FILE: &str = "config.toml";
const COCKPIT_API_MODEL_PROFILE: &str = "cockpit-api";
const BILLING_URL: &str = "https://cli-chat-proxy.grok.com/v1/billing?format=credits";
const CLI_USER_URL: &str = "https://cli-chat-proxy.grok.com/v1/user?include=subscription";
const SUBSCRIPTIONS_URL: &str = "https://grok.com/rest/subscriptions";
const TASK_USAGE_URL: &str = "https://grok.com/rest/tasks/usage";
/// billing / user / task_usage 传输层瞬时失败（SSL EOF、断连、超时）重试次数
const TRANSPORT_MAX_ATTEMPTS: usize = 3;
const FILE_LOCK_TIMEOUT: Duration = Duration::from_secs(5);

static ACCOUNT_LOCK: std::sync::LazyLock<Mutex<()>> = std::sync::LazyLock::new(|| Mutex::new(()));
static TOKEN_LOCKS: std::sync::LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
static QUOTA_ALERT_LAST_SENT: std::sync::LazyLock<Mutex<HashMap<String, i64>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
const QUOTA_ALERT_COOLDOWN_SECONDS: i64 = 6 * 60 * 60;

struct SecretFileLock {
    path: PathBuf,
}

impl Drop for SecretFileLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn now_ts() -> i64 {
    Utc::now().timestamp()
}

fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

fn normalize_text(value: Option<&str>) -> Option<String> {
    value.and_then(|value| {
        let value = value.trim();
        (!value.is_empty()).then(|| value.to_string())
    })
}

fn normalize_api_base_url(value: Option<&str>) -> Result<Option<String>, String> {
    let Some(value) = normalize_text(value) else {
        return Ok(None);
    };
    let parsed = url::Url::parse(&value).map_err(|_| {
        "第三方 API Base URL 格式无效，请输入完整的 http:// 或 https:// 地址".to_string()
    })?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err("第三方 API Base URL 仅支持 http:// 或 https:// 地址".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("第三方 API Base URL 不能包含用户名或密码".to_string());
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err("第三方 API Base URL 不能包含查询参数或片段".to_string());
    }
    Ok(Some(crate::modules::apikey_fun_links::resolve(&value)
        .unwrap_or_else(|| value.trim_end_matches('/').to_string())))
}

fn validate_api_provider_config(
    api_base_url: Option<&str>,
    api_model: Option<&str>,
) -> Result<(Option<String>, Option<String>), String> {
    let api_base_url = normalize_api_base_url(api_base_url)?;
    let api_model = normalize_text(api_model);
    match (api_base_url, api_model) {
        (None, None) => Ok((None, None)),
        (Some(base_url), Some(model)) => Ok((Some(base_url), Some(model))),
        (Some(_), None) => Err("第三方 API 缺少模型 ID".to_string()),
        (None, Some(_)) => Err("第三方 API 缺少 Base URL".to_string()),
    }
}

fn data_dir() -> Result<PathBuf, String> {
    account::get_data_dir()
}

fn accounts_dir() -> Result<PathBuf, String> {
    let path = data_dir()?.join(ACCOUNTS_DIR);
    ensure_secret_dir(&path)?;
    Ok(path)
}

pub fn profiles_dir() -> Result<PathBuf, String> {
    let path = data_dir()?.join(PROFILES_DIR);
    ensure_secret_dir(&path)?;
    Ok(path)
}

fn index_path() -> Result<PathBuf, String> {
    Ok(data_dir()?.join(INDEX_FILE))
}

pub fn default_grok_home() -> Result<PathBuf, String> {
    Ok(dirs::home_dir()
        .ok_or_else(|| "无法获取用户主目录".to_string())?
        .join(DEFAULT_HOME_DIR))
}

pub fn managed_profile_dir(account_id: &str) -> Result<PathBuf, String> {
    Ok(profiles_dir()?.join(normalize_id(account_id)?))
}

fn normalize_id(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty()
        || value.contains('/')
        || value.contains('\\')
        || value.contains("..")
        || !value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
    {
        return Err("Grok 账号 ID 非法".to_string());
    }
    Ok(value.to_string())
}

fn account_path(account_id: &str) -> Result<PathBuf, String> {
    Ok(accounts_dir()?.join(format!("{}.json", normalize_id(account_id)?)))
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .map_err(|error| format!("设置文件权限失败({}): {}", path.display(), error))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> Result<(), String> {
    Ok(())
}

fn ensure_secret_dir(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path)
        .map_err(|error| format!("创建 Grok 凭据目录失败({}): {}", path.display(), error))?;
    set_mode(path, 0o700)
}

fn acquire_secret_lock(path: &Path) -> Result<SecretFileLock, String> {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("grok-secret");
    let lock_path = path.with_file_name(format!("{}.cockpit.lock", file_name));
    let started = Instant::now();
    loop {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&lock_path) {
            Ok(mut file) => {
                let _ = writeln!(file, "{}", std::process::id());
                let _ = file.sync_all();
                set_mode(&lock_path, 0o600)?;
                return Ok(SecretFileLock { path: lock_path });
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                let owner_pid = fs::read_to_string(&lock_path)
                    .ok()
                    .and_then(|value| value.trim().parse::<u32>().ok());
                let owner_is_gone = owner_pid
                    .map(|pid| !crate::modules::process::is_pid_running(pid))
                    .unwrap_or(false);
                let lock_is_expired = fs::metadata(&lock_path)
                    .and_then(|metadata| metadata.modified())
                    .ok()
                    .and_then(|modified| modified.elapsed().ok())
                    .map(|elapsed| elapsed > Duration::from_secs(120))
                    .unwrap_or(false);
                // Never steal a lock from a live process merely because a slow
                // network refresh has exceeded the age threshold.
                let owner_is_stale = owner_is_gone || (owner_pid.is_none() && lock_is_expired);
                if owner_is_stale {
                    let _ = fs::remove_file(&lock_path);
                    continue;
                }
                if started.elapsed() >= FILE_LOCK_TIMEOUT {
                    return Err(format!("等待 Grok 凭据文件锁超时: {}", lock_path.display()));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(error) => {
                return Err(format!("创建 Grok 凭据文件锁失败: {}", error));
            }
        }
    }
}

fn acquire_store_lock() -> Result<SecretFileLock, String> {
    acquire_secret_lock(&data_dir()?.join("grok-store"))
}

fn open_secret_temp(path: &Path) -> Result<std::fs::File, String> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(path)
        .map_err(|error| format!("创建 Grok 凭据临时文件失败({}): {}", path.display(), error))
}

fn write_secret_atomic(path: &Path, content: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("无法定位 Grok 凭据目录: {}", path.display()))?;
    ensure_secret_dir(parent)?;
    let _lock = acquire_secret_lock(path)?;

    write_secret_atomic_locked(path, content)
}

fn write_secret_atomic_locked(path: &Path, content: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("无法定位 Grok 凭据目录: {}", path.display()))?;

    if path.exists() {
        if let Ok(current) = fs::read_to_string(path) {
            if serde_json::from_str::<Value>(&current).is_ok() {
                let backup = path.with_extension("json.bak");
                let backup_temp = parent.join(format!(".{}.{}.backup", AUTH_FILE, Uuid::new_v4()));
                let mut file = open_secret_temp(&backup_temp)?;
                file.write_all(current.as_bytes())
                    .map_err(|error| format!("写入 Grok 凭据备份失败: {}", error))?;
                file.sync_all()
                    .map_err(|error| format!("同步 Grok 凭据备份失败: {}", error))?;
                fs::rename(&backup_temp, &backup)
                    .map_err(|error| format!("替换 Grok 凭据备份失败: {}", error))?;
                set_mode(&backup, 0o600)?;
            }
        }
    }

    replace_secret_atomic_locked(path, content)
}

fn replace_secret_atomic_locked(path: &Path, content: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("无法定位 Grok 凭据目录: {}", path.display()))?;
    let temp = parent.join(format!(".{}.{}.atomic", AUTH_FILE, Uuid::new_v4()));
    let mut file = open_secret_temp(&temp)?;
    if let Err(error) = file.write_all(content.as_bytes()) {
        let _ = fs::remove_file(&temp);
        return Err(format!("写入 Grok 凭据临时文件失败: {}", error));
    }
    if let Err(error) = file.sync_all() {
        let _ = fs::remove_file(&temp);
        return Err(format!("同步 Grok 凭据临时文件失败: {}", error));
    }
    drop(file);
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format!("原子替换 Grok 凭据失败: {}", error));
    }
    set_mode(path, 0o600)
}

fn load_index() -> Result<GrokAccountIndex, String> {
    let path = index_path()?;
    let details_dir = data_dir()?.join(ACCOUNTS_DIR);
    load_index_from_paths(&path, &details_dir)
}

fn load_index_from_paths(path: &Path, details_dir: &Path) -> Result<GrokAccountIndex, String> {
    use crate::modules::antigravity_account_index_store::IndexRead;
    match crate::modules::provider_account_index::load(path, crate::modules::provider_index_maintenance::schedule)? {
        IndexRead::Active(index) => Ok(index),
        IndexRead::Legacy(index) if !index.accounts.is_empty() => Ok(index),
        _ => rebuild_index_from_details_at(details_dir),
    }
}

fn save_index(index: &GrokAccountIndex) -> Result<(), String> {
    crate::modules::provider_account_index::save(&index_path()?, index)
}

pub fn load_account(account_id: &str) -> Option<GrokAccount> {
    let path = account_path(account_id).ok()?;
    load_account_from_path(&path, account_id).map(resolve_relay_account)
}

// Resolve at read time so a route change preserves the original profile ID.
fn resolve_relay_account(mut account: GrokAccount) -> GrokAccount {
    if let Some(next) = account.api_base_url.as_deref().and_then(crate::modules::apikey_fun_links::resolve) {
        account.api_base_url = Some(next);
    }
    account
}

fn write_account_content_to_path(path: &Path, account: &GrokAccount) -> Result<(), String> {
    let content = crate::modules::secure_account_storage::serialize_account_file("grok", account)?;
    write_secret_atomic(path, &content)
}

fn load_account_from_path(path: &Path, account_id: &str) -> Option<GrokAccount> {
    let content = fs::read_to_string(path).ok()?;
    match crate::modules::secure_account_storage::deserialize_account_file::<GrokAccount>(
        path, &content,
    ) {
        Ok((account, needs_rotation)) => {
            // Backup restore may use the shared atomic writer. Tighten secret permissions
            // immediately; the encryption rewrite remains deferred off the read path.
            if let Err(error) = set_mode(path, 0o600) {
                logger::log_warn(&format!(
                    "[Grok Account] 收紧账号详情权限失败: account_id={}, error={}",
                    account_id, error
                ));
            }
            if needs_rotation {
                // Grok secrets use write_secret_atomic (not shared CAS writer). Still
                // re-check source bytes before rewrite so delayed jobs cannot clobber
                // a newer token rotation or resurrect a deleted account file.
                let account_for_rewrite = account.clone();
                let path_buf = path.to_path_buf();
                let account_id_owned = account_id.to_string();
                let expected_content = content.clone();
                crate::modules::deferred_account_rewrite::schedule_account_rewrite(
                    "grok",
                    account_for_rewrite.id.clone(),
                    move || {
                        match fs::read_to_string(&path_buf) {
                            Ok(current) if current == expected_content => {}
                            Ok(_) => {
                                logger::log_info(&format!(
                                    "[Grok Account] 延迟迁移跳过：源文件已变化 account_id={}",
                                    account_id_owned
                                ));
                                return;
                            }
                            Err(_) => {
                                logger::log_info(&format!(
                                    "[Grok Account] 延迟迁移跳过：源文件不存在 account_id={}",
                                    account_id_owned
                                ));
                                return;
                            }
                        }
                        // 若 path 即正式账号文件，走全量 save（含 index/profile）
                        if account_path(&account_id_owned).ok().as_deref()
                            == Some(path_buf.as_path())
                        {
                            let _ = save_account_file(&account_for_rewrite);
                        } else {
                            let _ = write_account_content_to_path(&path_buf, &account_for_rewrite);
                        }
                    },
                );
            }
            Some(account)
        }
        Err(error) => {
            let backup = path.with_extension("json.bak");
            let restored = fs::read_to_string(&backup).ok().and_then(|backup_content| {
                crate::modules::secure_account_storage::deserialize_account_file::<GrokAccount>(
                    &backup,
                    &backup_content,
                )
                .ok()
                .map(|(account, _)| account)
            });
            if let Some(account) = restored {
                let write_result = if account_path(account_id).ok().as_deref() == Some(path) {
                    save_account_file(&account)
                } else {
                    write_account_content_to_path(path, &account)
                };
                match write_result {
                    Ok(()) => {
                        logger::log_warn(&format!(
                            "[Grok Account] 账号详情损坏，已从备份恢复: account_id={}",
                            account_id
                        ));
                        return Some(account);
                    }
                    Err(restore_error) => logger::log_warn(&format!(
                        "[Grok Account] 账号详情损坏且备份恢复失败: account_id={}, parse_error={}, restore_error={}",
                        account_id, error, restore_error
                    )),
                }
            } else {
                logger::log_warn(&format!(
                    "[Grok Account] 账号详情损坏且没有有效备份: account_id={}, error={}",
                    account_id, error
                ));
            }
            None
        }
    }
}

fn save_account_file(account: &GrokAccount) -> Result<(), String> {
    let path = account_path(&account.id)?;
    let content = crate::modules::secure_account_storage::serialize_account_file("grok", account)?;
    write_secret_atomic(&path, &content)
}

fn save_account_locked(account: &GrokAccount) -> Result<(), String> {
    save_account_file(account)?;
    let mut index = load_index()?;
    if let Some(existing) = index.accounts.iter_mut().find(|item| item.id == account.id) {
        *existing = account.summary();
    } else {
        index.accounts.push(account.summary());
    }
    save_index(&index)?;
    write_account_to_profile(account, &managed_profile_dir(&account.id)?)
}

pub fn list_accounts_checked() -> Result<Vec<GrokAccountView>, String> {
    let index = load_index()?;
    let root = data_dir()?;
    let mut accounts = Vec::new();
    let started = Instant::now();
    for summary in index.accounts {
        if started.elapsed() > Duration::from_secs(10) {
            return Err("读取 Grok 账号超时，请重试；原数据未修改".to_string());
        }
        let id = normalize_id(&summary.id)?;
        let path = root.join(ACCOUNTS_DIR).join(format!("{}.json", id));
        let account = read_account_for_index(&path, &root)?;
        // Historical fixtures are filtered only. Listing is not authorized to
        // delete profiles, unbind instances or rewrite the user's account index.
        if !is_known_test_fixture(&account) {
            accounts.push(GrokAccountView::from(&account));
        }
    }
    accounts.sort_by(|left, right| right.created_at.cmp(&left.created_at));
    Ok(accounts)
}

fn is_known_test_fixture(account: &GrokAccount) -> bool {
    account.id == "account-1"
        && account.email == "person@example.com"
        && account.auth_mode == GrokAuthMode::Oauth
        && account.user_id.as_deref() == Some("user-1")
        && account.principal_id.as_deref() == Some("principal-1")
        && account.access_token == "secret-access"
        && account.refresh_token.as_deref() == Some("secret-refresh")
        && account.created_at == 1
        && account.last_used == 1
}

pub(super) fn read_indexed_account_view(id: &str) -> Option<GrokAccountView> {
    let root = data_dir().ok()?;
    let path = root
        .join(ACCOUNTS_DIR)
        .join(format!("{}.json", normalize_id(id).ok()?));
    let account = read_account_for_index(&path, &root).ok()?;
    (!is_known_test_fixture(&account)).then(|| GrokAccountView::from(&account))
}

fn read_account_for_index(path: &Path, root: &Path) -> Result<GrokAccount, String> {
    let key = root.join("secure-account-storage.key");
    let read = |source: &Path| {
        crate::modules::secure_account_storage::read_account_file_readonly::<GrokAccount>(
            source, &key,
        )
    };
    let account = read(path).or_else(|error| {
        read(&path.with_extension("json.bak")).map_err(|_| {
            format!(
                "读取 Grok 账号失败({}): {}；原数据未修改",
                path.display(),
                error
            )
        })
    })?;
    if path.file_stem().and_then(|value| value.to_str()) != Some(account.id.as_str()) {
        return Err(format!(
            "Grok 账号详情 ID 与文件名不一致: {}",
            path.display()
        ));
    }
    Ok(resolve_relay_account(account))
}

fn rebuild_index_from_details_at(details_dir: &Path) -> Result<GrokAccountIndex, String> {
    let mut index = GrokAccountIndex {
        version: "1.0".into(),
        accounts: Vec::new(),
        storage_revision: Default::default(),
    };
    let entries = match fs::read_dir(details_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(index),
        Err(error) => return Err(format!("扫描 Grok 账号目录失败: {}", error)),
    };
    let root = details_dir.parent().ok_or("无法定位 Grok 数据目录")?;
    let started = Instant::now();
    for entry in entries {
        if started.elapsed() > Duration::from_secs(10) {
            return Err("恢复 Grok 账号索引超时，请重试；原数据未修改".into());
        }
        let entry = entry.map_err(|error| format!("读取 Grok 账号目录项失败: {}", error))?;
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("json") {
            continue;
        }
        // Shared decryption, no automatic writes/rotation. Any unreadable
        // account aborts recovery instead of silently dropping part of the pool.
        let account = read_account_for_index(&path, root)?;
        if !is_known_test_fixture(&account) {
            index.accounts.push(account.summary());
        }
        std::thread::yield_now();
    }
    index.accounts.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(index)
}

fn official_auth_object(account: &GrokAccount) -> Value {
    let mut object = account
        .auth_raw
        .as_ref()
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    object.insert(
        "key".to_string(),
        Value::String(account.access_token.clone()),
    );
    // Preserve the unified CLI's own authority, expiry and refresh fields verbatim.
    if account.is_cursor_session() {
        return Value::Object(object);
    }
    object.insert("auth_mode".to_string(), Value::String("oidc".to_string()));
    object.insert("email".to_string(), Value::String(account.email.clone()));
    insert_optional(
        &mut object,
        "refresh_token",
        account.refresh_token.as_deref(),
    );
    insert_optional(&mut object, "user_id", account.user_id.as_deref());
    insert_optional(&mut object, "principal_id", account.principal_id.as_deref());
    insert_optional(
        &mut object,
        "principal_type",
        account.principal_type.as_deref(),
    );
    insert_optional(&mut object, "team_id", account.team_id.as_deref());
    insert_optional(&mut object, "first_name", account.first_name.as_deref());
    insert_optional(&mut object, "last_name", account.last_name.as_deref());
    insert_optional(
        &mut object,
        "profile_image_asset_id",
        account.profile_image_asset_id.as_deref(),
    );
    let retention = account
        .coding_data_retention_opt_out
        .or_else(|| {
            object
                .get("coding_data_retention_opt_out")
                .and_then(Value::as_bool)
        })
        .unwrap_or(true);
    object.insert(
        "coding_data_retention_opt_out".to_string(),
        Value::Bool(retention),
    );
    object.insert(
        "oidc_issuer".to_string(),
        Value::String(
            account
                .oidc_issuer
                .clone()
                .unwrap_or_else(|| grok_oauth::OIDC_ISSUER.to_string()),
        ),
    );
    object.insert(
        "oidc_client_id".to_string(),
        Value::String(
            account
                .oidc_client_id
                .clone()
                .unwrap_or_else(|| grok_oauth::OIDC_CLIENT_ID.to_string()),
        ),
    );
    if let Some(expires_at_raw) = account
        .expires_at_raw
        .clone()
        .filter(|value| !value.is_null())
        .or_else(|| {
            object
                .get("expires_at")
                .filter(|value| !value.is_null())
                .cloned()
        })
    {
        object.insert("expires_at".to_string(), expires_at_raw);
    } else if let Some(expires_at) = account.expires_at {
        if let Some(timestamp) = DateTime::from_timestamp(expires_at, 0) {
            object.insert(
                "expires_at".to_string(),
                Value::String(timestamp.to_rfc3339()),
            );
        }
    }
    Value::Object(object)
}

fn insert_optional(object: &mut Map<String, Value>, key: &str, value: Option<&str>) {
    if let Some(value) = normalize_text(value) {
        object.insert(key.to_string(), Value::String(value));
    } else {
        object.remove(key);
    }
}

fn auth_registry_key(issuer: Option<&str>, client_id: Option<&str>) -> String {
    let issuer = normalize_text(issuer)
        .unwrap_or_else(|| grok_oauth::OIDC_ISSUER.to_string())
        .trim_end_matches('/')
        .to_string();
    let client_id =
        normalize_text(client_id).unwrap_or_else(|| grok_oauth::OIDC_CLIENT_ID.to_string());
    format!("{}::{}", issuer, client_id)
}

fn account_auth_registry_key(account: &GrokAccount) -> String {
    if account.is_cursor_session() {
        return CURSOR_SESSION.into();
    }
    auth_registry_key(
        account.oidc_issuer.as_deref(),
        account.oidc_client_id.as_deref(),
    )
}

fn split_xai_auth_registry_key(key: &str) -> Option<(&str, &str)> {
    let (issuer, client_id) = key.rsplit_once("::")?;
    if issuer.trim_end_matches('/') != grok_oauth::OIDC_ISSUER || client_id.trim().is_empty() {
        return None;
    }
    Some((issuer, client_id))
}

fn registry_key_matches_source(key: &str, account: &GrokAccount) -> bool {
    match account.auth_mode {
        GrokAuthMode::Cursor => key == CURSOR_SESSION,
        GrokAuthMode::Oauth => split_xai_auth_registry_key(key).is_some(),
        GrokAuthMode::ApiKey => false,
    }
}

fn auth_registry_for(account: &GrokAccount, existing: Option<Value>) -> Value {
    let mut registry = existing
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default();
    let matching_keys = registry
        .iter()
        .filter(|(key, value)| {
            registry_key_matches_source(key, account) && auth_entry_matches_account(value, account)
        })
        .map(|(key, _)| key.clone())
        .collect::<Vec<_>>();
    for key in matching_keys {
        registry.remove(&key);
    }
    registry.insert(
        account_auth_registry_key(account),
        official_auth_object(account),
    );
    Value::Object(registry)
}

fn read_auth_registry(path: &Path) -> Result<Option<Value>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let content =
        fs::read_to_string(path).map_err(|error| format!("读取 Grok 默认凭据失败: {}", error))?;
    if content.trim().is_empty() {
        return Ok(None);
    }
    let registry: Value = serde_json::from_str(&content)
        .map_err(|error| format!("解析 Grok 默认凭据失败: {}", error))?;
    if !registry.is_object() {
        return Err("Grok 默认凭据不是 registry 对象".to_string());
    }
    Ok(Some(registry))
}

// The official installers share auth.json. The unified installer selects
// the unified channel, while the original stable installer writes only
// cli.installer. A leftover Cursor slot must not shadow an explicit legacy
// installation. This projection is for local reads only, never for writes.
fn local_registry_view(path: &Path, mut registry: Value) -> Value {
    if registry.get(CURSOR_SESSION).is_none() {
        return registry;
    }
    let Some(config) = fs::read_to_string(path.with_file_name(CONFIG_FILE))
        .ok()
        .and_then(|s| s.parse::<Document>().ok())
    else {
        return registry;
    };
    let Some(cli) = config.get("cli") else { return registry };
    let legacy = match cli.get("channel").and_then(|item| item.as_str()) {
        Some("stable" | "alpha" | "enterprise") => true,
        None => cli.get("installer").and_then(|item| item.as_str()) == Some("internal"),
        _ => false,
    };
    if legacy && registry.as_object().is_some_and(|entries| {
        entries.keys().any(|key| split_xai_auth_registry_key(key).is_some())
    }) {
        if let Some(entries) = registry.as_object_mut() {
            entries.remove(CURSOR_SESSION);
        }
    }
    registry
}

fn auth_registry_entry(registry: &Value) -> Option<&Map<String, Value>> {
    if let Some(session) = registry.get(CURSOR_SESSION) {
        let entry = session.as_object()?;
        string_field(entry, "key")?;
        return Some(entry);
    }
    if let Some(entry) = registry
        .get(grok_oauth::AUTH_REGISTRY_KEY)
        .and_then(Value::as_object)
    {
        return Some(entry);
    }
    registry.as_object()?.iter().find_map(|(key, value)| {
        split_xai_auth_registry_key(key)?;
        value.as_object()
    })
}

fn unique_account_match<'a, F>(
    accounts: &'a [GrokAccount],
    source: GrokAuthMode,
    mut predicate: F,
) -> Option<&'a GrokAccount>
where
    F: FnMut(&GrokAccount) -> bool,
{
    let mut matches = accounts.iter().filter(|account| account.auth_mode == source && predicate(account));
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

fn normalized_identity(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

fn compare_strong_identity(
    left_principal_id: Option<&str>,
    left_user_id: Option<&str>,
    right_principal_id: Option<&str>,
    right_user_id: Option<&str>,
) -> Option<bool> {
    let left = [
        normalized_identity(left_principal_id),
        normalized_identity(left_user_id),
    ];
    let right = [
        normalized_identity(right_principal_id),
        normalized_identity(right_user_id),
    ];
    if left.iter().all(Option::is_none) || right.iter().all(Option::is_none) {
        return None;
    }
    for (left_value, right_value) in left.iter().zip(right.iter()) {
        if let (Some(left_value), Some(right_value)) = (left_value, right_value) {
            if left_value != right_value {
                return Some(false);
            }
        }
    }
    Some(left.iter().flatten().any(|left_value| {
        right
            .iter()
            .flatten()
            .any(|right_value| left_value == right_value)
    }))
}

fn resolve_account_id_from_registry(accounts: &[GrokAccount], registry: &Value) -> Option<String> {
    let auth = auth_registry_entry(registry)?;
    let source = if registry.get(CURSOR_SESSION).is_some() { GrokAuthMode::Cursor } else { GrokAuthMode::Oauth };
    if let Some(access_token) = string_field(auth, "key") {
        if let Some(account) =
            unique_account_match(accounts, source, |account| account.access_token == access_token)
        {
            return Some(account.id.clone());
        }
    }
    let principal_id = string_field(auth, "principal_id");
    let user_id = string_field(auth, "user_id");
    if principal_id.is_some() || user_id.is_some() {
        return unique_account_match(accounts, source, |account| {
            compare_strong_identity(
                principal_id.as_deref(),
                user_id.as_deref(),
                account.principal_id.as_deref(),
                account.user_id.as_deref(),
            ) == Some(true)
        })
        .map(|account| account.id.clone());
    }
    if let Some(email) = string_field(auth, "email") {
        if let Some(account) = unique_account_match(accounts, source, |account| {
            account.email.eq_ignore_ascii_case(&email)
        }) {
            return Some(account.id.clone());
        }
    }
    None
}

fn reconcile_current_account_id() -> Result<Option<String>, String> {
    let auth_path = default_grok_home()?.join(AUTH_FILE);
    let registry = read_auth_registry(&auth_path)?.map(|value| local_registry_view(&auth_path, value));
    let resolved = if let Some(registry) = registry.as_ref() {
        let accounts = load_index()?
            .accounts
            .into_iter()
            .filter_map(|summary| load_account(&summary.id))
            .collect::<Vec<_>>();
        resolve_account_id_from_registry(&accounts, registry)
    } else {
        None
    };
    let tracked = provider_current_state::get_current_account_id("grok")?;
    if tracked != resolved {
        provider_current_state::set_current_account_id("grok", resolved.as_deref())?;
    }
    Ok(resolved)
}

fn write_account_to_auth_path_if_token_matches(
    account: &GrokAccount,
    auth_path: &Path,
    expected_access_token: &str,
) -> Result<bool, String> {
    let parent = auth_path
        .parent()
        .ok_or_else(|| format!("无法定位 Grok 凭据目录: {}", auth_path.display()))?;
    ensure_secret_dir(parent)?;
    let _lock = acquire_secret_lock(auth_path)?;
    let Some(existing) = read_auth_registry(auth_path)? else {
        return Ok(false);
    };
    let active = local_registry_view(auth_path, existing.clone());
    if account.is_cursor_session() != active.get(CURSOR_SESSION).is_some() {
        return Ok(false);
    }
    let matches_expected = auth_registry_entry(&active)
        .and_then(|auth| auth.get("key"))
        .and_then(Value::as_str)
        .map(|token| token == expected_access_token)
        .unwrap_or(false);
    if !matches_expected {
        return Ok(false);
    }
    let content = serde_json::to_string_pretty(&auth_registry_for(account, Some(existing)))
        .map_err(|error| format!("序列化 Grok 默认凭据失败: {}", error))?;
    write_secret_atomic_locked(auth_path, &content)?;
    Ok(true)
}

fn write_empty_auth_file(auth_path: &Path) -> Result<(), String> {
    // API key auth uses XAI_API_KEY at launch time. Clear session auth so OAuth
    // tokens do not outrank the environment key (official credential priority).
    write_secret_atomic(auth_path, "{}")
}

fn write_api_key_profile_config(account: &GrokAccount, profile_dir: &Path) -> Result<(), String> {
    let (Some(base_url), Some(model)) = (
        account.api_base_url.as_deref(),
        account.api_model.as_deref(),
    ) else {
        return Ok(());
    };
    let config_path = profile_dir.join(CONFIG_FILE);
    let _lock = acquire_secret_lock(&config_path)?;
    let mut document = if config_path.exists() {
        fs::read_to_string(&config_path)
            .map_err(|error| format!("读取 Grok CLI 配置失败: {}", error))?
            .parse::<Document>()
            .map_err(|error| format!("解析 Grok CLI config.toml 失败: {}", error))?
    } else {
        Document::new()
    };
    for section in ["models", "model"] {
        if !document
            .as_table()
            .get(section)
            .is_some_and(toml_edit::Item::is_table_like)
        {
            document[section] = table();
        }
    }
    document["models"]["default"] = value(COCKPIT_API_MODEL_PROFILE);
    let mut model_config = table();
    model_config["model"] = value(model);
    model_config["base_url"] = value(base_url);
    model_config["name"] = value(model);
    // Keep the secret out of config.toml. The launcher injects XAI_API_KEY only
    // into the selected account process, and Grok resolves it through env_key.
    model_config["env_key"] = value("XAI_API_KEY");
    document["model"]
        .as_table_like_mut()
        .expect("Grok model table was initialized")
        .insert(COCKPIT_API_MODEL_PROFILE, model_config);
    write_secret_atomic_locked(&config_path, &document.to_string())
}

fn write_account_to_official_auth_path(
    account: &GrokAccount,
    auth_path: &Path,
) -> Result<bool, String> {
    if account.is_api_key_auth() {
        if account.resolved_api_key().is_none() {
            return Err("Grok API Key 账号缺少 api_key".to_string());
        }
        // API Key 仅通过启动时的 XAI_API_KEY 生效，绝不清空或覆盖官方 OAuth 登录。
        return Ok(false);
    }

    let parent = auth_path
        .parent()
        .ok_or_else(|| format!("无法定位 Grok 凭据目录: {}", auth_path.display()))?;
    ensure_secret_dir(parent)?;
    let _lock = acquire_secret_lock(auth_path)?;
    let existing = read_auth_registry(auth_path)?;
    let content = serde_json::to_string_pretty(&auth_registry_for(account, existing))
        .map_err(|error| format!("序列化 Grok 默认凭据失败: {}", error))?;
    write_secret_atomic_locked(auth_path, &content)?;
    Ok(true)
}

pub fn write_account_to_profile(account: &GrokAccount, profile_dir: &Path) -> Result<(), String> {
    ensure_secret_dir(profile_dir)?;
    let auth_path = profile_dir.join(AUTH_FILE);
    if account.is_api_key_auth() {
        if account.resolved_api_key().is_none() {
            return Err("Grok API Key 账号缺少 api_key".to_string());
        }
        write_empty_auth_file(&auth_path)?;
        return write_api_key_profile_config(account, profile_dir);
    }
    write_account_to_official_auth_path(account, &auth_path).map(|_| ())
}

/// 准备账号独立运行目录（GROK_HOME），不写官方默认 `~/.grok`，也不维护「当前账号」。
pub fn prepare_account_home(account_id: &str) -> Result<(String, PathBuf), String> {
    let _guard = ACCOUNT_LOCK.lock().map_err(|_| "获取 Grok 账号锁失败")?;
    let _store_guard = acquire_store_lock()?;
    let mut account =
        load_account(account_id).ok_or_else(|| format!("Grok 账号不存在: {}", account_id))?;
    account.last_used = now_ms();
    save_account_locked(&account)?;
    let home = managed_profile_dir(&account.id)?;
    write_account_to_profile(&account, &home)?;
    Ok((account.email, home))
}

/// 将默认实例切换到指定账号。OAuth 写入官方 auth.json；API Key 仅记录选择，
/// 实际凭据由默认实例启动命令通过 XAI_API_KEY 注入。
pub fn inject_to_default(account_id: &str) -> Result<String, String> {
    let _guard = ACCOUNT_LOCK.lock().map_err(|_| "获取 Grok 账号锁失败")?;
    let _store_guard = acquire_store_lock()?;
    let mut account =
        load_account(account_id).ok_or_else(|| format!("Grok 账号不存在: {}", account_id))?;
    account.last_used = now_ms();
    save_account_locked(&account)?;

    let auth_path = default_grok_home()?.join(AUTH_FILE);
    let wrote_official_auth = write_account_to_official_auth_path(&account, &auth_path)?;
    provider_current_state::set_current_account_id("grok", Some(account_id))?;
    if wrote_official_auth {
        logger::log_info(&format!(
            "[Grok Account] 已同步官方登录: account_id={}, auth_path={}",
            account_id,
            auth_path.display()
        ));
    } else {
        logger::log_info(&format!(
            "[Grok Account] API Key 账号已选中，官方 auth.json 保持不变: account_id={}",
            account_id
        ));
    }
    Ok(account.email)
}

fn account_from_auth_object(value: &Value) -> Result<GrokAccount, String> {
    let object = value
        .as_object()
        .ok_or_else(|| "Grok auth.json 账号记录必须是对象".to_string())?;
    let access_token = object
        .get("key")
        .and_then(Value::as_str)
        .and_then(|value| normalize_text(Some(value)))
        .ok_or_else(|| "Grok auth.json 缺少 key".to_string())?;
    let email = object
        .get("email")
        .and_then(Value::as_str)
        .and_then(|value| normalize_text(Some(value)))
        .unwrap_or_else(|| "unknown@grok.local".to_string());
    let expires_at = object.get("expires_at").and_then(parse_timestamp);
    let created_at = object
        .get("create_time")
        .and_then(parse_timestamp)
        .map(|value| value * 1000)
        .unwrap_or_else(now_ms);
    Ok(GrokAccount {
        id: Uuid::new_v4().to_string(),
        email,
        auth_mode: GrokAuthMode::Oauth,
        tags: None,
        first_name: string_field(object, "first_name"),
        last_name: string_field(object, "last_name"),
        user_id: string_field(object, "user_id"),
        principal_id: string_field(object, "principal_id"),
        principal_type: string_field(object, "principal_type"),
        team_id: string_field(object, "team_id"),
        profile_image_asset_id: string_field(object, "profile_image_asset_id"),
        coding_data_retention_opt_out: object
            .get("coding_data_retention_opt_out")
            .and_then(Value::as_bool),
        access_token,
        api_key: None,
        api_base_url: None,
        api_model: None,
        refresh_token: string_field(object, "refresh_token"),
        id_token: None,
        token_type: Some("Bearer".to_string()),
        expires_at,
        expires_at_raw: object
            .get("expires_at")
            .filter(|value| !value.is_null())
            .cloned(),
        oidc_issuer: string_field(object, "oidc_issuer")
            .or_else(|| Some(grok_oauth::OIDC_ISSUER.to_string())),
        oidc_client_id: string_field(object, "oidc_client_id")
            .or_else(|| Some(grok_oauth::OIDC_CLIENT_ID.to_string())),
        token_endpoint: Some(grok_oauth::DEFAULT_TOKEN_ENDPOINT.to_string()),
        plan_type: None,
        quota: None,
        auth_raw: Some(value.clone()),
        billing_raw: None,
        subscription_raw: None,
        user_raw: None,
        task_usage_raw: None,
        has_grok_code_access: None,
        status: None,
        status_reason: None,
        quota_query_last_error: None,
        quota_query_last_error_at: None,
        usage_updated_at: None,
        working_dir: None,
        created_at,
        last_used: now_ms(),
    })
}

fn string_field(object: &Map<String, Value>, key: &str) -> Option<String> {
    object
        .get(key)
        .and_then(Value::as_str)
        .and_then(|value| normalize_text(Some(value)))
}

fn parse_timestamp(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64().map(|value| {
            if value > 10_000_000_000 {
                value / 1000
            } else {
                value
            }
        }),
        Value::String(text) => text
            .parse::<i64>()
            .ok()
            .map(|value| {
                if value > 10_000_000_000 {
                    value / 1000
                } else {
                    value
                }
            })
            .or_else(|| {
                DateTime::parse_from_rfc3339(text)
                    .ok()
                    .map(|date| date.timestamp())
            }),
        _ => None,
    }
}

fn find_existing_account(candidate: &GrokAccount) -> Option<GrokAccount> {
    let index = load_index().ok()?;
    index.accounts.into_iter().find_map(|summary| {
        let account = load_account(&summary.id)?;
        accounts_match_for_upsert(candidate, &account).then_some(account)
    })
}

fn mask_api_key_email(api_key: &str) -> String {
    let trimmed = api_key.trim();
    let suffix: String = trimmed
        .chars()
        .rev()
        .take(4)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    if suffix.is_empty() {
        "API_KEY".to_string()
    } else {
        format!("xai-****{}", suffix)
    }
}

fn api_key_account_display(
    api_key: &str,
    api_base_url: Option<&str>,
    api_model: Option<&str>,
) -> String {
    match (api_base_url, api_model) {
        (Some(base_url), Some(model)) => url::Url::parse(base_url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_string))
            .map(|host| format!("{} @ {}", model, host))
            .unwrap_or_else(|| model.to_string()),
        _ => mask_api_key_email(api_key),
    }
}

fn api_key_account_id(
    api_key: &str,
    api_base_url: Option<&str>,
    api_model: Option<&str>,
) -> String {
    let identity = match (api_base_url, api_model) {
        (Some(base_url), Some(model)) => {
            format!("{}\n{}\n{}", api_key.trim(), base_url.trim(), model.trim())
        }
        _ => api_key.trim().to_string(),
    };
    format!("{:x}", md5::compute(identity.as_bytes()))
}

fn accounts_match_for_upsert(candidate: &GrokAccount, existing: &GrokAccount) -> bool {
    if candidate.auth_mode != existing.auth_mode {
        return false;
    }
    if candidate.is_api_key_auth() {
        return match (candidate.resolved_api_key(), existing.resolved_api_key()) {
            (Some(left), Some(right)) => {
                left == right
                    && candidate.api_base_url == existing.api_base_url
                    && candidate.api_model == existing.api_model
            }
            _ => false,
        };
    }
    if candidate.is_cursor_session() && candidate.access_token == existing.access_token {
        return true;
    }
    if let Some(matches) = compare_strong_identity(
        candidate.principal_id.as_deref(),
        candidate.user_id.as_deref(),
        existing.principal_id.as_deref(),
        existing.user_id.as_deref(),
    ) {
        return matches;
    }
    candidate.email != "unknown@grok.local" && existing.email.eq_ignore_ascii_case(&candidate.email)
}

fn resolve_reauth_target(
    candidate: &GrokAccount,
    target_account_id: Option<&str>,
) -> Result<Option<GrokAccount>, String> {
    let Some(target_account_id) = target_account_id else {
        return Ok(None);
    };
    let target_account_id = normalize_id(target_account_id)?;
    let target = load_account(&target_account_id)
        .ok_or_else(|| format!("Grok 重新授权目标账号不存在: {}", target_account_id))?;
    if target.is_cursor_session() != candidate.is_cursor_session() {
        return Err(cursor_session_help());
    }
    if !target.email.trim().is_empty()
        && target.email != "unknown@grok.local"
        && !target.email.eq_ignore_ascii_case(&candidate.email)
    {
        return Err(format!(
            "Grok 重新授权账号邮箱不匹配: 目标账号为 {}，本次授权为 {}",
            target.email, candidate.email
        ));
    }
    Ok(Some(target))
}

fn upsert_candidate(
    mut candidate: GrokAccount,
    reauth_target_account_id: Option<&str>,
) -> Result<GrokAccount, String> {
    if candidate.is_api_key_auth() {
        let api_key = candidate
            .resolved_api_key()
            .ok_or_else(|| "Grok API Key 账号缺少 api_key".to_string())?;
        if api_key.contains(char::is_whitespace) {
            return Err("API Key 格式无效".to_string());
        }
        let (api_base_url, api_model) = validate_api_provider_config(
            candidate.api_base_url.as_deref(),
            candidate.api_model.as_deref(),
        )?;
        candidate.api_base_url = api_base_url;
        candidate.api_model = api_model;
    }
    let _guard = ACCOUNT_LOCK.lock().map_err(|_| "获取 Grok 账号锁失败")?;
    let _store_guard = acquire_store_lock()?;
    let existing = resolve_reauth_target(&candidate, reauth_target_account_id)?
        .or_else(|| find_existing_account(&candidate));
    if let Some(existing) = existing {
        if !candidate.is_cursor_session() {
            if candidate.refresh_token.is_none() {
                candidate.refresh_token = existing.refresh_token.clone();
            }
            if candidate.id_token.is_none() {
                candidate.id_token = existing.id_token.clone();
            }
            if candidate.token_type.is_none() {
                candidate.token_type = existing.token_type.clone();
            }
            if candidate.expires_at.is_none() {
                candidate.expires_at = existing.expires_at;
            }
            if candidate.token_endpoint.is_none() {
                candidate.token_endpoint = existing.token_endpoint.clone();
            }
            if candidate.oidc_issuer.is_none() {
                candidate.oidc_issuer = existing.oidc_issuer.clone();
            }
            if candidate.oidc_client_id.is_none() {
                candidate.oidc_client_id = existing.oidc_client_id.clone();
            }
            let mut merged_auth = existing
                .auth_raw
                .as_ref()
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            if let Some(incoming) = candidate.auth_raw.as_ref().and_then(Value::as_object) {
                merged_auth.extend(incoming.clone());
            }
            candidate.auth_raw = (!merged_auth.is_empty()).then_some(Value::Object(merged_auth));
        }
        candidate.id = existing.id;
        candidate.auth_mode = existing.auth_mode;
        if candidate.api_key.is_none() {
            candidate.api_key = existing.api_key.clone();
        }
        candidate.tags = existing.tags;
        candidate.created_at = existing.created_at;
        if !candidate.is_api_key_auth() {
            candidate.plan_type = existing.plan_type;
        }
        candidate.quota = existing.quota;
        candidate.billing_raw = existing.billing_raw;
        candidate.subscription_raw = existing.subscription_raw;
        candidate.user_raw = existing.user_raw;
        candidate.task_usage_raw = existing.task_usage_raw;
        candidate.has_grok_code_access = candidate
            .has_grok_code_access
            .or(existing.has_grok_code_access);
        candidate.quota_query_last_error = existing.quota_query_last_error;
        candidate.quota_query_last_error_at = existing.quota_query_last_error_at;
        candidate.usage_updated_at = existing.usage_updated_at;
        candidate.working_dir = existing.working_dir;
    }
    save_account_locked(&candidate)?;
    Ok(candidate)
}

fn oauth_account_candidate(payload: GrokOAuthCompletePayload) -> GrokAccount {
    let now = now_ms();
    let expires_at_raw = payload
        .auth_raw
        .get("expires_at")
        .filter(|value| !value.is_null())
        .cloned();
    GrokAccount {
        id: Uuid::new_v4().to_string(),
        email: payload.email,
        auth_mode: GrokAuthMode::Oauth,
        tags: None,
        first_name: payload.first_name,
        last_name: payload.last_name,
        user_id: payload.user_id,
        principal_id: payload.principal_id,
        principal_type: payload.principal_type,
        team_id: payload.team_id,
        profile_image_asset_id: payload.profile_image_asset_id,
        coding_data_retention_opt_out: payload.coding_data_retention_opt_out,
        access_token: payload.access_token,
        api_key: None,
        api_base_url: None,
        api_model: None,
        refresh_token: payload.refresh_token,
        id_token: payload.id_token,
        token_type: payload.token_type.or_else(|| Some("Bearer".to_string())),
        expires_at: payload.expires_at,
        expires_at_raw,
        oidc_issuer: Some(grok_oauth::OIDC_ISSUER.to_string()),
        oidc_client_id: Some(grok_oauth::OIDC_CLIENT_ID.to_string()),
        token_endpoint: Some(payload.token_endpoint),
        plan_type: None,
        quota: None,
        auth_raw: Some(payload.auth_raw),
        billing_raw: None,
        subscription_raw: None,
        user_raw: None,
        task_usage_raw: None,
        has_grok_code_access: None,
        status: None,
        status_reason: None,
        quota_query_last_error: None,
        quota_query_last_error_at: None,
        usage_updated_at: None,
        working_dir: None,
        created_at: now,
        last_used: now,
    }
}

pub fn upsert_oauth(payload: GrokOAuthCompletePayload) -> Result<GrokAccount, String> {
    upsert_candidate(oauth_account_candidate(payload), None)
}

pub fn upsert_oauth_for_reauth(
    payload: GrokOAuthCompletePayload,
    target_account_id: &str,
) -> Result<GrokAccount, String> {
    upsert_candidate(oauth_account_candidate(payload), Some(target_account_id))
}

pub fn upsert_api_key(
    api_key: &str,
    api_base_url: Option<&str>,
    api_model: Option<&str>,
) -> Result<GrokAccountView, String> {
    let api_key = normalize_text(Some(api_key)).ok_or_else(|| "API Key 不能为空".to_string())?;
    if api_key.contains(char::is_whitespace) {
        return Err("API Key 格式无效".to_string());
    }
    let (api_base_url, api_model) = validate_api_provider_config(api_base_url, api_model)?;
    let now = now_ms();
    let candidate = GrokAccount {
        id: api_key_account_id(&api_key, api_base_url.as_deref(), api_model.as_deref()),
        email: api_key_account_display(&api_key, api_base_url.as_deref(), api_model.as_deref()),
        auth_mode: GrokAuthMode::ApiKey,
        tags: None,
        first_name: None,
        last_name: None,
        user_id: None,
        principal_id: None,
        principal_type: None,
        team_id: None,
        profile_image_asset_id: None,
        coding_data_retention_opt_out: None,
        access_token: String::new(),
        api_key: Some(api_key),
        api_base_url,
        api_model,
        refresh_token: None,
        id_token: None,
        token_type: None,
        expires_at: None,
        expires_at_raw: None,
        oidc_issuer: None,
        oidc_client_id: None,
        token_endpoint: None,
        plan_type: Some("API_KEY".to_string()),
        quota: None,
        auth_raw: None,
        billing_raw: None,
        subscription_raw: None,
        user_raw: None,
        task_usage_raw: None,
        has_grok_code_access: None,
        status: Some("normal".to_string()),
        status_reason: None,
        quota_query_last_error: None,
        quota_query_last_error_at: None,
        usage_updated_at: Some(now),
        working_dir: None,
        created_at: now,
        last_used: now,
    };
    let account = upsert_candidate(candidate, None)?;
    Ok(GrokAccountView::from(&account))
}

fn parse_auth_registry(value: &Value) -> Result<GrokAccount, String> {
    // An older xAI entry can remain after the unified CLI signs in through Cursor.
    // Do not silently fall back to that old identity if the current slot is broken.
    if let Some(session) = value.get(CURSOR_SESSION) {
        let mut account = account_from_auth_object(session)?;
        account.auth_mode = GrokAuthMode::Cursor;
        account.oidc_issuer = None;
        account.oidc_client_id = None;
        account.token_endpoint = None;
        return Ok(account);
    }
    if let Some(auth) = value.get(grok_oauth::AUTH_REGISTRY_KEY) {
        return account_from_auth_object(auth);
    }
    if let Some((registry_key, auth)) = value.as_object().and_then(|registry| {
        registry
            .iter()
            .find(|(key, auth)| split_xai_auth_registry_key(key).is_some() && auth.is_object())
    }) {
        let mut auth = auth.clone();
        if let (Some((issuer, client_id)), Some(object)) = (
            split_xai_auth_registry_key(registry_key),
            auth.as_object_mut(),
        ) {
            object
                .entry("oidc_issuer".to_string())
                .or_insert_with(|| Value::String(issuer.to_string()));
            object
                .entry("oidc_client_id".to_string())
                .or_insert_with(|| Value::String(client_id.to_string()));
        }
        return account_from_auth_object(&auth);
    }
    if value.get("key").is_some() {
        return account_from_auth_object(value);
    }
    if let Ok(account) = serde_json::from_value::<GrokAccount>(value.clone()) {
        validate_importable_account(&account)?;
        return Ok(account);
    }
    Err("未识别 Grok JSON 格式（支持官方 auth.json 或 Cockpit 导出账号数组）".to_string())
}

/// 是否具备可恢复的登录凭据（OAuth access/refresh 或 API Key）。
fn account_has_importable_credentials(account: &GrokAccount) -> bool {
    if account.is_cursor_session() {
        return !account.access_token.trim().is_empty()
            && account.auth_raw.as_ref().and_then(|raw| raw.get("key")).and_then(Value::as_str)
                == Some(account.access_token.as_str());
    }
    if account.is_api_key_auth() {
        return account.resolved_api_key().is_some();
    }
    normalize_text(Some(&account.access_token)).is_some()
        || account
            .refresh_token
            .as_deref()
            .and_then(|value| normalize_text(Some(value)))
            .is_some()
}

fn validate_importable_account(account: &GrokAccount) -> Result<(), String> {
    if account_has_importable_credentials(account) {
        return Ok(());
    }
    Err(
        "Grok 导入 JSON 缺少登录凭据（access_token / refresh_token / api_key），不能用于恢复账号；请使用官方 auth.json 或本应用导出的完整 JSON"
            .to_string(),
    )
}

fn import_full_accounts(accounts: Vec<GrokAccount>) -> Result<Vec<GrokAccountView>, String> {
    if accounts.is_empty() {
        return Err("导入数组为空".to_string());
    }
    let mut result = Vec::new();
    for (idx, account) in accounts.into_iter().enumerate() {
        validate_importable_account(&account)
            .map_err(|error| format!("第 {} 条记录解析失败: {}", idx + 1, error))?;
        let saved = upsert_candidate(account, None)
            .map_err(|error| format!("第 {} 条记录导入失败: {}", idx + 1, error))?;
        result.push(GrokAccountView::from(&saved));
    }
    Ok(result)
}

/// 尝试按 Cockpit 完整账号结构解析（导出格式）。
fn try_import_cockpit_export(value: &Value) -> Option<Result<Vec<GrokAccountView>, String>> {
    // 数组：[GrokAccount, ...]
    if let Ok(accounts) = serde_json::from_value::<Vec<GrokAccount>>(value.clone()) {
        if !accounts.is_empty()
            && accounts
                .iter()
                .any(|account| account_has_importable_credentials(account))
        {
            return Some(import_full_accounts(accounts));
        }
        // 可能是脱敏视图数组，交给后续路径给出明确错误
        if !accounts.is_empty() {
            return Some(Err(
                "Grok 导入 JSON 缺少登录凭据（access_token / refresh_token / api_key），不能用于恢复账号；请使用官方 auth.json 或本应用导出的完整 JSON"
                    .to_string(),
            ));
        }
    }
    // 单对象账号
    if let Ok(account) = serde_json::from_value::<GrokAccount>(value.clone()) {
        if account_has_importable_credentials(&account) {
            return Some(import_full_accounts(vec![account]));
        }
        // 可能是脱敏视图：若字段像账号但无凭据，直接报错
        if !account.id.trim().is_empty() || !account.email.trim().is_empty() {
            return Some(Err(
                "Grok 导入 JSON 缺少登录凭据（access_token / refresh_token / api_key），不能用于恢复账号；请使用官方 auth.json 或本应用导出的完整 JSON"
                    .to_string(),
            ));
        }
    }
    // 包装：{ "accounts": [...] } / { "items": [...] }
    if let Some(items) = value
        .get("accounts")
        .or_else(|| value.get("items"))
        .and_then(Value::as_array)
    {
        if let Ok(accounts) =
            serde_json::from_value::<Vec<GrokAccount>>(Value::Array(items.clone()))
        {
            return Some(import_full_accounts(accounts));
        }
    }
    None
}

pub fn import_from_local() -> Result<Vec<GrokAccountView>, String> {
    let path = default_grok_home()?.join(AUTH_FILE);
    if !path.exists() {
        return Err("未找到本机 Grok CLI 登录信息".to_string());
    }
    let content = fs::read_to_string(&path)
        .map_err(|error| format!("读取本机 Grok auth.json 失败: {}", error))?;
    let registry = serde_json::from_str(&content)
        .map_err(|error| format!("解析 Grok JSON 失败: {}", error))?;
    import_from_value(local_registry_view(&path, registry))
}

pub fn import_from_json(content: &str) -> Result<Vec<GrokAccountView>, String> {
    let value = serde_json::from_str(content).map_err(|error| format!("解析 Grok JSON 失败: {}", error))?;
    import_from_value(value)
}

fn import_from_value(value: Value) -> Result<Vec<GrokAccountView>, String> {
    // 1) Cockpit 导出的完整账号（含凭据）— 与文件导入 / Token 粘贴共用
    if let Some(result) = try_import_cockpit_export(&value) {
        return result;
    }

    // 2) 官方 auth.json / 注册表对象 / 数组
    let values = if let Some(items) = value.as_array() {
        items.clone()
    } else {
        vec![value]
    };
    if values.is_empty() {
        return Err("导入数组为空".to_string());
    }
    let mut accounts = Vec::new();
    for (idx, value) in values.into_iter().enumerate() {
        let candidate = parse_auth_registry(&value)
            .map_err(|error| format!("第 {} 条记录解析失败: {}", idx + 1, error))?;
        let account = upsert_candidate(candidate, None)
            .map_err(|error| format!("第 {} 条记录导入失败: {}", idx + 1, error))?;
        accounts.push(GrokAccountView::from(&account));
    }
    Ok(accounts)
}

/// 导出完整账号 JSON（含凭据），可再导入恢复；与 Codex / WorkBuddy 等平台一致。
pub fn export_accounts(
    account_ids: &[String],
) -> Result<crate::modules::account_export::Report, String> {
    crate::modules::account_export::collect(account_ids, load_account, |account| {
        (&account.id, true)
    })
}

pub fn remove_account(account_id: &str) -> Result<(), String> {
    let id = normalize_id(account_id)?;
    // 删除时自动解绑默认/多开实例，无需用户先手动解绑
    let unbound = crate::modules::grok_instance::unbind_account(&id)?;
    if !unbound.is_empty() {
        logger::log_info(&format!(
            "删除 Grok 账号前已自动解绑实例: account_id={}, instances={}",
            id,
            unbound.join(", ")
        ));
    }
    let _guard = ACCOUNT_LOCK.lock().map_err(|_| "获取 Grok 账号锁失败")?;
    let _store_guard = acquire_store_lock()?;
    let path = account_path(&id)?;
    let backup_path = path.with_extension("json.bak");
    if backup_path.exists() {
        fs::remove_file(&backup_path)
            .map_err(|error| format!("删除 Grok 账号备份失败: {}", error))?;
    }
    if path.exists() {
        fs::remove_file(&path).map_err(|error| format!("删除 Grok 账号失败: {}", error))?;
    }
    let profile = managed_profile_dir(&id)?;
    if profile.exists() {
        fs::remove_dir_all(&profile)
            .map_err(|error| format!("删除 Grok profile 失败: {}", error))?;
    }
    let mut index = load_index()?;
    index.accounts.retain(|item| item.id != id);
    save_index(&index)?;
    Ok(())
}

fn remove_matching_default_auth(account: &GrokAccount) -> Result<(), String> {
    let auth_path = default_grok_home()?.join(AUTH_FILE);
    remove_matching_auth_scope(&auth_path, account, true)?;
    remove_matching_auth_scope(&auth_path.with_extension("json.bak"), account, false)?;
    Ok(())
}

fn auth_entry_matches_account(current: &Value, account: &GrokAccount) -> bool {
    let current_object = current.as_object();
    let same_token = current_object
        .and_then(|value| value.get("key"))
        .and_then(Value::as_str)
        .map(|value| value == account.access_token)
        .unwrap_or(false);
    if same_token {
        return true;
    }
    let current_principal_id = current_object
        .and_then(|value| value.get("principal_id"))
        .and_then(Value::as_str);
    let current_user_id = current_object
        .and_then(|value| value.get("user_id"))
        .and_then(Value::as_str);
    if let Some(matches) = compare_strong_identity(
        current_principal_id,
        current_user_id,
        account.principal_id.as_deref(),
        account.user_id.as_deref(),
    ) {
        return matches;
    }
    let same_email = current_object
        .and_then(|value| value.get("email"))
        .and_then(Value::as_str)
        .map(|value| value.eq_ignore_ascii_case(&account.email))
        .unwrap_or(false);
    same_email
}

fn remove_matching_auth_scope(
    path: &Path,
    account: &GrokAccount,
    create_backup: bool,
) -> Result<bool, String> {
    if !path.exists() {
        return Ok(false);
    }
    let _lock = acquire_secret_lock(path)?;
    let content =
        fs::read_to_string(path).map_err(|error| format!("读取 Grok 默认凭据失败: {}", error))?;
    let mut registry: Map<String, Value> = serde_json::from_str::<Value>(&content)
        .map_err(|error| format!("解析 Grok 默认凭据失败: {}", error))?
        .as_object()
        .cloned()
        .ok_or_else(|| "Grok 默认凭据不是 registry 对象".to_string())?;
    let matching_keys = registry
        .iter()
        .filter(|(key, current)| {
            registry_key_matches_source(key, account) && auth_entry_matches_account(current, account)
        })
        .map(|(key, _)| key.clone())
        .collect::<Vec<_>>();
    if matching_keys.is_empty() {
        return Ok(false);
    }
    for key in matching_keys {
        registry.remove(&key);
    }
    if registry.is_empty() {
        fs::remove_file(path).map_err(|error| format!("删除 Grok 默认凭据失败: {}", error))?;
    } else {
        let next = serde_json::to_string_pretty(&Value::Object(registry))
            .map_err(|error| format!("序列化 Grok 默认凭据失败: {}", error))?;
        if create_backup {
            write_secret_atomic_locked(path, &next)?;
        } else {
            replace_secret_atomic_locked(path, &next)?;
        }
    }
    Ok(true)
}

pub fn remove_accounts(account_ids: &[String]) -> Result<(), String> {
    for account_id in account_ids {
        remove_account(account_id)?;
    }
    Ok(())
}

pub fn update_tags(account_id: &str, tags: Vec<String>) -> Result<GrokAccountView, String> {
    let _guard = ACCOUNT_LOCK.lock().map_err(|_| "获取 Grok 账号锁失败")?;
    let _store_guard = acquire_store_lock()?;
    let mut account =
        load_account(account_id).ok_or_else(|| format!("Grok 账号不存在: {}", account_id))?;
    let mut normalized = Vec::new();
    for tag in tags {
        if let Some(tag) = normalize_text(Some(&tag)) {
            if !normalized.iter().any(|existing| existing == &tag) {
                normalized.push(tag);
            }
        }
    }
    account.tags = (!normalized.is_empty()).then_some(normalized);
    save_account_locked(&account)?;
    Ok(GrokAccountView::from(&account))
}

pub fn update_working_dir(
    account_id: &str,
    working_dir: Option<String>,
) -> Result<GrokAccountView, String> {
    let _guard = ACCOUNT_LOCK.lock().map_err(|_| "获取 Grok 账号锁失败")?;
    let _store_guard = acquire_store_lock()?;
    let mut account =
        load_account(account_id).ok_or_else(|| format!("Grok 账号不存在: {}", account_id))?;
    let normalized = working_dir
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string());
    if let Some(ref path) = normalized {
        if !Path::new(path).is_dir() {
            return Err(format!("Grok CLI 工作目录不存在: {}", path));
        }
    }
    account.working_dir = normalized;
    save_account_locked(&account)?;
    Ok(GrokAccountView::from(&account))
}

fn cli_proxy_get(
    client: &reqwest::Client,
    url: &str,
    access_token: &str,
    client_version: &str,
) -> reqwest::RequestBuilder {
    // 与官方 Grok CLI / task_usage 一致：cli-chat-proxy 的 billing/user 需要 x-xai-token-auth
    client
        .get(url)
        .header(AUTHORIZATION, format!("Bearer {}", access_token))
        .header(ACCEPT, "application/json")
        .header("x-xai-token-auth", "xai-grok-cli")
        .header("x-grok-cli-version", client_version)
        .header("x-grok-client-version", client_version)
        .header("x-grok-client-surface", "grok-cli")
        .header("x-grok-client-identifier", "cockpit-tools")
        .header(USER_AGENT, format!("grok-cli/{}", client_version))
}

/// 传输层瞬时错误（SSL EOF / 断连 / 超时）重试；RequestBuilder 不可复用，需每次重建。
async fn send_with_transport_retry<F>(
    label: &str,
    max_attempts: usize,
    mut build: F,
) -> Result<reqwest::Response, String>
where
    F: FnMut() -> reqwest::RequestBuilder,
{
    let mut attempt = 0_usize;
    loop {
        attempt += 1;
        match build().send().await {
            Ok(response) => return Ok(response),
            Err(error) if attempt < max_attempts => {
                logger::log_warn(&format!(
                    "[Grok Account] {} 传输失败，第 {}/{} 次: {}",
                    label, attempt, max_attempts, error
                ));
                // 线性退避：0.5s / 1s / 1.5s…
                tokio::time::sleep(Duration::from_millis(500 * attempt as u64)).await;
            }
            Err(error) => {
                return Err(format!("{}失败: {}", label, error));
            }
        }
    }
}

async fn cli_user_for(
    client: &reqwest::Client,
    account: &GrokAccount,
    client_version: &str,
) -> Option<Value> {
    let access_token = account.access_token.clone();
    let client_version = client_version.to_string();
    let response =
        send_with_transport_retry("查询 Grok 用户信息", TRANSPORT_MAX_ATTEMPTS, || {
            cli_proxy_get(client, CLI_USER_URL, &access_token, &client_version)
        })
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    response.json::<Value>().await.ok()
}

async fn subscriptions_for(account: &GrokAccount, client_version: &str) -> Option<Value> {
    let client = crate::utils::http::account_proxy_builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?;
    let access_token = account.access_token.clone();
    let client_version = client_version.to_string();
    let user_id = account.user_id.clone();
    let response = send_with_transport_retry("查询 Grok 订阅", TRANSPORT_MAX_ATTEMPTS, || {
        let mut request = client
            .get(SUBSCRIPTIONS_URL)
            .header(AUTHORIZATION, format!("Bearer {}", access_token))
            .header(ACCEPT, "application/json,text/plain,*/*")
            .header("x-xai-token-auth", "xai-grok-cli")
            .header("x-grok-client-version", &client_version)
            .header(USER_AGENT, format!("grok-cli/{}", client_version));
        if let Some(user_id) = user_id.as_deref() {
            request = request.header("x-userid", user_id);
        }
        request
    })
    .await
    .ok()?;
    if !response.status().is_success() {
        return None;
    }
    response.json::<Value>().await.ok()
}

async fn task_usage_for(account: &GrokAccount) -> Result<Value, String> {
    let client = crate::utils::http::account_proxy_builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|error| format!("创建 Grok 任务配额客户端失败: {}", error))?;
    let access_token = account.access_token.clone();
    let response =
        send_with_transport_retry("查询 Grok 任务配额", TRANSPORT_MAX_ATTEMPTS, || {
            client
                .get(TASK_USAGE_URL)
                .header(AUTHORIZATION, format!("Bearer {}", access_token))
                .header(ACCEPT, "application/json")
                .header("x-xai-token-auth", "xai-grok-cli")
                .header(USER_AGENT, "Grok Build")
        })
        .await?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|error| format!("读取 Grok 任务配额失败: {}", error))?;
    if !status.is_success() {
        return Err(format!("查询 Grok 任务配额返回 {}", status.as_u16()));
    }
    serde_json::from_str(&body).map_err(|error| format!("解析 Grok 任务配额失败: {}", error))
}

fn live_auth_path_for_account(account: &GrokAccount) -> Result<PathBuf, String> {
    if config::get_user_config().grok_sync_official_auth_on_switch
        && provider_current_state::get_current_account_id("grok")?.as_deref()
            == Some(account.id.as_str())
        && !account.is_api_key_auth()
    {
        return Ok(default_grok_home()?.join(AUTH_FILE));
    }
    Ok(managed_profile_dir(&account.id)?.join(AUTH_FILE))
}

/// access 仍可用的缓冲（秒）：未到 expires_at 且距过期大于该值时优先直接使用，不抢刷。
const ACCESS_USABLE_LEAD_SECS: i64 = 60;
/// 与 CLIProxyAPI RefreshLead 对齐：到期前 5 分钟主动 refresh。
const ACCESS_REFRESH_LEAD_SECS: i64 = 5 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GrokCredSource {
    Store,
    ManagedHome,
    OfficialHome,
}

impl GrokCredSource {
    fn as_str(self) -> &'static str {
        match self {
            Self::Store => "store",
            Self::ManagedHome => "managed_home",
            Self::OfficialHome => "official_home",
        }
    }

    /// 时间并列时的稳定次序（数值越大越优先）。
    fn tie_break_rank(self) -> u8 {
        match self {
            Self::OfficialHome => 3,
            Self::ManagedHome => 2,
            Self::Store => 1,
        }
    }
}

#[derive(Debug, Clone)]
struct LiveCredentialCandidate {
    source: GrokCredSource,
    access_token: String,
    refresh_token: Option<String>,
    expires_at: Option<i64>,
    expires_at_raw: Option<Value>,
    /// 文件 mtime 或账号文件 mtime（秒）。
    observed_at: i64,
    /// 匹配到的完整条目，用于合并 auth_raw。
    entry: Option<Map<String, Value>>,
    path: Option<PathBuf>,
}

fn path_mtime_secs(path: &Path) -> i64 {
    fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| {
            time.duration_since(std::time::UNIX_EPOCH)
                .ok()
                .map(|d| d.as_secs() as i64)
        })
        .unwrap_or(0)
}

/// 在 registry 中找**同账号**条目：principal/user/email/token 与现有逻辑一致，绝不串号。
fn find_matching_auth_entry_in_registry<'a>(
    registry: &'a Value,
    account: &GrokAccount,
) -> Option<&'a Map<String, Value>> {
    let object = registry.as_object()?;
    let mut matches: Vec<&Map<String, Value>> = object
        .iter()
        .filter_map(|(key, value)| {
            if !registry_key_matches_source(key, account) {
                return None;
            }
            let entry = value.as_object()?;
            auth_entry_matches_account(value, account).then_some(entry)
        })
        .collect();
    if matches.is_empty() {
        return None;
    }
    if matches.len() == 1 {
        return Some(matches[0]);
    }
    // 多条同账号（极少见）：取 expires_at 最晚的
    matches.sort_by(|left, right| {
        let left_exp = left
            .get("expires_at")
            .and_then(parse_timestamp)
            .unwrap_or(0);
        let right_exp = right
            .get("expires_at")
            .and_then(parse_timestamp)
            .unwrap_or(0);
        right_exp.cmp(&left_exp)
    });
    Some(matches[0])
}

fn live_candidate_from_entry(
    source: GrokCredSource,
    path: &Path,
    entry: &Map<String, Value>,
) -> Option<LiveCredentialCandidate> {
    let access_token = string_field(entry, "key")?;
    let refresh_token = string_field(entry, "refresh_token");
    let expires_at = entry.get("expires_at").and_then(parse_timestamp);
    let expires_at_raw = entry
        .get("expires_at")
        .filter(|value| !value.is_null())
        .cloned();
    Some(LiveCredentialCandidate {
        source,
        access_token,
        refresh_token,
        expires_at,
        expires_at_raw,
        observed_at: path_mtime_secs(path),
        entry: Some(entry.clone()),
        path: Some(path.to_path_buf()),
    })
}

fn live_candidate_from_auth_path(
    path: &Path,
    account: &GrokAccount,
    source: GrokCredSource,
) -> Option<LiveCredentialCandidate> {
    let registry = read_auth_registry(path).ok().flatten()?;
    let entry = find_matching_auth_entry_in_registry(&registry, account)?;
    live_candidate_from_entry(source, path, entry)
}

fn live_candidate_from_store(account: &GrokAccount) -> Option<LiveCredentialCandidate> {
    if account.access_token.trim().is_empty() && account.refresh_token.is_none() {
        return None;
    }
    let path = account_path(&account.id).ok();
    let observed_at = path
        .as_ref()
        .map(|p| path_mtime_secs(p))
        .filter(|t| *t > 0)
        .or_else(|| account.usage_updated_at.map(|ms| ms / 1000))
        .unwrap_or_else(|| account.last_used / 1000);
    Some(LiveCredentialCandidate {
        source: GrokCredSource::Store,
        access_token: account.access_token.clone(),
        refresh_token: account.refresh_token.clone(),
        expires_at: account.expires_at,
        expires_at_raw: account.expires_at_raw.clone(),
        observed_at,
        entry: account
            .auth_raw
            .as_ref()
            .and_then(Value::as_object)
            .cloned(),
        path,
    })
}

fn collect_live_credential_candidates(account: &GrokAccount) -> Vec<LiveCredentialCandidate> {
    let mut candidates = Vec::new();
    if let Some(store) = live_candidate_from_store(account) {
        candidates.push(store);
    }
    if let Ok(managed) = managed_profile_dir(&account.id) {
        let path = managed.join(AUTH_FILE);
        if let Some(candidate) =
            live_candidate_from_auth_path(&path, account, GrokCredSource::ManagedHome)
        {
            candidates.push(candidate);
        }
    }
    if let Ok(official) = default_grok_home() {
        let path = official.join(AUTH_FILE);
        if let Some(candidate) =
            live_candidate_from_auth_path(&path, account, GrokCredSource::OfficialHome)
        {
            candidates.push(candidate);
        }
    }
    candidates
}

fn access_still_usable(expires_at: Option<i64>, now: i64) -> bool {
    match expires_at {
        Some(exp) => exp > now + ACCESS_USABLE_LEAD_SECS,
        // 无过期信息时不视为「确定可用」，避免盲用旧 token
        None => false,
    }
}

fn pick_best_live_credential(
    candidates: &[LiveCredentialCandidate],
    now: i64,
) -> Option<&LiveCredentialCandidate> {
    if candidates.is_empty() {
        return None;
    }
    // 优先「access 仍可用」的集合；若没有，再退回全部（靠 RT 兜底 refresh）
    let usable: Vec<&LiveCredentialCandidate> = candidates
        .iter()
        .filter(|c| !c.access_token.trim().is_empty() && access_still_usable(c.expires_at, now))
        .collect();
    let pool: Vec<&LiveCredentialCandidate> = if usable.is_empty() {
        candidates.iter().collect()
    } else {
        usable
    };
    pool.into_iter().max_by(|left, right| {
        left.observed_at
            .cmp(&right.observed_at)
            .then_with(|| {
                left.expires_at
                    .unwrap_or(0)
                    .cmp(&right.expires_at.unwrap_or(0))
            })
            .then_with(|| {
                left.source
                    .tie_break_rank()
                    .cmp(&right.source.tie_break_rank())
            })
    })
}

fn apply_live_credential_candidate(
    account: &mut GrokAccount,
    candidate: &LiveCredentialCandidate,
) -> bool {
    let mut changed = false;
    if account.is_cursor_session() {
        if let Some(entry) = &candidate.entry {
            let raw = Value::Object(entry.clone());
            if account.auth_raw.as_ref() != Some(&raw) {
                account.access_token = candidate.access_token.clone();
                account.refresh_token = candidate.refresh_token.clone();
                account.expires_at = candidate.expires_at;
                account.expires_at_raw = candidate.expires_at_raw.clone();
                account.auth_raw = Some(raw);
                return true;
            }
        }
        return false;
    }
    if !candidate.access_token.is_empty() && candidate.access_token != account.access_token {
        account.access_token = candidate.access_token.clone();
        changed = true;
    }
    if let Some(refresh) = candidate.refresh_token.as_ref() {
        if account.refresh_token.as_deref() != Some(refresh.as_str()) {
            account.refresh_token = Some(refresh.clone());
            changed = true;
        }
    }
    if candidate.expires_at.is_some() && candidate.expires_at != account.expires_at {
        account.expires_at = candidate.expires_at;
        account.expires_at_raw = candidate.expires_at_raw.clone();
        changed = true;
    }
    if let Some(entry) = candidate.entry.as_ref() {
        let mut merged = account
            .auth_raw
            .as_ref()
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        for (key, value) in entry {
            merged.insert(key.clone(), value.clone());
        }
        account.auth_raw = Some(Value::Object(merged));
    }
    changed
}

/// 从账号库 / 受管 home / 官方 ~/.grok 中，仅匹配**同一账号**后选取最新可用凭据并 adopt。
/// 返回是否改动了内存中的 account。
fn adopt_best_live_credentials(account: &mut GrokAccount) -> Result<bool, String> {
    if account.is_api_key_auth() {
        return Ok(false);
    }
    let candidates = collect_live_credential_candidates(account);
    let now = now_ts();
    let Some(best) = pick_best_live_credential(&candidates, now).cloned() else {
        return Ok(false);
    };
    let changed = apply_live_credential_candidate(account, &best);
    if changed {
        logger::log_info(&format!(
            "[Grok Account] 已采用最新同账号凭据: account_id={}, email={}, source={}, path={}, observed_at={}, expires_at={:?}",
            account.id,
            account.email,
            best.source.as_str(),
            best.path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "-".to_string()),
            best.observed_at,
            best.expires_at
        ));
    }
    Ok(changed)
}

/// 兼容旧调用名：行为升级为多源同账号 best-adopt。
fn adopt_live_tokens_from_account_home(account: &mut GrokAccount) -> Result<bool, String> {
    adopt_best_live_credentials(account)
}

async fn refresh_credentials_for_injection(account: &mut GrokAccount) -> Result<(), String> {
    refresh_credentials_with_exchange(
        account,
        false,
        ACCESS_REFRESH_LEAD_SECS,
        |token, endpoint, client_id| {
            Box::pin(grok_oauth::refresh_token(token, endpoint, client_id))
        },
    )
    .await
}

type GrokTokenExchange =
    for<'a> fn(
        &'a str,
        Option<&'a str>,
        Option<&'a str>,
    )
        -> futures::future::BoxFuture<'a, Result<grok_oauth::GrokTokenResponse, String>>;

type GrokQuotaQuery =
    for<'a> fn(&'a mut GrokAccount) -> futures::future::BoxFuture<'a, Result<(), String>>;

fn persist_refreshed_credentials(
    account: &GrokAccount,
    previous_access_token: &str,
) -> Result<(), String> {
    // There must be no await between receiving a rotating token and this durable checkpoint.
    // Quota requests are optional and may be cancelled independently; retain their existing cache.
    save_refreshed_account(account, previous_access_token)?;
    crate::modules::codex_local_access::sync_grok_upstream_auth_files_in_background(
        account.id.clone(),
    );
    Ok(())
}

async fn refresh_credentials_with_exchange(
    account: &mut GrokAccount,
    force: bool,
    refresh_lead: i64,
    exchange: GrokTokenExchange,
) -> Result<(), String> {
    // 先在多源中找同账号「最新可用」凭据（官方 CLI / 受管 home / 库可能已轮换 RT）
    let _ = adopt_best_live_credentials(account);
    let now = now_ts();
    let should_refresh = force
        || account
            .expires_at
            .map(|expires_at| expires_at <= now + refresh_lead)
            .unwrap_or(true);
    if !should_refresh {
        return Ok(());
    }
    let refresh_token = account
        .refresh_token
        .clone()
        .ok_or_else(|| "Grok refresh_token 为空，请重新授权".to_string())?;
    let mut result = exchange(
        &refresh_token,
        account.token_endpoint.as_deref(),
        account.oidc_client_id.as_deref(),
    )
    .await;
    let may_have_rotated = result.as_ref().is_err_and(|error| {
        let normalized = error.to_ascii_lowercase();
        normalized.contains("invalid_grant") || normalized.contains("401")
    });
    if may_have_rotated && adopt_best_live_credentials(account).unwrap_or(false) {
        if !force && access_still_usable(account.expires_at, now_ts()) {
            return Ok(());
        }
        if let Some(rotated) = account
            .refresh_token
            .as_ref()
            .filter(|token| *token != &refresh_token)
        {
            result = exchange(
                rotated,
                account.token_endpoint.as_deref(),
                account.oidc_client_id.as_deref(),
            )
            .await;
        }
    }

    match result {
        Ok(token) => {
            apply_refreshed_token(account, token);
            Ok(())
        }
        Err(error) if !force && can_reuse_grok_access_token(account, &error, now_ts()) => {
            logger::log_warn(&format!(
                "[Grok Account] 提前续期暂时失败，继续使用仍有效的 access_token: account_id={}, error={}",
                account.id, error
            ));
            Ok(())
        }
        Err(error) => Err(error),
    }
}

fn can_reuse_grok_access_token(account: &GrokAccount, error: &str, now: i64) -> bool {
    account.status.as_deref() != Some("reauth_required")
        && !account.access_token.trim().is_empty()
        && account.expires_at.is_some_and(|expiry| expiry > now + 30)
        && is_transient_grok_refresh_error(error)
}

fn is_transient_grok_refresh_error(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    if let Some(code) = lower.strip_prefix("刷新 grok token 失败: ") {
        let code = code.split_whitespace().next().unwrap_or_default();
        return matches!(
            code,
            "temporarily_unavailable" | "server_error" | "slow_down"
        ) || code
            .parse()
            .ok()
            .is_some_and(super::oauth::is_transient_http_status);
    }
    lower.starts_with("刷新 grok token 失败（")
        || (lower.starts_with("读取 grok token 刷新响应失败:")
            && super::oauth::is_transient_network_message(&lower))
}

fn apply_refreshed_token(account: &mut GrokAccount, token: grok_oauth::GrokTokenResponse) {
    account.access_token = token.access_token;
    if let Some(rotated) = normalize_text(token.refresh_token.as_deref()) {
        account.refresh_token = Some(rotated);
    }
    if let Some(id_token) = normalize_text(token.id_token.as_deref()) {
        account.id_token = Some(id_token);
    }
    if let Some(token_type) = normalize_text(token.token_type.as_deref()) {
        account.token_type = Some(token_type);
    }
    if let Some(expires_at) = token
        .expires_in
        .filter(|seconds| *seconds > 0)
        .map(|seconds| now_ts() + seconds)
    {
        account.expires_at = Some(expires_at);
        account.expires_at_raw = DateTime::from_timestamp(expires_at, 0)
            .map(|timestamp| Value::String(timestamp.to_rfc3339()));
    }
    account.auth_raw = Some(official_auth_object(account));
}

pub(crate) fn quota_client_version(detected_version: Option<String>) -> String {
    crate::modules::grok_client_version::resolve(detected_version.as_deref())
}

async fn query_quota(account: &mut GrokAccount) -> Result<(), String> {
    let client_version = quota_client_version(None);
    let client = crate::utils::http::account_proxy_builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|error| format!("创建 Grok 配额客户端失败: {}", error))?;
    crate::modules::grok_client_version::refresh_in_background(client.clone());
    // billing 是主数据源：补上与 task_usage 相同的传输重试，降低 SSL EOF 等偶发失败
    let access_token = account.access_token.clone();
    let client_version_for_billing = client_version.clone();
    let response = send_with_transport_retry("查询 Grok 配额", TRANSPORT_MAX_ATTEMPTS, || {
        cli_proxy_get(
            &client,
            BILLING_URL,
            &access_token,
            &client_version_for_billing,
        )
    })
    .await?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|error| format!("读取 Grok 配额响应失败: {}", error))?;
    if !status.is_success() {
        return Err(format!("查询 Grok 配额返回 {}", status.as_u16()));
    }
    let billing: Value =
        serde_json::from_str(&body).map_err(|error| format!("解析 Grok 配额失败: {}", error))?;
    let cli_user = cli_user_for(&client, account, &client_version).await;
    let subscriptions = if billing.get("subscriptions").is_some()
        || billing.pointer("/config/subscriptions").is_some()
        || cli_user.as_ref().and_then(user_subscription).is_some()
    {
        None
    } else {
        subscriptions_for(account, &client_version).await
    };
    let task_usage_result = task_usage_for(account).await;
    apply_quota_response(account, billing, subscriptions, cli_user, task_usage_result)
}

fn has_included_billing_usage(quota: &GrokQuota) -> bool {
    quota.weekly_limit_percent.is_some()
        || quota.is_unified_billing_user != Some(true)
            && quota.products.iter().any(|product| {
                product.usage_percent.is_some()
                    || product.used.zip(product.remaining).is_some_and(|(used, remaining)| {
                        used + remaining > 0.0
                    })
            })
}

fn apply_quota_response(
    account: &mut GrokAccount,
    billing: Value,
    subscriptions: Option<Value>,
    cli_user: Option<Value>,
    task_usage_result: Result<Value, String>,
) -> Result<(), String> {
    let quota = quota_from_payload(
        &billing,
        subscriptions.as_ref(),
        cli_user.as_ref(),
        task_usage_result.as_ref().ok(),
    );
    let has_billing_usage = has_included_billing_usage(&quota);
    let missing_previous_billing_usage = account.quota.as_ref().is_some_and(|previous| {
        let tier_changed = previous.subscription_tier.as_deref()
            .or(account.plan_type.as_deref())
            .zip(quota.subscription_tier.as_deref())
            .is_some_and(|(old, new)| !old.eq_ignore_ascii_case(new));
        let billing_mode_changed = quota.is_unified_billing_user
            .is_some_and(|new| new != previous.is_unified_billing_user.unwrap_or(false));
        has_included_billing_usage(previous) && !tier_changed && !billing_mode_changed
    });
    // A partial reply can contain on-demand billing or task counters while
    // omitting the included pool and products. Keep the last complete sample
    // until billing returns usable usage or confirms the account changed plans.
    if missing_previous_billing_usage && !has_billing_usage {
        return Err(task_usage_result.err().unwrap_or_else(|| {
            i18n::translate(&config::get_user_config().language, "grok.emptyBillingQuota", &[])
        }));
    }
    let has_usage_quota = has_billing_usage
        || quota.on_demand_cap.is_some_and(|value| value > 0.0)
        || quota.prepaid_balance.is_some_and(|value| value > 0.0)
        || quota.frequent_limit.is_some_and(|value| value > 0.0)
        || quota.occasional_limit.is_some_and(|value| value > 0.0);
    let task_usage = match task_usage_result {
        Err(error) if !has_usage_quota => return Err(error),
        result => result.ok(),
    };
    // Supplemental subscription lookups can fail while billing succeeds.
    // Preserve the last known tier until the server supplies a replacement.
    if quota.subscription_tier.is_some() {
        account.plan_type = quota.subscription_tier.clone();
    }
    account.quota = Some(quota);
    account.billing_raw = Some(billing);
    account.subscription_raw = subscriptions;
    account.task_usage_raw = task_usage;
    if let Some(user) = cli_user {
        if let Some(has_access) = user_payload(&user)
            .get("hasGrokCodeAccess")
            .or_else(|| user_payload(&user).get("has_grok_code_access"))
            .and_then(Value::as_bool)
        {
            account.has_grok_code_access = Some(has_access);
        }
        account.user_raw = Some(user);
    }
    account.usage_updated_at = Some(now_ms());
    account.quota_query_last_error = None;
    account.quota_query_last_error_at = None;
    account.status = None;
    account.status_reason = None;
    Ok(())
}

fn save_refreshed_account(
    account: &GrokAccount,
    expected_default_access_token: &str,
) -> Result<(), String> {
    {
        let _guard = ACCOUNT_LOCK.lock().map_err(|_| "获取 Grok 账号锁失败")?;
        let _store_guard = acquire_store_lock()?;
        // Deletion uses these same locks. A quota/refresh request that started earlier must
        // never recreate a removed source account and reactivate its sidecar credential.
        let path = account_path(&account.id)?;
        if !path
            .try_exists()
            .map_err(|error| format!("检查 Grok 账号文件失败: {}", error))?
        {
            return Err(format!("Grok 账号已删除，取消刷新保存: {}", account.id));
        }
        save_account_locked(account)?;
    }

    if config::get_user_config().grok_sync_official_auth_on_switch
        && !account.is_api_key_auth()
        && provider_current_state::get_current_account_id("grok")?.as_deref()
            == Some(account.id.as_str())
    {
        let auth_path = default_grok_home()?.join(AUTH_FILE);
        if !write_account_to_auth_path_if_token_matches(
            account,
            &auth_path,
            expected_default_access_token,
        )? {
            logger::log_info(&format!(
                "[Grok Account] 官方登录已被外部切换，跳过刷新回写: account_id={}",
                account.id
            ));
        }
    }
    Ok(())
}

fn token_lock_for(account_id: &str) -> Result<Arc<tokio::sync::Mutex<()>>, String> {
    let account_id = normalize_id(account_id)?;
    let mut locks = TOKEN_LOCKS
        .lock()
        .map_err(|_| "获取 Grok token 锁失败".to_string())?;
    Ok(locks
        .entry(account_id)
        .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
        .clone())
}

fn acquire_token_refresh_file_lock(account_id: &str) -> Result<SecretFileLock, String> {
    let profile = managed_profile_dir(account_id)?;
    ensure_secret_dir(&profile)?;
    acquire_secret_lock(&profile.join("token-refresh"))
}

fn refresh_error_status(error: &str) -> &'static str {
    let normalized = error.to_ascii_lowercase();
    if normalized.contains("invalid_grant")
        || normalized.contains("refresh_token 为空")
        || normalized.contains("access_denied")
    {
        "reauth_required"
    } else {
        "error"
    }
}

fn persist_refresh_failure(
    account: &mut GrokAccount,
    previous_access_token: &str,
    error: &str,
) -> Result<(), String> {
    if !is_transient_grok_refresh_error(error) {
        account.status = Some(refresh_error_status(error).to_string());
        account.status_reason = Some(error.to_string());
    }
    save_refreshed_account(account, previous_access_token)
}

const MAX_QUOTA_AUTH_RETRIES: usize = 1;

fn should_retry_quota_after_unauthorized(
    force_credentials: bool,
    retry_count: usize,
    result: &Result<(), String>,
) -> bool {
    !force_credentials
        && retry_count < MAX_QUOTA_AUTH_RETRIES
        && result
            .as_ref()
            .err()
            .map(|error| error.contains(" 401"))
            .unwrap_or(false)
}

async fn refresh_account_inner(
    account_id: &str,
    force_credentials: bool,
) -> Result<GrokAccountView, String> {
    crate::modules::platform_account_proxy::with_route("grok", account_id, async {
        refresh_account_inner_with_io(
            account_id,
            force_credentials,
            |token, endpoint, client_id| {
                Box::pin(grok_oauth::refresh_token(token, endpoint, client_id))
            },
            |account| Box::pin(query_quota(account)),
        )
        .await
    }).await
}

pub(crate) fn cursor_session_help() -> String {
    i18n::translate(&config::get_user_config().language, "grok.cursorSession", &[])
}

// Cursor sessions are renewed by Grok CLI. Read a newer matching record locally
// without calling xAI's token or billing endpoints or writing back into the CLI.
async fn sync_cursor_session(account_id: &str) -> Result<GrokAccount, String> {
    let id = account_id.to_owned();
    tokio::task::spawn_blocking(move || sync_cursor_session_blocking(&id))
        .await
        .map_err(|error| error.to_string())?
}

fn sync_cursor_session_blocking(id: &str) -> Result<GrokAccount, String> {
    let _guard = ACCOUNT_LOCK.lock().map_err(|_| "获取 Grok 账号锁失败")?;
    let _store_guard = acquire_store_lock()?;
    let mut current = load_account(id).ok_or_else(|| format!("Grok 账号不存在: {id}"))?;
    if !current.is_cursor_session() {
        return Err(cursor_session_help());
    }
    if adopt_best_live_credentials(&mut current)? {
        save_account_locked(&current)?;
    }
    Ok(current)
}

async fn refresh_account_inner_with_io(
    account_id: &str,
    force_credentials: bool,
    exchange: GrokTokenExchange,
    query: GrokQuotaQuery,
) -> Result<GrokAccountView, String> {
    let token_lock = token_lock_for(account_id)?;
    let _token_guard = token_lock.lock().await;
    let _file_guard = acquire_token_refresh_file_lock(account_id)?;
    let mut account =
        load_account(account_id).ok_or_else(|| format!("Grok 账号不存在: {}", account_id))?;
    if account.is_cursor_session() {
        return sync_cursor_session(account_id).await.map(|saved| GrokAccountView::from(&saved));
    }
    if account.is_api_key_auth() {
        if account.resolved_api_key().is_none() {
            account.status = Some("error".to_string());
            account.status_reason = Some("API Key 为空".to_string());
            save_account_locked(&account)?;
            return Err("Grok API Key 账号缺少 api_key".to_string());
        }
        account.status = Some("normal".to_string());
        account.status_reason = None;
        account.quota_query_last_error = None;
        account.quota_query_last_error_at = None;
        account.usage_updated_at = Some(now_ms());
        account.last_used = now_ms();
        save_account_locked(&account)?;
        return Ok(GrokAccountView::from(&account));
    }
    let mut previous_access_token = account.access_token.clone();
    if let Err(error) =
        refresh_credentials_with_exchange(&mut account, force_credentials, ACCESS_USABLE_LEAD_SECS, exchange).await
    {
        persist_refresh_failure(&mut account, &previous_access_token, &error)?;
        return Err(error);
    }
    persist_refreshed_credentials(&account, &previous_access_token)?;
    previous_access_token = account.access_token.clone();

    let mut quota_result = query(&mut account).await;
    let mut quota_auth_retries = 0;
    while should_retry_quota_after_unauthorized(
        force_credentials,
        quota_auth_retries,
        &quota_result,
    ) {
        quota_auth_retries += 1;
        match refresh_credentials_with_exchange(&mut account, true, ACCESS_USABLE_LEAD_SECS, exchange).await {
            Ok(()) => {
                persist_refreshed_credentials(&account, &previous_access_token)?;
                previous_access_token = account.access_token.clone();
                quota_result = query(&mut account).await;
            }
            Err(error) => {
                persist_refresh_failure(&mut account, &previous_access_token, &error)?;
                return Err(error);
            }
        }
    }
    if let Err(error) = quota_result {
        // 软失败：保留上次成功的 quota/plan 缓存，仅记录错误，避免后台刷新把界面刷成空
        account.quota_query_last_error = Some(error.clone());
        account.quota_query_last_error_at = Some(now_ms());
        logger::log_warn(&format!(
            "[Grok Account] 配额查询失败（保留缓存展示）: account_id={}, error={}",
            account.id, error
        ));
    }
    save_refreshed_account(&account, &previous_access_token)?;
    Ok(GrokAccountView::from(&account))
}

pub async fn prepare_account_for_injection(account_id: &str) -> Result<GrokAccount, String> {
    let token_lock = token_lock_for(account_id)?;
    let _token_guard = token_lock.lock().await;
    let _file_guard = acquire_token_refresh_file_lock(account_id)?;
    let mut account =
        load_account(account_id).ok_or_else(|| format!("Grok 账号不存在: {}", account_id))?;
    if account.is_cursor_session() {
        return sync_cursor_session(account_id).await;
    }
    if account.is_api_key_auth() {
        if account.resolved_api_key().is_none() {
            return Err("Grok API Key 账号缺少 api_key".to_string());
        }
        account.last_used = now_ms();
        save_account_locked(&account)?;
        return Ok(account);
    }
    let previous_access_token = account.access_token.clone();
    if let Err(error) = refresh_credentials_for_injection(&mut account).await {
        persist_refresh_failure(&mut account, &previous_access_token, &error)?;
        return Err(error);
    }
    save_refreshed_account(&account, &previous_access_token)?;
    Ok(account)
}

pub async fn refresh_account(account_id: &str) -> Result<GrokAccountView, String> {
    refresh_account_inner(account_id, false).await
}

pub async fn force_refresh_account(account_id: &str) -> Result<GrokAccountView, String> {
    refresh_account_inner(account_id, true).await
}

pub async fn refresh_all_accounts() -> Result<Vec<(String, Result<GrokAccountView, String>)>, String>
{
    use futures::future::join_all;
    use std::sync::Arc;
    use tokio::sync::Semaphore;

    // 多账号时全串行易拖垮 IPC/超时；过高并发会触发上游限流与 token 旋转压力。
    // 每账号有独立 token 锁，跨账号限流并发是安全的。
    const MAX_CONCURRENT: usize = 3;
    let ids: Vec<String> = load_index()?
        .accounts
        .into_iter()
        .map(|item| item.id)
        .collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }

    let semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT));
    let tasks: Vec<_> = ids
        .into_iter()
        .map(|account_id| {
            let semaphore = semaphore.clone();
            async move {
                let _permit = semaphore
                    .acquire_owned()
                    .await
                    .map_err(|error| format!("获取 Grok 刷新并发许可失败: {}", error))?;
                let result = refresh_account(&account_id).await;
                Ok::<(String, Result<GrokAccountView, String>), String>((account_id, result))
            }
        })
        .collect();

    let mut results = Vec::with_capacity(tasks.len());
    for task in join_all(tasks).await {
        match task {
            Ok(item) => results.push(item),
            Err(error) => return Err(error),
        }
    }
    Ok(results)
}

pub fn current_account_id() -> Result<Option<String>, String> {
    if !config::get_user_config().grok_sync_official_auth_on_switch {
        return Ok(None);
    }
    if let Some(tracked) = provider_current_state::get_current_account_id("grok")? {
        if load_account(&tracked).is_some_and(|account| account.is_api_key_auth()) {
            return Ok(Some(tracked));
        }
    }
    reconcile_current_account_id()
}

pub fn accounts_index_path_string() -> Result<String, String> {
    Ok(crate::modules::provider_account_index::storage_path::<GrokAccountIndex>(&index_path()?)?
        .to_string_lossy().into_owned())
}

fn remaining_percent_from_used_total(used: f64, total: f64) -> Option<i32> {
    if !used.is_finite() || !total.is_finite() || total <= 0.0 {
        return None;
    }
    Some(remaining_percent_from_used_pct(used / total * 100.0))
}

fn remaining_percent_from_used_pct(used_percent: f64) -> i32 {
    // Match the official CLI: 99.99% used still has 1% displayed allowance.
    (100.0 - used_percent.clamp(0.0, 100.0).floor()) as i32
}

/// 与账号页/概览可见桶对齐：周额度 + productUsage + 任务/按量。
fn quota_remaining_metrics(account: &GrokAccountView) -> Vec<(String, i32)> {
    let Some(quota) = account.quota.as_ref() else {
        return Vec::new();
    };
    let mut metrics = Vec::new();
    // 周总池（creditUsagePercent / weeklyCredits）剩余
    if let Some(used_pct) = quota.weekly_limit_percent {
        metrics.push((
            "weekly".to_string(),
            remaining_percent_from_used_pct(used_pct),
        ));
    } else if let (Some(used), Some(total)) = (quota.weekly_used, quota.weekly_total) {
        if let Some(remaining) = remaining_percent_from_used_total(used, total) {
            metrics.push(("weekly".to_string(), remaining));
        }
    }
    if quota.is_unified_billing_user == Some(true) {
        return metrics;
    }
    for product in &quota.products {
        let remaining = match (product.used, product.total) {
            (Some(used), Some(total)) => remaining_percent_from_used_total(used, total),
            _ => product
                .usage_percent
                .map(remaining_percent_from_used_pct)
                .or_else(|| match (product.used, product.remaining, product.total) {
                    (None, Some(remaining), Some(total)) if total > 0.0 => {
                        remaining_percent_from_used_total((total - remaining).max(0.0), total)
                    }
                    _ => None,
                }),
        };
        if let Some(remaining) = remaining {
            metrics.push((product.product.clone(), remaining));
        }
    }
    if let (Some(used), Some(limit)) = (quota.frequent_usage, quota.frequent_limit) {
        if let Some(remaining) = remaining_percent_from_used_total(used, limit) {
            metrics.push(("frequent".to_string(), remaining));
        }
    }
    if let (Some(used), Some(limit)) = (quota.occasional_usage, quota.occasional_limit) {
        if let Some(remaining) = remaining_percent_from_used_total(used, limit) {
            metrics.push(("occasional".to_string(), remaining));
        }
    }
    if quota.on_demand_enabled != Some(false) {
        if let (Some(used), Some(cap)) = (quota.on_demand_used, quota.on_demand_cap) {
            if let Some(remaining) = remaining_percent_from_used_total(used, cap) {
                metrics.push(("on-demand".to_string(), remaining));
            }
        }
    }
    metrics
}

fn clear_quota_alert_cooldown(account_id: &str, threshold: i32) {
    if let Ok(mut state) = QUOTA_ALERT_LAST_SENT.lock() {
        state.remove(&format!("{}:{}", account_id, threshold));
    }
}

pub fn run_quota_alert_if_needed() -> Result<(), String> {
    let config = crate::modules::config::get_user_config();
    if !config.grok_quota_alert_enabled {
        return Ok(());
    }
    let threshold = config.grok_quota_alert_threshold.clamp(0, 100);
    let accounts = list_accounts_checked()?;
    let now = now_ts();

    // 无全局「当前账号」：对每个已有配额数据的账号独立预警。
    for current in &accounts {
        let metrics = quota_remaining_metrics(current);
        if metrics.is_empty() {
            clear_quota_alert_cooldown(&current.id, threshold);
            continue;
        }
        let lowest = metrics
            .iter()
            .map(|(_, remaining)| *remaining)
            .min()
            .unwrap_or(100);
        let low_products: Vec<String> = metrics
            .iter()
            .filter(|(_, remaining)| *remaining <= threshold)
            .map(|(name, _)| name.clone())
            .collect();
        if low_products.is_empty() {
            clear_quota_alert_cooldown(&current.id, threshold);
            continue;
        }

        let cooldown_key = format!("{}:{}", current.id, threshold);
        if let Ok(mut state) = QUOTA_ALERT_LAST_SENT.lock() {
            if state
                .get(&cooldown_key)
                .map(|sent_at| now - *sent_at < QUOTA_ALERT_COOLDOWN_SECONDS)
                .unwrap_or(false)
            {
                continue;
            }
            state.insert(cooldown_key, now);
        }

        let recommendation = accounts
            .iter()
            .filter(|account| account.id != current.id)
            .filter(|account| {
                account.quota_query_last_error.is_none()
                    && account
                        .status
                        .as_deref()
                        .map(|status| matches!(status, "normal" | "ok"))
                        .unwrap_or(true)
            })
            .filter_map(|account| {
                let minimum = quota_remaining_metrics(account)
                    .into_iter()
                    .map(|(_, remaining)| remaining)
                    .min()?;
                if minimum <= 0 {
                    return None;
                }
                Some((account, minimum))
            })
            .max_by_key(|(_, minimum)| *minimum)
            .map(|(account, _)| account);
        crate::modules::account::dispatch_quota_alert(
            &crate::modules::account::QuotaAlertPayload {
                platform: "grok".to_string(),
                current_account_id: current.id.clone(),
                current_email: current.email.clone(),
                threshold,
                threshold_display: None,
                lowest_percentage: lowest,
                low_models: low_products,
                recommended_account_id: recommendation.map(|account| account.id.clone()),
                recommended_email: recommendation.map(|account| account.email.clone()),
                triggered_at: now,
            },
        );
    }
    Ok(())
}

#[cfg(test)]
#[path = "grok_auth_registry_tests.rs"]
mod auth_registry_tests;
