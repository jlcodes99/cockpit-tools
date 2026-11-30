use std::path::Path;

use base64::{engine::general_purpose, Engine as _};
use rusqlite::Connection;

use crate::models::{DefaultInstanceSettings, InstanceProfileView};
use crate::modules;

const DEFAULT_INSTANCE_ID: &str = "__default__";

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
                    modules::antigravity_credential::read_antigravity_system_credential()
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

#[derive(Debug, Clone, PartialEq, Eq)]
struct ResolvedDesktopInstanceDir {
    match_dir: Option<String>,
    effective_dir: String,
}

fn resolve_desktop_instance_dir(
    stored_dir: &str,
    default_dir: &str,
    raw_extra_args: &str,
    managed_macos_direct: bool,
) -> ResolvedDesktopInstanceDir {
    let args = modules::process::parse_extra_args(raw_extra_args);
    let stored_blank = stored_dir.trim().is_empty();
    match modules::process::resolve_antigravity_launch_profile(
        modules::antigravity_shared_switch::SwitchTarget::Desktop,
        stored_dir,
        default_dir,
        &args,
        managed_macos_direct,
        false,
    ) {
        Ok(resolved) => {
            let match_dir = if stored_blank && resolved.snapshot_profile.is_empty() {
                None
            } else {
                Some(resolved.effective_dir.clone())
            };
            ResolvedDesktopInstanceDir {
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
            ResolvedDesktopInstanceDir {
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

fn push_unique_desktop_target_dir(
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

fn collect_desktop_close_all_target_dirs(
    default_dir: &str,
    default_extra_args: &str,
    instances: &[(&str, &str)],
    managed_macos_direct: bool,
) -> Vec<String> {
    let mut target_dirs = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let default_resolved = resolve_desktop_instance_dir("", default_dir, default_extra_args, false);
    push_unique_desktop_target_dir(&mut target_dirs, &mut seen, default_dir);
    push_unique_desktop_target_dir(&mut target_dirs, &mut seen, &default_resolved.effective_dir);
    for (stored_dir, extra_args) in instances {
        let resolved = resolve_desktop_instance_dir(
            stored_dir,
            default_dir,
            extra_args,
            managed_macos_direct,
        );
        push_unique_desktop_target_dir(&mut target_dirs, &mut seen, &resolved.effective_dir);
        push_unique_desktop_target_dir(&mut target_dirs, &mut seen, stored_dir);
    }
    target_dirs
}

#[tauri::command]
pub async fn antigravity_legacy_list_instances() -> Result<Vec<InstanceProfileView>, String> {
    let store = modules::antigravity_legacy_instance::load_instance_store()?;
    let default_settings = store.default_settings.clone();
    let default_dir = modules::antigravity_legacy_instance::get_default_user_data_dir()?;
    let default_dir_str = default_dir.to_string_lossy().to_string();
    let process_entries = modules::process::collect_antigravity_legacy_process_entries();
    let mut result: Vec<InstanceProfileView> = store
        .instances
        .into_iter()
        .map(|instance| {
            let resolved_dir = resolve_desktop_instance_dir(
                &instance.user_data_dir,
                &default_dir_str,
                &instance.extra_args,
                cfg!(target_os = "macos"),
            );
            let resolved_pid = modules::process::resolve_antigravity_legacy_pid_from_entries(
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
        resolve_desktop_instance_dir("", &default_dir_str, &default_settings.extra_args, false);
    let default_pid = modules::process::resolve_antigravity_legacy_pid_from_entries(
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
    modules::antigravity_legacy_instance::delete_instance(&instance_id)
}

#[tauri::command]
pub async fn antigravity_legacy_start_instance(
    instance_id: String,
) -> Result<InstanceProfileView, String> {
    modules::process::ensure_antigravity_legacy_launch_path_configured()?;

    if instance_id == DEFAULT_INSTANCE_ID {
        let default_dir = modules::antigravity_legacy_instance::get_default_user_data_dir()?;
        let default_dir_str = default_dir.to_string_lossy().to_string();
        let default_settings = modules::antigravity_legacy_instance::load_default_settings()?;
        let default_bind_account_id = resolve_default_account_id(&default_settings);
        let egress_proxy_url = match default_bind_account_id.as_deref() {
            Some(id) => modules::antigravity_proxy::launch_url(id).await?,
            None => None,
        };
        let uses_shared = matches!(
            modules::antigravity_legacy_instance::resolve_auth_mode(),
            modules::antigravity_legacy_instance::AntigravityDesktopAuthMode::SystemCredential
        );
        let raw_extra_args = modules::process::parse_extra_args(&default_settings.extra_args);
        let resolved_profile = modules::process::resolve_antigravity_launch_profile(
            modules::antigravity_shared_switch::SwitchTarget::Desktop,
            "",
            &default_dir_str,
            &raw_extra_args,
            false,
            default_bind_account_id.is_some() && !uses_shared,
        )?;
        let closing_pid = modules::process::resolve_antigravity_legacy_pid(
            default_settings.last_pid,
            Some(&resolved_profile.effective_dir),
        );
        let preserved = closing_pid
            .map(|pid| {
                modules::process::snapshot_antigravity_restart_debug_args(
                    modules::antigravity_shared_switch::SwitchTarget::Desktop,
                    &resolved_profile.snapshot_profile,
                    pid,
                )
            })
            .unwrap_or_default();
        let extra_args = modules::process::merge_preserved_debug_args_for_launch(
            modules::antigravity_shared_switch::SwitchTarget::Desktop,
            &resolved_profile.snapshot_profile,
            &raw_extra_args,
            &preserved,
            false,
        );
        let prepared = modules::process::prepare_antigravity_launch(
            modules::antigravity_shared_switch::SwitchTarget::Desktop,
            "",
            &extra_args,
            egress_proxy_url.as_deref(),
            false,
        )?;
        if let Some(pid) = closing_pid {
            modules::process::close_pid(pid, 20)?;
            let _ = modules::antigravity_legacy_instance::update_default_pid(None)?;
        }
        modules::process::close_antigravity_legacy_instances(
            &[resolved_profile.effective_dir.clone()],
            &default_dir_str,
            20,
            modules::process::AntigravityCloseMode::Restart,
        )?;
        let _ = modules::antigravity_legacy_instance::update_default_pid(None)?;
        if let Some(ref account_id) = default_bind_account_id {
            let _ = modules::prepare_account_for_injection(account_id).await?;
            modules::antigravity_legacy_instance::inject_account_to_profile(
                &default_dir,
                account_id,
            )?;
        }
        let pid = modules::process::start_antigravity_prepared(&prepared)?;
        let _ = modules::antigravity_legacy_instance::update_default_pid(Some(pid))?;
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

    let store = modules::antigravity_legacy_instance::load_instance_store()?;
    let instance = store
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .ok_or("实例不存在")?;

    let egress_proxy_url = match instance.bind_account_id.as_deref() {
        Some(id) => modules::antigravity_proxy::launch_url(id).await?,
        None => None,
    };
    let uses_shared = matches!(
        modules::antigravity_legacy_instance::resolve_auth_mode(),
        modules::antigravity_legacy_instance::AntigravityDesktopAuthMode::SystemCredential
    );
    let default_dir = modules::antigravity_legacy_instance::get_default_user_data_dir()?;
    let default_dir_str = default_dir.to_string_lossy().to_string();
    let raw_extra_args = modules::process::parse_extra_args(&instance.extra_args);
    let resolved_profile = modules::process::resolve_antigravity_launch_profile(
        modules::antigravity_shared_switch::SwitchTarget::Desktop,
        &instance.user_data_dir,
        &default_dir_str,
        &raw_extra_args,
        cfg!(target_os = "macos"),
        instance.bind_account_id.is_some() && !uses_shared,
    )?;
    let closing_pid = modules::process::resolve_antigravity_legacy_pid(
        instance.last_pid,
        Some(&resolved_profile.effective_dir),
    );
    let preserved = closing_pid
        .map(|pid| {
            modules::process::snapshot_antigravity_restart_debug_args(
                modules::antigravity_shared_switch::SwitchTarget::Desktop,
                &resolved_profile.snapshot_profile,
                pid,
            )
        })
        .unwrap_or_default();
    let extra_args = modules::process::merge_preserved_debug_args_for_launch(
        modules::antigravity_shared_switch::SwitchTarget::Desktop,
        &resolved_profile.snapshot_profile,
        &raw_extra_args,
        &preserved,
        cfg!(target_os = "macos"),
    );
    let prepared = modules::process::prepare_antigravity_launch(
        modules::antigravity_shared_switch::SwitchTarget::Desktop,
        &instance.user_data_dir,
        &extra_args,
        egress_proxy_url.as_deref(),
        cfg!(target_os = "macos"),
    )?;
    if let Some(pid) = closing_pid {
        modules::process::close_pid(pid, 20)?;
        let _ = modules::antigravity_legacy_instance::update_instance_pid(&instance.id, None)?;
    }
    modules::process::close_antigravity_legacy_instances(
        &[resolved_profile.effective_dir.clone()],
        &default_dir_str,
        20,
        modules::process::AntigravityCloseMode::Restart,
    )?;
    let _ = modules::antigravity_legacy_instance::update_instance_pid(&instance.id, None)?;

    if let Some(ref account_id) = instance.bind_account_id {
        let _ = modules::prepare_account_for_injection(account_id).await?;
        let profile_dir = std::path::PathBuf::from(&instance.user_data_dir);
        modules::antigravity_legacy_instance::inject_account_to_profile(&profile_dir, account_id)?;
    }

    let pid = modules::process::start_antigravity_prepared(&prepared)?;
    let updated =
        modules::antigravity_legacy_instance::update_instance_after_start(&instance.id, pid)?;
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
        let resolved_dir =
            resolve_desktop_instance_dir("", &default_dir_str, &default_settings.extra_args, false);
        if let Some(pid) = modules::process::resolve_antigravity_legacy_pid(
            default_settings.last_pid,
            resolved_dir.match_dir.as_deref(),
        ) {
            modules::process::close_pid(pid, 20)?;
        }
        modules::process::close_antigravity_legacy_instances(
            &[resolved_dir.effective_dir],
            &default_dir_str,
            20,
            modules::process::AntigravityCloseMode::Stop,
        )?;
        let _ = modules::antigravity_legacy_instance::update_default_pid(None)?;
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

    let store = modules::antigravity_legacy_instance::load_instance_store()?;
    let instance = store
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .ok_or("实例不存在")?;
    let default_dir = modules::antigravity_legacy_instance::get_default_user_data_dir()?;
    let default_dir_str = default_dir.to_string_lossy().to_string();
    let resolved_dir = resolve_desktop_instance_dir(
        &instance.user_data_dir,
        &default_dir_str,
        &instance.extra_args,
        cfg!(target_os = "macos"),
    );

    if let Some(pid) = modules::process::resolve_antigravity_legacy_pid(
        instance.last_pid,
        resolved_dir.match_dir.as_deref(),
    ) {
        modules::process::close_pid(pid, 20)?;
    }
    modules::process::close_antigravity_legacy_instances(
        &[resolved_dir.effective_dir],
        &default_dir_str,
        20,
        modules::process::AntigravityCloseMode::Stop,
    )?;
    let updated = modules::antigravity_legacy_instance::update_instance_pid(&instance.id, None)?;
    let initialized = is_profile_initialized(&updated.user_data_dir);
    Ok(InstanceProfileView::from_profile(
        updated,
        false,
        initialized,
    ))
}

#[tauri::command]
pub async fn antigravity_legacy_close_all_instances() -> Result<(), String> {
    let store = modules::antigravity_legacy_instance::load_instance_store()?;
    let default_dir = modules::antigravity_legacy_instance::get_default_user_data_dir()?;
    let default_dir_str = default_dir.to_string_lossy().to_string();
    let instance_refs: Vec<(&str, &str)> = store
        .instances
        .iter()
        .map(|item| (item.user_data_dir.as_str(), item.extra_args.as_str()))
        .collect();
    let target_dirs = collect_desktop_close_all_target_dirs(
        &default_dir_str,
        &store.default_settings.extra_args,
        &instance_refs,
        cfg!(target_os = "macos"),
    );

    modules::process::close_antigravity_legacy_instances(
        &target_dirs,
        &default_dir_str,
        20,
        modules::process::AntigravityCloseMode::Stop,
    )?;
    let _ = modules::antigravity_legacy_instance::clear_all_pids();
    Ok(())
}

#[tauri::command]
pub async fn antigravity_legacy_open_instance_window(instance_id: String) -> Result<(), String> {
    let default_dir = modules::antigravity_legacy_instance::get_default_user_data_dir()?;
    let default_dir_str = default_dir.to_string_lossy().to_string();
    if instance_id == DEFAULT_INSTANCE_ID {
        let default_settings = modules::antigravity_legacy_instance::load_default_settings()?;
        let resolved_dir =
            resolve_desktop_instance_dir("", &default_dir_str, &default_settings.extra_args, false);
        modules::process::focus_antigravity_legacy_instance(
            default_settings.last_pid,
            resolved_dir.match_dir.as_deref(),
        )
        .map_err(|err| format!("定位 Antigravity 默认实例窗口失败: {}", err))?;
        return Ok(());
    }

    let store = modules::antigravity_legacy_instance::load_instance_store()?;
    let instance = store
        .instances
        .into_iter()
        .find(|item| item.id == instance_id)
        .ok_or("实例不存在")?;
    let resolved_dir = resolve_desktop_instance_dir(
        &instance.user_data_dir,
        &default_dir_str,
        &instance.extra_args,
        cfg!(target_os = "macos"),
    );

    modules::process::focus_antigravity_legacy_instance(
        instance.last_pid,
        resolved_dir.match_dir.as_deref(),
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
mod tests {
    use super::*;

    #[test]
    fn desktop_instance_lifecycle_dirs_follow_effective_profile_rules() {
        let (default_dir, stored_dir, override_a, override_b) = if cfg!(windows) {
            (
                r"C:\desktop\default",
                r"C:\desktop\named",
                r"C:\desktop\override-a",
                r"C:\desktop\override-b",
            )
        } else {
            (
                "/desktop/default",
                "/desktop/named",
                "/desktop/override-a",
                "/desktop/override-b",
            )
        };

        let default_plain = resolve_desktop_instance_dir("", default_dir, "", false);
        assert_eq!(default_plain.match_dir, None);
        assert_eq!(default_plain.effective_dir, default_dir);

        let default_override = resolve_desktop_instance_dir(
            "",
            default_dir,
            &format!("--user-data-dir={override_a}"),
            false,
        );
        assert_eq!(default_override.match_dir.as_deref(), Some(override_a));
        assert_eq!(default_override.effective_dir, override_a);

        // On Windows or macOS managed direct launch, stored named Desktop profile overrides extra_args;
        // on Linux, extra_args --user-data-dir overrides the stored named Desktop profile.
        let named_override = resolve_desktop_instance_dir(
            stored_dir,
            default_dir,
            &format!("--user-data-dir={override_b}"),
            cfg!(target_os = "macos"),
        );
        let expected_named = if cfg!(any(target_os = "windows", target_os = "macos")) {
            stored_dir
        } else {
            override_b
        };
        assert_eq!(named_override.match_dir.as_deref(), Some(expected_named));
        assert_eq!(named_override.effective_dir, expected_named);

        let close_all = collect_desktop_close_all_target_dirs(
            default_dir,
            &format!("--user-data-dir={override_a}"),
            &[(stored_dir, &format!("--user-data-dir={override_b}"))],
            cfg!(target_os = "macos"),
        );
        assert!(close_all.contains(&default_dir.to_string()));
        assert!(close_all.contains(&override_a.to_string()));
        assert!(close_all.contains(&expected_named.to_string()));
        assert!(close_all.contains(&stored_dir.to_string()));
    }
}
