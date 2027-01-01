use std::fs;
use std::path::{Path, PathBuf};

use crate::models::InstanceProfileView;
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

fn build_session_json(account: &crate::models::codebuddy::CodebuddyAccount) -> String {
    let uid = account.uid.as_deref().unwrap_or("");
    let nickname = account.nickname.as_deref().unwrap_or("");
    let enterprise_id = account.enterprise_id.as_deref().unwrap_or("");
    let enterprise_name = account.enterprise_name.as_deref().unwrap_or("");
    let domain = account.domain.as_deref().unwrap_or("");
    let refresh_token = account.refresh_token.as_deref().unwrap_or("");
    let expires_at = account.expires_at.unwrap_or(0);

    let session = serde_json::json!({
        "id": "Tencent-Cloud.genie-ide",
        "token": account.access_token,
        "refreshToken": refresh_token,
        "expiresAt": expires_at,
        "domain": domain,
        "accessToken": format!("{}+{}", uid, account.access_token),
        "converted": true,
        "account": {
            "id": uid,
            "uid": uid,
            "label": nickname,
            "nickname": nickname,
            "enterpriseId": enterprise_id,
            "enterpriseName": enterprise_name,
            "pluginEnabled": true,
            "lastLogin": true,
        },
        "auth": {
            "accessToken": account.access_token,
            "refreshToken": refresh_token,
            "tokenType": account.token_type.as_deref().unwrap_or("Bearer"),
            "domain": domain,
            "expiresAt": expires_at,
            "expiresIn": expires_at,
            "refreshExpiresIn": 0,
            "refreshExpiresAt": 0,
            "lastRefreshTime": chrono::Utc::now().timestamp_millis(),
        }
    });

    session.to_string()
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

    let user_data_dir = user_data_dir.to_string();
    let bind_id = bind_id.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        inject_bound_account_for_instance_start_blocking(&user_data_dir, &bind_id)
    })
    .await
    .map_err(|error| format!("CodeBuddy 账号切换后台任务失败: {}", error))?
}

fn inject_bound_account_for_instance_start_blocking(
    user_data_dir: &str,
    bind_id: &str,
) -> Result<(), String> {
    let account = modules::codebuddy_account::load_account(bind_id)
        .ok_or_else(|| format!("绑定账号不存在: {}", bind_id))?;
    modules::logger::log_info(&format!(
        "实例启动检测到绑定 CodeBuddy 账号，准备注入: bind_account_id={}, email={}, user_data_dir={}",
        bind_id, account.email, user_data_dir
    ));

    let state_db_path = ensure_codebuddy_state_db_path(user_data_dir)?;

    if modules::config::get_user_config().codebuddy_share_sessions_on_switch {
        let target_uid = account
            .uid
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or("目标 CodeBuddy 账号缺少 UID，无法共享本地会话")?;
        let current_session = if state_db_path.is_file() {
            modules::vscode_inject::read_codebuddy_secret_storage_value(
                "tencent-cloud.coding-copilot",
                "planning-genie.new.accessToken",
                Some(user_data_dir),
            )
            .map_err(|error| format!("读取当前 CodeBuddy 登录状态失败: {}", error))?
        } else {
            None
        };
        if let Some(source_uid) = current_session
            .as_deref()
            .and_then(modules::codebuddy_session_transfer::extract_codebuddy_uid)
        {
            if source_uid != target_uid {
                modules::logger::log_info(&format!(
                    "[CodeBuddy Session Transfer] 账号切换前开始合并本地会话: source_uid={}, target_uid={}, user_data_dir={}",
                    source_uid, target_uid, user_data_dir
                ));
                modules::codebuddy_session_transfer::transfer_local_sessions(
                    Path::new(user_data_dir),
                    &source_uid,
                    target_uid,
                )?;
            }
        } else if current_session.is_some() {
            modules::logger::log_warn(
                "[CodeBuddy Session Transfer] 当前登录信息中未找到 UID，已跳过来源会话合并",
            );
        }
    }

    let session_json = build_session_json(&account);
    let secret_key =
        r#"{"extensionId":"tencent-cloud.coding-copilot","key":"planning-genie.new.accessToken"}"#;
    let db_key = format!("secret://{}", secret_key);

    if let Err(err) = modules::vscode_inject::inject_secret_to_state_db_for_codebuddy(
        &state_db_path,
        &db_key,
        &session_json,
    ) {
        let friendly_err = if err.contains("Safe Storage password")
            || err.contains("Keychain")
            || err.contains("Failed to read")
        {
            format!(
                "注入登录状态失败：{}\n\n可能的原因：\n\
                1. CodeBuddy 从未登录过，请先手动打开 CodeBuddy 并登录一次\n\
                2. macOS Keychain 中缺少加密密钥条目\n\n\
                请尝试：打开 CodeBuddy → 登录任意账号 → 退出 → 再使用切号功能",
                err
            )
        } else {
            err
        };
        return Err(friendly_err);
    }
    verify_state_db_injection(&state_db_path, &db_key)?;

    modules::logger::log_info(&format!(
        "CodeBuddy 账号注入完成: email={}, db={}",
        account.email,
        state_db_path.to_string_lossy()
    ));

    modules::provider_current_state::record_switch_time(
        "CodeBuddy", bind_id, modules::codebuddy_account::touch_last_used,
    );
    Ok(())
}

fn ensure_codebuddy_state_db_path(user_data_dir: &str) -> Result<PathBuf, String> {
    let root = Path::new(user_data_dir);
    let candidates = vec![
        root.join("User").join("globalStorage").join("state.vscdb"),
        root.join("globalStorage").join("state.vscdb"),
        root.join("state.vscdb"),
    ];

    if let Some(path) = candidates.iter().find(|path| path.exists()) {
        return Ok(path.clone());
    }

    let preferred = root.join("User").join("globalStorage").join("state.vscdb");
    if let Some(parent) = preferred.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建 globalStorage 目录失败: {}", e))?;
    }

    if let Some(default_db) = modules::codebuddy_account::get_default_codebuddy_state_db_path() {
        if default_db.exists() && default_db != preferred {
            match fs::copy(&default_db, &preferred) {
                Ok(_) => {
                    modules::logger::log_info(&format!(
                        "[CodeBuddy Inject] 已回退复制默认 state.vscdb: from={}, to={}",
                        default_db.to_string_lossy(),
                        preferred.to_string_lossy()
                    ));
                }
                Err(err) => {
                    modules::logger::log_warn(&format!(
                        "[CodeBuddy Inject] 复制默认 state.vscdb 失败，改为写入新库: from={}, to={}, error={}",
                        default_db.to_string_lossy(),
                        preferred.to_string_lossy(),
                        err
                    ));
                }
            }
        }
    }

    Ok(preferred)
}

fn verify_state_db_injection(state_db_path: &Path, db_key: &str) -> Result<(), String> {
    let conn = rusqlite::Connection::open(state_db_path)
        .map_err(|e| format!("注入校验失败，无法打开 state.vscdb: {}", e))?;

    let value: Option<String> = conn
        .query_row(
            "SELECT value FROM ItemTable WHERE key = ?1",
            [db_key],
            |row| row.get(0),
        )
        .ok();
    match value {
        Some(stored) if !stored.trim().is_empty() => Ok(()),
        _ => Err(format!(
            "注入校验失败，未在 state.vscdb 找到目标 key: db={}, key={}",
            state_db_path.to_string_lossy(),
            db_key
        )),
    }
}

#[tauri::command]
pub async fn codebuddy_get_instance_defaults() -> Result<modules::instance::InstanceDefaults, String>
{
    modules::codebuddy_instance::get_instance_defaults()
}

#[tauri::command]
pub async fn codebuddy_list_instances() -> Result<Vec<InstanceProfileView>, String> {
    use super::instance_list::InstanceList;
    static READER: InstanceList<InstanceProfileView> = InstanceList::new();
    READER.read("codebuddy", read_instance_list).await
}

fn read_instance_list() -> Result<Vec<InstanceProfileView>, String> {
    let store = modules::codebuddy_instance::load_instance_store()?;
    let default_dir = modules::codebuddy_instance::get_default_codebuddy_user_data_dir()?;
    let default_dir_str = default_dir.to_string_lossy().to_string();

    let default_settings = store.default_settings.clone();
    let process_entries = modules::process::collect_codebuddy_process_entries();

    let mut result: Vec<InstanceProfileView> = store
        .instances
        .into_iter()
        .map(|instance| {
            let resolved_pid = modules::process::resolve_codebuddy_pid_from_entries(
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

    let default_pid = modules::process::resolve_codebuddy_pid_from_entries(
        default_settings.last_pid,
        None,
        &process_entries,
    );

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
        running: default_pid.is_some(),
        initialized: is_profile_initialized(&default_dir.to_string_lossy()),
        is_default: true,
        follow_local_account: false,
    });

    Ok(result)
}

#[tauri::command]
pub async fn codebuddy_create_instance(
    name: String,
    user_data_dir: String,
    extra_args: Option<String>,
    bind_account_id: Option<String>,
    copy_source_instance_id: Option<String>,
    init_mode: Option<String>,
) -> Result<InstanceProfileView, String> {
    let instance = modules::codebuddy_instance::create_instance(
        modules::codebuddy_instance::CreateInstanceParams {
            name,
            user_data_dir,
            working_dir: None,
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
pub async fn codebuddy_update_instance(
    instance_id: String,
    name: Option<String>,
    extra_args: Option<String>,
    bind_account_id: Option<Option<String>>,
    follow_local_account: Option<bool>,
) -> Result<InstanceProfileView, String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        let default_dir = modules::codebuddy_instance::get_default_codebuddy_user_data_dir()?;
        let default_dir_str = default_dir.to_string_lossy().to_string();
        let updated = modules::codebuddy_instance::update_default_settings(
            bind_account_id,
            extra_args,
            follow_local_account,
        )?;
        let running = updated
            .last_pid
            .and_then(|pid| modules::process::resolve_codebuddy_pid(Some(pid), None))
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

    let instance = modules::codebuddy_instance::update_instance(
        modules::codebuddy_instance::UpdateInstanceParams {
            instance_id,
            name,
            working_dir: None,
            extra_args,
            bind_account_id,
        },
    )?;

    let running = instance
        .last_pid
        .and_then(|pid| {
            modules::process::resolve_codebuddy_pid(Some(pid), Some(&instance.user_data_dir))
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
pub async fn codebuddy_delete_instance(instance_id: String) -> Result<(), String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        return Err("默认实例不可删除".to_string());
    }
    modules::codebuddy_instance::delete_instance(&instance_id)
}

#[tauri::command]
pub async fn codebuddy_launch_current() -> Result<(), String> {
    let settings = modules::codebuddy_instance::load_default_settings()?;
    let launch = modules::platform_account_proxy::PreparedLaunch::prepare(
        "codebuddy", settings.bind_account_id.as_deref(),
    ).await?;
    tokio::task::spawn_blocking(move || {
        let args = modules::process::parse_extra_args(&settings.extra_args);
        let pid = launch.run(|| modules::process::start_codebuddy_default_with_args_with_new_window(&args, true))?;
        modules::codebuddy_instance::update_default_pid(Some(pid)).map(|_| ())
    }).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn codebuddy_start_instance(instance_id: String) -> Result<InstanceProfileView, String> {
    codebuddy_start_instance_internal(instance_id, None).await
}

pub(crate) async fn codebuddy_switch_default_account_and_start(
    launch: modules::platform_account_proxy::PreparedLaunch,
) -> Result<InstanceProfileView, String> {
    codebuddy_start_instance_internal(DEFAULT_INSTANCE_ID.to_string(), Some(launch)).await
}

async fn codebuddy_start_instance_internal(
    instance_id: String,
    prepared: Option<modules::platform_account_proxy::PreparedLaunch>,
) -> Result<InstanceProfileView, String> {
    let launch_path_error = match modules::process::ensure_codebuddy_launch_path_configured() {
        Ok(()) => None,
        Err(error) if prepared.is_some() => Some(error),
        Err(error) => return Err(error),
    };

    if instance_id == DEFAULT_INSTANCE_ID {
        let default_dir = modules::codebuddy_instance::get_default_codebuddy_user_data_dir()?;
        let default_dir_str = default_dir.to_string_lossy().to_string();
        let default_settings = modules::codebuddy_instance::load_default_settings()?;
        let launch = modules::platform_account_proxy::PreparedLaunch::for_binding(
            prepared, "codebuddy", default_settings.bind_account_id.as_deref(),
        ).await?;
        let extra_args = modules::process::parse_extra_args(&default_settings.extra_args);
        let _initialization = if default_settings.bind_account_id.is_some() && launch_path_error.is_none() {
            let directory = default_dir.clone();
            let root = directory.clone();
            let last_pid = default_settings.last_pid;
            let args = extra_args.clone();
            let init = launch.clone();
            modules::client_initialization::prepare_profile(
                "codebuddy", instance_id.clone(),
                move || modules::vscode_inject::client_secret_storage_ready("codebuddy", &root),
                move || {
                    if modules::process::resolve_codebuddy_pid(last_pid, None).is_none() {
                        init.run(|| modules::process::start_codebuddy_default_with_args_with_new_window(&args, true))?;
                    }
                    Ok(())
                },
            ).await?
        } else { None };

        if let Some(pid) = modules::process::resolve_codebuddy_pid(default_settings.last_pid, None)
        {
            modules::process::close_pid(pid, 20)?;
            let _ = modules::codebuddy_instance::update_default_pid(None)?;
        }
        modules::process::close_codebuddy_instances(&[default_dir_str.clone()], 20)?;
        let _ = modules::codebuddy_instance::update_default_pid(None)?;
        inject_bound_account_for_instance_start(
            &default_dir_str,
            default_settings.bind_account_id.as_deref(),
        )
        .await?;
        if let Some(error) = launch_path_error.as_ref() {
            return Err(error.clone());
        }
        let pid = launch.run(|| modules::process::start_codebuddy_default_with_args_with_new_window(&extra_args, true))?;
        let _ = modules::codebuddy_instance::update_default_pid(Some(pid))?;
        let running = modules::process::resolve_codebuddy_pid(Some(pid), None).is_some();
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

    let store = modules::codebuddy_instance::load_instance_store()?;
    let instance = store
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .ok_or("实例不存在")?;
    let launch = modules::platform_account_proxy::PreparedLaunch::for_binding(
        prepared, "codebuddy", instance.bind_account_id.as_deref(),
    ).await?;
    let extra_args = modules::process::parse_extra_args(&instance.extra_args);
    let _initialization = if instance.bind_account_id.is_some() && launch_path_error.is_none() {
        let directory = std::path::PathBuf::from(&instance.user_data_dir);
        let root = directory.clone();
        let dir = directory.to_string_lossy().into_owned();
        let last_pid = instance.last_pid;
        let args = extra_args.clone();
        let init = launch.clone();
        modules::client_initialization::prepare_profile(
            "codebuddy", instance_id.clone(),
            move || modules::vscode_inject::client_secret_storage_ready("codebuddy", &root),
            move || {
                if modules::process::resolve_codebuddy_pid(last_pid, directory.to_str()).is_none() {
                    init.run(|| modules::process::start_codebuddy_with_args_with_new_window(&dir, &args, true))?;
                }
                Ok(())
            },
        ).await?
    } else { None };


    if let Some(pid) =
        modules::process::resolve_codebuddy_pid(instance.last_pid, Some(&instance.user_data_dir))
    {
        modules::process::close_pid(pid, 20)?;
        let _ = modules::codebuddy_instance::update_instance_pid(&instance.id, None)?;
    }
    modules::process::close_codebuddy_instances(&[instance.user_data_dir.clone()], 20)?;
    let _ = modules::codebuddy_instance::update_instance_pid(&instance.id, None)?;

    inject_bound_account_for_instance_start(
        &instance.user_data_dir,
        instance.bind_account_id.as_deref(),
    )
    .await?;
    if let Some(error) = launch_path_error.as_ref() {
        return Err(error.clone());
    }
    let pid = launch.run(|| modules::process::start_codebuddy_with_args_with_new_window(
        &instance.user_data_dir,
        &extra_args,
        true,
    ))?;

    let updated = modules::codebuddy_instance::update_instance_after_start(&instance.id, pid)?;
    let running =
        modules::process::resolve_codebuddy_pid(Some(pid), Some(&updated.user_data_dir)).is_some();
    let initialized = is_profile_initialized(&updated.user_data_dir);
    Ok(InstanceProfileView::from_profile(
        updated,
        running,
        initialized,
    ))
}

#[tauri::command]
pub async fn codebuddy_stop_instance(instance_id: String) -> Result<InstanceProfileView, String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        let default_dir = modules::codebuddy_instance::get_default_codebuddy_user_data_dir()?;
        let default_dir_str = default_dir.to_string_lossy().to_string();
        let default_settings = modules::codebuddy_instance::load_default_settings()?;
        if let Some(pid) = modules::process::resolve_codebuddy_pid(default_settings.last_pid, None)
        {
            modules::process::close_pid(pid, 20)?;
        }
        modules::process::close_codebuddy_instances(&[default_dir_str.clone()], 20)?;
        let _ = modules::codebuddy_instance::update_default_pid(None)?;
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

    let store = modules::codebuddy_instance::load_instance_store()?;
    let instance = store
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .ok_or("实例不存在")?;

    if let Some(pid) =
        modules::process::resolve_codebuddy_pid(instance.last_pid, Some(&instance.user_data_dir))
    {
        modules::process::close_pid(pid, 20)?;
    }
    modules::process::close_codebuddy_instances(&[instance.user_data_dir.clone()], 20)?;
    let updated = modules::codebuddy_instance::update_instance_pid(&instance.id, None)?;
    let initialized = is_profile_initialized(&updated.user_data_dir);
    Ok(InstanceProfileView::from_profile(
        updated,
        false,
        initialized,
    ))
}

#[tauri::command]
pub async fn codebuddy_open_instance_window(instance_id: String) -> Result<(), String> {
    if instance_id == DEFAULT_INSTANCE_ID {
        let default_settings = modules::codebuddy_instance::load_default_settings()?;
        let pid = modules::process::resolve_codebuddy_pid(default_settings.last_pid, None)
            .ok_or("默认实例未运行")?;
        modules::process::focus_process_pid(pid)
            .map_err(|err| format!("定位 CodeBuddy 默认实例窗口失败: {}", err))?;
        return Ok(());
    }

    let store = modules::codebuddy_instance::load_instance_store()?;
    let instance = store
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .ok_or("实例不存在")?;
    let pid =
        modules::process::resolve_codebuddy_pid(instance.last_pid, Some(&instance.user_data_dir))
            .ok_or("实例未运行")?;

    modules::process::focus_process_pid(pid).map_err(|err| {
        format!(
            "定位 CodeBuddy 实例窗口失败: instance_id={}, err={}",
            instance.id, err
        )
    })?;
    Ok(())
}

#[tauri::command]
pub async fn codebuddy_close_all_instances() -> Result<(), String> {
    let store = modules::codebuddy_instance::load_instance_store()?;
    let default_dir = modules::codebuddy_instance::get_default_codebuddy_user_data_dir()?;
    let mut target_dirs: Vec<String> = Vec::new();
    target_dirs.push(default_dir.to_string_lossy().to_string());
    for instance in &store.instances {
        let dir = instance.user_data_dir.trim();
        if !dir.is_empty() {
            target_dirs.push(dir.to_string());
        }
    }

    modules::process::close_codebuddy_instances(&target_dirs, 20)?;
    let _ = modules::codebuddy_instance::clear_all_pids();
    Ok(())
}
