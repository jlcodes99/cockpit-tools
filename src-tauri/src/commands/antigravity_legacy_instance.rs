use std::path::Path;

use base64::{engine::general_purpose, Engine as _};
use rusqlite::Connection;

use crate::models::{DefaultInstanceSettings, InstanceProfileView};
use crate::modules::{self, process::AntigravityRestartClient};

#[cfg(target_os = "windows")]
#[path = "antigravity_legacy_instance_accounts.rs"]
mod instance_accounts;
#[cfg(target_os = "windows")]
pub(crate) use instance_accounts::{
    active_accounts, check_main_account_available, emit_usage_changed, run_named_auto_switches,
    refresh_running_named_quotas, running_named_account_ids,
};

const DEFAULT_INSTANCE_ID: &str = "__default__";
#[cfg(target_os = "windows")]
static MANAGED_LIFECYCLE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn is_profile_initialized(user_data_dir: &str) -> bool {
    modules::antigravity_legacy_instance::is_profile_initialized(Path::new(user_data_dir))
}

fn resolve_default_account_id(settings: &DefaultInstanceSettings) -> Option<String> {
    if settings.follow_local_account {
        resolve_local_account_id().or_else(|| modules::get_current_account_id().ok().flatten())
    } else {
        settings.bind_account_id.clone()
    }
}

fn resolve_local_account_id() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        use modules::antigravity_legacy_instance::{resolve_auth_mode, AntigravityDesktopAuthMode};
        match resolve_auth_mode() {
            AntigravityDesktopAuthMode::SystemCredential => {
                if let Ok(Some(system_credential)) =
                    modules::antigravity_credential::read_antigravity_desktop_credential()
                {
                    if let Ok(accounts) = modules::list_accounts() {
                        for account in accounts {
                            if account.token.refresh_token == system_credential.refresh_token {
                                return Some(account.id);
                            }
                        }
                    }
                }
                None
            }
            AntigravityDesktopAuthMode::LegacyStateDb => resolve_local_account_id_from_db(),
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        resolve_local_account_id_from_db()
    }
}

fn resolve_local_account_id_from_db() -> Option<String> {
    let default_dir = modules::antigravity_legacy_instance::get_default_user_data_dir().ok()?;
    let db_path = default_dir
        .join("User")
        .join("globalStorage")
        .join("state.vscdb");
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
pub async fn antigravity_legacy_get_instance_defaults(
) -> Result<modules::antigravity_legacy_instance::InstanceDefaults, String> {
    modules::antigravity_legacy_instance::get_instance_defaults()
}

#[tauri::command]
pub async fn antigravity_legacy_active_accounts() -> Result<Vec<DesktopAccountUsage>, String> {
    #[cfg(target_os = "windows")]
    return tokio::task::spawn_blocking(instance_accounts::active_accounts)
        .await
        .map_err(|error| error.to_string())?;
    #[cfg(not(target_os = "windows"))]
    Ok(Vec::new())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopAccountUsage {
    pub(crate) instance_id: String,
    instance_name: String,
    pub(crate) account_id: String,
    pub(crate) is_default: bool,
    #[cfg(target_os = "windows")]
    #[serde(skip)]
    pub(crate) pid: u32,
}

#[tauri::command]
pub async fn antigravity_legacy_list_instances() -> Result<Vec<InstanceProfileView>, String> {
    let store = modules::antigravity_legacy_instance::load_instance_store()?;
    let default_settings = store.default_settings.clone();
    let process_entries = modules::process::collect_antigravity_legacy_process_entries();
    let mut result: Vec<InstanceProfileView> = store
        .instances
        .into_iter()
        .map(|instance| {
            let resolved_pid = modules::process::resolve_antigravity_legacy_pid_from_entries(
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

    let default_dir = modules::antigravity_legacy_instance::get_default_user_data_dir()?;
    let default_dir_str = default_dir.to_string_lossy().to_string();
    let default_pid = modules::process::resolve_antigravity_legacy_pid_from_entries(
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
        initialized: modules::antigravity_legacy_instance::is_profile_initialized(&default_dir),
        is_default: true,
        follow_local_account: default_settings.follow_local_account,
    });

    Ok(result)
}

#[tauri::command]
pub async fn antigravity_legacy_create_instance(
    name: String,
    user_data_dir: String,
    extra_args: Option<String>,
    bind_account_id: Option<String>,
    copy_source_instance_id: Option<String>,
    init_mode: Option<String>,
) -> Result<InstanceProfileView, String> {
    let instance = modules::antigravity_legacy_instance::create_instance(
        modules::antigravity_legacy_instance::CreateInstanceParams {
            working_dir: None,
            name,
            user_data_dir,
            extra_args: extra_args.unwrap_or_default(),
            bind_account_id,
            copy_source_instance_id,
            init_mode,
        },
    )?;

    let initialized = is_profile_initialized(&instance.user_data_dir);
    Ok(InstanceProfileView::from_profile(
        instance,
        false,
        initialized,
    ))
}

#[tauri::command]
pub async fn antigravity_legacy_update_instance(
    instance_id: String,
    name: Option<String>,
    extra_args: Option<String>,
    bind_account_id: Option<Option<String>>,
    follow_local_account: Option<bool>,
) -> Result<InstanceProfileView, String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        let default_dir = modules::antigravity_legacy_instance::get_default_user_data_dir()?;
        let default_dir_str = default_dir.to_string_lossy().to_string();
        let updated = modules::antigravity_legacy_instance::update_default_settings(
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
            initialized: modules::antigravity_legacy_instance::is_profile_initialized(&default_dir),
            is_default: true,
            follow_local_account: updated.follow_local_account,
        });
    }

    #[cfg(target_os = "windows")]
    let _guard = MANAGED_LIFECYCLE.lock().await;
    let instance = modules::antigravity_legacy_instance::update_instance(
        modules::antigravity_legacy_instance::UpdateInstanceParams {
            working_dir: None,
            instance_id,
            name,
            extra_args,
            bind_account_id,
        },
    )?;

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
pub async fn antigravity_legacy_delete_instance(instance_id: String) -> Result<(), String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        return Err("默认实例不可删除".to_string());
    }
    #[cfg(target_os = "windows")]
    let _guard = MANAGED_LIFECYCLE.lock().await;
    #[cfg(target_os = "windows")]
    {
        let store = modules::antigravity_legacy_instance::load_instance_store()?;
        if let Some(instance) = store
            .instances
            .iter()
            .find(|instance| instance.id == instance_id)
        {
            if modules::process::resolve_antigravity_legacy_pid(
                instance.last_pid,
                Some(&instance.user_data_dir),
            )
            .is_some()
            {
                return Err("请先停止 Antigravity 实例，再删除实例".into());
            }
        }
    }
    modules::antigravity_legacy_instance::delete_instance(&instance_id)
}

#[tauri::command]
pub async fn antigravity_legacy_start_instance(
    instance_id: String,
    account_id: Option<String>,
    launch: Option<bool>,
) -> Result<InstanceProfileView, String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        if account_id.is_some() || launch == Some(false) {
            return Err("主实例切号请使用 switch_account".into());
        }
        #[cfg(target_os = "windows")]
        let _permit = modules::account::try_begin_antigravity_switch(
            &modules::account::ANTIGRAVITY_SWITCH_GATE,
        )?;
        modules::process::ensure_antigravity_legacy_launch_path_configured()?;
        let default_dir = modules::antigravity_legacy_instance::get_default_user_data_dir()?;
        let default_dir_str = default_dir.to_string_lossy().to_string();
        let default_settings = modules::antigravity_legacy_instance::load_default_settings()?;
        let default_bind_account_id = resolve_default_account_id(&default_settings);
        #[cfg(target_os = "windows")]
        if let Some(account_id) = default_bind_account_id.as_deref() {
            check_main_account_available(account_id)?;
        }
        let launch_proxy = match default_bind_account_id.as_deref() {
            Some(id) => modules::antigravity_proxy::launch_proxy(id).await?,
            None => modules::antigravity_proxy::LaunchProxy::Follow,
        };
        if let Some(account_id) = default_bind_account_id.as_deref() {
            let writes_db = desktop_writes_state_db().await?;
            modules::account::prepare_antigravity_switch(account_id, writes_db).await?;
        }
        let extra_args = modules::process::antigravity_restart_args(
            AntigravityRestartClient::Desktop,
            default_dir_str.clone(),
            modules::process::parse_extra_args(&default_settings.extra_args),
        )
        .await;
        if let Some(pid) =
            modules::process::resolve_antigravity_legacy_pid(default_settings.last_pid, None)
        {
            modules::process::close_pid(pid, 20)?;
            let _ = modules::antigravity_legacy_instance::update_default_pid(None)?;
        }
        modules::process::close_antigravity_legacy_instances(
            &[default_dir_str.clone()],
            &default_dir_str,
            20,
            modules::process::AntigravityCloseMode::Restart,
        )?;
        let _ = modules::antigravity_legacy_instance::update_default_pid(None)?;
        if let Some(ref account_id) = default_bind_account_id {
            modules::antigravity_legacy_instance::inject_account_to_profile(
                &default_dir,
                account_id,
            )?;
        }
        let pid = modules::process::start_antigravity_legacy_with_args_proxy(
            "",
            &extra_args,
            &launch_proxy,
        )?;
        let _ = modules::antigravity_legacy_instance::update_default_pid(Some(pid))?;
        #[cfg(target_os = "windows")]
        emit_usage_changed();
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
            initialized: modules::antigravity_legacy_instance::is_profile_initialized(&default_dir),
            is_default: true,
            follow_local_account: default_settings.follow_local_account,
        });
    }

    start_named_instance(
        instance_id,
        #[cfg(target_os = "windows")]
        None,
        account_id,
        launch.unwrap_or(true),
    )
    .await
}

async fn start_named_instance(
    instance_id: String,
    #[cfg(target_os = "windows")] automatic: Option<instance_accounts::AutomaticSwitch>,
    account_id: Option<String>,
    launch: bool,
) -> Result<InstanceProfileView, String> {
    #[cfg(target_os = "windows")]
    let _guard = MANAGED_LIFECYCLE.lock().await;
    #[cfg(target_os = "windows")]
    let _permit =
        modules::account::try_begin_antigravity_switch(&modules::account::ANTIGRAVITY_SWITCH_GATE)?;
    let store = modules::antigravity_legacy_instance::load_instance_store()?;
    let instance = store
        .instances
        .iter()
        .find(|item| item.id == instance_id)
        .ok_or("实例不存在")?;
    let mut selected = instance.clone();
    if let Some(account_id) = account_id.as_ref() {
        selected.bind_account_id = Some(account_id.clone());
    }
    let instance = &selected;

    if !launch {
        let updated = modules::antigravity_legacy_instance::update_instance(
            modules::antigravity_legacy_instance::UpdateInstanceParams {
                instance_id: instance.id.clone(), name: None, working_dir: None, extra_args: None,
                bind_account_id: account_id.map(Some),
            },
        )?;
        #[cfg(target_os = "windows")]
        emit_usage_changed();
        let running = modules::process::resolve_antigravity_legacy_pid(
            updated.last_pid, Some(&updated.user_data_dir),
        ).is_some();
        let initialized = is_profile_initialized(&updated.user_data_dir);
        return Ok(InstanceProfileView::from_profile(updated, running, initialized));
    }

    #[cfg(not(target_os = "windows"))]
    let bound_account_id = instance.bind_account_id.clone();
    #[cfg(target_os = "windows")]
    let bound_account_id = {
        let instance = instance.clone();
        let store = store.clone();
        let automatic = automatic.clone();
        tokio::task::spawn_blocking(move || {
            instance_accounts::validate_named_start(&store, &instance, automatic.as_ref())
                .map(|account| account.map(str::to_owned))
        })
        .await
        .map_err(|error| error.to_string())??
    };

    let default_dir = modules::antigravity_legacy_instance::get_default_user_data_dir()?;
    let default_dir_str = default_dir.to_string_lossy().to_string();
    let extra_args = modules::process::antigravity_restart_args(
        AntigravityRestartClient::Desktop,
        instance.user_data_dir.clone(),
        modules::process::parse_extra_args(&instance.extra_args),
    )
    .await;
    #[cfg(not(target_os = "windows"))]
    modules::process::ensure_antigravity_legacy_launch_path_configured()?;
    #[cfg(target_os = "windows")]
    let (executable, isolation) = {
        use modules::antigravity_desktop_isolation::{validate_profile_arguments, IsolatedDesktop};
        use modules::antigravity_legacy_instance::{
            auth_mode_for_launch_path, AntigravityDesktopAuthMode,
        };

        validate_profile_arguments(&extra_args)?;
        let executable = modules::process::resolve_antigravity_legacy_launch_path()?;
        let profile = std::path::PathBuf::from(&instance.user_data_dir);
        let other_profiles: Vec<_> = std::iter::once(default_dir)
            .chain(
                store
                    .instances
                    .iter()
                    .filter(|other| other.id != instance_id)
                    .map(|other| std::path::PathBuf::from(&other.user_data_dir)),
            )
            .collect();
        tokio::task::spawn_blocking(move || {
            let executable = modules::process::normalize_actual_path_case(&executable);
            let isolation = match auth_mode_for_launch_path(&executable) {
                AntigravityDesktopAuthMode::SystemCredential => Some(IsolatedDesktop::prepare(
                    &executable,
                    &instance_id,
                    &profile,
                    other_profiles,
                )?),
                AntigravityDesktopAuthMode::LegacyStateDb => None,
            };
            Ok::<_, String>((executable, isolation))
        })
        .await
        .map_err(|error| error.to_string())??
    };
    let launch_proxy = match bound_account_id.as_deref() {
        Some(id) => modules::antigravity_proxy::launch_proxy(id).await?,
        None => modules::antigravity_proxy::LaunchProxy::Follow,
    };
    let account = match bound_account_id.as_deref() {
        Some(id) => {
            #[cfg(target_os = "windows")]
            let writes_db = isolation.is_none();
            #[cfg(not(target_os = "windows"))]
            let writes_db = desktop_writes_state_db().await?;
            Some(modules::account::prepare_antigravity_switch(id, writes_db).await?)
        },
        None => None,
    };
    #[cfg(target_os = "windows")]
    if automatic.is_some() && isolation.is_none() {
        return Err("当前 Antigravity 版本未启用独立登录目录".into());
    }
    let stopping = instance.clone();
    #[cfg(target_os = "windows")]
    let automatic_start = automatic.is_some();
    tokio::task::spawn_blocking(move || {
        let running_pid = modules::process::resolve_antigravity_legacy_pid(
            stopping.last_pid,
            Some(&stopping.user_data_dir),
        );
        #[cfg(target_os = "windows")]
        if automatic_start && running_pid.is_none() {
            return Err("Antigravity 副实例已停止，跳过自动切号".into());
        }
        if let Some(pid) = running_pid {
            modules::process::close_pid(pid, 20)?;
            let _ = modules::antigravity_legacy_instance::update_instance_pid(&stopping.id, None)?;
        }
        modules::process::close_antigravity_legacy_instances(
            &[stopping.user_data_dir],
            &default_dir_str,
            20,
            modules::process::AntigravityCloseMode::Restart,
        )?;
        let _ = modules::antigravity_legacy_instance::update_instance_pid(&stopping.id, None)?;
        Ok::<_, String>(())
    })
    .await
    .map_err(|error| error.to_string())??;

    #[cfg(target_os = "windows")]
    let pid = {
        emit_usage_changed();
        let user_data_dir = instance.user_data_dir.clone();
        tokio::task::spawn_blocking(move || {
            if let Some(account) = account.as_ref() {
                if let Some(isolation) = isolation.as_ref() {
                    isolation.write_account(account)?;
                } else {
                    modules::antigravity_legacy_instance::inject_legacy_account_to_profile(
                        Path::new(&user_data_dir),
                        account,
                    )?;
                }
            }
            modules::process::start_named_antigravity_legacy_windows(
                &executable,
                &user_data_dir,
                &extra_args,
                &launch_proxy,
                isolation.as_ref(),
                isolation
                    .as_ref()
                    .and(account.as_ref())
                    .map(|account| account.email.as_str()),
            )
        })
        .await
        .map_err(|error| error.to_string())??
    };
    #[cfg(not(target_os = "windows"))]
    if let Some(account) = account.as_ref() {
        modules::antigravity_legacy_instance::inject_account_to_profile(
            Path::new(&instance.user_data_dir),
            &account.id,
        )?;
    }
    #[cfg(target_os = "macos")]
    let pid = modules::process::start_managed_antigravity_on_macos_for_account(
        &instance.user_data_dir,
        &extra_args,
        &launch_proxy,
    )?;
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let pid = modules::process::start_antigravity_legacy_with_args_proxy(
        &instance.user_data_dir,
        &extra_args,
        &launch_proxy,
    )?;
    let updated = modules::antigravity_legacy_instance::update_instance_after_start(
        &instance.id,
        pid,
        #[cfg(target_os = "windows")]
        account_id.or_else(|| automatic.map(|request| request.account_id)),
        #[cfg(not(target_os = "windows"))]
        account_id,
    )?;
    #[cfg(target_os = "windows")]
    emit_usage_changed();
    let running = modules::process::is_pid_running(pid);
    let initialized = is_profile_initialized(&updated.user_data_dir);
    Ok(InstanceProfileView::from_profile(
        updated,
        running,
        initialized,
    ))
}

#[tauri::command]
pub async fn antigravity_legacy_stop_instance(
    instance_id: String,
) -> Result<InstanceProfileView, String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        let default_dir = modules::antigravity_legacy_instance::get_default_user_data_dir()?;
        let default_dir_str = default_dir.to_string_lossy().to_string();
        let default_settings = modules::antigravity_legacy_instance::load_default_settings()?;
        if let Some(pid) =
            modules::process::resolve_antigravity_legacy_pid(default_settings.last_pid, None)
        {
            modules::process::close_pid(pid, 20)?;
        }
        modules::process::close_antigravity_legacy_instances(
            &[default_dir_str.clone()],
            &default_dir_str,
            20,
            modules::process::AntigravityCloseMode::Stop,
        )?;
        let _ = modules::antigravity_legacy_instance::update_default_pid(None)?;
        #[cfg(target_os = "windows")]
        emit_usage_changed();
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
            running: false,
            initialized: modules::antigravity_legacy_instance::is_profile_initialized(&default_dir),
            is_default: true,
            follow_local_account: default_settings.follow_local_account,
        });
    }

    #[cfg(target_os = "windows")]
    let _guard = MANAGED_LIFECYCLE.lock().await;
    let store = modules::antigravity_legacy_instance::load_instance_store()?;
    let instance = store
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .ok_or("实例不存在")?;

    if let Some(pid) = modules::process::resolve_antigravity_legacy_pid(
        instance.last_pid,
        Some(&instance.user_data_dir),
    ) {
        modules::process::close_pid(pid, 20)?;
    }
    let default_dir = modules::antigravity_legacy_instance::get_default_user_data_dir()?;
    let default_dir_str = default_dir.to_string_lossy().to_string();
    modules::process::close_antigravity_legacy_instances(
        &[instance.user_data_dir.clone()],
        &default_dir_str,
        20,
        modules::process::AntigravityCloseMode::Stop,
    )?;
    let updated = modules::antigravity_legacy_instance::update_instance_pid(&instance.id, None)?;
    #[cfg(target_os = "windows")]
    emit_usage_changed();
    let initialized = is_profile_initialized(&updated.user_data_dir);
    Ok(InstanceProfileView::from_profile(
        updated,
        false,
        initialized,
    ))
}

#[tauri::command]
pub async fn antigravity_legacy_close_all_instances() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let _guard = MANAGED_LIFECYCLE.lock().await;
    let store = modules::antigravity_legacy_instance::load_instance_store()?;
    let default_dir = modules::antigravity_legacy_instance::get_default_user_data_dir()?;
    let default_dir_str = default_dir.to_string_lossy().to_string();
    let mut target_dirs: Vec<String> = Vec::new();
    target_dirs.push(default_dir_str.clone());
    for instance in &store.instances {
        let dir = instance.user_data_dir.trim();
        if !dir.is_empty() {
            target_dirs.push(dir.to_string());
        }
    }

    modules::process::close_antigravity_legacy_instances(
        &target_dirs,
        &default_dir_str,
        20,
        modules::process::AntigravityCloseMode::Stop,
    )?;
    let _ = modules::antigravity_legacy_instance::clear_all_pids();
    #[cfg(target_os = "windows")]
    emit_usage_changed();
    Ok(())
}

#[tauri::command]
pub async fn antigravity_legacy_open_instance_window(instance_id: String) -> Result<(), String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        let default_settings = modules::antigravity_legacy_instance::load_default_settings()?;
        modules::process::focus_antigravity_legacy_instance(default_settings.last_pid, None)
            .map_err(|err| format!("定位 Antigravity 默认实例窗口失败: {}", err))?;
        return Ok(());
    }

    let store = modules::antigravity_legacy_instance::load_instance_store()?;
    let instance = store
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .ok_or("实例不存在")?;

    modules::process::focus_antigravity_legacy_instance(
        instance.last_pid,
        Some(&instance.user_data_dir),
    )
    .map_err(|err| {
        format!(
            "定位 Antigravity 实例窗口失败: instance_id={}, err={}",
            instance.id, err
        )
    })?;
    Ok(())
}

#[cfg(test)]
mod launch_picker_tests {
    use super::*;

    #[tokio::test]
    async fn named_account_launch_arguments_cannot_mutate_the_main_instance() {
        let error = antigravity_legacy_start_instance(
            DEFAULT_INSTANCE_ID.into(), Some("named-account".into()), Some(true),
        ).await.unwrap_err();
        assert_eq!(error, "主实例切号请使用 switch_account");
        let error = antigravity_legacy_start_instance(
            DEFAULT_INSTANCE_ID.into(), None, Some(false),
        ).await.unwrap_err();
        assert_eq!(error, "主实例切号请使用 switch_account");
    }
}


async fn desktop_writes_state_db() -> Result<bool, String> {
    use modules::antigravity_legacy_instance::{resolve_auth_mode, AntigravityDesktopAuthMode};
    tokio::task::spawn_blocking(|| resolve_auth_mode() == AntigravityDesktopAuthMode::LegacyStateDb)
        .await.map_err(|error| error.to_string())
}
