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

async fn inject_bound_account_for_instance_start(
    user_data_dir: &str,
    bind_account_id: Option<&str>,
) -> Result<(), String> {
    let bind_id = bind_account_id
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let Some(bind_id) = bind_id else {
        return Ok(());
    };

    let account = modules::windsurf_account::load_account(bind_id)
        .ok_or_else(|| format!("绑定账号不存在: {}", bind_id))?;
    let safe_dir = std::path::Path::new(user_data_dir)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "...".to_string());
    modules::logger::log_info(&format!(
        "实例启动检测到绑定账号，准备注入: bind_account_id={}, dir_name={}",
        bind_id, safe_dir
    ));

    modules::windsurf_instance::inject_account_to_profile(Path::new(user_data_dir), bind_id)?;
    modules::logger::log_info(&format!("Windsurf 账号注入完成: {}", account.github_login));
    modules::provider_current_state::record_switch_time(
        "Windsurf",
        bind_id,
        modules::windsurf_account::touch_last_used,
    );
    Ok(())
}

#[tauri::command]
pub async fn windsurf_get_instance_defaults() -> Result<modules::instance::InstanceDefaults, String>
{
    modules::windsurf_instance::get_instance_defaults()
}

#[tauri::command]
pub async fn windsurf_list_instances() -> Result<Vec<InstanceProfileView>, String> {
    use super::instance_list::InstanceList;
    static READER: InstanceList<InstanceProfileView> = InstanceList::new();
    READER.read("windsurf", read_instance_list).await
}

fn read_instance_list() -> Result<Vec<InstanceProfileView>, String> {
    let store = modules::windsurf_instance::load_instance_store()?;
    let default_dir = modules::windsurf_instance::get_default_windsurf_user_data_dir()?;
    let default_dir_str = default_dir.to_string_lossy().to_string();

    let default_settings = store.default_settings.clone();
    let process_entries = modules::windsurf_instance::collect_windsurf_process_entries();
    let mut result: Vec<InstanceProfileView> = store
        .instances
        .into_iter()
        .map(|instance| {
            let resolved_pid = modules::windsurf_instance::resolve_windsurf_pid_from_entries(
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

    let default_pid = modules::windsurf_instance::resolve_windsurf_pid_from_entries(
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
pub async fn windsurf_create_instance(
    name: String,
    user_data_dir: String,
    extra_args: Option<String>,
    bind_account_id: Option<String>,
    copy_source_instance_id: Option<String>,
    init_mode: Option<String>,
) -> Result<InstanceProfileView, String> {
    let instance = modules::windsurf_instance::create_instance(
        modules::windsurf_instance::CreateInstanceParams {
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
pub async fn windsurf_update_instance(
    instance_id: String,
    name: Option<String>,
    extra_args: Option<String>,
    bind_account_id: Option<Option<String>>,
    follow_local_account: Option<bool>,
) -> Result<InstanceProfileView, String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        let default_dir = modules::windsurf_instance::get_default_windsurf_user_data_dir()?;
        let default_dir_str = default_dir.to_string_lossy().to_string();
        let updated = modules::windsurf_instance::update_default_settings(
            bind_account_id,
            extra_args,
            follow_local_account,
        )?;
        let running = updated
            .last_pid
            .and_then(|pid| modules::windsurf_instance::resolve_windsurf_pid(Some(pid), None))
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

    let instance = modules::windsurf_instance::update_instance(
        modules::windsurf_instance::UpdateInstanceParams {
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
            modules::windsurf_instance::resolve_windsurf_pid(
                Some(pid),
                Some(&instance.user_data_dir),
            )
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
pub async fn windsurf_delete_instance(instance_id: String) -> Result<(), String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        return Err("默认实例不可删除".to_string());
    }
    modules::windsurf_instance::delete_instance(&instance_id)
}

#[tauri::command]
pub async fn windsurf_start_instance(instance_id: String) -> Result<InstanceProfileView, String> {
    start_prepared_instance(instance_id, None).await
}

pub(super) async fn start_prepared_instance(
    instance_id: String,
    prepared: Option<modules::platform_account_proxy::PreparedLaunch>,
) -> Result<InstanceProfileView, String> {
    modules::logger::log_info(&format!("开始启动 Windsurf 实例: {}", instance_id));
    modules::windsurf_instance::ensure_windsurf_launch_path_configured()?;

    if instance_id == DEFAULT_INSTANCE_ID {
        let default_dir = modules::windsurf_instance::get_default_windsurf_user_data_dir()?;
        let default_dir_str = default_dir.to_string_lossy().to_string();
        let default_settings = modules::windsurf_instance::load_default_settings()?;
        let launch = modules::platform_account_proxy::PreparedLaunch::for_binding(
            prepared, "windsurf", default_settings.bind_account_id.as_deref(),
        ).await?;
        let devin = modules::windsurf_account::prepare_windsurf_launch(default_settings.bind_account_id.as_deref(), &launch).await?;
        let extra_args = modules::process::parse_extra_args(&default_settings.extra_args);
        let _initialization = if default_settings.bind_account_id.is_some() {
            let root = default_dir.clone();
            let args = extra_args.clone();
            let init = launch.clone();
            let last_pid = default_settings.last_pid;
            modules::client_initialization::prepare_profile(
                "windsurf", instance_id.clone(), move || modules::client_initialization::state_db_ready(&root),
                move || {
                    if modules::windsurf_instance::resolve_windsurf_pid(last_pid, None).is_none() {
                        init.run(|| modules::windsurf_instance::start_windsurf_default_with_args_with_new_window(&args, true))?;
                    }
                    Ok(())
                },
            ).await?
        } else { None };

        modules::windsurf_instance::close_windsurf(&[default_dir_str.clone()], 20)?;
        let _ = modules::windsurf_instance::update_default_pid(None)?;
        inject_bound_account_for_instance_start(
            &default_dir_str,
            default_settings.bind_account_id.as_deref(),
        )
        .await?;
        let pid = launch.run(|| modules::windsurf_instance::start_windsurf_default_with_args_with_new_window(
            &extra_args,
            true,
        ))?;
        modules::windsurf_account::schedule_devin_details(devin);
        let _ = modules::windsurf_instance::update_default_pid(Some(pid))?;
        let running = modules::windsurf_instance::resolve_windsurf_pid(Some(pid), None).is_some();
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

    let store = modules::windsurf_instance::load_instance_store()?;
    let instance = store
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .ok_or("实例不存在")?;
    let launch = modules::platform_account_proxy::PreparedLaunch::for_binding(
        prepared, "windsurf", instance.bind_account_id.as_deref(),
    ).await?;
    let devin = modules::windsurf_account::prepare_windsurf_launch(instance.bind_account_id.as_deref(), &launch).await?;
    let extra_args = modules::process::parse_extra_args(&instance.extra_args);
    let _initialization = if instance.bind_account_id.is_some() {
        let directory = instance.user_data_dir.clone();
        let root = std::path::PathBuf::from(&directory);
        let args = extra_args.clone();
        let init = launch.clone();
        let last_pid = instance.last_pid;
        modules::client_initialization::prepare_profile(
            "windsurf", instance_id.clone(), move || modules::client_initialization::state_db_ready(&root),
            move || {
                if modules::windsurf_instance::resolve_windsurf_pid(last_pid, Some(&directory)).is_none() {
                    init.run(|| modules::windsurf_instance::start_windsurf_with_args_with_new_window(&directory, &args, true))?;
                }
                Ok(())
            },
        ).await?
    } else { None };


    modules::windsurf_instance::close_windsurf(&[instance.user_data_dir.clone()], 20)?;
    let _ = modules::windsurf_instance::update_instance_pid(&instance.id, None)?;
    inject_bound_account_for_instance_start(
        &instance.user_data_dir,
        instance.bind_account_id.as_deref(),
    )
    .await?;
    let pid = launch.run(|| modules::windsurf_instance::start_windsurf_with_args_with_new_window(
        &instance.user_data_dir,
        &extra_args,
        true,
    ))?;
    modules::windsurf_account::schedule_devin_details(devin);
    let updated = modules::windsurf_instance::update_instance_after_start(&instance.id, pid)?;
    let running =
        modules::windsurf_instance::resolve_windsurf_pid(Some(pid), Some(&updated.user_data_dir))
            .is_some();
    let initialized = is_profile_initialized(&updated.user_data_dir);
    Ok(InstanceProfileView::from_profile(
        updated,
        running,
        initialized,
    ))
}

#[tauri::command]
pub async fn windsurf_stop_instance(instance_id: String) -> Result<InstanceProfileView, String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        let default_dir = modules::windsurf_instance::get_default_windsurf_user_data_dir()?;
        let default_dir_str = default_dir.to_string_lossy().to_string();
        let default_settings = modules::windsurf_instance::load_default_settings()?;
        modules::windsurf_instance::close_windsurf(&[default_dir_str.clone()], 20)?;
        let _ = modules::windsurf_instance::update_default_pid(None)?;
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
            running: false,
            initialized: is_profile_initialized(&default_dir.to_string_lossy()),
            is_default: true,
            follow_local_account: false,
        });
    }

    let store = modules::windsurf_instance::load_instance_store()?;
    let instance = store
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .ok_or("实例不存在")?;

    modules::windsurf_instance::close_windsurf(&[instance.user_data_dir.clone()], 20)?;
    let updated = modules::windsurf_instance::update_instance_pid(&instance.id, None)?;
    let initialized = is_profile_initialized(&updated.user_data_dir);
    Ok(InstanceProfileView::from_profile(
        updated,
        false,
        initialized,
    ))
}

#[tauri::command]
pub async fn windsurf_open_instance_window(instance_id: String) -> Result<(), String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        let default_settings: DefaultInstanceSettings =
            modules::windsurf_instance::load_default_settings()?;
        modules::windsurf_instance::focus_windsurf_instance(default_settings.last_pid, None)
            .map_err(|err| format!("定位 Windsurf 默认实例窗口失败: {}", err))?;
        return Ok(());
    }

    let store = modules::windsurf_instance::load_instance_store()?;
    let instance = store
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .ok_or("实例不存在")?;

    modules::windsurf_instance::focus_windsurf_instance(
        instance.last_pid,
        Some(&instance.user_data_dir),
    )
    .map_err(|err| {
        format!(
            "定位 Windsurf 实例窗口失败: instance_id={}, err={}",
            instance.id, err
        )
    })?;
    Ok(())
}

#[tauri::command]
pub async fn windsurf_close_all_instances() -> Result<(), String> {
    let store = modules::windsurf_instance::load_instance_store()?;
    let default_dir = modules::windsurf_instance::get_default_windsurf_user_data_dir()?;
    let mut target_dirs: Vec<String> = Vec::new();
    target_dirs.push(default_dir.to_string_lossy().to_string());
    for instance in &store.instances {
        let dir = instance.user_data_dir.trim();
        if !dir.is_empty() {
            target_dirs.push(dir.to_string());
        }
    }
    modules::windsurf_instance::close_windsurf(&target_dirs, 20)?;
    let _ = modules::windsurf_instance::clear_all_pids();
    Ok(())
}
