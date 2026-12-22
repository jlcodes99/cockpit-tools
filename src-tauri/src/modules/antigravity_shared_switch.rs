use super::antigravity_switch_diagnostics as diag;
use crate::models::Account;
use crate::modules::{
    self, antigravity_credential, antigravity_legacy_instance, antigravity_paths, instance, process,
};

#[cfg(target_os = "macos")]
#[path = "antigravity_shared_switch_hub.rs"]
mod hub;

#[path = "antigravity_service_reload.rs"]
mod service_reload;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SwitchTarget {
    Desktop,
    Ide,
    Cli,
}

pub(crate) const DESKTOP_RESTART_REQUIRED: &str = "ANTIGRAVITY_DESKTOP_RESTART_REQUIRED";

pub(crate) const RELOAD_UNCONFIRMED: &str = "ANTIGRAVITY_RELOAD_UNCONFIRMED";

pub(crate) fn reload_notice() -> String {
    modules::i18n::translate(
        &modules::config::get_user_config().language,
        "antigravityLaunch.reloadUnconfirmed",
        &[],
    )
}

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
    prefer_reload: bool,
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
    diag::event(format_args!("stage=shared desktop={desktop_is_shared} ide={ide_is_shared}"));
    let desktop = desktop_is_shared
        .then(antigravity_legacy_instance::load_default_settings)
        .transpose()?;
    let ide = ide_is_shared
        .then(instance::load_default_settings)
        .transpose()?;
    let ide_profile = ide_is_shared
        .then(antigravity_paths::ide_user_data_dir)
        .transpose()?;
    let ide_pid = if launch {
        ide.as_ref().and_then(|settings| process::resolve_antigravity_pid(settings.last_pid, None))
    } else { None };
    let target_pid = match target {
        SwitchTarget::Ide if prefer_reload => ide_pid,
        SwitchTarget::Desktop if prefer_reload && launch => desktop.as_ref().and_then(|settings| {
            process::resolve_antigravity_legacy_pid(settings.last_pid, None)
        }),
        _ => None,
    };
    let reload = target_pid.and_then(|pid| service_reload::Reload::capture(pid, target));
    let (open_desktop, open_ide) = clients_to_open(target, launch && target_pid.is_none());
    // Keep the other client's window intact in seamless mode. The explicit
    // restart flow closes the shared IDE before writing its USS state.
    let ide_running = !prefer_reload && ide_pid.is_some();
    if open_desktop {
        process::ensure_antigravity_legacy_launch_path_configured()?;
    }
    if open_ide || ide_running {
        process::ensure_antigravity_launch_path_configured()?;
    }

    #[cfg(target_os = "macos")]
    let hubs = if !prefer_reload && (open_desktop || open_ide) {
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
            diag::event(format_args!("stage=close target=desktop"));
            match close_desktop_for_shared_switch(settings.last_pid) {
                Ok(Some(debug_args)) => {
                    desktop_restart = DesktopRestart::Stopped(debug_args);
                    let _ = antigravity_legacy_instance::update_default_pid(None);
                }
                Ok(None) => desktop_restart = DesktopRestart::Ready,
                Err(error) if error.starts_with(process::ANTIGRAVITY_DESKTOP_PROBE_FAILED) => {
                    diag::event(format_args!("stage=close desktop=probe_failed"));
                    desktop_restart = DesktopRestart::ProbeFailed;
                }
                Err(error) => return Err(error),
            }
        }
        if ide_running {
            diag::event(format_args!("stage=close target=ide"));
            let dir = instance::get_default_user_data_dir()?
                .to_string_lossy()
                .into_owned();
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
            diag::event(format_args!("stage=close target=hub"));
            if hub::stop(&candidate)? {
                stopped_hubs.push(candidate);
            }
        }
        let desktop_state = match &desktop_restart {
            DesktopRestart::NotRequested => "skipped",
            DesktopRestart::Ready => "not_running",
            DesktopRestart::Stopped(_) => "stopped",
            DesktopRestart::ProbeFailed => "probe_failed",
        };
        diag::event(format_args!("stage=closed desktop={desktop_state} ide_stopped={ide_closed}"));
        #[cfg(target_os = "macos")]
        diag::event(format_args!("stage=closed hubs_stopped={}", stopped_hubs.len()));
        diag::event(format_args!("stage=persist ide_db={}", ide_profile.is_some()));
        let write_credentials = || match target {
            SwitchTarget::Cli => {
                antigravity_credential::write_antigravity_cli_switch_credentials(account)
            }
            _ => {
                antigravity_credential::write_antigravity_desktop_switch_credentials(
                    account,
                    desktop_is_shared,
                )?;
                if desktop_is_shared {
                    match modules::antigravity_paths::legacy_default_user_data_dir() {
                        Ok(profile_dir) => {
                            if let Err(error) = antigravity_credential::sync_desktop_profile_state(
                                &profile_dir,
                                &account.email,
                            ) {
                                modules::logger::log_warn(&format!(
                                    "[Antigravity] 同步桌面登录状态失败: {error}"
                                ));
                            }
                        }
                        Err(error) => {
                            modules::logger::log_warn(&format!(
                                "[Antigravity] 获取桌面配置目录失败: {error}"
                            ));
                        }
                    }
                }
                Ok(())
            }
        };
        sync_ide_profile(ide_profile.as_deref(), account, write_credentials)
    })();
    #[cfg(target_os = "macos")]
    let hub_error = hub::restart(stopped_hubs).err();
    #[cfg(not(target_os = "macos"))]
    let hub_error: Option<String> = None;
    diag::event(format_args!("stage=persist written={} hub_restart_failed={}", written.is_ok(), hub_error.is_some()));
    let switched =
        written.and_then(|()| commit_shared_switch(&account.id, desktop_is_shared, ide_is_shared));

    let mut reload_error = None;
    if switched.is_ok() && target_pid.is_some() {
        // Never reassert a stale token over a concurrent external login.
        let ready = reload.is_some_and(|plan| plan.run())
            && antigravity_credential::read_antigravity_desktop_credential()
                .is_ok_and(|current| current.is_some_and(|c| c.refresh_token == account.token.refresh_token));
        diag::event(format_args!("stage=reload verified={ready}"));
        if ready {
            diag::launched(account);
        } else {
            reload_error = Some(RELOAD_UNCONFIRMED.to_owned());
        }
    }
    let mut desktop_started = false;
    let desktop_error = desktop_restart.finish(switched.is_ok(), |desktop_debug_args| {
        diag::event(format_args!("stage=launch target=desktop"));
        desktop_started = true;
        let args = desktop
            .as_ref()
            .map(|settings| process::parse_extra_args(&settings.extra_args))
            .unwrap_or_default();
        let args = process::merge_antigravity_restart_debug_args(args, desktop_debug_args);
        process::start_antigravity_legacy_with_args_proxy("", &args, launch_proxy)
            .and_then(|pid| antigravity_legacy_instance::update_default_pid(Some(pid)).map(|_| ()))
    });
    let ide_started = ide_closed || (open_ide && switched.is_ok());
    let ide_error = if ide_started {
        diag::event(format_args!("stage=launch target=ide"));
        let args = ide
            .as_ref()
            .map(|settings| process::parse_extra_args(&settings.extra_args))
            .unwrap_or_default();
        let args = process::merge_antigravity_restart_debug_args(args, ide_debug_args);
        process::start_antigravity_with_args_proxy("", &args, launch_proxy)
            .and_then(|pid| instance::update_default_pid(Some(pid)).map(|_| ()))
            .err()
    } else {
        None
    };
    diag::event(format_args!("stage=launch committed={} desktop_attempted={desktop_started} desktop_error={} ide_attempted={ide_started} ide_error={}",
        switched.is_ok(), desktop_error.is_some(), ide_error.is_some()));
    if switched.is_ok() && ((desktop_started && desktop_error.is_none()) || (ide_started && ide_error.is_none())) {
        diag::launched(account);
    }
    let errors: Vec<_> = [reload_error, hub_error, desktop_error, ide_error]
        .into_iter()
        .flatten()
        .collect();
    let launch_error = (!errors.is_empty()).then(|| errors.join("\n"));
    if switched.is_err() && launch_error.is_some() {
        modules::logger::log_warn("[Antigravity] 恢复客户端失败");
    }
    #[cfg(not(test))]
    if let Ok(ref acc) = switched {
        enqueue_orca_sync(acc.id.clone(), acc.email.clone());
    }
    Ok((switched?, launch_error))
}

fn close_desktop_for_shared_switch(last_pid: Option<u32>) -> Result<Option<Vec<String>>, String> {
    #[cfg(target_os = "windows")]
    let entries = process::try_collect_antigravity_legacy_process_entries()?;
    #[cfg(target_os = "windows")]
    let running_pid =
        process::resolve_antigravity_legacy_pid_from_entries(last_pid, None, &entries);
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

#[derive(Default)]
struct OrcaSyncQueue {
    running: bool,
    pending: Option<(String, String)>,
}

impl OrcaSyncQueue {
    fn enqueue(&mut self, id: String, email: String) -> bool {
        self.pending = Some((id, email));
        !std::mem::replace(&mut self.running, true)
    }

    fn next_target(&mut self) -> Option<(String, String)> {
        let target = self.pending.take();
        self.running = target.is_some();
        target
    }
}

#[cfg(not(test))]
fn enqueue_orca_sync(id: String, email: String) {
    use std::sync::{LazyLock, Mutex};
    static QUEUE: LazyLock<Mutex<OrcaSyncQueue>> = LazyLock::new(Default::default);
    if !QUEUE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .enqueue(id, email)
    {
        return;
    }
    std::thread::spawn(|| loop {
        let target = QUEUE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .next_target();
        let Some((target_id, target_email)) = target else {
            break;
        };
        match modules::orca::sync_live_antigravity_selection_best_effort(&target_email, &target_id)
        {
            Ok(
                modules::orca::runtime_rpc::OrcaAntigravitySyncOutcome::SelectedExisting(_)
                | modules::orca::runtime_rpc::OrcaAntigravitySyncOutcome::AddedAndSelected(_),
            ) => {
                modules::logger::log_info("[Antigravity] 已同步 Orca Antigravity 选中账号");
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
            Err(_) => {
                modules::logger::log_warn("[Antigravity] 同步 Orca 选中账号失败（已忽略，不影响本次切号）");
            }
        }
    });
}

#[test]
fn orca_worker_serializes_and_coalesces_pending_switches() {
    let mut queue = OrcaSyncQueue::default();
    assert!(queue.enqueue("a".into(), "a@example.org".into()));
    assert_eq!(queue.next_target().unwrap().0, "a");
    assert!(!queue.enqueue("b".into(), "b@example.org".into()));
    assert!(!queue.enqueue("c".into(), "c@example.org".into()));
    assert_eq!(queue.next_target().unwrap().0, "c");
    assert!(queue.next_target().is_none());
    assert!(queue.enqueue("d".into(), "d@example.org".into()));
}
