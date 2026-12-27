use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::collections::HashSet;

use chrono::Utc;
use uuid::Uuid;

use crate::models::codex::CodexAppSpeed;
use crate::models::{
    CodexInstanceModelRouting, DefaultInstanceSettings, InstanceLaunchMode, InstanceProfile,
    InstanceStore,
};
use crate::modules;
use crate::modules::instance::InstanceDefaults;
use crate::modules::instance_store;

static CODEX_INSTANCE_STORE_LOCK: std::sync::LazyLock<Mutex<()>> =
    std::sync::LazyLock::new(|| Mutex::new(()));
static CODEX_INSTANCE_SAVE_NOTIFY_LOCK: Mutex<()> = Mutex::new(());

const CODEX_INSTANCES_FILE: &str = "codex_instances.json";
pub const CODEX_API_SERVICE_BIND_ACCOUNT_ID: &str = "__api_service__";
const CODEX_PROVIDER_GATEWAY_BIND_ACCOUNT_PREFIX: &str = "__provider_gateway__:";
const CODEX_SHARED_SKILLS_DIR_NAME: &str = "skills";
const CODEX_SHARED_RULES_DIR_NAME: &str = "rules";
const CODEX_SHARED_AGENTS_FILE_NAME: &str = "AGENTS.md";
const CODEX_SHARED_VENDOR_IMPORTS_SKILLS_DIR: &str = "vendor_imports/skills";
#[cfg(target_os = "windows")]
const CODEX_SHARED_COPY_MARKER_FILE_NAME: &str = ".cockpit-tools-shared-copy";
#[cfg(target_os = "windows")]
const CODEX_WINDOWS_APP_DATA_DIR_NAME: &str = "codex-app-data";
#[cfg(target_os = "macos")]
const CODEX_MACOS_APP_DATA_DIR_NAME: &str = "codex-app-data";
#[cfg(target_os = "linux")]
const CODEX_LINUX_APP_DATA_DIR_NAME: &str = "codex-app-data";
#[cfg(target_os = "windows")]
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;

pub fn is_api_service_bind_account_id(account_id: &str) -> bool {
    account_id.trim() == CODEX_API_SERVICE_BIND_ACCOUNT_ID
}

pub fn parse_provider_gateway_bind_account_id(account_id: &str) -> Option<String> {
    account_id
        .trim()
        .strip_prefix(CODEX_PROVIDER_GATEWAY_BIND_ACCOUNT_PREFIX)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

pub fn provider_gateway_bind_account_id(account_id: &str) -> Option<String> {
    let account_id = account_id.trim();
    if account_id.is_empty() {
        return None;
    }
    Some(format!(
        "{}{}",
        CODEX_PROVIDER_GATEWAY_BIND_ACCOUNT_PREFIX, account_id
    ))
}

/// 预检桌面客户端出口；API 服务与 API Key 卡片使用独立的客户端配置。
pub async fn preflight_egress_proxy_for_bind_account(bind_account_id: Option<&str>) -> Result<(), String> {
    let Some(bound) = bind_account_id.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(());
    };
    if is_api_service_bind_account_id(bound) {
        super::codex_client_proxy::resolve(bound).await?;
        return Ok(());
    }
    let normalized = parse_provider_gateway_bind_account_id(bound).unwrap_or_else(|| bound.to_owned());
    let account = super::codex_proxy_runtime::load(&normalized).await?;
    if account.is_api_key_auth() {
        super::codex_client_proxy::resolve(&normalized).await?;
        return Ok(());
    }
    let account_id = parse_provider_gateway_bind_account_id(bound).unwrap_or_else(|| bound.to_owned());
    crate::modules::codex_proxy_engine_preflight::for_account(
        &account_id,
        crate::modules::codex_proxy_engine_preflight::Usage::Desktop,
    ).await?;
    // Prepare the local listener before stopping a working desktop or writing
    // credentials. This opens no upstream connection and does not test a model.
    crate::modules::codex_proxy_desktop_router::ensure(&account_id).await?;
    Ok(())
}

/// 解析桌面客户端出口；API 服务与 API Key 卡片不消费账号上游出口。
///
/// 受管客户端启动时统一走 `codex_proxy_desktop_router::ensure`：账号符合资格且已有
/// 生效出口（账号绑定或统一代理）时才注入固定入口。已接入入口的客户端换节点或解绑
/// 只影响新连接；尚未接入的客户端首次绑定后需重启。未绑定账号的新启动沿用原有出口。
/// 已配置出口的入口创建失败时返回错误，禁止静默沿用其他代理或系统出口。
/// 显式“不使用代理”返回 Direct，由启动层覆盖代理默认值，不创建本地入口。
pub async fn resolve_egress_proxy_for_bind_account(
    bind_account_id: Option<&str>,
) -> Result<crate::modules::process::CodexLaunchProxy, String> {
    use crate::modules::process::CodexLaunchProxy;
    let Some(bind_account_id) = bind_account_id.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(CodexLaunchProxy::Inherit);
    };
    if is_api_service_bind_account_id(bind_account_id) {
        return super::codex_client_proxy::resolve(bind_account_id).await;
    }
    let account_id =
        parse_provider_gateway_bind_account_id(bind_account_id).unwrap_or_else(|| bind_account_id.to_string());
    let account = crate::modules::codex_proxy_runtime::load(&account_id).await?;
    if account.is_api_key_auth() { return super::codex_client_proxy::resolve(&account_id).await; }
    if crate::modules::codex_account_proxy::eligible(&account) && account.egress_proxy_client_defaults {
        return Ok(CodexLaunchProxy::ClientDefaults);
    }
    if crate::modules::codex_account_proxy::eligible(&account) && account.egress_proxy_disabled {
        return Ok(CodexLaunchProxy::Direct);
    }
    Ok(match crate::modules::codex_proxy_desktop_router::ensure(&account_id).await? {
        Some(port) => CodexLaunchProxy::Managed(port),
        None => CodexLaunchProxy::Inherit,
    })
}

#[derive(Debug, Clone)]
pub struct CreateInstanceParams {
    pub name: String,
    pub user_data_dir: String,
    pub working_dir: Option<String>,
    pub extra_args: String,
    pub bind_account_id: Option<String>,
    pub model_routing: Option<CodexInstanceModelRouting>,
    pub copy_source_instance_id: Option<String>,
    pub init_mode: Option<String>,
    pub launch_mode: Option<InstanceLaunchMode>,
    pub app_speed: Option<CodexAppSpeed>,
}

#[derive(Debug, Clone)]
pub struct UpdateInstanceParams {
    pub instance_id: String,
    pub name: Option<String>,
    pub working_dir: Option<String>,
    pub extra_args: Option<String>,
    pub bind_account_id: Option<Option<String>>,
    pub model_routing: Option<Option<CodexInstanceModelRouting>>,
    pub launch_mode: Option<InstanceLaunchMode>,
    pub app_speed: Option<CodexAppSpeed>,
}

fn instances_path() -> Result<PathBuf, String> {
    let data_dir = modules::account::get_data_dir()?;
    Ok(data_dir.join(CODEX_INSTANCES_FILE))
}

pub(crate) fn default_uses_api_service() -> Result<bool, String> {
    default_uses_api_service_at(&instances_path()?)
}

fn default_uses_api_service_at(path: &Path) -> Result<bool, String> {
    // Following the local account resolves to an ordinary account or None.
    // Only an explicit default binding can select the shared API service.
    let settings = modules::instance_registry::account_bindings(path, false)?.default;
    Ok(!settings.follow_local_account
        && settings.bind_account_id.as_deref() == Some(CODEX_API_SERVICE_BIND_ACCOUNT_ID))
}

#[test]
fn dashboard_service_binding_follows_only_the_default_instance() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join(CODEX_INSTANCES_FILE);
    let mut store = InstanceStore::new();
    store.instances.push(serde_json::from_value(serde_json::json!({
        "id": "child", "name": "other", "userDataDir": "/test/other", "extraArgs": "",
        "createdAt": 1, "bindAccountId": CODEX_API_SERVICE_BIND_ACCOUNT_ID
    })).unwrap());
    fs::write(&path, serde_json::to_vec(&store).unwrap()).unwrap();
    assert!(!default_uses_api_service_at(&path).unwrap());

    let settings = &mut store.default_settings;
    set_default_switch_binding(settings, CODEX_API_SERVICE_BIND_ACCOUNT_ID, None, true);
    fs::write(&path, serde_json::to_vec(&store).unwrap()).unwrap();
    assert!(default_uses_api_service_at(&path).unwrap());

    // The registry supersedes the old file, including when switching back.
    for (follow, binding, expected) in [
        (true, CODEX_API_SERVICE_BIND_ACCOUNT_ID, false),
        (false, "__provider_gateway__:other", false),
        (false, CODEX_API_SERVICE_BIND_ACCOUNT_ID, true),
        (false, "ordinary", false),
    ] {
        store.default_settings.follow_local_account = follow;
        store.default_settings.bind_account_id = Some(binding.into());
        modules::instance_registry::save(&path, &store, false).unwrap();
        assert_eq!(default_uses_api_service_at(&path).unwrap(), expected);
    }
}

pub fn load_instance_store() -> Result<InstanceStore, String> {
    let _creation_guard = crate::modules::instance_storage_cleanup::protect_instance_creation()?;
    let path = instances_path()?;
    let mut store = instance_store::load_instance_store(&path, CODEX_INSTANCES_FILE)?;
    if normalize_managed_instance_dirs(&mut store)? {
        save_instance_store_raw(&store)?;
    }
    Ok(store)
}

pub fn save_instance_store(store: &InstanceStore) -> Result<(), String> {
    let _guard = CODEX_INSTANCE_SAVE_NOTIFY_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    save_instance_store_raw(store)?;
    modules::ssh_server::default_binding_saved(store.default_settings.bind_account_id.as_deref());
    crate::commands::codex_instance_gateway_watchdog::instance_store_saved(store);
    Ok(())
}

fn save_instance_store_raw(store: &InstanceStore) -> Result<(), String> {
    let path = instances_path()?;
    instance_store::save_instance_store(&path, CODEX_INSTANCES_FILE, store)
}

pub fn load_default_settings() -> Result<DefaultInstanceSettings, String> {
    let store = load_instance_store()?;
    Ok(store.default_settings)
}

/// A prepared profile must not launch through a different account's proxy.
pub(crate) fn verify_prepared_launch_binding(
    expected: Option<&str>,
    actual: Option<&str>,
) -> Result<(), String> {
    if expected.is_some() && expected != actual {
        return Err("CODEX_SWITCH_BINDING_FAILED".into());
    }
    Ok(())
}

fn set_default_switch_binding(
    settings: &mut DefaultInstanceSettings,
    account_id: &str,
    mode: Option<InstanceLaunchMode>,
    disable_routing: bool,
) {
    settings.follow_local_account = false;
    settings.bind_account_id = Some(account_id.to_owned());
    if let Some(mode) = mode { settings.launch_mode = mode; }
    if let Some(routing) = settings.model_routing.as_mut().filter(|_| disable_routing) {
        routing.enabled = false;
    }
}

pub(crate) fn bind_default_account_for_switch(
    account_id: &str,
    mode: Option<InstanceLaunchMode>,
    disable_routing: bool,
    routing_update: Option<(&Option<CodexInstanceModelRouting>, CodexInstanceModelRouting)>,
) -> Result<(), String> {
    let _lock = CODEX_INSTANCE_STORE_LOCK.lock().map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;
    if let Some((previous, routing)) = routing_update {
        if &store.default_settings.model_routing == previous {
            store.default_settings.model_routing = Some(routing);
        }
    }
    set_default_switch_binding(&mut store.default_settings, account_id, mode, disable_routing);
    save_instance_store(&store).map_err(|error| {
        modules::logger::log_warn(&format!("更新 Codex 默认实例绑定失败，停止启动: {error}"));
        "CODEX_SWITCH_BINDING_FAILED".to_owned()
    })?;
    let updated = &store.default_settings;
    verify_prepared_launch_binding(Some(account_id), updated.bind_account_id.as_deref())?;
    let persisted = load_default_settings().map_err(|_| "CODEX_SWITCH_BINDING_FAILED")?;
    verify_prepared_launch_binding(Some(account_id), persisted.bind_account_id.as_deref())
}

/// Persist and verify the API Service binding before returning the expected launch identity.
/// The caller's pre-activation account snapshot is no longer valid after this switch.
pub(crate) fn bind_default_api_service_for_launch() -> Result<&'static str, String> {
    bind_default_account_for_switch(CODEX_API_SERVICE_BIND_ACCOUNT_ID, None, true, None)?;
    Ok(CODEX_API_SERVICE_BIND_ACCOUNT_ID)
}

// The API profile is now on disk. Commit only the instance selected before
// preflight, preserving unrelated changes to this or other instances.
pub(crate) fn bind_instance_api_service_for_launch(
    instance_id: &str,
    profile: &Path,
    previous: Option<&str>,
) -> Result<(), String> {
    let _lock = CODEX_INSTANCE_STORE_LOCK.lock().map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;
    set_api_service_binding(&mut store, instance_id, profile, previous)?;
    save_instance_store(&store)
}

fn set_api_service_binding(
    store: &mut InstanceStore,
    instance_id: &str,
    profile: &Path,
    previous: Option<&str>,
) -> Result<(), String> {
    let instance = store.instances.iter_mut().find(|i| i.id == instance_id).ok_or("实例不存在")?;
    if Path::new(&instance.user_data_dir) != profile || instance.bind_account_id.as_deref() != previous {
        return Err("CODEX_SWITCH_BINDING_FAILED".into());
    }
    instance.bind_account_id = Some(CODEX_API_SERVICE_BIND_ACCOUNT_ID.to_owned());
    if let Some(routing) = &mut instance.model_routing {
        routing.enabled = false;
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn api_activation_commits_only_the_selected_unchanged_binding() {
    let mut store: InstanceStore = serde_json::from_value(serde_json::json!({
        "defaultSettings": {"bindAccountId": "default-account"},
        "instances": [
            {"id":"a","name":"A","userDataDir":"profile-a","extraArgs":"","createdAt":1,
             "bindAccountId":"first", "modelRouting":{"enabled":true,"version":2}},
            {"id":"b","name":"B","userDataDir":"profile-b","extraArgs":"","createdAt":2,
             "bindAccountId":"other"}
        ]
    })).unwrap();
    let path = Path::new("profile-a");
    assert!(set_api_service_binding(&mut store, "a", path, Some("stale")).is_err());
    assert!(set_api_service_binding(&mut store, "a", Path::new("profile-b"), Some("first")).is_err());
    assert_eq!(store.instances[0].bind_account_id.as_deref(), Some("first"));
    assert!(store.instances[0].model_routing.as_ref().unwrap().enabled);
    set_api_service_binding(&mut store, "a", path, Some("first")).unwrap();
    assert_eq!(store.instances[0].bind_account_id.as_deref(), Some(CODEX_API_SERVICE_BIND_ACCOUNT_ID));
    let routing = store.instances[0].model_routing.as_ref().unwrap();
    assert!(!routing.enabled);
    assert_eq!(routing.version, 2);
    assert_eq!(store.default_settings.bind_account_id.as_deref(), Some("default-account"));
    assert_eq!(store.instances[1].bind_account_id.as_deref(), Some("other"));
}

pub fn update_default_settings(
    bind_account_id: Option<Option<String>>,
    model_routing: Option<Option<CodexInstanceModelRouting>>,
    extra_args: Option<String>,
    follow_local_account: Option<bool>,
    launch_mode: Option<InstanceLaunchMode>,
    auto_sync_threads: Option<bool>,
) -> Result<DefaultInstanceSettings, String> {
    let _lock = CODEX_INSTANCE_STORE_LOCK
        .lock()
        .map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;
    let settings = &mut store.default_settings;

    if follow_local_account == Some(true) {
        settings.follow_local_account = true;
        settings.bind_account_id = None;
    }

    if let Some(bind) = bind_account_id {
        settings.bind_account_id = bind;
        settings.follow_local_account = false;
    }

    if let Some(routing) = model_routing {
        settings.model_routing = routing;
    }

    if follow_local_account == Some(false) && settings.bind_account_id.is_none() {
        settings.follow_local_account = false;
    }

    if let Some(args) = extra_args {
        settings.extra_args = args.trim().to_string();
    }

    if let Some(mode) = launch_mode {
        settings.launch_mode = mode;
    }

    if let Some(enabled) = auto_sync_threads {
        settings.auto_sync_threads = enabled;
    }

    let updated = settings.clone();
    save_instance_store(&store)?;
    Ok(updated)
}

pub fn update_default_app_speed(speed: CodexAppSpeed) -> Result<DefaultInstanceSettings, String> {
    let _lock = CODEX_INSTANCE_STORE_LOCK
        .lock()
        .map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;
    store.default_settings.app_speed = speed;
    let updated = store.default_settings.clone();
    save_instance_store(&store)?;
    Ok(updated)
}

pub fn get_default_codex_home() -> Result<PathBuf, String> {
    Ok(modules::codex_account::get_codex_home())
}

pub fn get_default_instances_root_dir() -> Result<PathBuf, String> {
    Ok(modules::account::get_data_dir()?
        .join("instances")
        .join("codex"))
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn managed_home_comparison_path(path: &Path) -> PathBuf {
    #[cfg(target_os = "windows")]
    return PathBuf::from(path.to_string_lossy().to_lowercase());
    #[cfg(target_os = "macos")]
    return path.to_path_buf();
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub(crate) fn is_inherited_managed_codex_home(home: &Path) -> bool {
    let comparison_home = managed_home_comparison_path(home);
    let canonical_home = fs::canonicalize(home)
        .ok()
        .as_deref()
        .map(managed_home_comparison_path);
    let within_managed_root = [
        get_default_instances_root_dir().ok(),
        legacy_hardcoded_instances_root_dir().ok().flatten(),
    ]
    .into_iter()
    .flatten()
    .any(|root| {
        comparison_home.starts_with(managed_home_comparison_path(&root))
            || canonical_home.as_ref().is_some_and(|home| {
                fs::canonicalize(&root)
                    .is_ok_and(|root| home.starts_with(managed_home_comparison_path(&root)))
            })
    });
    if within_managed_root {
        return true;
    }
    let Some(app_data) = std::env::var_os("CODEX_ELECTRON_USER_DATA_PATH") else {
        return false;
    };
    // Managed profiles can also be created outside the default instances root.
    #[cfg(target_os = "windows")]
    let managed_app_data = get_windows_app_user_data_dir(home);
    #[cfg(target_os = "macos")]
    let managed_app_data = get_macos_app_user_data_dir(home);
    managed_app_data.is_ok_and(|expected| {
        managed_home_comparison_path(Path::new(&app_data)) == managed_home_comparison_path(&expected)
    })
}

fn legacy_hardcoded_instances_root_dir() -> Result<Option<PathBuf>, String> {
    #[cfg(target_os = "macos")]
    {
        let home = dirs::home_dir().ok_or("无法获取用户主目录")?;
        return Ok(Some(home.join(".antigravity_cockpit/instances/codex")));
    }

    #[cfg(target_os = "windows")]
    {
        let appdata =
            std::env::var("APPDATA").map_err(|_| "无法获取 APPDATA 环境变量".to_string())?;
        return Ok(Some(
            PathBuf::from(appdata).join(".antigravity_cockpit\\instances\\codex"),
        ));
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Ok(None)
    }
}

fn migrate_managed_instance_dir(
    instance: &mut InstanceProfile,
    active_root: &Path,
    legacy_root: &Path,
) -> Result<bool, String> {
    let current = PathBuf::from(instance.user_data_dir.trim());
    let relative_path = match current.strip_prefix(legacy_root) {
        Ok(path) if path.components().next().is_some() => path.to_path_buf(),
        _ => return Ok(false),
    };
    let next = active_root.join(relative_path);
    if paths_point_to_same_location(&current, &next) {
        return Ok(false);
    }

    if current.exists() && !next.exists() {
        instance_store::copy_dir_recursive(&current, &next)?;
    }

    instance.user_data_dir = next.to_string_lossy().to_string();
    Ok(true)
}

fn normalize_managed_instance_dirs(store: &mut InstanceStore) -> Result<bool, String> {
    let active_root = get_default_instances_root_dir()?;
    let Some(legacy_root) = legacy_hardcoded_instances_root_dir()? else {
        return Ok(false);
    };
    if paths_point_to_same_location(&active_root, &legacy_root) {
        return Ok(false);
    }

    let mut changed = false;
    for instance in &mut store.instances {
        if migrate_managed_instance_dir(instance, &active_root, &legacy_root)? {
            changed = true;
        }
    }
    Ok(changed)
}

pub fn get_instance_defaults() -> Result<InstanceDefaults, String> {
    let root_dir = get_default_instances_root_dir()?;
    let default_user_data_dir = get_default_codex_home()?;
    Ok(InstanceDefaults {
        root_dir: root_dir.to_string_lossy().to_string(),
        default_user_data_dir: default_user_data_dir.to_string_lossy().to_string(),
    })
}

#[cfg(target_os = "windows")]
fn normalize_windows_codex_home_for_hash(path: &Path) -> String {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    resolved.to_string_lossy().replace('/', "\\").to_lowercase()
}

#[cfg(target_os = "windows")]
pub fn get_windows_app_user_data_dir(codex_home: &Path) -> Result<PathBuf, String> {
    let root = get_default_instances_root_dir()?
        .parent()
        .ok_or("无法获取 Codex 实例根目录")?
        .join(CODEX_WINDOWS_APP_DATA_DIR_NAME);
    let normalized = normalize_windows_codex_home_for_hash(codex_home);
    let digest = format!("{:x}", md5::compute(normalized.as_bytes()));
    Ok(root.join(digest))
}

#[cfg(target_os = "windows")]
pub fn delete_windows_app_user_data_dir(codex_home: &Path) -> Result<(), String> {
    let app_user_data_dir = get_windows_app_user_data_dir(codex_home)?;
    modules::instance::delete_instance_directory(&app_user_data_dir)
}

#[cfg(target_os = "macos")]
fn normalize_macos_codex_home_for_hash(path: &Path) -> String {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    resolved.to_string_lossy().to_string()
}

#[cfg(target_os = "macos")]
pub fn get_macos_app_user_data_dir(codex_home: &Path) -> Result<PathBuf, String> {
    let root = get_default_instances_root_dir()?
        .parent()
        .ok_or("无法获取 Codex 实例根目录")?
        .join(CODEX_MACOS_APP_DATA_DIR_NAME);
    let normalized = normalize_macos_codex_home_for_hash(codex_home);
    let digest = format!("{:x}", md5::compute(normalized.as_bytes()));
    Ok(root.join(digest))
}

#[cfg(target_os = "linux")]
fn normalize_linux_codex_home_for_hash(path: &Path) -> String {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    resolved.to_string_lossy().to_string()
}

#[cfg(target_os = "linux")]
pub fn get_linux_app_user_data_dir(codex_home: &Path) -> Result<PathBuf, String> {
    let root = get_default_instances_root_dir()?
        .parent()
        .ok_or("无法获取 Codex 实例根目录")?
        .join(CODEX_LINUX_APP_DATA_DIR_NAME);
    let normalized = normalize_linux_codex_home_for_hash(codex_home);
    let digest = format!("{:x}", md5::compute(normalized.as_bytes()));
    Ok(root.join(digest))
}

#[cfg(target_os = "linux")]
pub fn delete_linux_app_user_data_dir(codex_home: &Path) -> Result<(), String> {
    let app_user_data_dir = get_linux_app_user_data_dir(codex_home)?;
    modules::instance::delete_instance_directory(&app_user_data_dir)
}

#[cfg(unix)]
fn create_directory_symlink(source: &Path, target: &Path) -> Result<(), String> {
    std::os::unix::fs::symlink(source, target).map_err(|e| format!("创建目录共享链接失败: {}", e))
}

#[cfg(windows)]
fn create_directory_symlink(source: &Path, target: &Path) -> Result<(), String> {
    create_directory_shared_link_or_copy(
        source,
        target,
        |source, target| junction::create(source, target).map_err(|e| e.to_string()),
        |source, target| instance_store::copy_dir_recursive(source, target),
    )
}

#[cfg(windows)]
fn create_directory_shared_link_or_copy<J, C>(
    source: &Path,
    target: &Path,
    create_junction: J,
    copy_directory: C,
) -> Result<(), String>
where
    J: FnOnce(&Path, &Path) -> Result<(), String>,
    C: FnOnce(&Path, &Path) -> Result<(), String>,
{
    if let Err(junction_error) = create_junction(source, target) {
        modules::logger::log_warn(&format!(
            "Windows directory junction failed, copying shared directory instead: source={}, target={}, error={}",
            display_abs_path(source),
            display_abs_path(target),
            junction_error
        ));
        prepare_directory_copy_fallback_target(target)?;
        copy_directory(source, target).map_err(|copy_error| {
            format!(
                "创建目录共享存储失败: junction_error={}, copy_error={}, source={}, target={}",
                junction_error,
                copy_error,
                display_abs_path(source),
                display_abs_path(target)
            )
        })?;
        mark_directory_copy_fallback(target).map_err(|marker_error| {
            format!(
                "共享目录已复制但写入 fallback 标记失败: junction_error={}, marker_error={}, source={}, target={}",
                junction_error,
                marker_error,
                display_abs_path(source),
                display_abs_path(target)
            )
        })?;
        return Ok(());
    }
    Ok(())
}

#[cfg(windows)]
fn prepare_directory_copy_fallback_target(target: &Path) -> Result<(), String> {
    let Ok(metadata) = fs::symlink_metadata(target) else {
        return Ok(());
    };
    if is_shared_directory_link(&metadata) {
        return remove_symlink(target);
    }
    if metadata.is_dir() && is_directory_empty(target)? {
        return fs::remove_dir(target).map_err(|e| {
            format!(
                "清理目录联接创建后残留的空目录失败 ({}): {}",
                display_abs_path(target),
                e
            )
        });
    }
    Err(format!(
        "目录联接创建失败后目标路径已存在且非空，拒绝覆盖: {}",
        display_abs_path(target)
    ))
}

#[cfg(target_os = "windows")]
fn mark_directory_copy_fallback(target: &Path) -> Result<(), String> {
    fs::write(
        target.join(CODEX_SHARED_COPY_MARKER_FILE_NAME),
        "cockpit-tools-shared-copy-v1\n",
    )
    .map_err(|e| format!("写入目录复制 fallback 标记失败: {}", e))
}

#[cfg(target_os = "windows")]
fn is_directory_copy_fallback(target: &Path) -> bool {
    target.join(CODEX_SHARED_COPY_MARKER_FILE_NAME).is_file()
}

#[cfg(not(any(unix, windows)))]
fn create_directory_symlink(_source: &Path, _target: &Path) -> Result<(), String> {
    Err("当前系统不支持创建目录符号链接".to_string())
}

#[cfg(unix)]
fn create_file_symlink(source: &Path, target: &Path) -> Result<(), String> {
    std::os::unix::fs::symlink(source, target).map_err(|e| format!("创建文件共享链接失败: {}", e))
}

#[cfg(windows)]
fn create_file_symlink(source: &Path, target: &Path) -> Result<(), String> {
    fs::copy(source, target)
        .map(|_| ())
        .map_err(|e| format!("复制共享文件失败: {}", e))
}

#[cfg(not(any(unix, windows)))]
fn create_file_symlink(_source: &Path, _target: &Path) -> Result<(), String> {
    Err("当前系统不支持创建文件符号链接".to_string())
}

fn remove_symlink(path: &Path) -> Result<(), String> {
    fs::remove_file(path)
        .or_else(|_| fs::remove_dir(path))
        .map_err(|e| format!("移除已有共享链接失败: {}", e))
}

#[cfg(target_os = "windows")]
fn is_windows_reparse_point(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(target_os = "windows")]
fn is_shared_directory_link(metadata: &fs::Metadata) -> bool {
    metadata.file_type().is_symlink() || is_windows_reparse_point(metadata)
}

#[cfg(not(target_os = "windows"))]
fn is_shared_directory_link(metadata: &fs::Metadata) -> bool {
    metadata.file_type().is_symlink()
}

fn is_directory_empty(path: &Path) -> Result<bool, String> {
    let mut iter = fs::read_dir(path).map_err(|e| format!("读取目录失败: {}", e))?;
    Ok(iter.next().is_none())
}

fn files_have_same_content(a: &Path, b: &Path) -> Result<bool, String> {
    let meta_a = fs::metadata(a).map_err(|e| format!("读取文件元数据失败: {}", e))?;
    let meta_b = fs::metadata(b).map_err(|e| format!("读取文件元数据失败: {}", e))?;
    if meta_a.len() != meta_b.len() {
        return Ok(false);
    }
    let bytes_a = fs::read(a).map_err(|e| format!("读取文件失败: {}", e))?;
    let bytes_b = fs::read(b).map_err(|e| format!("读取文件失败: {}", e))?;
    Ok(bytes_a == bytes_b)
}

fn sorted_entries(path: &Path) -> Result<Vec<fs::DirEntry>, String> {
    let mut entries: Vec<fs::DirEntry> = fs::read_dir(path)
        .map_err(|e| format!("读取目录失败: {}", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("读取目录项失败: {}", e))?;
    entries.sort_by(|a, b| {
        a.file_name()
            .to_string_lossy()
            .cmp(&b.file_name().to_string_lossy())
    });
    Ok(entries)
}

fn directories_are_equivalent(a: &Path, b: &Path) -> Result<bool, String> {
    let entries_a = sorted_entries(a)?;
    let entries_b = sorted_entries(b)?;
    if entries_a.len() != entries_b.len() {
        return Ok(false);
    }

    for (entry_a, entry_b) in entries_a.into_iter().zip(entries_b.into_iter()) {
        if entry_a.file_name() != entry_b.file_name() {
            return Ok(false);
        }

        let path_a = entry_a.path();
        let path_b = entry_b.path();
        let meta_a =
            fs::symlink_metadata(&path_a).map_err(|e| format!("读取路径元数据失败: {}", e))?;
        let meta_b =
            fs::symlink_metadata(&path_b).map_err(|e| format!("读取路径元数据失败: {}", e))?;
        let type_a = meta_a.file_type();
        let type_b = meta_b.file_type();

        if type_a.is_symlink() || type_b.is_symlink() {
            return Ok(false);
        }

        if type_a.is_dir() && type_b.is_dir() {
            if !directories_are_equivalent(&path_a, &path_b)? {
                return Ok(false);
            }
            continue;
        }

        if type_a.is_file() && type_b.is_file() {
            if !files_have_same_content(&path_a, &path_b)? {
                return Ok(false);
            }
            continue;
        }

        return Ok(false);
    }

    Ok(true)
}

fn paths_point_to_same_location(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(left), Ok(right)) => left == right,
        _ => a == b,
    }
}

fn display_abs_path(path: &Path) -> String {
    instance_store::display_path(path)
}

fn resolve_link_target(link_path: &Path, target: PathBuf) -> PathBuf {
    if target.is_absolute() {
        target
    } else {
        link_path
            .parent()
            .unwrap_or_else(|| Path::new(""))
            .join(target)
    }
}

fn ensure_instance_skill_directory(
    profile_dir: &Path,
    default_codex_home: &Path,
    relative_path: &Path,
) -> Result<(), String> {
    let instance_dir = profile_dir.join(relative_path);
    let global_dir = default_codex_home.join(relative_path);
    let needs_link = match fs::symlink_metadata(&instance_dir) {
        Ok(metadata) if is_shared_directory_link(&metadata) => {
            let target = fs::read_link(&instance_dir).map_err(|error| {
                format!(
                    "读取实例 Skills 目录链接失败 ({}): {error}",
                    display_abs_path(&instance_dir)
                )
            })?;
            if !paths_point_to_same_location(&resolve_link_target(&instance_dir, target), &global_dir)
            {
                return Ok(());
            }
            false
        }
        // A real directory is the instance's own choice, even if empty or identical to the default.
        Ok(metadata) if metadata.is_dir() => return Ok(()),
        Ok(_) => {
            return Err(format!(
                "实例 Skills 路径不是目录 ({})",
                display_abs_path(&instance_dir)
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
        Err(error) => {
            return Err(format!(
                "读取实例 Skills 目录失败 ({}): {error}",
                display_abs_path(&instance_dir)
            ));
        }
    };
    fs::create_dir_all(&global_dir).map_err(|error| {
        format!("创建全局 Skills 目录失败 ({}): {error}", display_abs_path(&global_dir))
    })?;
    if !needs_link {
        return Ok(());
    }
    if let Some(parent) = instance_dir.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            format!("创建实例 Skills 目录父路径失败 ({}): {error}", display_abs_path(parent))
        })?;
    }
    create_directory_symlink(&global_dir, &instance_dir)
}

fn sync_shared_directory(
    profile_dir: &Path,
    default_codex_home: &Path,
    relative_path: &Path,
) -> Result<(), String> {
    let global_dir = default_codex_home.join(relative_path);
    let instance_dir = profile_dir.join(relative_path);
    let relative_display = relative_path.to_string_lossy();

    fs::create_dir_all(&global_dir).map_err(|e| {
        format!(
            "创建全局共享目录失败 ({}): {}",
            display_abs_path(&global_dir),
            e
        )
    })?;
    if let Some(parent) = instance_dir.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            format!(
                "创建实例共享目录父路径失败 ({}): {}",
                display_abs_path(parent),
                e
            )
        })?;
    }

    if !instance_dir.exists() {
        return create_directory_symlink(&global_dir, &instance_dir);
    }

    let metadata = fs::symlink_metadata(&instance_dir).map_err(|e| {
        format!(
            "读取实例共享目录信息失败 ({}): {}",
            display_abs_path(&instance_dir),
            e
        )
    })?;
    if is_shared_directory_link(&metadata) {
        let current_target = fs::read_link(&instance_dir).map_err(|e| {
            format!(
                "读取实例共享目录链接失败 ({}): {}",
                display_abs_path(&instance_dir),
                e
            )
        })?;
        let resolved_target = resolve_link_target(&instance_dir, current_target);
        if paths_point_to_same_location(&resolved_target, &global_dir) {
            return Ok(());
        }
        remove_symlink(&instance_dir)?;
        return create_directory_symlink(&global_dir, &instance_dir);
    }

    #[cfg(target_os = "windows")]
    if is_directory_copy_fallback(&instance_dir) {
        modules::logger::log_warn(&format!(
            "Windows shared directory is using a generated copy fallback; keeping it without destructive resync: path={}",
            display_abs_path(&instance_dir)
        ));
        return Ok(());
    }

    if !metadata.is_dir() {
        return Err(format!(
            "实例共享目录路径不是目录 ({}): {}",
            relative_display,
            display_abs_path(&instance_dir)
        ));
    }

    let instance_empty = is_directory_empty(&instance_dir)?;
    let global_empty = is_directory_empty(&global_dir)?;
    if instance_empty {
        fs::remove_dir(&instance_dir).map_err(|e| {
            format!(
                "清理空实例共享目录失败 ({}): {}",
                display_abs_path(&instance_dir),
                e
            )
        })?;
        return create_directory_symlink(&global_dir, &instance_dir);
    }

    if global_empty {
        fs::remove_dir(&global_dir).map_err(|e| {
            format!(
                "移除空全局共享目录失败 ({}): {}",
                display_abs_path(&global_dir),
                e
            )
        })?;
        instance_store::copy_dir_recursive(&instance_dir, &global_dir).map_err(|e| {
            format!(
                "迁移实例共享目录到全局失败 ({}): {}",
                display_abs_path(&instance_dir),
                e
            )
        })?;
        fs::remove_dir_all(&instance_dir).map_err(|e| {
            format!(
                "清理实例共享目录失败 ({}): {}",
                display_abs_path(&instance_dir),
                e
            )
        })?;
        return create_directory_symlink(&global_dir, &instance_dir);
    }

    if directories_are_equivalent(&instance_dir, &global_dir)? {
        fs::remove_dir_all(&instance_dir).map_err(|e| {
            format!(
                "清理实例共享目录失败 ({}): {}",
                display_abs_path(&instance_dir),
                e
            )
        })?;
        return create_directory_symlink(&global_dir, &instance_dir);
    }

    // Both directories contain different user data. Keep the instance's local
    // skills/rules intact instead of replacing them with the default profile.
    modules::logger::log_info(&format!(
        "[Codex Instance] Preserving distinct instance directory: path={}, shared={}",
        display_abs_path(&instance_dir),
        relative_display,
    ));
    Ok(())
}

fn sync_shared_file(
    profile_dir: &Path,
    default_codex_home: &Path,
    relative_path: &Path,
) -> Result<(), String> {
    let global_file = default_codex_home.join(relative_path);
    let instance_file = profile_dir.join(relative_path);
    let relative_display = relative_path.to_string_lossy();

    if let Some(parent) = global_file.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            format!(
                "创建全局共享文件父目录失败 ({}): {}",
                display_abs_path(parent),
                e
            )
        })?;
    }
    if let Some(parent) = instance_file.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            format!(
                "创建实例共享文件父目录失败 ({}): {}",
                display_abs_path(parent),
                e
            )
        })?;
    }

    if !global_file.exists() {
        if instance_file.exists() {
            let meta = fs::symlink_metadata(&instance_file).map_err(|e| {
                format!(
                    "读取实例共享文件信息失败 ({}): {}",
                    display_abs_path(&instance_file),
                    e
                )
            })?;
            if meta.file_type().is_symlink() {
                remove_symlink(&instance_file)?;
            } else if meta.is_file() {
                fs::copy(&instance_file, &global_file).map_err(|e| {
                    format!(
                        "迁移实例共享文件到全局失败 ({} -> {}): {}",
                        display_abs_path(&instance_file),
                        display_abs_path(&global_file),
                        e
                    )
                })?;
                fs::remove_file(&instance_file).map_err(|e| {
                    format!(
                        "清理实例共享文件失败 ({}): {}",
                        display_abs_path(&instance_file),
                        e
                    )
                })?;
            } else {
                return Err(format!(
                    "实例共享文件路径不是文件 ({}): {}",
                    relative_display,
                    display_abs_path(&instance_file)
                ));
            }
        } else {
            return Ok(());
        }
    }

    let global_meta = fs::metadata(&global_file).map_err(|e| {
        format!(
            "读取全局共享文件信息失败 ({}): {}",
            display_abs_path(&global_file),
            e
        )
    })?;
    if !global_meta.is_file() {
        return Err(format!(
            "全局共享路径不是文件 ({}): {}",
            relative_display,
            display_abs_path(&global_file)
        ));
    }

    if !instance_file.exists() {
        return create_file_symlink(&global_file, &instance_file);
    }

    let instance_meta = fs::symlink_metadata(&instance_file).map_err(|e| {
        format!(
            "读取实例共享文件信息失败 ({}): {}",
            display_abs_path(&instance_file),
            e
        )
    })?;
    if instance_meta.file_type().is_symlink() {
        let current_target = fs::read_link(&instance_file).map_err(|e| {
            format!(
                "读取实例共享文件链接失败 ({}): {}",
                display_abs_path(&instance_file),
                e
            )
        })?;
        let resolved_target = resolve_link_target(&instance_file, current_target);
        if paths_point_to_same_location(&resolved_target, &global_file) {
            return Ok(());
        }
        remove_symlink(&instance_file)?;
        return create_file_symlink(&global_file, &instance_file);
    }

    if !instance_meta.is_file() {
        return Err(format!(
            "实例共享文件路径不是文件 ({}): {}",
            relative_display,
            display_abs_path(&instance_file)
        ));
    }

    if files_have_same_content(&instance_file, &global_file)? {
        fs::remove_file(&instance_file).map_err(|e| {
            format!(
                "清理实例共享文件失败 ({}): {}",
                display_abs_path(&instance_file),
                e
            )
        })?;
        return create_file_symlink(&global_file, &instance_file);
    }

    modules::logger::log_info(&format!(
        "[Codex Instance] Preserving distinct instance file: path={}, shared={}",
        display_abs_path(&instance_file),
        relative_display,
    ));
    Ok(())
}

pub fn ensure_instance_shared_skills(profile_dir: &Path) -> Result<(), String> {
    let default_codex_home = get_default_codex_home()?;
    if paths_point_to_same_location(profile_dir, &default_codex_home) {
        return Ok(());
    }
    fs::create_dir_all(profile_dir).map_err(|e| format!("创建实例目录失败: {}", e))?;

    ensure_instance_skill_directory(
        profile_dir,
        &default_codex_home,
        Path::new(CODEX_SHARED_SKILLS_DIR_NAME),
    )?;
    sync_shared_directory(
        profile_dir,
        &default_codex_home,
        Path::new(CODEX_SHARED_RULES_DIR_NAME),
    )?;
    let vendor_skills = Path::new(CODEX_SHARED_VENDOR_IMPORTS_SKILLS_DIR);
    let global_vendor_skills = default_codex_home.join(vendor_skills);
    // An occupied optional path must survive copying, including a regular file in the source.
    let vendor_skills_unavailable = match fs::symlink_metadata(&global_vendor_skills) {
        Ok(metadata) if is_shared_directory_link(&metadata) => {
            match fs::metadata(&global_vendor_skills) {
                Ok(target) => target.is_file(),
                Err(error) => error.kind() == std::io::ErrorKind::NotFound,
            }
        }
        Ok(metadata) => metadata.is_file(),
        Err(_) => false,
    };
    if vendor_skills_unavailable {
        modules::logger::log_warn(&format!(
            "[Codex Instance] Skipping vendor skills sharing: {}",
            display_abs_path(&global_vendor_skills)
        ));
    } else {
        ensure_instance_skill_directory(profile_dir, &default_codex_home, vendor_skills)?;
    }
    sync_shared_file(
        profile_dir,
        &default_codex_home,
        Path::new(CODEX_SHARED_AGENTS_FILE_NAME),
    )?;

    Ok(())
}

include!("codex_instance_creation.rs");

pub fn update_instance(params: UpdateInstanceParams) -> Result<InstanceProfile, String> {
    let _lock = CODEX_INSTANCE_STORE_LOCK
        .lock()
        .map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;
    let index = store
        .instances
        .iter()
        .position(|instance| instance.id == params.instance_id)
        .ok_or("实例不存在")?;

    let current_id = store.instances[index].id.clone();
    let current_dir = store.instances[index].user_data_dir.clone();
    let next_name = params
        .name
        .as_ref()
        .map(|name| instance_store::normalize_name(name))
        .transpose()?;

    if let Some(ref normalized) = next_name {
        instance_store::ensure_unique(&store, normalized, &current_dir, Some(&current_id))?;
    }

    let instance = &mut store.instances[index];
    if let Some(normalized) = next_name {
        instance.name = normalized;
    }
    if let Some(ref extra_args) = params.extra_args {
        instance.extra_args = extra_args.trim().to_string();
    }
    if let Some(working_dir) = params.working_dir {
        instance.working_dir = if working_dir.trim().is_empty() {
            None
        } else {
            Some(working_dir.trim().to_string())
        };
    }
    if let Some(bind) = params.bind_account_id.clone() {
        instance.bind_account_id = bind;
    }
    if let Some(routing) = params.model_routing.clone() {
        instance.model_routing = routing;
    }
    if let Some(mode) = params.launch_mode {
        instance.launch_mode = mode;
    }
    if let Some(speed) = params.app_speed {
        instance.app_speed = speed;
    }

    let updated = instance.clone();
    save_instance_store(&store)?;
    Ok(updated)
}

pub fn update_bound_instances_app_speed(
    account_id: &str,
    speed: CodexAppSpeed,
) -> Result<Vec<InstanceProfile>, String> {
    let target_account_id = account_id.trim();
    if target_account_id.is_empty() {
        return Ok(Vec::new());
    }

    let _lock = CODEX_INSTANCE_STORE_LOCK
        .lock()
        .map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;
    let mut changed = false;
    let mut updated_instances = Vec::new();

    for instance in &mut store.instances {
        if instance.bind_account_id.as_deref() != Some(target_account_id) {
            continue;
        }
        if instance.app_speed != speed {
            instance.app_speed = speed.clone();
            changed = true;
        }
        updated_instances.push(instance.clone());
    }

    if changed {
        save_instance_store(&store)?;
    }

    Ok(updated_instances)
}

pub fn delete_instance(instance_id: &str) -> Result<(), String> {
    delete_instance_with(instance_id, modules::instance::delete_instance_directory)
}

fn contains_other_instance_home(store: &InstanceStore, id: &str, home: &Path) -> bool {
    store
        .instances
        .iter()
        .any(|other| other.id != id && Path::new(&other.user_data_dir).starts_with(home))
}

pub(crate) fn detach_deleted_acp_accounts(
    ids: &std::collections::HashSet<String>,
) -> Result<Vec<(PathBuf, String)>, String> {
    let _lock = CODEX_INSTANCE_STORE_LOCK
        .lock()
        .map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;
    let mut detached = Vec::new();
    let take = |binding: &mut Option<String>| {
        let current = binding.as_deref()?;
        let id =
            parse_provider_gateway_bind_account_id(current).unwrap_or_else(|| current.to_owned());
        if !ids.contains(&id) {
            return None;
        }
        *binding = None;
        Some(id)
    };
    if let Some(id) = take(&mut store.default_settings.bind_account_id) {
        detached.push((get_default_codex_home()?, id));
    }
    for entry in &mut store.instances {
        if let Some(id) = take(&mut entry.bind_account_id) {
            detached.push((PathBuf::from(&entry.user_data_dir), id));
        }
    }
    if !detached.is_empty() {
        save_instance_store(&store)?;
    }
    Ok(detached)
}

fn delete_instance_with(
    instance_id: &str,
    delete_directory: impl Fn(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let _creation_guard = crate::modules::instance_storage_cleanup::protect_instance_creation()?;
    let (user_data_dir, contains_registered_home) = {
        let _lock = CODEX_INSTANCE_STORE_LOCK
            .lock()
            .map_err(|_| "无法获取实例锁")?;
        let store = load_instance_store()?;
        let home = store
            .instances
            .iter()
            .find(|instance| instance.id == instance_id)
            .ok_or("实例不存在")?
            .user_data_dir
            .clone();
        let contains_home = contains_other_instance_home(&store, instance_id, Path::new(&home));
        (home, contains_home)
    };

    // Imported CLI homes can contain desktop instances. Unregistering the
    // parent must not trash a different instance's conversations.
    if !user_data_dir.trim().is_empty() && !contains_registered_home {
        let dir_path = PathBuf::from(&user_data_dir);
        // Resolve the canonical home before moving it to the trash: desktop data
        // is keyed by the original resolved path, including symlinked homes.
        #[cfg(target_os = "windows")]
        let app_user_data_dir = get_windows_app_user_data_dir(&dir_path)?;
        #[cfg(target_os = "macos")]
        let app_user_data_dir = get_macos_app_user_data_dir(&dir_path)?;
        #[cfg(target_os = "linux")]
        let app_user_data_dir = get_linux_app_user_data_dir(&dir_path)?;
        delete_directory(&dir_path)?;
        #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
        delete_directory(&app_user_data_dir)?;
    }

    let _lock = CODEX_INSTANCE_STORE_LOCK
        .lock()
        .map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;
    store
        .instances
        .retain(|instance| instance.id != instance_id);
    save_instance_store(&store)?;
    Ok(())
}

/// Preflight uses a proposed binding. Publish it when the matching credentials
/// reach the profile, independently of PID confirmation or session resume.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLaunchSwitch {
    pub bind_account_id: String,
    pub app_speed: Option<CodexAppSpeed>,
    pub launch_mode: Option<InstanceLaunchMode>,
    pub working_dir: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_routing: Option<CodexInstanceModelRouting>,
    #[serde(skip)]
    pub previous_routing: Option<CodexInstanceModelRouting>,
    #[serde(skip)]
    pub previous: Option<String>,
    #[serde(skip)]
    pub disable_routing: bool,
}

impl CodexLaunchSwitch {
    fn apply(
        &self,
        binding: &mut Option<String>,
        mode: &mut InstanceLaunchMode,
        speed: &mut CodexAppSpeed,
        routing: &mut Option<CodexInstanceModelRouting>,
    ) -> Result<(), String> {
        if binding != &self.previous {
            return Err("CODEX_SWITCH_BINDING_FAILED".into());
        }
        *binding = Some(self.bind_account_id.clone());
        if let Some(value) = &self.launch_mode { *mode = value.clone(); }
        if let Some(value) = &self.app_speed { *speed = value.clone(); }
        if let Some(edited) = &self.model_routing {
            if *routing == self.previous_routing {
                *routing = Some(edited.clone());
            }
        }
        if let Some(current) = routing.as_mut().filter(|_| self.disable_routing) {
            current.enabled = false;
        }
        Ok(())
    }

    pub fn apply_to_instance(&self, instance: &mut InstanceProfile) -> Result<(), String> {
        self.apply(&mut instance.bind_account_id, &mut instance.launch_mode,
            &mut instance.app_speed, &mut instance.model_routing)?;
        if let Some(dir) = &self.working_dir {
            instance.working_dir = (!dir.trim().is_empty()).then(|| dir.trim().to_owned());
        }
        Ok(())
    }

    pub fn apply_to_default(&self, settings: &mut DefaultInstanceSettings) -> Result<(), String> {
        self.apply(&mut settings.bind_account_id, &mut settings.launch_mode,
            &mut settings.app_speed, &mut settings.model_routing)?;
        settings.follow_local_account = false;
        Ok(())
    }
}

pub fn finish_instance_start(
    instance_id: &str,
    pid: Option<u32>,
) -> Result<InstanceProfile, String> {
    let _lock = CODEX_INSTANCE_STORE_LOCK.lock().map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;
    let instance = store.instances.iter_mut().find(|item| item.id == instance_id).ok_or("实例不存在")?;
    instance.last_launched_at = Some(Utc::now().timestamp_millis());
    instance.last_pid = pid;
    let updated = instance.clone();
    save_instance_store(&store)?;
    Ok(updated)
}

/// Called under the profile lease immediately after a successful credential
/// write. PID updates must never replay a switch over later user edits.
pub(crate) fn commit_launch_switch(
    instance_id: &str,
    pending: &CodexLaunchSwitch,
) -> Result<(), String> {
    let _lock = CODEX_INSTANCE_STORE_LOCK.lock().map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;
    if instance_id == CODEX_DEFAULT_INSTANCE_ID {
        pending.apply_to_default(&mut store.default_settings)?;
    } else {
        let instance = store.instances.iter_mut()
            .find(|item| item.id == instance_id)
            .ok_or("实例不存在")?;
        pending.apply_to_instance(instance)?;
    }
    save_instance_store(&store)
}

#[test]
fn switch_route_draft_is_applied_to_the_target_and_preserves_later_edits() {
    let mut pending: CodexLaunchSwitch = serde_json::from_value(serde_json::json!({
        "bindAccountId": "next",
        "modelRouting": { "enabled": true, "version": 1, "routes": [] }
    })).unwrap();
    pending.previous = Some("first".into());
    let mut settings: DefaultInstanceSettings = serde_json::from_value(serde_json::json!({
        "bindAccountId": "first", "followLocalAccount": false,
    })).unwrap();
    pending.previous_routing = settings.model_routing.clone();
    let mut changed = settings.clone();
    changed.model_routing = Some(CodexInstanceModelRouting { version: 2, ..Default::default() });
    let newer = changed.model_routing.clone();
    pending.apply_to_default(&mut settings).unwrap();
    assert_eq!(settings.model_routing, pending.model_routing);
    assert_eq!(settings.bind_account_id.as_deref(), Some("next"));
    pending.apply_to_default(&mut changed).unwrap();
    assert_eq!(changed.model_routing, newer);
}

#[test]
fn staged_switch_preserves_previous_binding_and_routing_until_commit() {
    let mut store: InstanceStore = serde_json::from_value(serde_json::json!({
        "defaultSettings": {"bindAccountId":"first"},
        "instances": [{"id":"a","name":"A","userDataDir":"profile-a","extraArgs":"","createdAt":1,
            "bindAccountId":"first","modelRouting":{"enabled":true,"version":2}}]
    })).unwrap();
    let mut pending: CodexLaunchSwitch = serde_json::from_value(serde_json::json!({
        "bindAccountId": "next", "launchMode": "cli", "workingDir": "/repo",
    })).unwrap();
    pending.previous = Some("first".into());
    pending.disable_routing = true;
    let mut candidate = store.instances[0].clone();
    pending.apply_to_instance(&mut candidate).unwrap();
    assert_eq!(candidate.working_dir.as_deref(), Some("/repo"));
    assert_eq!(candidate.launch_mode, InstanceLaunchMode::Cli);
    assert!(!candidate.model_routing.as_ref().unwrap().enabled);
    drop(candidate);
    assert_eq!(store.instances[0].bind_account_id.as_deref(), Some("first"));
    assert!(store.instances[0].model_routing.as_ref().unwrap().enabled);
    store.instances[0].bind_account_id = Some("newer".into());
    assert!(pending.apply_to_instance(&mut store.instances[0]).is_err());
    assert_eq!(store.instances[0].bind_account_id.as_deref(), Some("newer"));
    pending.apply_to_default(&mut store.default_settings).unwrap();
    assert_eq!(store.default_settings.bind_account_id.as_deref(), Some("next"));
    assert!(!store.default_settings.follow_local_account);
}

pub fn update_instance_pid(instance_id: &str, pid: Option<u32>) -> Result<InstanceProfile, String> {
    let _lock = CODEX_INSTANCE_STORE_LOCK
        .lock()
        .map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;
    let mut updated = None;
    for instance in &mut store.instances {
        if instance.id == instance_id {
            instance.last_pid = pid;
            updated = Some(instance.clone());
            break;
        }
    }
    let updated = updated.ok_or("实例不存在")?;
    save_instance_store(&store)?;
    Ok(updated)
}

/// 默认实例 ID（与前端和其他模块保持一致）。
pub(crate) const CODEX_DEFAULT_INSTANCE_ID: &str = "__default__";

/// 关闭指定实例（或默认实例）的混合模型路由，保留渠道配置。
///
/// 混合路由只在实例绑定「可直接登录的 OAuth 订阅账号」时才有意义。绑定账号换成普通
/// API Key / API 服务账号，或用户手动停止实例网关时调用它：路由必须自动让位，不能拦住
/// 普通的账号切换、实例启动和其他功能。
pub fn disable_model_routing(instance_id: &str) -> Result<bool, String> {
    let instance_id = instance_id.trim();
    if instance_id.is_empty() {
        return Ok(false);
    }
    if instance_id == CODEX_DEFAULT_INSTANCE_ID {
        let current = load_default_settings()?;
        let Some(routing) = current.model_routing.clone().filter(|routing| routing.enabled) else {
            return Ok(false);
        };
        update_default_settings(
            None,
            Some(Some(CodexInstanceModelRouting {
                enabled: false,
                ..routing
            })),
            None,
            None,
            None,
            None,
        )?;
        return Ok(true);
    }
    let store = load_instance_store()?;
    let Some(routing) = store
        .instances
        .iter()
        .find(|item| item.id == instance_id)
        .and_then(|item| item.model_routing.clone())
        .filter(|routing| routing.enabled)
    else {
        return Ok(false);
    };
    update_instance(UpdateInstanceParams {
        instance_id: instance_id.to_string(),
        name: None,
        working_dir: None,
        extra_args: None,
        bind_account_id: None,
        model_routing: Some(Some(CodexInstanceModelRouting {
            enabled: false,
            ..routing
        })),
        launch_mode: None,
        app_speed: None,
    })?;
    Ok(true)
}

/// 读取指定实例（或默认实例）当前启用中的混合模型路由配置。
pub fn load_enabled_model_routing(
    instance_id: &str,
) -> Result<CodexInstanceModelRouting, String> {
    let instance_id = instance_id.trim();
    if instance_id == CODEX_DEFAULT_INSTANCE_ID {
        return load_default_settings()?
            .model_routing
            .filter(|routing| routing.enabled)
            .ok_or_else(|| "该实例未启用混合模型路由".to_string());
    }
    load_instance_store()?
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .and_then(|item| item.model_routing)
        .filter(|routing| routing.enabled)
        .ok_or_else(|| "该实例未启用混合模型路由".to_string())
}

/// 指定实例（或默认实例）的 profile 目录。
pub fn profile_dir_for_instance(instance_id: &str) -> Result<PathBuf, String> {
    let instance_id = instance_id.trim();
    if instance_id == CODEX_DEFAULT_INSTANCE_ID {
        return get_default_codex_home();
    }
    load_instance_store()?
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .map(|item| PathBuf::from(item.user_data_dir))
        .ok_or_else(|| "实例不存在".to_string())
}

/// 路由（含底座账号）是否引用了给定账号集合。
fn routing_references_accounts(
    routing: &CodexInstanceModelRouting,
    bind_account_id: Option<&str>,
    deleted: &HashSet<&str>,
) -> bool {
    if let Some(bind_account_id) = bind_account_id.map(str::trim).filter(|value| !value.is_empty()) {
        let resolved = parse_provider_gateway_bind_account_id(bind_account_id)
            .unwrap_or_else(|| bind_account_id.to_string());
        if deleted.contains(resolved.trim()) {
            return true;
        }
    }
    routing
        .routes
        .iter()
        .any(|route| deleted.contains(route.provider_account_id.trim()))
}

/// 账号被删除后，自动关闭引用了这些账号的混合模型路由（渠道配置保留），
/// 返回被关闭路由的实例 ID 列表。
///
/// 底座账号或路由里的 API 账号消失后，继续保留启用状态只会让后台监控反复尝试恢复
/// 注定失败的网关，并弹出与本意无关的报错。
pub fn disable_model_routing_for_deleted_accounts(
    deleted_account_ids: &[String],
) -> Result<Vec<String>, String> {
    let deleted: HashSet<&str> = deleted_account_ids
        .iter()
        .map(|id| id.trim())
        .filter(|id| !id.is_empty())
        .collect();
    if deleted.is_empty() {
        return Ok(Vec::new());
    }

    let mut affected = Vec::new();
    let settings = load_default_settings()?;
    if settings.model_routing.as_ref().is_some_and(|routing| {
        routing.enabled
            && routing_references_accounts(
                routing,
                settings.bind_account_id.as_deref(),
                &deleted,
            )
    }) {
        disable_model_routing(CODEX_DEFAULT_INSTANCE_ID)?;
        affected.push(CODEX_DEFAULT_INSTANCE_ID.to_string());
    }
    for instance in load_instance_store()?.instances {
        let Some(routing) = instance.model_routing.as_ref().filter(|r| r.enabled) else {
            continue;
        };
        if routing_references_accounts(routing, instance.bind_account_id.as_deref(), &deleted) {
            disable_model_routing(&instance.id)?;
            affected.push(instance.id.clone());
        }
    }
    Ok(affected)
}

pub fn update_default_pid(pid: Option<u32>) -> Result<DefaultInstanceSettings, String> {
    let _lock = CODEX_INSTANCE_STORE_LOCK
        .lock()
        .map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;
    store.default_settings.last_pid = pid;
    let updated = store.default_settings.clone();
    save_instance_store(&store)?;
    Ok(updated)
}

pub fn clear_all_pids() -> Result<(), String> {
    let _lock = CODEX_INSTANCE_STORE_LOCK
        .lock()
        .map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;
    store.default_settings.last_pid = None;
    for instance in &mut store.instances {
        instance.last_pid = None;
    }
    save_instance_store(&store)?;
    Ok(())
}

fn replace_instance_account_reference(value: &mut Option<String>, old_id: &str, new_id: &str) -> bool {
    let Some(current) = value.as_deref() else { return false; };
    let replacement = if current.trim() == old_id {
        Some(new_id.to_string())
    } else if parse_provider_gateway_bind_account_id(current).as_deref() == Some(old_id) {
        provider_gateway_bind_account_id(new_id)
    } else { None };
    if let Some(replacement) = replacement { *value = Some(replacement); true } else { false }
}

fn replace_instance_routing_references(routing: &mut Option<CodexInstanceModelRouting>, old_id: &str, new_id: &str) -> bool {
    let mut changed = false;
    if let Some(routing) = routing {
        for route in &mut routing.routes {
            if route.provider_account_id.trim() == old_id {
                route.provider_account_id = new_id.to_string();
                changed = true;
            }
        }
    }
    changed
}

fn replace_instance_store_account_references(store: &mut InstanceStore, old_id: &str, new_id: &str) -> bool {
    let settings = &mut store.default_settings;
    let mut changed = replace_instance_account_reference(&mut settings.bind_account_id, old_id, new_id);
    if changed { settings.follow_local_account = false; }
    changed |= replace_instance_routing_references(&mut settings.model_routing, old_id, new_id);
    for instance in &mut store.instances {
        changed |= replace_instance_account_reference(&mut instance.bind_account_id, old_id, new_id);
        changed |= replace_instance_routing_references(&mut instance.model_routing, old_id, new_id);
    }
    changed
}

pub fn replace_bind_account_references(old_account_id: &str, new_account_id: &str) -> Result<(), String> {
    let old_id = old_account_id.trim();
    let new_id = new_account_id.trim();
    if old_id.is_empty() || new_id.is_empty() || old_id == new_id { return Ok(()); }
    let _lock = CODEX_INSTANCE_STORE_LOCK.lock().map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;
    if replace_instance_store_account_references(&mut store, old_id, new_id) {
        save_instance_store(&store)?;
    }
    Ok(())
}

pub async fn inject_account_to_profile(profile_dir: &Path, account_id: &str) -> Result<(), String> {
    modules::codex_account::prepare_account_for_injection_from_auth_dir(
        account_id,
        Some(profile_dir),
    )
    .await
    .map(|_| ())
}

/// 用户主动启动实例时使用：每次都重新验证当前凭据，不复用上一次刷新失败结论。
pub async fn inject_account_to_profile_for_launch(
    profile_dir: &Path,
    account_id: &str,
) -> Result<(), String> {
    modules::codex_account::prepare_account_for_instance_launch_from_auth_dir(
        account_id,
        Some(profile_dir),
    )
    .await
    .map(|_| ())
}

/// 启动前已完成 access_token 刷新时使用，只投影最新凭据，
/// 不再重复使用 refresh_token；官方在线检查仅属于主动切号流程。
pub async fn project_preflighted_account_to_profile_for_launch(
    profile_dir: &Path,
    account_id: &str,
) -> Result<(), String> {
    modules::codex_account::project_preflighted_account_for_instance_launch(account_id, profile_dir)
        .await
        .map(|_| ())
}
