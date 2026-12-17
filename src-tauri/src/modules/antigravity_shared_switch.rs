use crate::models::Account;
use crate::modules::{
    self, antigravity_credential, antigravity_legacy_instance, antigravity_paths, instance, process,
};

#[cfg(target_os = "macos")]
#[path = "antigravity_shared_switch_hub.rs"]
mod hub;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SwitchTarget {
    Desktop,
    Ide,
    Cli,
}

pub(crate) const DESKTOP_RESTART_REQUIRED: &str = "ANTIGRAVITY_DESKTOP_RESTART_REQUIRED";

enum DesktopRestart {
    NotRequested,
    Ready,
    Stopped(Vec<String>),
    ProbeFailed,
}

impl DesktopRestart {
    fn finish(
        self,
        switched: bool,
        launch: impl FnOnce(Vec<String>) -> Result<(), String>,
    ) -> Option<String> {
        let args = match self {
            Self::Stopped(args) => args,
            Self::Ready if switched => Vec::new(),
            Self::ProbeFailed if switched => return Some(DESKTOP_RESTART_REQUIRED.to_owned()),
            _ => return None,
        };
        launch(args).err()
    }
}

pub(crate) fn switch(
    account: &Account,
    target: SwitchTarget,
    launch: bool,
    ide_is_shared: bool,
    launch_proxy: &modules::antigravity_proxy::LaunchProxy,
) -> Result<(Account, Option<String>), String> {
    let ide_is_shared = ide_is_shared || target == SwitchTarget::Ide;
    #[cfg(target_os = "windows")]
    crate::commands::antigravity_legacy_instance::check_main_account_available(&account.id)?;
    let desktop_is_shared = target == SwitchTarget::Desktop
        || matches!(
            antigravity_legacy_instance::resolve_auth_mode(),
            antigravity_legacy_instance::AntigravityDesktopAuthMode::SystemCredential
        );
    let desktop = desktop_is_shared
        .then(antigravity_legacy_instance::load_default_settings)
        .transpose()?;
    let ide = ide_is_shared
        .then(instance::load_default_settings)
        .transpose()?;
    let ide_profile = ide_is_shared
        .then(antigravity_paths::ide_user_data_dir)
        .transpose()?;
    let (open_desktop, open_ide) = clients_to_open(target, launch);
    // A running shared IDE can flush its old USS state on exit. Close it before
    // modifying the DB when the switch is allowed to restart clients.
    let ide_running = launch
        && ide.as_ref().is_some_and(|settings| {
            process::resolve_antigravity_pid(settings.last_pid, None).is_some()
        });
    if open_desktop {
        process::ensure_antigravity_legacy_launch_path_configured()?;
    }
    if open_ide || ide_running {
        process::ensure_antigravity_launch_path_configured()?;
    }

    #[cfg(target_os = "macos")]
    let hubs = if open_desktop || open_ide {
        hub::snapshot(target, ide_running)
    } else {
        Vec::new()
    };

    let mut desktop_restart = DesktopRestart::NotRequested;
    let mut ide_debug_args = Vec::new();
    let mut ide_closed = false;
    #[cfg(target_os = "macos")]
    let mut stopped_hubs = Vec::new();
    let written = (|| {
        if let Some(settings) = desktop.as_ref().filter(|_| open_desktop) {
            match close_desktop_for_shared_switch(settings.last_pid) {
                Ok(Some(debug_args)) => {
                    desktop_restart = DesktopRestart::Stopped(debug_args);
                    let _ = antigravity_legacy_instance::update_default_pid(None);
                }
                Ok(None) => desktop_restart = DesktopRestart::Ready,
                Err(error) if error.starts_with(process::ANTIGRAVITY_DESKTOP_PROBE_FAILED) => {
                    modules::logger::log_warn(&format!("[AG Legacy Close] {error}"));
                    desktop_restart = DesktopRestart::ProbeFailed;
                }
                Err(error) => return Err(error),
            }
        }
        if ide_running {
            let dir = instance::get_default_user_data_dir()?.to_string_lossy().into_owned();
            ide_debug_args = process::capture_antigravity_restart_debug_args(
                process::AntigravityRestartClient::Ide,
                &dir,
            );
            process::close_antigravity_instances(
                &[dir],
                20,
                process::AntigravityCloseMode::Restart,
            )?;
            ide_closed = true;
            let _ = instance::update_default_pid(None);
        }
        #[cfg(target_os = "macos")]
        for candidate in hubs {
            if hub::stop(&candidate)? {
                stopped_hubs.push(candidate);
            }
        }
        let write_credentials = || match target {
            SwitchTarget::Cli => {
                antigravity_credential::write_antigravity_cli_switch_credentials(account)
            }
            _ => antigravity_credential::write_antigravity_desktop_switch_credentials(
                account,
                desktop_is_shared,
            ),
        };
        sync_ide_profile(ide_profile.as_deref(), account, write_credentials)
    })();
    #[cfg(target_os = "macos")]
    let hub_error = hub::restart(stopped_hubs).err();
    #[cfg(not(target_os = "macos"))]
    let hub_error: Option<String> = None;
    let switched =
        written.and_then(|()| commit_shared_switch(&account.id, desktop_is_shared, ide_is_shared));

    let desktop_error = desktop_restart.finish(switched.is_ok(), |desktop_debug_args| {
        let args = desktop
            .as_ref()
            .map(|settings| process::parse_extra_args(&settings.extra_args))
            .unwrap_or_default();
        let args = process::merge_antigravity_restart_debug_args(args, desktop_debug_args);
        process::start_antigravity_legacy_with_args_proxy(
            "",
            &args,
            launch_proxy,
        )
            .and_then(|pid| antigravity_legacy_instance::update_default_pid(Some(pid)).map(|_| ()))
    });
    let ide_error = if ide_closed || (open_ide && switched.is_ok()) {
        let args = ide
            .as_ref()
            .map(|settings| process::parse_extra_args(&settings.extra_args))
            .unwrap_or_default();
        let args = process::merge_antigravity_restart_debug_args(args, ide_debug_args);
        process::start_antigravity_with_args_proxy(
            "",
            &args,
            launch_proxy,
        )
            .and_then(|pid| instance::update_default_pid(Some(pid)).map(|_| ()))
            .err()
    } else {
        None
    };
    let errors: Vec<_> = [hub_error, desktop_error, ide_error]
        .into_iter()
        .flatten()
        .collect();
    let launch_error = (!errors.is_empty()).then(|| errors.join("\n"));
    if let (Err(_), Some(error)) = (&switched, &launch_error) {
        modules::logger::log_warn(&format!("[Antigravity] 恢复客户端失败: {error}"));
    }
    #[cfg(not(test))]
    if !modules::config::get_user_config().antigravity_isolate_orca_cli {
        if let Ok(ref acc) = switched {
            let target_email = acc.email.clone();
            std::thread::spawn(move || {
                match modules::orca::sync_live_antigravity_selection_best_effort(&target_email) {
                    Ok(
                        modules::orca::runtime_rpc::OrcaAntigravitySyncOutcome::SelectedExisting(id)
                        | modules::orca::runtime_rpc::OrcaAntigravitySyncOutcome::AddedAndSelected(id),
                    ) => {
                        modules::logger::log_info(&format!(
                            "[Antigravity] 已同步 Orca Antigravity 选中账号: orca_account_id={id}"
                        ));
                    }
                    Ok(
                        modules::orca::runtime_rpc::OrcaAntigravitySyncOutcome::SkippedAmbiguous
                        | modules::orca::runtime_rpc::OrcaAntigravitySyncOutcome::SkippedNotFoundAfterAdd,
                    ) => {
                        modules::logger::log_warn(
                            "[Antigravity] Orca 选中账号同步跳过（存在重名或新增后未找到对应账号）",
                        );
                    }
                    Ok(_) => {}
                    Err(err) => {
                        modules::logger::log_warn(&format!(
                            "[Antigravity] 同步 Orca 选中账号失败（已忽略，不影响本次切号）: {err}"
                        ));
                    }
                }
            });
        }
    }
    Ok((switched?, launch_error))
}

fn close_desktop_for_shared_switch(last_pid: Option<u32>) -> Result<Option<Vec<String>>, String> {
    #[cfg(target_os = "windows")]
    let entries = process::try_collect_antigravity_legacy_process_entries()?;
    #[cfg(target_os = "windows")]
    let running_pid = process::resolve_antigravity_legacy_pid_from_entries(last_pid, None, &entries);
    #[cfg(not(target_os = "windows"))]
    let running_pid = process::resolve_antigravity_legacy_pid(last_pid, None);
    if running_pid.is_none() {
        return Ok(None);
    }
    let dir = modules::antigravity_paths::legacy_default_user_data_dir()?;
    let dir = dir.to_string_lossy();
    let debug_args = process::capture_antigravity_restart_debug_args(
        process::AntigravityRestartClient::Desktop,
        &dir,
    );
    #[cfg(target_os = "windows")]
    process::close_antigravity_legacy_for_shared_switch(&dir)?;
    #[cfg(not(target_os = "windows"))]
    process::close_antigravity_legacy_instances(
        &[dir.to_string()],
        &dir,
        20,
        process::AntigravityCloseMode::Restart,
    )?;
    Ok(Some(debug_args))
}

pub(crate) fn sync_ide_profile(
    profile_dir: Option<&std::path::Path>,
    account: &Account,
    write_credentials: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    match profile_dir {
        Some(profile_dir) => {
            modules::db::inject_ide_account_to_profile(profile_dir, account, write_credentials)
        }
        None => write_credentials(),
    }
}

fn commit_shared_switch(
    account_id: &str,
    desktop_is_shared: bool,
    ide_is_shared: bool,
) -> Result<Account, String> {
    let result = (|| {
        let account = modules::account::commit_switched_account(account_id)?;
        let binding = Some(Some(account.id.clone()));
        let desktop = desktop_is_shared
            .then(|| {
                antigravity_legacy_instance::update_default_settings(
                    binding.clone(),
                    None,
                    Some(false),
                )
            })
            .transpose();
        let ide = ide_is_shared
            .then(|| instance::update_default_settings(binding, None, Some(false)))
            .transpose();
        desktop?;
        ide?;
        Ok::<_, String>(account)
    })();
    result.map_err(|error| format!("ANTIGRAVITY_SWITCH_STATE_SAVE_FAILED: {error}"))
}

fn clients_to_open(target: SwitchTarget, launch: bool) -> (bool, bool) {
    (
        launch && target == SwitchTarget::Desktop,
        launch && target == SwitchTarget::Ide,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inconclusive_desktop_probe_requires_manual_restart_only_after_credentials_switch() {
        let launch = |_| panic!("cannot launch while the old desktop might still be running");
        assert_eq!(
            DesktopRestart::ProbeFailed.finish(true, launch).as_deref(),
            Some(DESKTOP_RESTART_REQUIRED),
        );
        assert_eq!(DesktopRestart::ProbeFailed.finish(false, launch), None);
    }

    #[test]
    fn desktop_restart_launches_when_ready_and_restores_a_stopped_client_on_failure() {
        let start = std::cell::Cell::new(false);
        assert!(DesktopRestart::Ready
            .finish(true, |args| {
                assert!(args.is_empty());
                start.set(true);
                Ok(())
            })
            .is_none());
        assert!(start.get());

        let args = vec!["--remote-debugging-port=9222".to_owned()];
        assert!(DesktopRestart::Stopped(args.clone())
            .finish(false, |preserved| {
                assert_eq!(preserved, args);
                Ok(())
            })
            .is_none());
    }
}
