use std::{
    collections::{HashMap, HashSet},
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        LazyLock, Mutex,
    },
};

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::models::workbuddy::WorkbuddyAccount;

use super::{atomic_write, secure_account_storage, workbuddy_account, workbuddy_auth_crypto};

const PLATFORM: &str = "workbuddy_ai";
static SWITCH: Mutex<()> = Mutex::new(());
static WRITE: Mutex<()> = Mutex::new(());
static EMAILS_GENERATION: AtomicU64 = AtomicU64::new(0);

type AccountsByEmail = HashMap<String, Vec<String>>;
struct IndexedEmails {
    directory: PathBuf,
    modified: Option<std::time::SystemTime>,
    generation: u64,
    accounts: AccountsByEmail,
}
static EMAIL_INDEX: Mutex<Option<IndexedEmails>> = Mutex::new(None);

fn email_index_stamp(directory: &Path) -> Option<std::time::SystemTime> {
    fs::metadata(directory).ok()?.modified().ok()
}

fn update_email_index(path: &Path, id: &str, email: Option<&str>) {
    let generation = EMAILS_GENERATION
        .fetch_add(1, Ordering::AcqRel)
        .wrapping_add(1);
    let Some(directory) = path.parent() else {
        return;
    };
    let modified = email_index_stamp(directory);
    let Ok(mut index) = EMAIL_INDEX.lock() else {
        return;
    };
    if let Some(index) = index.as_mut() {
        if directory != index.directory.as_path() {
            return;
        }
        index.accounts.retain(|_, ids| {
            ids.retain(|existing| existing != id);
            !ids.is_empty()
        });
        if let Some(email) = email {
            index.accounts
                .entry(email.trim().to_ascii_lowercase())
                .or_default()
                .push(id.to_owned());
        }
        index.modified = modified;
        index.generation = generation;
    }
}

/// WorkBuddy AI's desktop accounts have no on-disk index. Cache the IDs only
/// when an external login needs email matching, and invalidate on local writes.
pub(super) fn account_ids_for_email(email: &str) -> Result<Vec<String>, String> {
    static BUILD: Mutex<()> = Mutex::new(());
    let directory = directory()?;
    let generation = EMAILS_GENERATION.load(Ordering::Acquire);
    let modified = email_index_stamp(&directory);
    let email = email.trim().to_ascii_lowercase();
    let cached = || {
        let index = EMAIL_INDEX.lock().ok()?;
        let index = index.as_ref()?;
        (index.directory == directory && index.generation == generation && index.modified == modified)
            .then(|| index.accounts.get(&email).cloned().unwrap_or_default())
    };
    if let Some(ids) = cached() {
        return Ok(ids);
    }
    let _guard = BUILD.try_lock().map_err(|error| error.to_string())?;
    if let Some(ids) = cached() {
        return Ok(ids);
    }
    let mut emails = AccountsByEmail::new();
    for account in list()? {
        emails
            .entry(account.email.trim().to_ascii_lowercase())
            .or_default()
            .push(account.id);
    }
    let modified_after_read = email_index_stamp(&directory);
    let mut index = EMAIL_INDEX.lock().map_err(|error| error.to_string())?;
    if generation != EMAILS_GENERATION.load(Ordering::Acquire)
        || modified != modified_after_read
    {
        return Err("WorkBuddy AI accounts changed during email lookup".into());
    }
    let ids = emails.get(&email).cloned().unwrap_or_default();
    *index = Some(IndexedEmails { directory, modified, generation, accounts: emails });
    Ok(ids)
}

// Refresh tokens can rotate server-side. A second request with the same
// account's old token must not race the first request.
static REFRESHING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

pub struct RefreshGuard(String);

impl RefreshGuard {
    pub fn acquire(id: &str) -> Result<Self, String> {
        let mut pending = REFRESHING.lock().map_err(|error| error.to_string())?;
        if !pending.insert(id.to_owned()) {
            return Err("WORKBUDDY_AI_REFRESH_IN_PROGRESS".into());
        }
        Ok(Self(id.to_owned()))
    }
}

impl Drop for RefreshGuard {
    fn drop(&mut self) {
        if let Ok(mut pending) = REFRESHING.lock() {
            pending.remove(&self.0);
        }
    }
}

fn directory() -> Result<PathBuf, String> {
    Ok(super::account::get_data_dir()?.join("workbuddy_ai_accounts"))
}

fn account_path(id: &str) -> Result<PathBuf, String> {
    let suffix = id
        .strip_prefix("workbuddy_ai_")
        .ok_or("WORKBUDDY_AI_INVALID_ID")?;
    if suffix.len() != 64 || !suffix.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("WORKBUDDY_AI_INVALID_ID".into());
    }
    Ok(directory()?.join(format!("{id}.json")))
}

pub(super) fn read_optional(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

pub fn load(id: &str) -> Result<WorkbuddyAccount, String> {
    let path = account_path(id)?;
    let content = read_optional(&path)?.ok_or("WORKBUDDY_AI_ACCOUNT_NOT_FOUND")?;
    secure_account_storage::deserialize_encrypted_snapshot(&content)
}

fn list_inner(tolerate_unreadable: bool) -> Result<Vec<WorkbuddyAccount>, String> {
    let entries = match fs::read_dir(directory()?) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.to_string()),
    };
    let mut accounts = Vec::new();
    for entry in entries {
        let path = entry.map_err(|error| error.to_string())?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            if let Some(id) = path.file_stem().and_then(|id| id.to_str()) {
                match load(id) {
                    Ok(account) => accounts.push(account),
                    Err(error) if tolerate_unreadable => {
                        super::logger::log_warn(&format!(
                            "[WorkBuddy AI Checkin] 跳过无法读取的账号文件: id={}, error={}",
                            id, error
                        ));
                    }
                    Err(error) => return Err(error),
                }
            }
        }
    }
    accounts.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(accounts)
}

pub fn list() -> Result<Vec<WorkbuddyAccount>, String> {
    list_inner(false)
}

pub(crate) fn list_available() -> Result<Vec<WorkbuddyAccount>, String> {
    list_inner(true)
}

fn write(account: &WorkbuddyAccount) -> Result<(), String> {
    let path = account_path(&account.id)?;
    let content = secure_account_storage::serialize_account_file(PLATFORM, account)?;
    atomic_write::write_secret_string_atomic_if_changed(&path, &content).map(|changed| {
        if changed {
            update_email_index(&path, &account.id, Some(&account.email));
        }
    })
}

fn identity(session: &Value) -> Result<String, String> {
    let account = &session["account"];
    let uid = account["uid"]
        .as_str()
        .filter(|uid| !uid.trim().is_empty())
        .ok_or("WORKBUDDY_AI_MISSING_ACCOUNT_ID")?;
    let enterprise = account["enterpriseId"].as_str().filter(|id| !id.is_empty());
    let identity = serde_json::to_vec(&(uid, enterprise)).map_err(|error| error.to_string())?;
    Ok(format!("{PLATFORM}_{:x}", Sha256::digest(identity)))
}

pub fn store_session(session: Value) -> Result<WorkbuddyAccount, String> {
    store_session_inner(session, None)
}

pub fn store_refreshed_session(
    previous: &WorkbuddyAccount,
    session: Value,
) -> Result<WorkbuddyAccount, String> {
    store_session_inner(session, Some(previous))
}

fn store_session_inner(
    session: Value,
    refreshing: Option<&WorkbuddyAccount>,
) -> Result<WorkbuddyAccount, String> {
    let id = identity(&session)?;
    let token = session["auth"]["accessToken"]
        .as_str()
        .filter(|token| !token.trim().is_empty())
        .ok_or("WORKBUDDY_AI_MISSING_ACCESS_TOKEN")?
        .to_string();
    if !session["accounts"].is_array() || !session["allAccounts"].is_array() {
        return Err("WORKBUDDY_AI_INVALID_SESSION".into());
    }
    let payload = workbuddy_account::build_local_import_payload(token, Some(session), None);
    let _guard = WRITE.lock().map_err(|error| error.to_string())?;
    let path = account_path(&id)?;
    let previous = read_optional(&path)?
        .map(|content| {
            secure_account_storage::deserialize_encrypted_snapshot::<WorkbuddyAccount>(&content)
        })
        .transpose()?;
    if let Some(expected) = refreshing {
        if id != expected.id
            || !previous
                .as_ref()
                .is_some_and(|current| current.auth_raw == expected.auth_raw)
        {
            return Err("WORKBUDDY_AI_ACCOUNT_CHANGED".into());
        }
    }
    let now = chrono::Utc::now().timestamp();
    let mut account: WorkbuddyAccount = serde_json::from_value(serde_json::json!({
        "id": id,
        "email": payload.email,
        "access_token": payload.access_token,
        "created_at": previous.as_ref().map_or(now, |value| value.created_at),
        "last_used": now,
    }))
    .map_err(|error| error.to_string())?;
    account.uid = payload.uid;
    account.nickname = payload.nickname;
    account.enterprise_id = payload.enterprise_id;
    account.enterprise_name = payload.enterprise_name;
    account.refresh_token = payload.refresh_token;
    account.token_type = payload.token_type;
    account.expires_at = payload.expires_at;
    account.domain = payload.domain;
    account.plan_type = payload.profile_raw.as_ref().and_then(|raw| {
        raw["editionType"]
            .as_str()
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    });
    account.auth_raw = payload.auth_raw;
    account.profile_raw = payload.profile_raw;
    account.status = payload.status;
    if let Some(previous) = previous {
        account.tags = previous.tags;
        account.last_switched_at = previous.last_switched_at;
        account.quota_raw = previous.quota_raw;
        account.quota_query_last_error = previous.quota_query_last_error;
        account.quota_query_last_error_at = previous.quota_query_last_error_at;
        account.usage_updated_at = previous.usage_updated_at;
        account.last_checkin_time = previous.last_checkin_time;
        account.checkin_streak = previous.checkin_streak;
        account.checkin_rewards = previous.checkin_rewards;
    }
    write(&account)?;
    Ok(account)
}

pub fn update_quota(
    id: &str,
    access_token: &str,
    result: Result<Value, String>,
) -> Result<WorkbuddyAccount, String> {
    let _guard = WRITE.lock().map_err(|error| error.to_string())?;
    let mut account = load(id)?;
    if account.access_token != access_token {
        return Ok(account);
    }
    match result {
        Ok(value) => {
            account.quota_raw = Some(serde_json::json!({"userResource": value}));
            account.usage_updated_at = Some(chrono::Utc::now().timestamp_millis());
            account.quota_query_last_error = None;
            account.quota_query_last_error_at = None;
        }
        Err(error) => {
            account.quota_query_last_error = Some(error);
            account.quota_query_last_error_at = Some(chrono::Utc::now().timestamp_millis());
        }
    }
    write(&account)?;
    drop(_guard);
    if let Err(error) = alert_if_low(&account) {
        super::logger::log_warn(&format!("[WorkBuddy AI] Credit alert: {error}"));
    }
    Ok(account)
}

fn remaining_percent(account: &WorkbuddyAccount, now_ms: i64) -> Option<i32> {
    if account.quota_query_last_error.is_some() {
        return None;
    }
    let credits = super::automation::workbuddy_credits::read(account, now_ms);
    let total = credits.packages.iter().map(|p| p.total).sum::<Option<f64>>()?;
    let remaining = credits.remaining_credits?;
    (total > 0.0 && total.is_finite() && remaining.is_finite())
        .then(|| (remaining * 100.0 / total).floor() as i32)
}

fn alert_if_low(account: &WorkbuddyAccount) -> Result<(), String> {
    let cfg = super::config::get_user_config();
    let threshold = cfg.workbuddy_ai_quota_alert_threshold;
    if !cfg.workbuddy_ai_quota_alert_enabled || threshold <= 0 {
        return Ok(());
    }
    let now = chrono::Utc::now();
    let Some(percent) = remaining_percent(account, now.timestamp_millis()) else {
        return Ok(());
    };
    if percent >= threshold || current_id()?.as_deref() != Some(account.id.as_str()) {
        return Ok(());
    }
    static ALERTS: LazyLock<Mutex<std::collections::HashMap<String, i64>>> =
        LazyLock::new(|| Mutex::new(std::collections::HashMap::new()));
    {
        let mut recent = ALERTS.lock().map_err(|e| e.to_string())?;
        recent.retain(|_, sent| now.timestamp() - *sent < 600);
        if recent.contains_key(&account.id) {
            return Ok(());
        }
        recent.insert(account.id.clone(), now.timestamp());
    }
    let recommended = list_available()
        .unwrap_or_else(|error| {
            super::logger::log_warn(&format!("[WorkBuddy AI] Credit suggestions: {error}"));
            Vec::new()
        })
        .into_iter()
        .filter(|other| other.id != account.id)
        .filter_map(|other| {
            let left = remaining_percent(&other, now.timestamp_millis())?;
            (left >= threshold).then_some((left, other.id, other.email))
        })
        .max_by_key(|item| item.0);
    super::account::dispatch_quota_alert(&super::account::QuotaAlertPayload {
        platform: PLATFORM.into(),
        current_account_id: account.id.clone(),
        current_email: account.email.clone(),
        threshold,
        threshold_display: None,
        lowest_percentage: percent,
        low_models: vec!["WorkBuddy AI".into()],
        recommended_account_id: recommended.as_ref().map(|item| item.1.clone()),
        recommended_email: recommended.map(|item| item.2),
        triggered_at: now.timestamp(),
    });
    Ok(())
}

#[test]
fn workbuddy_ai_alert_requires_fresh_credits_with_known_capacity() {
    let mut account: WorkbuddyAccount = serde_json::from_value(serde_json::json!({
        "id": "workbuddy_ai_test", "email": "test@example.org", "access_token": "",
        "created_at": 0, "last_used": 0,
        "quota_raw": {"userResource":{"data":{"resourceSummary":{"Packages":[
            {"CycleTotalCapacity":100, "CycleRemainCapacity":0},
            {"CycleTotalCapacity":100, "CycleRemainCapacity":39}
        ]}}}}
    })).unwrap();
    assert_eq!(remaining_percent(&account, 0), Some(19));
    account.quota_query_last_error = Some("offline".into());
    assert_eq!(remaining_percent(&account, 0), None);
    account.quota_query_last_error = None;
    let rows = &mut account.quota_raw.as_mut().unwrap()["userResource"]["data"]["resourceSummary"]["Packages"];
    rows[1]["CycleTotalCapacity"] = Value::Null;
    assert_eq!(remaining_percent(&account, 0), None);
}

pub fn update_tags(id: &str, tags: Vec<String>) -> Result<WorkbuddyAccount, String> {
    let _guard = WRITE.lock().map_err(|error| error.to_string())?;
    let mut account = load(id)?;
    account.tags = Some(tags);
    write(&account)?;
    Ok(account)
}

fn local_date(timestamp: i64) -> Option<chrono::NaiveDate> {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_opt(timestamp, 0)
        .single()
        .map(|datetime| datetime.date_naive())
}

pub fn update_checkin_info(
    id: &str,
    last_checkin_time: Option<i64>,
    streak: Option<i32>,
    rewards: Option<Value>,
) -> Result<WorkbuddyAccount, String> {
    let _guard = WRITE.lock().map_err(|error| error.to_string())?;
    let mut account = load(id)?;
    apply_checkin_result(&mut account, last_checkin_time, streak, rewards);
    write(&account)?;
    Ok(account)
}

fn apply_checkin_result(
    account: &mut WorkbuddyAccount,
    last_checkin_time: Option<i64>,
    streak: Option<i32>,
    rewards: Option<Value>,
) {
    let previous_time = account.last_checkin_time;
    if let Some(time) = last_checkin_time {
        account.last_checkin_time = Some(time);
    }
    account.checkin_streak = streak.or_else(|| {
        inferred_streak(previous_time?, last_checkin_time?, account.checkin_streak)
    });
    if rewards.is_some() {
        account.checkin_rewards = rewards;
    }
}

pub fn delete(ids: Vec<String>) -> Result<(), String> {
    let paths = ids
        .iter()
        .map(|id| account_path(id))
        .collect::<Result<Vec<_>, _>>()?;
    let _guard = WRITE.lock().map_err(|error| error.to_string())?;
    for (id, path) in ids.iter().zip(paths) {
        atomic_write::remove_file_locked(&path)?;
        update_email_index(&path, id, None);
    }
    Ok(())
}

pub fn import_json(content: &str) -> Result<Vec<WorkbuddyAccount>, String> {
    let value: Value = serde_json::from_str(content).map_err(|error| error.to_string())?;
    let items = match value {
        Value::Array(items) => items,
        item => vec![item],
    };
    let accounts = items
        .into_iter()
        .map(|value| {
            let account: WorkbuddyAccount =
                serde_json::from_value(value).map_err(|error| error.to_string())?;
            let session = account
                .auth_raw
                .as_ref()
                .ok_or("WORKBUDDY_AI_MISSING_SESSION")?;
            if identity(session)? != account.id
                || session["auth"]["accessToken"].as_str() != Some(account.access_token.as_str())
            {
                return Err("WORKBUDDY_AI_INVALID_BACKUP".into());
            }
            Ok(account)
        })
        .collect::<Result<Vec<_>, String>>()?;
    let _guard = WRITE.lock().map_err(|error| error.to_string())?;
    for account in &accounts {
        write(account)?;
    }
    Ok(accounts)
}

fn resolve_auth_path(root: &Path, shared: &Path) -> Result<PathBuf, String> {
    const NAME: &str = "workbuddy-desktop-ai.info";
    let local = root.join("auth").join(NAME);
    // 5.13 leaves the pre-migration login on disk, even after an explicit logout.
    if workbuddy_account::uses_instance_auth(&local)? {
        return Ok(local);
    }
    Ok(shared.join(NAME))
}

fn auth_path() -> Result<PathBuf, String> {
    let root = super::workbuddy_session_transfer::get_default_workbuddy_ai_config_dir()?;
    let shared = workbuddy_account::get_workbuddy_shared_auth_dir()
        .ok_or("WORKBUDDY_AI_AUTH_PATH_UNAVAILABLE")?;
    resolve_auth_path(&root, &shared)
}

fn decode(raw: &str, prepare: bool) -> Result<Value, String> {
    let value: Value = serde_json::from_str(raw).map_err(|error| error.to_string())?;
    if prepare && workbuddy_auth_crypto::contains_encrypted_wrapper(&value) {
        workbuddy_auth_crypto::prepare_international()?;
    }
    workbuddy_auth_crypto::decode_for_edition(&value, true)
}

pub fn current_id() -> Result<Option<String>, String> {
    let path = auth_path()?;
    if workbuddy_account::workbuddy_logout_marker_path(&path).try_exists().map_err(|e| e.to_string())? {
        return Ok(None);
    }
    let Some(raw) = read_optional(&path)? else {
        return Ok(None);
    };
    // Identity fields are clear even when the credential fields are encrypted.
    let session = serde_json::from_str(&raw).map_err(|error| error.to_string())?;
    let id = identity(&session)?;
    Ok(account_path(&id)?.is_file().then_some(id))
}

pub fn import_local() -> Result<WorkbuddyAccount, String> {
    let path = auth_path()?;
    let marker = workbuddy_account::workbuddy_logout_marker_path(&path);
    if marker.try_exists().map_err(|e| e.to_string())? {
        return Err("WORKBUDDY_AI_NO_LOCAL_LOGIN".into());
    }
    let raw = read_optional(&path)?.ok_or("WORKBUDDY_AI_NO_LOCAL_LOGIN")?;
    let session = decode(&raw, true)?;
    if marker.try_exists().map_err(|e| e.to_string())? || auth_path()? != path {
        return Err("WORKBUDDY_AI_NO_LOCAL_LOGIN".into());
    }
    store_session(session)
}

pub(crate) const MISSING_APP_PATH: &str = "APP_PATH_NOT_FOUND:workbuddy_ai";
pub(crate) const SWITCHED_MISSING_APP_PATH: &str = "APP_PATH_MISSING_AFTER_SWITCH:workbuddy_ai";

pub(crate) fn executable_at(path: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let bundle = if path.is_dir() {
            path
        } else {
            path.ancestors().nth(3)?
        };
        let executable = bundle.join("Contents/MacOS/Electron");
        if !executable.is_file() || (path != bundle && path != executable) {
            return None;
        }
        let info = plist::Value::from_file(bundle.join("Contents/Info.plist"))
            .ok()?
            .into_dictionary()?;
        return (info.get("CFBundleIdentifier")?.as_string()? == "com.workbuddy.workbuddy-ai")
            .then_some(executable);
    }
    #[cfg(target_os = "windows")]
    {
        let executable = if path.is_dir() { path.join("WorkBuddyAI.exe") } else { path.to_owned() };
        return (executable.is_file() && executable.file_name()?.to_str()?.eq_ignore_ascii_case("WorkBuddyAI.exe"))
            .then_some(executable);
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = path;
        None
    }
}

#[cfg(target_os = "windows")]
pub(super) const WINDOWS_LAUNCHER_PATHS: &[&str] = &[
    r"WorkBuddy AI\WorkBuddyAI.exe",
    r"workbuddy-ai\WorkBuddyAI.exe",
    r"WorkBuddyAI\WorkBuddyAI.exe",
];

#[cfg(target_os = "windows")]
fn launcher_under(root: PathBuf) -> Option<PathBuf> {
    WINDOWS_LAUNCHER_PATHS
        .iter()
        .find_map(|path| executable_at(&root.join(path)))
}

pub(crate) fn detect_executable() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let system = PathBuf::from("/Applications/WorkBuddy AI.app");
        let user = dirs::home_dir().map(|home| home.join("Applications/WorkBuddy AI.app"));
        return std::iter::once(system).chain(user).find_map(|path| executable_at(&path));
    }
    #[cfg(target_os = "windows")]
    {
        let local = std::env::var_os("LOCALAPPDATA").map(|path| PathBuf::from(path).join("Programs"));
        let system = ["ProgramFiles", "ProgramFiles(x86)"].into_iter().filter_map(std::env::var_os);
        return local
            .into_iter()
            .chain(system.map(PathBuf::from))
            .find_map(launcher_under);
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    None
}

#[cfg(all(test, target_os = "windows"))]
#[test]
fn detects_workbuddy_ai_launcher_without_accepting_versioned_apps() {
    let root = tempfile::tempdir().unwrap();
    let install = root.path().join("WorkBuddyAI");
    let app = install.join("versions/5.12.5/WorkBuddyAI-app.exe");
    std::fs::create_dir_all(app.parent().unwrap()).unwrap();
    std::fs::write(&app, []).unwrap();
    assert_eq!(executable_at(&app), None);
    assert_eq!(launcher_under(root.path().to_owned()), None);

    let launcher = install.join("WorkBuddyAI.exe");
    std::fs::write(&launcher, []).unwrap();
    assert_eq!(launcher_under(root.path().to_owned()), Some(launcher.clone()));
    assert_eq!(executable_at(&install), Some(launcher));
}

pub(super) fn resolve_executable() -> Result<PathBuf, String> {
    let config = super::config::get_user_config();
    let path = config.workbuddy_ai_app_path.trim();
    if !path.is_empty() {
        return executable_at(Path::new(path)).ok_or_else(|| MISSING_APP_PATH.into());
    }
    detect_executable().ok_or_else(|| MISSING_APP_PATH.into())
}

pub fn launch_current() -> Result<(), String> {
    let _switch = SWITCH.try_lock().map_err(|_| "WORKBUDDY_AI_SWITCH_IN_PROGRESS")?;
    launch(&resolve_executable()?)
}

#[cfg(target_os = "macos")]
fn stop(executable: &Path) -> Result<(), String> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::Always)
            .with_cmd(UpdateKind::Always),
    );
    for (pid, process) in system.processes() {
        if process.exe() == Some(executable)
            && !process.cmd().iter().skip(1).any(|arg| {
                let arg = arg.to_string_lossy();
                arg.ends_with("/daemon-app-server-entry.js")
                    || arg.contains("/app.asar.unpacked/cli/bin/")
            })
            && !process
                .cmd()
                .iter()
                .any(|arg| arg.to_string_lossy().starts_with("--type="))
        {
            super::process::close_pid(pid.as_u32(), 10)?;
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn stop(executable: &Path) -> Result<(), String> {
    super::process::close_processes_by_exact_exe_paths(&[executable.to_path_buf()], 10).map(|_| ())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn stop(_executable: &Path) -> Result<(), String> {
    Err("WORKBUDDY_AI_APP_NOT_FOUND".into())
}

fn launch(executable: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let bundle = executable
            .ancestors()
            .nth(3)
            .ok_or("WORKBUDDY_AI_APP_NOT_FOUND")?;
        let mut command = Command::new("/usr/bin/open");
        super::process::append_platform_proxy_env_to_open_args(&mut command, PLATFORM);
        let status = command.arg("-a")
            .arg(bundle)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|error| error.to_string())?;
        if !status.success() {
            return Err("WORKBUDDY_AI_LAUNCH_FAILED".into());
        }
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let mut command = Command::new(executable);
        super::process::apply_platform_proxy_env_to_command(&mut command, PLATFORM);
        let _ = command.creation_flags(0x08000000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| error.to_string())?;
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = executable;
        return Err("WORKBUDDY_AI_APP_NOT_FOUND".into());
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    Ok(())
}

struct ClientWriteLock(PathBuf);

impl ClientWriteLock {
    fn acquire(path: &Path) -> Result<Self, String> {
        let parent = path.parent().ok_or("WORKBUDDY_AI_AUTH_PATH_UNAVAILABLE")?;
        let basename = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("WORKBUDDY_AI_AUTH_PATH_UNAVAILABLE")?;
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        let lock = parent.join(format!(".{basename}.workbuddy.lock"));
        fs::create_dir(&lock).map_err(|error| {
            if error.kind() == ErrorKind::AlreadyExists {
                "WORKBUDDY_AI_CLIENT_SESSION_BUSY".to_string()
            } else {
                error.to_string()
            }
        })?;
        Ok(Self(lock))
    }
}

impl Drop for ClientWriteLock {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir(&self.0) {
            super::logger::log_warn(&format!(
                "[WorkBuddy AI] Could not release login file lock: {error}"
            ));
        }
    }
}

fn extract_session_scope(session: &Value) -> Result<(String, Option<String>), String> {
    let account = &session["account"];
    let uid = account["uid"]
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or("WORKBUDDY_AI_MISSING_ACCOUNT_ID")?
        .to_string();
    let enterprise_id = account["enterpriseId"]
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    Ok((uid, enterprise_id))
}

fn write_client_session_with_transfer(
    path: &Path,
    session: &Value,
    share_sessions: Option<(&Path, &WorkbuddyAccount)>,
) -> Result<super::workbuddy_session_transfer::WorkbuddySessionTransferReport, String> {
    let _client_lock = ClientWriteLock::acquire(path)?;
    let old = read_optional(path)?;
    let marker = workbuddy_account::workbuddy_logout_marker_path(path);
    let previous_marker = read_optional(&marker)?;
    let mut previous_session: Option<Value> = None;
    let encrypt = if let Some(raw) = old.as_deref() {
        let previous: Value = serde_json::from_str(raw).map_err(|error| error.to_string())?;
        let encrypted = workbuddy_auth_crypto::contains_encrypted_wrapper(&previous);
        if encrypted {
            decode(raw, true)?;
        }
        previous_session = Some(previous);
        encrypted
    } else {
        false
    };
    let written = if encrypt {
        workbuddy_auth_crypto::encode_for_edition(session, true)?
    } else {
        session.clone()
    };
    let content = serde_json::to_string_pretty(&written).map_err(|error| error.to_string())?;

    let report = if let Some((runtime_dir, account)) = share_sessions {
        let source = if previous_marker.is_some() {
            None
        } else {
            previous_session
                .as_ref()
                .map(extract_session_scope)
                .transpose()?
        };
        super::workbuddy_session_transfer::prepare_ai_account_switch_with_enabled(
            runtime_dir,
            source.as_ref().map(|(uid, _)| uid.as_str()),
            source.as_ref().and_then(|(_, enterprise_id)| enterprise_id.as_deref()),
            account,
            true,
        )?
    } else {
        super::workbuddy_session_transfer::WorkbuddySessionTransferReport::default()
    };

    let write_and_verify = || -> Result<(), String> {
        if !atomic_write::replace_private_string_if_matches(path, old.as_deref(), Some(&content))? {
            return Err("WORKBUDDY_AI_CLIENT_SESSION_CHANGED".into());
        }
        let clear_marker =
            atomic_write::replace_string_if_matches(&marker, previous_marker.as_deref(), None);
        if !matches!(clear_marker, Ok(true)) {
            atomic_write::replace_private_string_if_matches(path, Some(&content), old.as_deref())?;
            clear_marker?;
            return Err("WORKBUDDY_AI_CLIENT_SESSION_CHANGED".into());
        }
        if read_optional(path)?.as_deref() != Some(content.as_str()) || marker.exists() {
            return Err("WORKBUDDY_AI_CLIENT_SESSION_CHANGED".into());
        }
        Ok(())
    };
    write_and_verify().map_err(|error| {
        super::workbuddy_session_transfer::with_backup_dir(error, report.backup_dir.as_deref())
    })?;
    Ok(report)
}

pub fn switch(id: &str) -> Result<(), String> {
    let _switch = SWITCH
        .try_lock()
        .map_err(|_| "WORKBUDDY_AI_SWITCH_IN_PROGRESS")?;
    let executable = resolve_executable()?;
    load(id)?;
    stop(&executable)?;
    let path = auth_path()?;
    let _guard = WRITE.lock().map_err(|error| error.to_string())?;
    let account = load(id)?;
    let session = account
        .auth_raw
        .as_ref()
        .ok_or("WORKBUDDY_AI_MISSING_SESSION")?;
    let session = session.clone();
    drop(_guard);
    let share_enabled = super::config::get_user_config().workbuddy_ai_share_sessions_on_switch;
    let runtime_dir = if share_enabled {
        Some(super::workbuddy_session_transfer::get_default_workbuddy_ai_config_dir()?)
    } else {
        None
    };
    write_client_session_with_transfer(
        &path,
        &session,
        runtime_dir.as_deref().map(|dir| (dir, &account)),
    )?;
    let _guard = WRITE.lock().map_err(|error| error.to_string())?;
    if let Ok(mut account) = load(id) {
        account.last_switched_at = Some(chrono::Utc::now().timestamp());
        if let Err(error) = write(&account) {
            super::logger::log_warn(&format!(
                "[WorkBuddy AI] Could not record account switch: {error}"
            ));
        }
    }
    drop(_guard);
    if !executable.is_file() {
        return Err(SWITCHED_MISSING_APP_PATH.into());
    }
    launch(&executable)
}

#[test]
fn ai_switch_uses_the_migrated_login_even_with_a_stale_shared_copy() {
    let Some(dir) = crate::modules::account_storage_tests::isolated_data(concat!(
        module_path!(), "::ai_switch_uses_the_migrated_login_even_with_a_stale_shared_copy"
    )) else { return };
    let root = dir.join(".workbuddy-ai");
    let shared = dir.join("shared");
    let resolve = || resolve_auth_path(&root, &shared).unwrap();
    let session = |uid: &str| serde_json::json!({"account": {"uid": uid, "enterpriseId": "team"}});
    let legacy = shared.join("workbuddy-desktop-ai.info");
    let live = root.join("auth/workbuddy-desktop-ai.info");
    write_client_session_with_transfer(&resolve(), &session("old"), None).unwrap();
    assert_eq!(resolve(), legacy);
    let unchanged = fs::read(&legacy).unwrap();
    fs::create_dir_all(live.parent().unwrap()).unwrap();
    fs::write(&live, session("current").to_string()).unwrap();
    fs::write(workbuddy_account::workbuddy_logout_marker_path(&legacy), "").unwrap();
    assert_eq!(resolve(), live);
    let previous = decode(&fs::read_to_string(resolve()).unwrap(), false).unwrap();
    assert_eq!(extract_session_scope(&previous).unwrap().0, "current");
    let database = rusqlite::Connection::open(root.join("workbuddy.db")).unwrap();
    database.execute_batch(
        "CREATE TABLE sessions (id TEXT, user_id TEXT, deleted_at INTEGER, transport TEXT);
         INSERT INTO sessions VALUES ('one', 'current', -1, 'local'), ('two', 'old', -1, 'local'),
            ('three', 'current', -1, 'cloud');",
    ).unwrap();
    let target: WorkbuddyAccount = serde_json::from_value(serde_json::json!({
        "id":"test","email":"next@example.invalid","uid":"next","enterprise_id":"team",
        "access_token":"fixture","created_at":1,"last_used":1
    })).unwrap();
    let report = write_client_session_with_transfer(
        &resolve(), &session("next"), Some((&root, &target)),
    ).unwrap();
    assert_eq!(report.updated_session_rows, 1);
    let owner = |id: &str| database.query_row(
        "SELECT user_id FROM sessions WHERE id=?1", [id], |row| row.get::<_, String>(0),
    ).unwrap();
    assert_eq!(owner("one"), "next");
    assert_eq!(owner("two"), "old");
    assert_eq!(owner("three"), "current");
    assert_eq!(decode(&fs::read_to_string(&live).unwrap(), false).unwrap(), session("next"));
    assert_eq!(fs::read(legacy).unwrap(), unchanged);
}

#[test]
fn ai_migration_or_logout_never_reactivates_an_old_login() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join(".workbuddy-ai");
    let shared = dir.path().join("shared");
    let live = root.join("auth/workbuddy-desktop-ai.info");
    fs::create_dir_all(live.parent().unwrap()).unwrap();
    fs::create_dir_all(&shared).unwrap();
    fs::write(shared.join("workbuddy-desktop-ai.info"), "old").unwrap();
    for marker in [live.with_extension("info.migrated"), workbuddy_account::workbuddy_logout_marker_path(&live)] {
        fs::write(&marker, "{}").unwrap();
        let selected = resolve_auth_path(&root, &shared).unwrap();
        assert_eq!(selected, live);
        assert!(read_optional(&selected).unwrap().is_none());
        fs::remove_file(marker).unwrap();
    }
}

fn inferred_streak(previous: i64, current: i64, count: Option<i32>) -> Option<i32> {
    match (local_date(current)? - local_date(previous)?).num_days() {
        0 => count,
        1 => count.map(|days| days.saturating_add(1)),
        _ => None,
    }
}

#[test]
fn checkin_does_not_invent_a_streak_after_a_gap() {
    let now = 1704110400;
    let mut account: WorkbuddyAccount = serde_json::from_value(serde_json::json!({
        "id": "fixture", "email": "a@example.org", "access_token": "new",
        "created_at": now, "last_used": now,
    })).unwrap();
    let reward = serde_json::json!({"credit": 5});
    apply_checkin_result(&mut account, Some(now), Some(5), Some(reward.clone()));
    assert_eq!(account.checkin_rewards, Some(reward));
    assert_eq!(account.last_checkin_time, Some(now));
    assert_eq!(account.checkin_streak, Some(5));
    assert_eq!(account.access_token, "new");
    apply_checkin_result(&mut account, Some(now+172800), None, None);
    assert_eq!(account.checkin_streak, None);
    assert_eq!(inferred_streak(now, now, Some(5)), Some(5));
    assert_eq!(inferred_streak(now, now+86400, Some(5)), Some(6));
    assert_eq!(inferred_streak(now, now+172800, Some(5)), None);
    assert_eq!(inferred_streak(now, now+86400, None), None);
}
