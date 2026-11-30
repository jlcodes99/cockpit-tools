use base64::{engine::general_purpose, Engine as _};
use rusqlite::Connection;
use std::path::Path;

use crate::models::{DefaultInstanceSettings, InstanceProfileView};
use crate::modules;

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

#[derive(Debug, Clone, PartialEq, Eq)]
struct ResolvedIdeInstanceDir {
    match_dir: Option<String>,
    effective_dir: String,
}

fn resolve_ide_instance_dir(
    stored_dir: &str,
    default_dir: &str,
    raw_extra_args: &str,
) -> ResolvedIdeInstanceDir {
    let args = modules::process::parse_extra_args(raw_extra_args);
    let stored_blank = stored_dir.trim().is_empty();
    match modules::process::resolve_antigravity_launch_profile(
        modules::antigravity_shared_switch::SwitchTarget::Ide,
        stored_dir,
        default_dir,
        &args,
        false,
        false,
    ) {
        Ok(resolved) => {
            let match_dir = if stored_blank && resolved.snapshot_profile.is_empty() {
                None
            } else {
                Some(resolved.effective_dir.clone())
            };
            ResolvedIdeInstanceDir {
                match_dir,
                effective_dir: resolved.effective_dir,
            }
        }
        Err(_) => {
            let fallback = if stored_blank {
                default_dir.to_owned()
            } else {
                stored_dir.to_owned()
            };
            ResolvedIdeInstanceDir {
                match_dir: if stored_blank {
                    None
                } else {
                    Some(fallback.clone())
                },
                effective_dir: fallback,
            }
        }
    }
}

fn push_unique_ide_target_dir(
    target_dirs: &mut Vec<String>,
    seen: &mut std::collections::HashSet<String>,
    dir: &str,
) {
    if dir.trim().is_empty() {
        return;
    }
    let key = modules::process::normalize_profile_key_exact(dir).unwrap_or_else(|| dir.to_owned());
    if seen.insert(key) {
        target_dirs.push(dir.to_owned());
    }
}

fn collect_ide_close_all_target_dirs(
    default_dir: &str,
    default_extra_args: &str,
    instances: &[(&str, &str)],
) -> Vec<String> {
    let mut target_dirs = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let default_resolved = resolve_ide_instance_dir("", default_dir, default_extra_args);
    push_unique_ide_target_dir(&mut target_dirs, &mut seen, default_dir);
    push_unique_ide_target_dir(&mut target_dirs, &mut seen, &default_resolved.effective_dir);
    for (stored_dir, extra_args) in instances {
        let resolved = resolve_ide_instance_dir(stored_dir, default_dir, extra_args);
        push_unique_ide_target_dir(&mut target_dirs, &mut seen, &resolved.effective_dir);
        push_unique_ide_target_dir(&mut target_dirs, &mut seen, stored_dir);
    }
    target_dirs
}

#[tauri::command]
pub async fn list_instances() -> Result<Vec<InstanceProfileView>, String> {
    let store = modules::instance::load_instance_store()?;
    let default_settings = store.default_settings.clone();
    let default_dir = modules::instance::get_default_user_data_dir()?;
    let default_dir_str = default_dir.to_string_lossy().to_string();
    let process_entries = modules::process::collect_antigravity_process_entries();
    let mut result: Vec<InstanceProfileView> = store
        .instances
        .into_iter()
        .map(|instance| {
            let resolved_dir = resolve_ide_instance_dir(
                &instance.user_data_dir,
                &default_dir_str,
                &instance.extra_args,
            );
            let resolved_pid = modules::process::resolve_antigravity_pid_from_entries(
                instance.last_pid,
                resolved_dir.match_dir.as_deref(),
                &process_entries,
            );
            let running = resolved_pid.is_some();
            let initialized = is_profile_initialized(&instance.user_data_dir);
            let mut view = InstanceProfileView::from_profile(instance, running, initialized);
            view.last_pid = resolved_pid;
            view
        })
        .collect();

    let default_resolved_dir =
        resolve_ide_instance_dir("", &default_dir_str, &default_settings.extra_args);
    let default_pid = modules::process::resolve_antigravity_pid_from_entries(
        default_settings.last_pid,
        default_resolved_dir.match_dir.as_deref(),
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

    if instance_id == DEFAULT_INSTANCE_ID {
        let default_dir = modules::instance::get_default_user_data_dir()?;
        let default_dir_str = default_dir.to_string_lossy().to_string();
        let default_settings = modules::instance::load_default_settings()?;
        let default_bind_account_id = resolve_default_account_id(&default_settings);
        let egress_proxy_url = match default_bind_account_id.as_deref() {
            Some(id) => modules::antigravity_proxy::launch_url(id).await?,
            None => None,
        };
        let account = match default_bind_account_id.as_deref() {
            Some(id) => Some(modules::prepare_account_for_injection(id).await?),
            None => None,
        };
        let target = modules::antigravity_shared_switch::SwitchTarget::Ide;
        let raw_extra_args = modules::process::parse_extra_args(&default_settings.extra_args);
        let uses_shared = super::system::antigravity_ide_uses_shared_credentials();
        let resolved_profile = modules::process::resolve_antigravity_launch_profile(
            target,
            "",
            &default_dir_str,
            &raw_extra_args,
            false,
            default_bind_account_id.is_some() && !uses_shared,
        )?;
        let pre_init_prepared = modules::process::prepare_antigravity_launch(
            target,
            "",
            &raw_extra_args,
            egress_proxy_url.as_deref(),
            false,
        )?;
        let pre_existing = modules::process::capture_antigravity_restart_target(
            target,
            &resolved_profile.snapshot_profile,
            None,
        );
        let _initialization = if default_bind_account_id.is_some() && !uses_shared {
            prepare_ide_for_start(
                &instance_id,
                default_dir.clone(),
                None,
                default_settings.last_pid,
                &default_settings.extra_args,
                egress_proxy_url.clone(),
            )
            .await?
        } else {
            None
        };
        let closing_pid = modules::process::resolve_antigravity_pid(
            default_settings.last_pid,
            Some(&resolved_profile.effective_dir),
        );
        let preserved = modules::process::snapshot_antigravity_restart_debug_args_for_target(
            target,
            &resolved_profile.snapshot_profile,
            pre_existing,
        );
        let extra_args = modules::process::merge_preserved_debug_args_for_launch(
            target,
            &resolved_profile.snapshot_profile,
            &raw_extra_args,
            &preserved,
            false,
        );
        let prepared = pre_init_prepared.with_extra_args(&extra_args)?;
        if let Some(pid) = closing_pid {
            modules::process::close_pid(pid, 20)?;
            let _ = modules::instance::update_default_pid(None)?;
        }
        modules::process::close_antigravity_instances(
            &[resolved_profile.effective_dir.clone()],
            20,
            modules::process::AntigravityCloseMode::Restart,
        )?;
        if let Some(target_proc) = pre_existing {
            if modules::process::is_antigravity_restart_target_running(target_proc) {
                modules::process::close_pid(target_proc.pid(), 20)?;
            }
        }
        let _ = modules::instance::update_default_pid(None)?;
        if let Some(account) = account {
            inject_instance_account(default_dir.clone(), account).await?;
        }
        let pid = modules::process::start_antigravity_prepared(&prepared)?;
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
    let egress_proxy_url = match instance.bind_account_id.as_deref() {
        Some(id) => modules::antigravity_proxy::launch_url(id).await?,
        None => None,
    };
    let account = match instance.bind_account_id.as_deref() {
        Some(id) => Some(modules::prepare_account_for_injection(id).await?),
        None => None,
    };
    let target = modules::antigravity_shared_switch::SwitchTarget::Ide;
    let raw_extra_args = modules::process::parse_extra_args(&instance.extra_args);
    let uses_shared = super::system::antigravity_ide_uses_shared_credentials();
    let default_dir = modules::instance::get_default_user_data_dir()?;
    let default_dir_str = default_dir.to_string_lossy().to_string();
    let resolved_profile = modules::process::resolve_antigravity_launch_profile(
        target,
        &instance.user_data_dir,
        &default_dir_str,
        &raw_extra_args,
        false,
        instance.bind_account_id.is_some() && !uses_shared,
    )?;
    let pre_init_prepared = modules::process::prepare_antigravity_launch(
        target,
        &instance.user_data_dir,
        &raw_extra_args,
        egress_proxy_url.as_deref(),
        false,
    )?;
    let pre_existing = modules::process::capture_antigravity_restart_target(
        target,
        &resolved_profile.snapshot_profile,
        None,
    );
    let _initialization = if instance.bind_account_id.is_some() && !uses_shared {
        prepare_ide_for_start(
            &instance_id,
            std::path::PathBuf::from(&instance.user_data_dir),
            Some(default_dir),
            instance.last_pid,
            &instance.extra_args,
            egress_proxy_url.clone(),
        )
        .await?
    } else {
        None
    };
    let closing_pid = modules::process::resolve_antigravity_pid(
        instance.last_pid,
        Some(&resolved_profile.effective_dir),
    );
    let preserved = modules::process::snapshot_antigravity_restart_debug_args_for_target(
        target,
        &resolved_profile.snapshot_profile,
        pre_existing,
    );
    let extra_args = modules::process::merge_preserved_debug_args_for_launch(
        target,
        &resolved_profile.snapshot_profile,
        &raw_extra_args,
        &preserved,
        false,
    );
    let prepared = pre_init_prepared.with_extra_args(&extra_args)?;
    if let Some(pid) = closing_pid {
        modules::process::close_pid(pid, 20)?;
        let _ = modules::instance::update_instance_pid(&instance.id, None)?;
    }
    modules::process::close_antigravity_instances(
        &[resolved_profile.effective_dir.clone()],
        20,
        modules::process::AntigravityCloseMode::Restart,
    )?;
    if let Some(target_proc) = pre_existing {
        if modules::process::is_antigravity_restart_target_running(target_proc) {
            modules::process::close_pid(target_proc.pid(), 20)?;
        }
    }
    let _ = modules::instance::update_instance_pid(&instance.id, None)?;

    if let Some(account) = account {
        inject_instance_account(std::path::PathBuf::from(&instance.user_data_dir), account)
            .await?;
    }

    let pid = modules::process::start_antigravity_prepared(&prepared)?;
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
    egress_proxy_url: Option<String>,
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
                    directory.as_deref().unwrap_or(""), &args, egress_proxy_url.as_deref(),
                )?;
            }
            Ok(())
        },
    ).await
}

async fn inject_instance_account(
    profile_dir: std::path::PathBuf,
    account: crate::models::Account,
) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        let account = modules::account::verify_prepared_account_for_injection(&account)?;
        if super::system::antigravity_ide_uses_shared_credentials() {
            modules::antigravity_credential::write_antigravity_system_credential(&account)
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
        let resolved_dir =
            resolve_ide_instance_dir("", &default_dir_str, &default_settings.extra_args);
        if let Some(pid) = modules::process::resolve_antigravity_pid(
            default_settings.last_pid,
            resolved_dir.match_dir.as_deref(),
        ) {
            modules::process::close_pid(pid, 20)?;
        }
        modules::process::close_antigravity_instances(
            &[resolved_dir.effective_dir],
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
    let default_dir = modules::instance::get_default_user_data_dir()?;
    let default_dir_str = default_dir.to_string_lossy().to_string();
    let resolved_dir = resolve_ide_instance_dir(
        &instance.user_data_dir,
        &default_dir_str,
        &instance.extra_args,
    );

    if let Some(pid) = modules::process::resolve_antigravity_pid(
        instance.last_pid,
        resolved_dir.match_dir.as_deref(),
    ) {
        modules::process::close_pid(pid, 20)?;
    }
    modules::process::close_antigravity_instances(
        &[resolved_dir.effective_dir],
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
    let default_dir_str = default_dir.to_string_lossy().to_string();
    let instance_refs: Vec<(&str, &str)> = store
        .instances
        .iter()
        .map(|item| (item.user_data_dir.as_str(), item.extra_args.as_str()))
        .collect();
    let target_dirs = collect_ide_close_all_target_dirs(
        &default_dir_str,
        &store.default_settings.extra_args,
        &instance_refs,
    );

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
    let default_dir = modules::instance::get_default_user_data_dir()?;
    let default_dir_str = default_dir.to_string_lossy().to_string();
    if instance_id == DEFAULT_INSTANCE_ID {
        let default_settings = modules::instance::load_default_settings()?;
        let resolved_dir =
            resolve_ide_instance_dir("", &default_dir_str, &default_settings.extra_args);
        modules::process::focus_antigravity_instance(
            default_settings.last_pid,
            resolved_dir.match_dir.as_deref(),
        )
        .map_err(|err| format!("定位 Antigravity IDE 默认实例窗口失败: {}", err))?;
        return Ok(());
    }

    let store = modules::instance::load_instance_store()?;
    let instance = store
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .ok_or("实例不存在")?;
    let resolved_dir = resolve_ide_instance_dir(
        &instance.user_data_dir,
        &default_dir_str,
        &instance.extra_args,
    );

    modules::process::focus_antigravity_instance(
        instance.last_pid,
        resolved_dir.match_dir.as_deref(),
    )
    .map_err(|err| {
        format!(
            "定位 Antigravity IDE 实例窗口失败: instance_id={}, err={}",
            instance.id, err
        )
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ide_instance_lifecycle_dirs_follow_extra_args_override() {
        let (default_dir, stored_dir, override_a, override_b) = if cfg!(windows) {
            (
                r"C:\profiles\default",
                r"C:\profiles\named",
                r"C:\profiles\override-a",
                r"C:\profiles\override-b",
            )
        } else {
            (
                "/profiles/default",
                "/profiles/named",
                "/profiles/override-a",
                "/profiles/override-b",
            )
        };

        let default_plain = resolve_ide_instance_dir("", default_dir, "");
        assert_eq!(default_plain.match_dir, None);
        assert_eq!(default_plain.effective_dir, default_dir);

        let default_override = resolve_ide_instance_dir(
            "",
            default_dir,
            &format!("--user-data-dir={override_a}"),
        );
        assert_eq!(default_override.match_dir.as_deref(), Some(override_a));
        assert_eq!(default_override.effective_dir, override_a);

        let named_override = resolve_ide_instance_dir(
            stored_dir,
            default_dir,
            &format!("--user-data-dir={override_b}"),
        );
        assert_eq!(named_override.match_dir.as_deref(), Some(override_b));
        assert_eq!(named_override.effective_dir, override_b);

        let close_all = collect_ide_close_all_target_dirs(
            default_dir,
            &format!("--user-data-dir={override_a}"),
            &[(stored_dir, &format!("--user-data-dir={override_b}"))],
        );
        assert!(close_all.contains(&default_dir.to_string()));
        assert!(close_all.contains(&override_a.to_string()));
        assert!(close_all.contains(&override_b.to_string()));
        assert!(close_all.contains(&stored_dir.to_string()));
    }
}
