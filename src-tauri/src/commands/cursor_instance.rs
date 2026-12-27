use std::path::Path;

use crate::models::{DefaultInstanceSettings, InstanceProfileView};
use crate::modules;

const DEFAULT_INSTANCE_ID: &str = "__default__";

fn is_profile_initialized(user_data_dir: &str) -> bool {
    let path = Path::new(user_data_dir);
    if !path.exists() {
        return false;
    }
    match std::fs::read_dir(path) {
        Ok(mut iter) => iter.next().is_some(),
        Err(_) => false,
    }
}

fn inject_bound_account_for_instance_start(
    user_data_dir: &str,
    bind_account_id: Option<&str>,
) -> Result<(), String> {
    let bind_id = bind_account_id
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let Some(bind_id) = bind_id else {
        return Ok(());
    };

    let account = modules::cursor_account::load_account(bind_id)
        .ok_or_else(|| format!("绑定账号不存在: {}", bind_id))?;

    modules::logger::log_info(&format!(
        "实例启动检测到绑定 Cursor 账号，准备注入: bind_account_id={}, email={}, user_data_dir={}",
        bind_id, account.email, user_data_dir
    ));

    modules::cursor_instance::close_cursor(&[user_data_dir.to_string()], 20)?;
    modules::cursor_instance::inject_account_to_profile(Path::new(user_data_dir), bind_id)?;

    modules::logger::log_info(&format!("Cursor 账号注入完成: {}", account.email));
    Ok(())
}

#[tauri::command]
pub async fn cursor_get_instance_defaults() -> Result<modules::instance::InstanceDefaults, String> {
    modules::cursor_instance::get_instance_defaults()
}

#[tauri::command]
pub async fn cursor_list_instances() -> Result<Vec<InstanceProfileView>, String> {
    use super::instance_list::InstanceList;
    static READER: InstanceList<InstanceProfileView> = InstanceList::new();
    READER.read("cursor", read_instance_list).await
}

fn read_instance_list() -> Result<Vec<InstanceProfileView>, String> {
    let store = modules::cursor_instance::load_instance_store()?;
    let default_dir = modules::cursor_instance::get_default_cursor_user_data_dir()?;
    let default_dir_str = default_dir.to_string_lossy().to_string();

    let default_settings = store.default_settings.clone();
    let process_entries = modules::cursor_instance::collect_cursor_process_entries();

    let mut result: Vec<InstanceProfileView> = store
        .instances
        .into_iter()
        .map(|instance| {
            let resolved_pid = modules::cursor_instance::resolve_cursor_pid_from_entries(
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

    let default_pid = modules::cursor_instance::resolve_cursor_pid_from_entries(
        default_settings.last_pid,
        None,
        &process_entries,
    );
    let default_running = default_pid.is_some();
    result.push(InstanceProfileView {
        id: DEFAULT_INSTANCE_ID.to_string(),
        name: String::new(),
        user_data_dir: default_dir_str,
        working_dir: None,
        extra_args: default_settings.extra_args.clone(),
        bind_account_id: default_settings.bind_account_id.clone(),
        created_at: 0,
        last_launched_at: None,
        last_pid: default_pid,
        running: default_running,
        initialized: is_profile_initialized(&default_dir.to_string_lossy()),
        is_default: true,
        follow_local_account: false,
    });

    Ok(result)
}

#[tauri::command]
pub async fn cursor_create_instance(
    name: String,
    user_data_dir: String,
    extra_args: Option<String>,
    bind_account_id: Option<String>,
    copy_source_instance_id: Option<String>,
    init_mode: Option<String>,
) -> Result<InstanceProfileView, String> {
    let instance = modules::cursor_instance::create_instance(
        modules::cursor_instance::CreateInstanceParams {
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
pub async fn cursor_update_instance(
    instance_id: String,
    name: Option<String>,
    extra_args: Option<String>,
    bind_account_id: Option<Option<String>>,
    follow_local_account: Option<bool>,
) -> Result<InstanceProfileView, String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        let default_dir = modules::cursor_instance::get_default_cursor_user_data_dir()?;
        let default_dir_str = default_dir.to_string_lossy().to_string();
        let updated = modules::cursor_instance::update_default_settings(
            bind_account_id,
            extra_args,
            follow_local_account,
        )?;

        let running = updated
            .last_pid
            .and_then(|pid| modules::cursor_instance::resolve_cursor_pid(Some(pid), None))
            .is_some();

        return Ok(InstanceProfileView {
            id: DEFAULT_INSTANCE_ID.to_string(),
            name: String::new(),
            user_data_dir: default_dir_str,
            working_dir: None,
            extra_args: updated.extra_args,
            bind_account_id: updated.bind_account_id,
            created_at: 0,
            last_launched_at: None,
            last_pid: updated.last_pid,
            running,
            initialized: is_profile_initialized(&default_dir.to_string_lossy()),
            is_default: true,
            follow_local_account: false,
        });
    }

    let instance = modules::cursor_instance::update_instance(
        modules::cursor_instance::UpdateInstanceParams {
            working_dir: None,
            instance_id,
            name,
            extra_args,
            bind_account_id,
        },
    )?;

    let running = instance
        .last_pid
        .and_then(|pid| {
            modules::cursor_instance::resolve_cursor_pid(Some(pid), Some(&instance.user_data_dir))
        })
        .is_some();
    let initialized = is_profile_initialized(&instance.user_data_dir);
    Ok(InstanceProfileView::from_profile(
        instance,
        running,
        initialized,
    ))
}

#[tauri::command]
pub async fn cursor_delete_instance(instance_id: String) -> Result<(), String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        return Err("默认实例不可删除".to_string());
    }
    modules::cursor_instance::delete_instance(&instance_id)
}

pub(super) struct CursorLaunch {
    account_id: Option<String>,
    proxy: Option<String>,
}

impl CursorLaunch {
    pub(super) async fn prepare(account_id: Option<String>) -> Result<Self, String> {
        let proxy = modules::platform_account_proxy::launch_url("cursor", account_id.as_deref()).await?;
        Ok(Self { account_id, proxy })
    }

    fn verify_binding(&self, current: Option<&str>) -> Result<(), String> {
        if current != self.account_id.as_deref() {
            return Err("PROXY_BINDING_CHANGED".into());
        }
        Ok(())
    }

    fn with_proxy<T>(&self, start: impl FnOnce() -> T) -> T {
        modules::platform_account_proxy::with_launch_proxy(self.proxy.clone(), start)
    }
}

async fn prepare_instance_launch(instance_id: String) -> Result<CursorLaunch, String> {
    let account_id = tokio::task::spawn_blocking(move || {
        let store = modules::cursor_instance::load_instance_store()?;
        if instance_id == DEFAULT_INSTANCE_ID {
            return Ok(store.default_settings.bind_account_id);
        }
        store.instances.into_iter()
            .find(|item| item.id == instance_id)
            .map(|item| item.bind_account_id)
            .ok_or_else(|| "实例不存在".to_string())
    }).await.map_err(|error| error.to_string())??;
    CursorLaunch::prepare(account_id).await
}

#[tauri::command]
pub async fn cursor_launch_current() -> Result<(), String> {
    let launch = prepare_instance_launch(DEFAULT_INSTANCE_ID.to_string()).await?;
    tokio::task::spawn_blocking(move || {
        modules::cursor_instance::ensure_cursor_launch_path_configured()?;
        let settings = modules::cursor_instance::load_default_settings()?;
        launch.verify_binding(settings.bind_account_id.as_deref())?;
        let args = modules::process::parse_extra_args(&settings.extra_args);
        let pid = launch.with_proxy(|| modules::cursor_instance::start_cursor_default_with_args_with_new_window(&args, true))?;
        modules::cursor_instance::update_default_pid(Some(pid)).map(|_| ())
    }).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn cursor_start_instance(instance_id: String) -> Result<InstanceProfileView, String> {
    let launch = prepare_instance_launch(instance_id.clone()).await?;
    start_cursor_with_proxy(instance_id, launch).await
}

pub(super) async fn start_cursor_with_proxy(
    instance_id: String,
    launch: CursorLaunch,
) -> Result<InstanceProfileView, String> {
    tokio::task::spawn_blocking(move || launch.with_proxy(|| start_cursor_instance_impl(instance_id, &launch)))
        .await
        .map_err(|error| error.to_string())?
}

fn start_cursor_instance_impl(instance_id: String, launch: &CursorLaunch) -> Result<InstanceProfileView, String> {
    modules::logger::log_info(&format!("开始启动 Cursor 实例: {}", instance_id));
    modules::cursor_instance::ensure_cursor_launch_path_configured()?;

    if instance_id == DEFAULT_INSTANCE_ID {
        let default_dir = modules::cursor_instance::get_default_cursor_user_data_dir()?;
        let default_dir_str = default_dir.to_string_lossy().to_string();
        let default_settings = modules::cursor_instance::load_default_settings()?;
        launch.verify_binding(default_settings.bind_account_id.as_deref())?;
        let extra_args = modules::process::parse_extra_args(&default_settings.extra_args);
        let _initialization = if default_settings.bind_account_id.is_some() {
            modules::client_initialization::prepare(
                "cursor",
                &instance_id,
                || modules::client_initialization::state_db_ready(&default_dir),
                || {
                    if modules::cursor_instance::resolve_cursor_pid(default_settings.last_pid, None).is_none() {
                        modules::cursor_instance::start_cursor_default_with_args_with_new_window(&extra_args, true)?;
                    }
                    Ok(())
                },
            )?
        } else { None };

        if let Some(pid) =
            modules::cursor_instance::resolve_cursor_pid(default_settings.last_pid, None)
        {
            modules::process::close_pid(pid, 20)?;
            let _ = modules::cursor_instance::update_default_pid(None)?;
        }

        modules::cursor_instance::close_cursor(&[default_dir_str.clone()], 20)?;
        inject_bound_account_for_instance_start(
            &default_dir_str,
            default_settings.bind_account_id.as_deref(),
        )?;

        let pid = modules::cursor_instance::start_cursor_default_with_args_with_new_window(
            &extra_args,
            true,
        )?;
        let _ = modules::cursor_instance::update_default_pid(Some(pid))?;

        let running = modules::cursor_instance::resolve_cursor_pid(Some(pid), None).is_some();
        return Ok(InstanceProfileView {
            id: DEFAULT_INSTANCE_ID.to_string(),
            name: String::new(),
            user_data_dir: default_dir_str,
            working_dir: None,
            extra_args: default_settings.extra_args,
            bind_account_id: default_settings.bind_account_id,
            created_at: 0,
            last_launched_at: None,
            last_pid: Some(pid),
            running,
            initialized: is_profile_initialized(&default_dir.to_string_lossy()),
            is_default: true,
            follow_local_account: false,
        });
    }

    let store = modules::cursor_instance::load_instance_store()?;
    let instance = store
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .ok_or("实例不存在")?;
    launch.verify_binding(instance.bind_account_id.as_deref())?;
    let extra_args = modules::process::parse_extra_args(&instance.extra_args);
    let _initialization = if instance.bind_account_id.is_some() {
        modules::client_initialization::prepare(
            "cursor",
            &instance_id,
            || modules::client_initialization::state_db_ready(Path::new(&instance.user_data_dir)),
            || {
                if modules::cursor_instance::resolve_cursor_pid(instance.last_pid, Some(&instance.user_data_dir)).is_none() {
                    modules::cursor_instance::start_cursor_with_args_with_new_window(&instance.user_data_dir, &extra_args, true)?;
                }
                Ok(())
            },
        )?
    } else { None };

    if let Some(pid) = modules::cursor_instance::resolve_cursor_pid(
        instance.last_pid,
        Some(&instance.user_data_dir),
    ) {
        modules::process::close_pid(pid, 20)?;
        let _ = modules::cursor_instance::update_instance_pid(&instance.id, None)?;
    }

    modules::cursor_instance::close_cursor(&[instance.user_data_dir.clone()], 20)?;
    inject_bound_account_for_instance_start(
        &instance.user_data_dir,
        instance.bind_account_id.as_deref(),
    )?;

    let pid = modules::cursor_instance::start_cursor_with_args_with_new_window(
        &instance.user_data_dir,
        &extra_args,
        true,
    )?;
    let updated = modules::cursor_instance::update_instance_after_start(&instance.id, pid)?;

    let running =
        modules::cursor_instance::resolve_cursor_pid(Some(pid), Some(&updated.user_data_dir))
            .is_some();
    let initialized = is_profile_initialized(&updated.user_data_dir);
    Ok(InstanceProfileView::from_profile(
        updated,
        running,
        initialized,
    ))
}

#[tauri::command]
pub async fn cursor_stop_instance(instance_id: String) -> Result<InstanceProfileView, String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        let default_dir = modules::cursor_instance::get_default_cursor_user_data_dir()?;
        let default_dir_str = default_dir.to_string_lossy().to_string();
        let default_settings = modules::cursor_instance::load_default_settings()?;

        if let Some(pid) =
            modules::cursor_instance::resolve_cursor_pid(default_settings.last_pid, None)
        {
            modules::process::close_pid(pid, 20)?;
        }

        let updated_settings = modules::cursor_instance::update_default_pid(None)?;
        let running = updated_settings
            .last_pid
            .and_then(|pid| modules::cursor_instance::resolve_cursor_pid(Some(pid), None))
            .is_some();

        return Ok(InstanceProfileView {
            id: DEFAULT_INSTANCE_ID.to_string(),
            name: String::new(),
            user_data_dir: default_dir_str,
            working_dir: None,
            extra_args: default_settings.extra_args,
            bind_account_id: default_settings.bind_account_id,
            created_at: 0,
            last_launched_at: None,
            last_pid: None,
            running,
            initialized: is_profile_initialized(&default_dir.to_string_lossy()),
            is_default: true,
            follow_local_account: false,
        });
    }

    let store = modules::cursor_instance::load_instance_store()?;
    let instance = store
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .ok_or("实例不存在")?;

    if let Some(pid) = modules::cursor_instance::resolve_cursor_pid(
        instance.last_pid,
        Some(&instance.user_data_dir),
    ) {
        modules::process::close_pid(pid, 20)?;
    }

    let updated = modules::cursor_instance::update_instance_pid(&instance.id, None)?;
    let initialized = is_profile_initialized(&updated.user_data_dir);
    Ok(InstanceProfileView::from_profile(
        updated,
        false,
        initialized,
    ))
}

#[tauri::command]
pub async fn cursor_open_instance_window(instance_id: String) -> Result<(), String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        let default_settings: DefaultInstanceSettings =
            modules::cursor_instance::load_default_settings()?;
        modules::cursor_instance::focus_cursor_instance(default_settings.last_pid, None)
            .map_err(|err| format!("定位 Cursor 默认实例窗口失败: {}", err))?;
        return Ok(());
    }

    let store = modules::cursor_instance::load_instance_store()?;
    let instance = store
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .ok_or("实例不存在")?;

    modules::cursor_instance::focus_cursor_instance(
        instance.last_pid,
        Some(&instance.user_data_dir),
    )
    .map_err(|err| {
        format!(
            "定位 Cursor 实例窗口失败: instance_id={}, err={}",
            instance.id, err
        )
    })?;

    Ok(())
}

#[tauri::command]
pub async fn cursor_close_all_instances() -> Result<(), String> {
    let store = modules::cursor_instance::load_instance_store()?;
    let default_dir = modules::cursor_instance::get_default_cursor_user_data_dir()?;

    let mut target_dirs: Vec<String> = Vec::new();
    target_dirs.push(default_dir.to_string_lossy().to_string());
    for instance in &store.instances {
        let dir = instance.user_data_dir.trim();
        if !dir.is_empty() {
            target_dirs.push(dir.to_string());
        }
    }

    modules::cursor_instance::close_cursor(&target_dirs, 20)?;
    let _ = modules::cursor_instance::clear_all_pids();
    Ok(())
}

#[cfg(test)]
mod cursor_launch_tests {
    use super::CursorLaunch;
    use crate::modules::platform_account_proxy::launch_proxy_url;

    #[tokio::test]
    async fn invalid_proxy_target_cannot_prepare_a_launch() {
        let result = CursorLaunch::prepare(Some("invalid/id".into())).await;
        assert!(matches!(result, Err(ref error) if error == "PROXY_ACCOUNT_UNSUPPORTED"));
    }

    #[test]
    fn prepared_proxy_is_shared_by_initialization_and_launch_for_the_same_account() {
        let launch = CursorLaunch {
            account_id: Some("target".into()),
            proxy: Some("socks5h://127.0.0.1:9876".into()),
        };
        assert!(launch.verify_binding(Some("target")).is_ok());
        assert!(launch.verify_binding(Some("another")).is_err());
        assert!(launch.verify_binding(None).is_err());
        launch.with_proxy(|| {
            let initialize = launch_proxy_url();
            let start = launch_proxy_url();
            assert_eq!(initialize, launch.proxy);
            assert_eq!(start, initialize);
        });
        assert_eq!(launch_proxy_url(), None);
    }
}
