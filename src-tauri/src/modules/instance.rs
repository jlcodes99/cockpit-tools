use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::Utc;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::models::{Account, DefaultInstanceSettings, InstanceProfile, InstanceStore};
use crate::modules;
use crate::modules::antigravity_paths::profile_state_db;
use crate::modules::instance_store;

pub use crate::modules::instance_store::{CreateInstanceParams, UpdateInstanceParams};

static INSTANCE_STORE_LOCK: std::sync::LazyLock<Mutex<()>> =
    std::sync::LazyLock::new(|| Mutex::new(()));

const INSTANCES_FILE: &str = "instances.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceDefaults {
    pub root_dir: String,
    pub default_user_data_dir: String,
}

pub(super) fn instances_path() -> Result<PathBuf, String> {
    let data_dir = modules::account::get_data_dir()?;
    Ok(data_dir.join(INSTANCES_FILE))
}

pub fn load_instance_store() -> Result<InstanceStore, String> {
    let path = instances_path()?;
    instance_store::load_instance_store(&path, INSTANCES_FILE)
}

pub fn save_instance_store(store: &InstanceStore) -> Result<(), String> {
    let path = instances_path()?;
    instance_store::save_instance_store(&path, INSTANCES_FILE, store)
}

pub fn load_default_settings() -> Result<DefaultInstanceSettings, String> {
    let store = load_instance_store()?;
    Ok(store.default_settings)
}

pub fn update_default_settings(
    bind_account_id: Option<Option<String>>,
    extra_args: Option<String>,
    follow_local_account: Option<bool>,
) -> Result<DefaultInstanceSettings, String> {
    let _lock = INSTANCE_STORE_LOCK.lock().map_err(|_| "无法获取实例锁")?;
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

    if follow_local_account == Some(false) && settings.bind_account_id.is_none() {
        settings.follow_local_account = false;
    }

    if let Some(args) = extra_args {
        settings.extra_args = args.trim().to_string();
    }

    let updated = settings.clone();
    save_instance_store(&store)?;
    Ok(updated)
}

/// Update `default_settings.bind_account_id` only if follow-local is still disabled
/// and another account is currently bound (checked atomically under `INSTANCE_STORE_LOCK`).
pub(crate) fn update_default_bind_if_other(account_id: &str) -> Result<bool, String> {
    let _lock = INSTANCE_STORE_LOCK.lock().map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;
    let settings = &mut store.default_settings;
    if settings.follow_local_account
        || !settings
            .bind_account_id
            .as_deref()
            .is_some_and(|bound| bound != account_id)
    {
        return Ok(false);
    }
    settings.bind_account_id = Some(account_id.to_string());
    save_instance_store(&store)?;
    Ok(true)
}

pub fn get_default_user_data_dir() -> Result<PathBuf, String> {
    modules::antigravity_paths::default_user_data_dir()
}

pub fn get_all_antigravity_user_data_dirs() -> Vec<PathBuf> {
    modules::antigravity_paths::all_antigravity_user_data_dirs()
}

pub fn get_default_instances_root_dir() -> Result<PathBuf, String> {
    modules::antigravity_paths::managed_instances_root_dir()
}

pub fn get_instance_defaults() -> Result<InstanceDefaults, String> {
    let root_dir = get_default_instances_root_dir()?;
    let default_user_data_dir = get_default_user_data_dir()?;
    Ok(InstanceDefaults {
        root_dir: root_dir.to_string_lossy().to_string(),
        default_user_data_dir: default_user_data_dir.to_string_lossy().to_string(),
    })
}

fn is_ignored_entry_name(name: &str) -> bool {
    matches!(name, ".DS_Store" | "Thumbs.db" | "desktop.ini")
}

pub fn is_profile_initialized(profile_dir: &Path) -> bool {
    if !profile_dir.exists() {
        return false;
    }
    if !profile_dir.is_dir() {
        return false;
    }
    let Ok(entries) = fs::read_dir(profile_dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        if is_ignored_entry_name(&name) {
            continue;
        }
        return true;
    }
    false
}

fn ensure_profile_global_storage(profile_dir: &Path) -> Result<PathBuf, String> {
    let global_storage = profile_dir.join("User").join("globalStorage");
    if !global_storage.exists() {
        fs::create_dir_all(&global_storage)
            .map_err(|e| format!("创建 globalStorage 失败: {}", e))?;
    }
    Ok(global_storage)
}

pub(crate) const IDE_INITIALIZATION_REQUIRED: &str = "ANTIGRAVITY_IDE_INITIALIZATION_REQUIRED";

fn ide_state_db_ready(profile_dir: &Path) -> Result<Option<bool>, String> {
    let path = profile_state_db(profile_dir);
    if !path.try_exists().map_err(|error| error.to_string())? {
        return Ok(None);
    }
    // An IDE starting for the first time may create the file before its schema.
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|error| error.to_string())?;
    db.busy_timeout(std::time::Duration::from_millis(250))
        .map_err(|error| error.to_string())?;
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='ItemTable')",
        [],
        |row| row.get::<_, bool>(0),
    )
    .map(Some)
    .map_err(|error| error.to_string())
}

pub(crate) fn ide_profile_needs_initialization(
    profile_dir: &Path,
    copy_source: Option<&Path>,
) -> Result<bool, String> {
    if let Some(ready) = ide_state_db_ready(profile_dir)? {
        return Ok(!ready);
    }
    match copy_source {
        Some(source) => Ok(ide_state_db_ready(source)? != Some(true)),
        None => Ok(true),
    }
}

pub(crate) fn require_ide_switch_database(
    profile_dir: &Path,
    copy_source: Option<&Path>,
) -> Result<(), String> {
    if ide_profile_needs_initialization(profile_dir, copy_source)? {
        Err(IDE_INITIALIZATION_REQUIRED.to_string())
    } else {
        Ok(())
    }
}

fn ensure_state_db_for_injection(profile_dir: &Path) -> Result<PathBuf, String> {
    let db_path = profile_state_db(profile_dir);
    if db_path.exists() {
        return Ok(db_path);
    }

    let default_dir = get_default_user_data_dir()?;
    let default_db = profile_state_db(&default_dir);
    if default_db.exists() {
        let _ = ensure_profile_global_storage(profile_dir)?;
        fs::copy(&default_db, &db_path).map_err(|e| format!("复制 state.vscdb 失败: {}", e))?;
    }

    if !db_path.exists() {
        return Err(IDE_INITIALIZATION_REQUIRED.to_string());
    }

    let default_storage = default_dir
        .join("User")
        .join("globalStorage")
        .join("storage.json");
    let target_storage = profile_dir
        .join("User")
        .join("globalStorage")
        .join("storage.json");
    if default_storage.exists() && !target_storage.exists() {
        let _ = fs::copy(&default_storage, &target_storage);
    }

    Ok(db_path)
}

pub fn inject_account_to_profile(profile_dir: &Path, account_id: &str) -> Result<(), String> {
    let account = modules::load_account(account_id)?;
    inject_account_to_profile_with_account(profile_dir, &account)
}

pub fn inject_account_to_profile_with_account(
    profile_dir: &Path,
    account: &Account,
) -> Result<(), String> {
    ensure_state_db_for_injection(profile_dir)?;
    modules::db::inject_ide_account_to_profile(profile_dir, account, || Ok(()))
}

pub fn create_instance(params: CreateInstanceParams) -> Result<InstanceProfile, String> {
    let directory_preexisted = std::path::Path::new(params.user_data_dir.trim()).exists();
    let creation_mode = params.init_mode.clone().unwrap_or_else(|| "copy".to_string());
    let _creation_guard = crate::modules::instance_storage_cleanup::protect_instance_creation()?;
    let _lock = INSTANCE_STORE_LOCK.lock().map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;

    let name = instance_store::normalize_name(&params.name)?;
    let user_data_dir = params.user_data_dir.trim().to_string();
    if user_data_dir.is_empty() {
        return Err("实例目录不能为空".to_string());
    }

    instance_store::ensure_unique(&store, &name, &user_data_dir, None)?;

    let user_dir_path = PathBuf::from(&user_data_dir);

    let init_mode = params
        .init_mode
        .as_deref()
        .unwrap_or("copy")
        .to_ascii_lowercase();
    let create_empty = init_mode == "empty";
    let use_existing_dir = init_mode == "existingdir" || init_mode == "existing_dir";

    if use_existing_dir {
        if !user_dir_path.exists() {
            let resolved = instance_store::display_path(&user_dir_path);
            return Err(format!("所选目录不存在: {}", resolved));
        }
        if !user_dir_path.is_dir() {
            return Err("所选路径不是目录".to_string());
        }
    } else if create_empty {
        if user_dir_path.exists() {
            let mut has_entries = false;
            if let Ok(mut iter) = fs::read_dir(&user_dir_path) {
                if iter.next().is_some() {
                    has_entries = true;
                }
            }
            if has_entries {
                let resolved_path = instance_store::display_path(&user_dir_path);
                return Err(format!("空白实例需要目标目录为空: {}", resolved_path));
            }
        }
        fs::create_dir_all(&user_dir_path).map_err(|e| format!("创建实例目录失败: {}", e))?;
    } else {
        let source_dir = match params.copy_source_instance_id.as_deref() {
            Some("__default__") | None => get_default_user_data_dir()?,
            Some(source_id) => {
                let source_instance = store
                    .instances
                    .iter()
                    .find(|item| item.id == source_id)
                    .ok_or("复制来源实例不存在")?;
                PathBuf::from(&source_instance.user_data_dir)
            }
        };

        if user_dir_path.exists() {
            let mut has_entries = false;
            if let Ok(mut iter) = fs::read_dir(&user_dir_path) {
                if iter.next().is_some() {
                    has_entries = true;
                }
            }
            if has_entries {
                let resolved_path = instance_store::display_path(&user_dir_path);
                modules::logger::log_info(&format!(
                    "[Instance] 复制来源实例需要空目录，但目标已存在: {}",
                    resolved_path
                ));
                return Err(format!("复制来源实例需要目标目录为空: {}", resolved_path));
            }
        }

        instance_store::copy_dir_recursive(&source_dir, &user_dir_path)?;
    }

    let instance = InstanceProfile {
        id: Uuid::new_v4().to_string(),
        name,
        user_data_dir,
        working_dir: params.working_dir,
        extra_args: params.extra_args.trim().to_string(),
        bind_account_id: params.bind_account_id,
        model_routing: None,
        launch_mode: crate::models::InstanceLaunchMode::App,
        app_speed: crate::models::codex::CodexAppSpeed::Standard,
        created_at: Utc::now().timestamp_millis(),
        last_launched_at: None,
        last_pid: None,
    };

    crate::modules::instance_directory_ownership::record_creation(
        std::path::Path::new(&instance.user_data_dir), &instance.id, &creation_mode, directory_preexisted,
    )?;
    store.instances.push(instance.clone());
    save_instance_store(&store)?;
    Ok(instance)
}

pub fn update_instance(params: UpdateInstanceParams) -> Result<InstanceProfile, String> {
    let _lock = INSTANCE_STORE_LOCK.lock().map_err(|_| "无法获取实例锁")?;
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
    if let Some(working_dir) = params.working_dir {
        instance.working_dir = if working_dir.trim().is_empty() {
            None
        } else {
            Some(working_dir.trim().to_string())
        };
    }
    if let Some(ref extra_args) = params.extra_args {
        instance.extra_args = extra_args.trim().to_string();
    }
    if let Some(bind) = params.bind_account_id.clone() {
        instance.bind_account_id = bind;
    }

    let updated = instance.clone();
    save_instance_store(&store)?;
    Ok(updated)
}

pub fn delete_instance(instance_id: &str) -> Result<(), String> {
    let _creation_guard = crate::modules::instance_storage_cleanup::protect_instance_creation()?;
    let _lock = INSTANCE_STORE_LOCK.lock().map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;
    let index = store
        .instances
        .iter()
        .position(|instance| instance.id == instance_id)
        .ok_or("实例不存在")?;
    let user_data_dir = store.instances[index].user_data_dir.clone();

    if !user_data_dir.trim().is_empty() {
        let dir_path = PathBuf::from(&user_data_dir);
        delete_instance_directory(&dir_path)?;
    }

    store.instances.remove(index);
    save_instance_store(&store)?;
    Ok(())
}

pub fn delete_instance_directory(dir_path: &Path) -> Result<(), String> {
    if !dir_path.exists() {
        return Ok(());
    }

    if !modules::instance_storage_cleanup::can_delete_registered_instance_directory(dir_path)? {
        modules::logger::log_warn(&format!(
            "[Instance] Preserving directory outside owned instance storage; removing only its registration: {}",
            dir_path.display()
        ));
        return Ok(());
    }

    trash::delete(dir_path).map_err(|err| format!("移动实例目录到回收站失败: {}", err))
}

pub fn update_instance_after_start(instance_id: &str, pid: u32) -> Result<InstanceProfile, String> {
    let _lock = INSTANCE_STORE_LOCK.lock().map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;
    let mut updated = None;
    for instance in &mut store.instances {
        if instance.id == instance_id {
            instance.last_launched_at = Some(Utc::now().timestamp_millis());
            instance.last_pid = Some(pid);
            updated = Some(instance.clone());
            break;
        }
    }
    let updated = updated.ok_or("实例不存在")?;
    instance_store::record_process_state(INSTANCES_FILE, save_instance_store(&store));
    Ok(updated)
}

pub fn update_instance_pid(instance_id: &str, pid: Option<u32>) -> Result<InstanceProfile, String> {
    let _lock = INSTANCE_STORE_LOCK.lock().map_err(|_| "无法获取实例锁")?;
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
    instance_store::record_process_state(INSTANCES_FILE, save_instance_store(&store));
    Ok(updated)
}

pub fn update_default_pid(pid: Option<u32>) -> Result<DefaultInstanceSettings, String> {
    let _lock = INSTANCE_STORE_LOCK.lock().map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;
    store.default_settings.last_pid = pid;
    let updated = store.default_settings.clone();
    instance_store::record_process_state(INSTANCES_FILE, save_instance_store(&store));
    Ok(updated)
}

pub fn clear_all_pids() -> Result<(), String> {
    let _lock = INSTANCE_STORE_LOCK.lock().map_err(|_| "无法获取实例锁")?;
    let mut store = load_instance_store()?;
    store.default_settings.last_pid = None;
    for instance in &mut store.instances {
        instance.last_pid = None;
    }
    save_instance_store(&store)?;
    Ok(())
}
