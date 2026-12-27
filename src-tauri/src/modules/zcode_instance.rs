use chrono::Utc;
use serde_json::Value;
use std::collections::HashMap;
#[cfg(not(target_os = "macos"))]
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
#[cfg(not(target_os = "macos"))]
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use uuid::Uuid;

use crate::models::{DefaultInstanceSettings, InstanceProfile, InstanceStore};
use crate::modules::{self, instance_store};

pub use crate::modules::instance_store::{CreateInstanceParams, UpdateInstanceParams};

const INSTANCES_FILE: &str = "zcode_instances.json";
static STORE_LOCK: std::sync::LazyLock<Mutex<()>> = std::sync::LazyLock::new(|| Mutex::new(()));

fn instances_path() -> Result<PathBuf, String> {
    Ok(modules::account::get_data_dir()?.join(INSTANCES_FILE))
}

pub fn load_instance_store() -> Result<InstanceStore, String> {
    instance_store::load_instance_store(&instances_path()?, INSTANCES_FILE)
}

pub fn save_instance_store(store: &InstanceStore) -> Result<(), String> {
    instance_store::save_instance_store(&instances_path()?, INSTANCES_FILE, store)
}

pub fn load_default_settings() -> Result<DefaultInstanceSettings, String> {
    Ok(load_instance_store()?.default_settings)
}

pub fn update_default_settings(
    bind_account_id: Option<Option<String>>,
    extra_args: Option<String>,
    _follow_local_account: Option<bool>,
) -> Result<DefaultInstanceSettings, String> {
    let _guard = STORE_LOCK.lock().map_err(|_| "获取 ZCode 实例锁失败")?;
    let mut store = load_instance_store()?;
    if let Some(bind) = bind_account_id {
        store.default_settings.bind_account_id = bind;
        store.default_settings.follow_local_account = false;
    }
    if let Some(args) = extra_args {
        store.default_settings.extra_args = args.trim().to_string();
    }
    let value = store.default_settings.clone();
    save_instance_store(&store)?;
    Ok(value)
}

fn default_user_data_dir_for(
    platform: &str,
    home: Option<&Path>,
    app_data: Option<&Path>,
) -> Result<PathBuf, String> {
    match platform {
        "macos" => Ok(home
            .ok_or_else(|| "无法获取用户主目录".to_string())?
            .join("Library/Application Support/ZCode")),
        "windows" => Ok(app_data
            .ok_or_else(|| "无法获取 APPDATA".to_string())?
            .join("ZCode")),
        "linux" => Ok(home
            .ok_or_else(|| "无法获取用户主目录".to_string())?
            .join(".config/ZCode")),
        _ => Err("ZCode 多开仅支持 macOS、Windows 和 Linux".to_string()),
    }
}

pub fn get_default_user_data_dir() -> Result<PathBuf, String> {
    #[cfg(target_os = "macos")]
    {
        let home = dirs::home_dir();
        return default_user_data_dir_for("macos", home.as_deref(), None);
    }
    #[cfg(target_os = "windows")]
    {
        let app_data = std::env::var_os("APPDATA").map(PathBuf::from);
        return default_user_data_dir_for("windows", None, app_data.as_deref());
    }
    #[cfg(target_os = "linux")]
    {
        let home = dirs::home_dir();
        return default_user_data_dir_for("linux", home.as_deref(), None);
    }
    #[allow(unreachable_code)]
    Err("ZCode 多开仅支持 macOS、Windows 和 Linux".to_string())
}

pub fn get_instances_root_dir() -> Result<PathBuf, String> {
    crate::modules::data_paths::resolve_data_dir().map(|root| root.join("instances").join("zcode"))
}

pub fn get_instance_defaults() -> Result<modules::instance::InstanceDefaults, String> {
    Ok(modules::instance::InstanceDefaults {
        root_dir: get_instances_root_dir()?.to_string_lossy().to_string(),
        default_user_data_dir: get_default_user_data_dir()?.to_string_lossy().to_string(),
    })
}

fn is_non_empty_dir(path: &Path) -> bool {
    path.exists()
        && path.is_dir()
        && fs::read_dir(path)
            .ok()
            .and_then(|mut entries| entries.next())
            .is_some()
}

fn initialize_empty_root(root: &Path) -> Result<(), String> {
    fs::create_dir_all(root.join("electron/session"))
        .map_err(|error| format!("创建 ZCode Electron 实例目录失败: {}", error))?;
    fs::create_dir_all(root.join("data/.zcode/v2"))
        .map_err(|error| format!("创建 ZCode 数据实例目录失败: {}", error))
}

fn sanitize_managed_setting(root: &Path) -> Result<(), String> {
    let path = modules::zcode_account::settings_path_for_instance_root(root);
    if !path.exists() {
        return Ok(());
    }
    let content =
        fs::read_to_string(&path).map_err(|error| format!("读取 ZCode 实例设置失败: {}", error))?;
    let mut value: Value = serde_json::from_str(&content)
        .map_err(|error| format!("解析 ZCode 实例设置失败: {}", error))?;
    let Some(object) = value.as_object_mut() else {
        return Err("ZCode 实例 setting.json 必须是 JSON 对象".to_string());
    };
    if object.remove("dataBaseDir").is_none() {
        return Ok(());
    }
    let content = serde_json::to_string_pretty(&value)
        .map_err(|error| format!("序列化 ZCode 实例设置失败: {}", error))?;
    modules::atomic_write::write_string_atomic(&path, &content)
        .map_err(|error| format!("保存 ZCode 实例设置失败: {}", error))
}

fn should_normalize_family_domain_after_copy(mode: &str) -> bool {
    mode != "existingdir" && mode != "existing_dir" && mode != "empty"
}

fn copy_default_to_root(root: &Path) -> Result<(), String> {
    let electron_source = get_default_user_data_dir()?;
    if electron_source.exists() {
        instance_store::copy_dir_recursive(&electron_source, &root.join("electron"))?;
    } else {
        fs::create_dir_all(root.join("electron"))
            .map_err(|error| format!("创建 ZCode Electron 实例目录失败: {}", error))?;
    }
    copy_default_zcode_data(
        root,
        &modules::zcode_account::default_data_root_dir()?,
        &modules::zcode_account::default_settings_path()?,
    )
}

fn copy_default_zcode_data(root: &Path, source_data: &Path, source_setting: &Path) -> Result<(), String> {
    if source_data.exists() {
        instance_store::copy_dir_recursive(source_data, &root.join("data/.zcode"))?;
    }
    let setting = modules::zcode_account::settings_path_for_instance_root(root);
    fs::create_dir_all(root.join("data/.zcode/v2"))
        .map_err(|error| format!("创建 ZCode 数据实例目录失败: {error}"))?;
    if source_setting.exists() {
        fs::copy(source_setting, &setting)
            .map_err(|error| format!("复制 ZCode 默认实例设置失败: {error}"))?;
    }
    sanitize_managed_setting(root)
}

pub fn create_instance(params: CreateInstanceParams) -> Result<InstanceProfile, String> {
    let directory_preexisted = std::path::Path::new(params.user_data_dir.trim()).exists();
    let creation_mode = params.init_mode.clone().unwrap_or_else(|| "copy".to_string());
    let _creation_guard = crate::modules::instance_storage_cleanup::protect_instance_creation()?;
    let _guard = STORE_LOCK.lock().map_err(|_| "获取 ZCode 实例锁失败")?;
    let mut store = load_instance_store()?;
    let name = instance_store::normalize_name(&params.name)?;
    let root = PathBuf::from(params.user_data_dir.trim());
    if params.user_data_dir.trim().is_empty() {
        return Err("实例目录不能为空".to_string());
    }
    instance_store::ensure_unique(&store, &name, &params.user_data_dir, None)?;
    let mode = params
        .init_mode
        .as_deref()
        .unwrap_or("copy")
        .to_ascii_lowercase();
    if mode == "existingdir" || mode == "existing_dir" {
        if !root.is_dir() {
            return Err("所选 ZCode 实例目录不存在或不是目录".to_string());
        }
    } else {
        if is_non_empty_dir(&root) {
            return Err(format!(
                "ZCode 实例目标目录必须为空: {}",
                instance_store::display_path(&root)
            ));
        }
        if mode == "empty" {
            initialize_empty_root(&root)?;
        } else if let Some(source_id) = params
            .copy_source_instance_id
            .as_deref()
            .filter(|value| *value != "__default__")
        {
            let source = store
                .instances
                .iter()
                .find(|instance| instance.id == source_id)
                .ok_or_else(|| "复制来源实例不存在".to_string())?;
            instance_store::copy_dir_recursive(Path::new(&source.user_data_dir), &root)?;
        } else {
            copy_default_to_root(&root)?;
        }
    }
    if should_normalize_family_domain_after_copy(&mode) {
        if let Err(error) =
            modules::zcode_account::normalize_instance_family_domain_after_copy(&root)
        {
            modules::logger::log_warn(&format!(
                "归一化 ZCode 实例 provider family 失败: {error}"
            ));
        }
    }

    let instance = InstanceProfile {
        id: Uuid::new_v4().to_string(),
        name,
        user_data_dir: root.to_string_lossy().to_string(),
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
    let _guard = STORE_LOCK.lock().map_err(|_| "获取 ZCode 实例锁失败")?;
    let mut store = load_instance_store()?;
    let index = store
        .instances
        .iter()
        .position(|instance| instance.id == params.instance_id)
        .ok_or_else(|| "ZCode 实例不存在".to_string())?;
    let current = store.instances[index].clone();
    if let Some(name) = params.name.as_deref() {
        let name = instance_store::normalize_name(name)?;
        instance_store::ensure_unique(&store, &name, &current.user_data_dir, Some(&current.id))?;
        store.instances[index].name = name;
    }
    if let Some(working_dir) = params.working_dir {
        store.instances[index].working_dir = if working_dir.trim().is_empty() {
            None
        } else {
            Some(working_dir.trim().to_string())
        };
    }
    if let Some(args) = params.extra_args {
        store.instances[index].extra_args = args.trim().to_string();
    }
    if let Some(bind) = params.bind_account_id {
        store.instances[index].bind_account_id = bind;
    }
    let value = store.instances[index].clone();
    save_instance_store(&store)?;
    Ok(value)
}

pub fn delete_instance(instance_id: &str) -> Result<(), String> {
    let _creation_guard = crate::modules::instance_storage_cleanup::protect_instance_creation()?;
    let _guard = STORE_LOCK.lock().map_err(|_| "获取 ZCode 实例锁失败")?;
    let mut store = load_instance_store()?;
    let index = store
        .instances
        .iter()
        .position(|instance| instance.id == instance_id)
        .ok_or_else(|| "ZCode 实例不存在".to_string())?;
    modules::instance::delete_instance_directory(Path::new(&store.instances[index].user_data_dir))?;
    store.instances.remove(index);
    save_instance_store(&store)
}

fn update_pid(instance_id: Option<&str>, pid: Option<u32>, launched: bool) -> Result<(), String> {
    let _guard = STORE_LOCK.lock().map_err(|_| "获取 ZCode 实例锁失败")?;
    let mut store = load_instance_store()?;
    if let Some(id) = instance_id {
        let instance = store
            .instances
            .iter_mut()
            .find(|instance| instance.id == id)
            .ok_or_else(|| "ZCode 实例不存在".to_string())?;
        instance.last_pid = pid;
        if launched {
            instance.last_launched_at = Some(Utc::now().timestamp_millis());
        }
    } else {
        store.default_settings.last_pid = pid;
    }
    instance_store::record_process_state(INSTANCES_FILE, save_instance_store(&store));
    Ok(())
}

pub fn mark_started(instance_id: Option<&str>, pid: u32) -> Result<(), String> {
    update_pid(instance_id, Some(pid), true)
}

pub fn mark_stopped(instance_id: Option<&str>) -> Result<(), String> {
    update_pid(instance_id, None, false)
}

pub fn clear_all_pids() -> Result<(), String> {
    let _guard = STORE_LOCK.lock().map_err(|_| "获取 ZCode 实例锁失败")?;
    let mut store = load_instance_store()?;
    store.default_settings.last_pid = None;
    for instance in &mut store.instances {
        instance.last_pid = None;
    }
    save_instance_store(&store)
}

pub fn resolve_executable() -> Result<PathBuf, String> {
    modules::process::resolve_zcode_launch_path()
}

fn normalize_path_for_compare(path: &Path) -> String {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let value = resolved.to_string_lossy().trim().to_string();
    #[cfg(target_os = "windows")]
    {
        return value.to_ascii_lowercase();
    }
    #[cfg(not(target_os = "windows"))]
    value
}

#[cfg(not(target_os = "macos"))]
fn extract_user_data_dir(arguments: &[OsString]) -> Option<String> {
    let mut index = 0;
    while index < arguments.len() {
        let argument = arguments[index].to_string_lossy();
        if let Some(value) = argument.strip_prefix("--user-data-dir=") {
            let value = value.trim();
            return (!value.is_empty()).then(|| value.to_string());
        }
        if argument == "--user-data-dir" {
            return arguments
                .get(index + 1)
                .map(|value| value.to_string_lossy().trim().to_string())
                .filter(|value| !value.is_empty());
        }
        index += 1;
    }
    None
}

#[cfg(not(target_os = "macos"))]
fn is_helper_command(command: &str) -> bool {
    let lower = command.to_ascii_lowercase();
    lower.contains("zcode helper")
        || lower.contains("--type=")
        || lower.contains("crashpad_handler")
}

#[cfg(not(target_os = "macos"))]
fn is_main_process(process: &sysinfo::Process) -> bool {
    let name = process.name().to_string_lossy().to_ascii_lowercase();
    let executable_name = process
        .exe()
        .and_then(Path::file_name)
        .map(|value| value.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let command = process
        .cmd()
        .iter()
        .map(|value| value.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    (name == "zcode"
        || name == "zcode.exe"
        || name.starts_with("zcode [")
        || executable_name == "zcode"
        || executable_name == "zcode.exe")
        && !is_helper_command(&command)
}

#[cfg(target_os = "macos")]
fn parse_ps_process_line(line: &str) -> Option<(u32, u32, &str)> {
    let line = line.trim_start();
    let pid_end = line.find(char::is_whitespace)?;
    let pid = line[..pid_end].parse().ok()?;
    let rest = line[pid_end..].trim_start();
    let parent_end = rest.find(char::is_whitespace)?;
    let parent_pid = rest[..parent_end].parse().ok()?;
    Some((pid, parent_pid, rest[parent_end..].trim_start()))
}

#[cfg(target_os = "macos")]
fn collect_process_entries_from_ps(
    output: &str,
    executable_for_pid: impl Fn(u32) -> Option<String>,
) -> Vec<(u32, Option<String>)> {
    let mut main_entries = HashMap::new();
    let mut user_data_by_parent = HashMap::new();
    for line in output.lines() {
        let Some((pid, parent_pid, command)) = parse_ps_process_line(line.trim_end()) else {
            continue;
        };
        let Some(executable) = executable_for_pid(pid) else {
            continue;
        };
        let lower = executable.to_ascii_lowercase();
        let Some((bundle, name)) = lower.rsplit_once(".app/contents/macos/") else {
            continue;
        };
        let helper = name == "zcode helper" || name.starts_with("zcode helper (");
        if (name != "zcode" && !helper) || bundle.rsplit('/').next() != Some(name) {
            continue;
        }
        let args = command.strip_prefix(&executable).unwrap_or(command);
        let dir = modules::process::macos_user_data_dir_from_ps(args);
        if helper
            || args
                .split_whitespace()
                .any(|arg| arg == "--type" || arg.starts_with("--type="))
        {
            if let Some(dir) = dir {
                user_data_by_parent.entry(parent_pid).or_insert(dir);
            }
        } else {
            main_entries.insert(pid, dir);
        }
    }
    for (pid, dir) in user_data_by_parent {
        if let Some(entry) = main_entries.get_mut(&pid) {
            entry.get_or_insert(dir);
        }
    }
    let mut entries: Vec<_> = main_entries.into_iter().collect();
    entries.sort_by_key(|(pid, _)| *pid);
    entries
}

pub fn collect_process_entries() -> Vec<(u32, Option<String>)> {
    #[cfg(target_os = "macos")]
    {
        return Command::new("ps")
            .args(["-ww", "-axo", "pid=,ppid=,command="])
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| collect_process_entries_from_ps(
                &String::from_utf8_lossy(&output.stdout),
                modules::process::macos_process_executable,
            ))
            .unwrap_or_default();
    }

    #[cfg(not(target_os = "macos"))]
    {
        let mut system = System::new();
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_exe(UpdateKind::OnlyIfNotSet)
                .with_cmd(UpdateKind::OnlyIfNotSet),
        );
        let mut main_entries = Vec::new();
        let mut user_data_by_parent = HashMap::new();
        for (pid, process) in system.processes() {
            let name = process.name().to_string_lossy().to_ascii_lowercase();
            let executable = process
                .exe()
                .map(|value| value.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if !name.contains("zcode") && !executable.contains("zcode") {
                continue;
            }
            let command = process
                .cmd()
                .iter()
                .map(|value| value.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" ");
            let user_data_dir = extract_user_data_dir(process.cmd());
            if is_helper_command(&command) {
                if let (Some(parent), Some(user_data_dir)) = (process.parent(), user_data_dir) {
                    user_data_by_parent
                        .entry(parent.as_u32())
                        .or_insert(user_data_dir);
                }
                continue;
            }
            if is_main_process(process) {
                main_entries.push((pid.as_u32(), user_data_dir));
            }
        }

        for (pid, user_data_dir) in &mut main_entries {
            if user_data_dir.is_none() {
                *user_data_dir = user_data_by_parent.remove(pid);
            }
        }
        main_entries.sort_by_key(|(pid, _)| *pid);
        main_entries
    }
}

pub(crate) fn resolve_pid_from_entries(
    instance_root: Option<&Path>,
    last_pid: Option<u32>,
    default_user_data_dir: &Path,
    entries: &[(u32, Option<String>)],
) -> Option<u32> {
    let target = instance_root
        .map(|root| root.join("electron"))
        .unwrap_or_else(|| default_user_data_dir.to_path_buf());
    let target = normalize_path_for_compare(&target);
    let allow_missing_dir = instance_root.is_none();
    let matches: Vec<u32> = entries
        .iter()
        .filter_map(|(pid, actual)| match actual {
            Some(actual) if normalize_path_for_compare(Path::new(actual)) == target => Some(*pid),
            None if allow_missing_dir => Some(*pid),
            _ => None,
        })
        .collect();
    if let Some(pid) = last_pid {
        if matches.contains(&pid) {
            return Some(pid);
        }
    }
    matches.into_iter().min()
}

pub fn resolve_pid(instance_root: Option<&Path>, last_pid: Option<u32>) -> Option<u32> {
    let default_user_data_dir = get_default_user_data_dir().ok()?;
    resolve_pid_from_entries(
        instance_root,
        last_pid,
        &default_user_data_dir,
        &collect_process_entries(),
    )
}

fn base_command(executable: &Path) -> Command {
    let mut command = Command::new(executable);
    if modules::platform_account_proxy::launch_proxy_url().is_some() {
        modules::process::apply_managed_proxy_env_to_command(&mut command);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000 | 0x00000200 | 0x00000008);
    }
    command
}

fn configure_managed_environment(
    command: &mut Command,
    root: &Path,
    instance_name: &str,
    real_home: &Path,
) {
    let electron = root.join("electron");
    let session = electron.join("session");
    let data = root.join("data");
    command
        .env("ZCODE_DESKTOP_USER_DATA_DIR", electron)
        .env("ZCODE_DESKTOP_SESSION_DATA_DIR", session)
        .env("ZCODE_DATA_BASE_DIR", &data)
        .env("ZCODE_DESKTOP_HOME_DIR", &data)
        .env(
            "ZCODE_CREDENTIAL_SECRET",
            modules::zcode_account::credential_secret_for_home(real_home),
        )
        .env(
            "ZCODE_DESKTOP_APPLICATION_NAME",
            format!("ZCode [{}]", instance_name),
        );

    // ZCode 3.3.4 fails Electron initialization on Windows when these generic
    // home variables are redirected. Its ZCODE_* variables provide isolation.
    #[cfg(not(target_os = "windows"))]
    command.env("HOME", &data).env("USERPROFILE", &data);
}

pub fn start_default(extra_args: &[String]) -> Result<u32, String> {
    let executable = resolve_executable()?;
    let mut command = base_command(&executable);
    command.args(extra_args);
    let child = command
        .spawn()
        .map_err(|error| format!("启动 ZCode 失败: {}", error))?;
    Ok(modules::process::background_child_pid(child))
}

pub fn start_managed(instance: &InstanceProfile, extra_args: &[String]) -> Result<u32, String> {
    let executable = resolve_executable()?;
    let root = Path::new(&instance.user_data_dir);
    initialize_empty_root(root)?;
    sanitize_managed_setting(root)?;
    let real_home = dirs::home_dir().ok_or_else(|| "无法获取用户主目录".to_string())?;
    let mut command = base_command(&executable);
    configure_managed_environment(&mut command, root, &instance.name, &real_home);
    command.args(extra_args);
    if let Some(working_dir) = instance
        .working_dir
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        command.current_dir(working_dir);
    }
    let child = command
        .spawn()
        .map_err(|error| format!("启动 ZCode 多开实例失败: {}", error))?;
    Ok(modules::process::background_child_pid(child))
}

pub fn close_all() -> Result<(), String> {
    let store = load_instance_store()?;
    let mut errors = Vec::new();
    if let Some(pid) = resolve_pid(None, store.default_settings.last_pid) {
        if let Err(error) = modules::process::close_pid(pid, 20) {
            errors.push(format!("默认实例: {}", error));
        }
    }
    for instance in &store.instances {
        if let Some(pid) = resolve_pid(Some(Path::new(&instance.user_data_dir)), instance.last_pid)
        {
            if let Err(error) = modules::process::close_pid(pid, 20) {
                errors.push(format!("{}: {}", instance.name, error));
            }
        }
    }
    if errors.is_empty() {
        clear_all_pids()
    } else {
        Err(format!("部分 ZCode 实例关闭失败: {}", errors.join("; ")))
    }
}

pub fn is_profile_initialized(root: &Path, is_default: bool) -> bool {
    if is_default {
        return root.exists()
            && modules::zcode_account::default_credentials_path().is_ok_and(|path| path.exists());
    }
    modules::zcode_account::credentials_path_for_instance_root(root).exists()
        || is_non_empty_dir(&root.join("electron"))
}
