use base64::{engine::general_purpose, Engine as _};
use rusqlite::Connection;
use std::path::Path;

use crate::models::{DefaultInstanceSettings, InstanceProfileView};
use crate::modules::{self, process::AntigravityRestartClient};

const DEFAULT_INSTANCE_ID: &str = "__default__";

fn is_profile_initialized(user_data_dir: &str) -> bool {
    modules::instance::is_profile_initialized(Path::new(user_data_dir))
}

fn resolve_default_account_id(settings: &DefaultInstanceSettings) -> Option<String> {
    if settings.follow_local_account {
        resolve_local_account_id()
    } else {
        settings.bind_account_id.clone()
    }
}

fn resolve_local_account_id() -> Option<String> {
    let db_path = modules::db::get_db_path().ok()?;
    let conn = Connection::open(&db_path).ok()?;
    let state_data: String = conn
        .query_row(
            "SELECT value FROM ItemTable WHERE key = ?",
            ["antigravityUnifiedStateSync.oauthToken"],
            |row| row.get(0),
        )
        .ok()?;

    let blob = general_purpose::STANDARD.decode(&state_data).ok()?;
    let local_refresh_token =
        match crate::utils::protobuf::extract_refresh_token_from_unified_oauth_token(&blob) {
            Some(token) if !token.is_empty() => token,
            _ => return None,
        };

    let accounts = modules::list_accounts().ok()?;
    accounts
        .into_iter()
        .find(|account| account.token.refresh_token == local_refresh_token)
        .map(|account| account.id)
}

#[tauri::command]
pub async fn get_instance_defaults() -> Result<modules::instance::InstanceDefaults, String> {
    modules::instance::get_instance_defaults()
}

#[tauri::command]
pub async fn list_instances() -> Result<Vec<InstanceProfileView>, String> {
    let store = modules::instance::load_instance_store()?;
    let default_settings = store.default_settings.clone();
    let process_entries = modules::process::collect_antigravity_process_entries();
    let mut result: Vec<InstanceProfileView> = store
        .instances
        .into_iter()
        .map(|instance| {
            let resolved_pid = modules::process::resolve_antigravity_pid_from_entries(
                instance.last_pid,
                Some(&instance.user_data_dir),
                &process_entries,
            );
            let running = resolved_pid.is_some();
            let initialized = is_profile_initialized(&instance.user_data_dir);
            let mut view = InstanceProfileView::from_profile(instance, running, initialized);
            view.last_pid = resolved_pid;
            view
        })
        .collect();

    let default_dir = modules::instance::get_default_user_data_dir()?;
    let default_dir_str = default_dir.to_string_lossy().to_string();
    let default_pid = modules::process::resolve_antigravity_pid_from_entries(
        default_settings.last_pid,
        None,
        &process_entries,
    );
    let default_running = default_pid.is_some();
    let default_bind_account_id = resolve_default_account_id(&default_settings);
    result.push(InstanceProfileView {
        id: DEFAULT_INSTANCE_ID.to_string(),
        name: String::new(),
        user_data_dir: default_dir_str,
        working_dir: None,
        extra_args: default_settings.extra_args.clone(),
        bind_account_id: default_bind_account_id,
        created_at: 0,
        last_launched_at: None,
        last_pid: default_pid,
        running: default_running,
        initialized: modules::instance::is_profile_initialized(&default_dir),
        is_default: true,
        follow_local_account: default_settings.follow_local_account,
    });

    Ok(result)
}

#[tauri::command]
pub async fn create_instance(
    name: String,
    user_data_dir: String,
    extra_args: Option<String>,
    bind_account_id: Option<String>,
    copy_source_instance_id: Option<String>,
    init_mode: Option<String>,
) -> Result<InstanceProfileView, String> {
    let instance = modules::instance::create_instance(modules::instance::CreateInstanceParams {
        working_dir: None,
        name,
        user_data_dir,
        extra_args: extra_args.unwrap_or_default(),
        bind_account_id,
        copy_source_instance_id,
        init_mode,
    })?;

    let initialized = is_profile_initialized(&instance.user_data_dir);
    Ok(InstanceProfileView::from_profile(
        instance,
        false,
        initialized,
    ))
}

#[tauri::command]
pub async fn update_instance(
    instance_id: String,
    name: Option<String>,
    extra_args: Option<String>,
    bind_account_id: Option<Option<String>>,
    follow_local_account: Option<bool>,
) -> Result<InstanceProfileView, String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        let default_dir = modules::instance::get_default_user_data_dir()?;
        let default_dir_str = default_dir.to_string_lossy().to_string();
        let updated = modules::instance::update_default_settings(
            bind_account_id,
            extra_args,
            follow_local_account,
        )?;
        let running = updated
            .last_pid
            .map(modules::process::is_pid_running)
            .unwrap_or(false);
        let default_bind_account_id = resolve_default_account_id(&updated);
        return Ok(InstanceProfileView {
            id: DEFAULT_INSTANCE_ID.to_string(),
            name: String::new(),
            user_data_dir: default_dir_str,
            working_dir: None,
            extra_args: updated.extra_args,
            bind_account_id: default_bind_account_id,
            created_at: 0,
            last_launched_at: None,
            last_pid: updated.last_pid,
            running,
            initialized: modules::instance::is_profile_initialized(&default_dir),
            is_default: true,
            follow_local_account: updated.follow_local_account,
        });
    }

    let instance = modules::instance::update_instance(modules::instance::UpdateInstanceParams {
        working_dir: None,
        instance_id,
        name,
        extra_args,
        bind_account_id,
    })?;

    let running = instance
        .last_pid
        .map(modules::process::is_pid_running)
        .unwrap_or(false);
    let initialized = is_profile_initialized(&instance.user_data_dir);
    Ok(InstanceProfileView::from_profile(
        instance,
        running,
        initialized,
    ))
}

#[tauri::command]
pub async fn delete_instance(instance_id: String) -> Result<(), String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        return Err("默认实例不可删除".to_string());
    }
    modules::instance::delete_instance(&instance_id)
}

#[path = "antigravity_ide_initialization.rs"]
pub(crate) mod initialization;

#[tauri::command]
pub async fn start_instance(instance_id: String) -> Result<InstanceProfileView, String> {
    modules::process::ensure_antigravity_launch_path_configured()?;
    let shared = super::system::antigravity_ide_uses_shared_credentials();
    let shared_switch_permit = shared
        .then(|| {
            modules::account::try_begin_antigravity_switch(&modules::account::ANTIGRAVITY_SWITCH_GATE)
        })
        .transpose()?
        .map(std::sync::Arc::new);

    if instance_id == DEFAULT_INSTANCE_ID {
        let default_dir = if shared {
            modules::antigravity_paths::ide_user_data_dir()?
        } else {
            modules::instance::get_default_user_data_dir()?
        };
        let default_dir_str = default_dir.to_string_lossy().to_string();
        let default_settings = modules::instance::load_default_settings()?;
        let default_bind_account_id = resolve_default_account_id(&default_settings);
        let launch_proxy = match default_bind_account_id.as_deref() {
            Some(id) => modules::antigravity_proxy::launch_proxy(id).await?,
            None => modules::antigravity_proxy::LaunchProxy::Follow,
        };
        let _initialization = if default_bind_account_id.is_some() && !shared {
            prepare_ide_for_start(&instance_id, default_dir.clone(), None, default_settings.last_pid,
                &default_settings.extra_args, launch_proxy.clone()).await?
        } else { None };
        let prepared = match default_bind_account_id.as_deref() {
            Some(id) => Some(modules::account::prepare_antigravity_switch(id, true).await?),
            None => None,
        };
        let extra_args = modules::process::antigravity_restart_args(
            AntigravityRestartClient::Ide,
            default_dir_str.clone(),
            modules::process::parse_extra_args(&default_settings.extra_args),
        )
        .await;
        if let Some(pid) =
            modules::process::resolve_antigravity_pid(default_settings.last_pid, None)
        {
            modules::process::close_pid(pid, 20)?;
            let _ = modules::instance::update_default_pid(None)?;
        }
        modules::process::close_antigravity_instances(
            &[default_dir_str.clone()],
            20,
            modules::process::AntigravityCloseMode::Restart,
        )?;
        let _ = modules::instance::update_default_pid(None)?;
        if let Some(account) = prepared {
            inject_instance_account(default_dir.clone(), account, shared_switch_permit.clone())
                .await?;
        }
        let pid = modules::process::start_antigravity_with_args_proxy(
            "",
            &extra_args,
            &launch_proxy,
        )?;
        let _ = modules::instance::update_default_pid(Some(pid))?;
        let running = modules::process::is_pid_running(pid);
        return Ok(InstanceProfileView {
            id: DEFAULT_INSTANCE_ID.to_string(),
            name: String::new(),
            user_data_dir: default_dir_str,
            working_dir: None,
            extra_args: default_settings.extra_args,
            bind_account_id: default_bind_account_id,
            created_at: 0,
            last_launched_at: None,
            last_pid: Some(pid),
            running,
            initialized: modules::instance::is_profile_initialized(&default_dir),
            is_default: true,
            follow_local_account: default_settings.follow_local_account,
        });
    }

    let store = modules::instance::load_instance_store()?;
    let instance = store
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .ok_or("实例不存在")?;
    let launch_proxy = match instance.bind_account_id.as_deref() {
        Some(id) => modules::antigravity_proxy::launch_proxy(id).await?,
        None => modules::antigravity_proxy::LaunchProxy::Follow,
    };
    let _initialization = if instance.bind_account_id.is_some() && !shared {
        prepare_ide_for_start(&instance_id, std::path::PathBuf::from(&instance.user_data_dir),
            Some(modules::instance::get_default_user_data_dir()?), instance.last_pid,
            &instance.extra_args, launch_proxy.clone()).await?
    } else { None };

    let prepared = match instance.bind_account_id.as_deref() {
        Some(id) => Some(modules::account::prepare_antigravity_switch(id, true).await?),
        None => None,
    };
    let extra_args = modules::process::antigravity_restart_args(
        AntigravityRestartClient::Ide,
        instance.user_data_dir.clone(),
        modules::process::parse_extra_args(&instance.extra_args),
    )
    .await;
    if let Some(pid) =
        modules::process::resolve_antigravity_pid(instance.last_pid, Some(&instance.user_data_dir))
    {
        modules::process::close_pid(pid, 20)?;
        let _ = modules::instance::update_instance_pid(&instance.id, None)?;
    }
    modules::process::close_antigravity_instances(
        &[instance.user_data_dir.clone()],
        20,
        modules::process::AntigravityCloseMode::Restart,
    )?;
    let _ = modules::instance::update_instance_pid(&instance.id, None)?;

    if let Some(account) = prepared {
        inject_instance_account(
            std::path::PathBuf::from(&instance.user_data_dir),
            account,
            shared_switch_permit.clone(),
        )
        .await?;
    }

    let pid = modules::process::start_antigravity_with_args_proxy(
        &instance.user_data_dir,
        &extra_args,
        &launch_proxy,
    )?;
    let updated = modules::instance::update_instance_after_start(&instance.id, pid)?;
    let running = modules::process::is_pid_running(pid);
    let initialized = is_profile_initialized(&updated.user_data_dir);
    Ok(InstanceProfileView::from_profile(
        updated,
        running,
        initialized,
    ))
}

async fn prepare_ide_for_start(
    id: &str,
    root: std::path::PathBuf,
    copy_source: Option<std::path::PathBuf>,
    last_pid: Option<u32>,
    raw_args: &str,
    launch_proxy: modules::antigravity_proxy::LaunchProxy,
) -> Result<Option<modules::client_initialization::StartupProgress>, String> {
    let args = modules::process::parse_extra_args(raw_args);
    let directory = (id != DEFAULT_INSTANCE_ID).then(|| root.to_string_lossy().into_owned());
    modules::client_initialization::prepare_profile(
        "antigravity_ide", id.to_owned(),
        move || if copy_source.is_some() && !root.join("User/globalStorage/state.vscdb").is_file() {
            modules::instance::ide_profile_needs_initialization(&root, copy_source.as_deref()).map(|required| !required)
        } else {
            modules::client_initialization::state_db_ready(&root)
        },
        move || {
            if modules::process::resolve_antigravity_pid(last_pid, directory.as_deref()).is_none() {
                modules::process::start_antigravity_with_args_proxy(
                    directory.as_deref().unwrap_or(""), &args, &launch_proxy,
                )?;
            }
            Ok(())
        },
    ).await
}

async fn inject_instance_account(
    profile_dir: std::path::PathBuf,
    account: crate::models::Account,
    shared_switch_permit: Option<std::sync::Arc<tokio::sync::OwnedSemaphorePermit>>,
) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        if let Some(_permit) = shared_switch_permit {
            modules::antigravity_shared_switch::sync_ide_profile(Some(&profile_dir), &account, || {
                modules::antigravity_credential::write_antigravity_system_credential(&account)
            })
        } else {
            modules::instance::inject_account_to_profile_with_account(&profile_dir, &account)
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn stop_instance(instance_id: String) -> Result<InstanceProfileView, String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        let default_dir = modules::instance::get_default_user_data_dir()?;
        let default_dir_str = default_dir.to_string_lossy().to_string();
        let default_settings = modules::instance::load_default_settings()?;
        if let Some(pid) =
            modules::process::resolve_antigravity_pid(default_settings.last_pid, None)
        {
            modules::process::close_pid(pid, 20)?;
        }
        modules::process::close_antigravity_instances(
            &[default_dir_str.clone()],
            20,
            modules::process::AntigravityCloseMode::Stop,
        )?;
        let _ = modules::instance::update_default_pid(None)?;
        let running = false;
        let default_bind_account_id = resolve_default_account_id(&default_settings);
        return Ok(InstanceProfileView {
            id: DEFAULT_INSTANCE_ID.to_string(),
            name: String::new(),
            user_data_dir: default_dir_str,
            working_dir: None,
            extra_args: default_settings.extra_args,
            bind_account_id: default_bind_account_id,
            created_at: 0,
            last_launched_at: None,
            last_pid: None,
            running,
            initialized: modules::instance::is_profile_initialized(&default_dir),
            is_default: true,
            follow_local_account: default_settings.follow_local_account,
        });
    }

    let store = modules::instance::load_instance_store()?;
    let instance = store
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .ok_or("实例不存在")?;

    if let Some(pid) =
        modules::process::resolve_antigravity_pid(instance.last_pid, Some(&instance.user_data_dir))
    {
        modules::process::close_pid(pid, 20)?;
    }
    modules::process::close_antigravity_instances(
        &[instance.user_data_dir.clone()],
        20,
        modules::process::AntigravityCloseMode::Stop,
    )?;
    let updated = modules::instance::update_instance_pid(&instance.id, None)?;
    let initialized = is_profile_initialized(&updated.user_data_dir);
    Ok(InstanceProfileView::from_profile(
        updated,
        false,
        initialized,
    ))
}

#[tauri::command]
pub async fn close_all_instances() -> Result<(), String> {
    let store = modules::instance::load_instance_store()?;
    let default_dir = modules::instance::get_default_user_data_dir()?;
    let mut target_dirs: Vec<String> = Vec::new();
    target_dirs.push(default_dir.to_string_lossy().to_string());
    for instance in &store.instances {
        let dir = instance.user_data_dir.trim();
        if !dir.is_empty() {
            target_dirs.push(dir.to_string());
        }
    }

    modules::process::close_antigravity_instances(
        &target_dirs,
        20,
        modules::process::AntigravityCloseMode::Stop,
    )?;
    let _ = modules::instance::clear_all_pids();
    Ok(())
}

#[tauri::command]
pub async fn open_instance_window(instance_id: String) -> Result<(), String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        let default_settings = modules::instance::load_default_settings()?;
        modules::process::focus_antigravity_instance(default_settings.last_pid, None)
            .map_err(|err| format!("定位 Antigravity IDE 默认实例窗口失败: {}", err))?;
        return Ok(());
    }

    let store = modules::instance::load_instance_store()?;
    let instance = store
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .ok_or("实例不存在")?;

    modules::process::focus_antigravity_instance(instance.last_pid, Some(&instance.user_data_dir))
        .map_err(|err| {
            format!(
                "定位 Antigravity IDE 实例窗口失败: instance_id={}, err={}",
                instance.id, err
            )
        })?;
    Ok(())
}
