use crate::modules::antigravity_switch_diagnostics as ag_diag;
/// Only commit Tools' account identity after the real client credential is written.
/// A launch failure is separate: the credential switch has already succeeded.
fn complete_desktop_switch<T>(
    inject: impl FnOnce() -> Result<(), String>,
    commit: impl FnOnce() -> Result<T, String>,
    launch_on_switch: bool,
    launch: impl FnOnce() -> Result<(), String>,
) -> Result<(T, Option<String>), String> {
    inject()?;
    let committed =
        commit().map_err(|error| format!("ANTIGRAVITY_SWITCH_STATE_SAVE_FAILED: {error}"))?;
    let launch_error = if launch_on_switch {
        launch().err()
    } else {
        None
    };
    Ok((committed, launch_error))
}

pub(crate) async fn switch_account_desktop(
    account_id: String,
    launch_on_switch: bool,
) -> Result<models::Account, String> {
    let (account, launch_error, _permit) =
        perform_desktop_switch(account_id, launch_on_switch).await?;
    match launch_error {
        Some(error) => Err(after_switch_launch_error(
            AntigravityRuntimeTarget::Legacy,
            error,
        )),
        None => Ok(account),
    }
}

async fn perform_desktop_switch(
    account_id: String,
    launch_on_switch: bool,
) -> Result<
    (
        models::Account,
        Option<String>,
        tokio::sync::OwnedSemaphorePermit,
    ),
    String,
> {
    ag_diag::run("desktop", launch_on_switch, perform_desktop_switch_inner(account_id, launch_on_switch)).await
}

async fn perform_desktop_switch_inner(
    account_id: String,
    launch_on_switch: bool,
) -> Result<
    (
        models::Account,
        Option<String>,
        tokio::sync::OwnedSemaphorePermit,
    ),
    String,
> {
    let permit =
        modules::account::try_begin_antigravity_switch(&modules::account::ANTIGRAVITY_SWITCH_GATE)?;
    ag_diag::acquired();
    if !launch_on_switch {
        modules::account::ensure_antigravity_proxy_no_restart_switch(&account_id).await?;
    }
    let (auth_mode, shared_ide) = ag_diag::blocking(|| {
        let mode = resolve_antigravity_desktop_auth_mode()?;
        Ok::<_, String>((mode, mode == AntigravityDesktopAuthMode::SystemCredential
            && crate::commands::system::antigravity_ide_uses_shared_credentials()))
    }).await.map_err(|error| error.to_string())??;
    ag_diag::event(format_args!("stage=route legacy_db={} shared_ide={shared_ide}", auth_mode == AntigravityDesktopAuthMode::LegacyStateDb));
    let reload = launch_on_switch && auth_mode == AntigravityDesktopAuthMode::SystemCredential
        && modules::account::prefer_service_reload(&account_id).await?;
    let account = modules::account::prepare_antigravity_switch(
        &account_id, shared_ide || auth_mode == AntigravityDesktopAuthMode::LegacyStateDb,
    ).await?;
    // Fail before closing a working client or injecting credentials if its route is unavailable.
    let launch_proxy = modules::antigravity_proxy::launch_proxy(&account.id).await?;

    // Version probes, process control, credential access and disk writes must not
    // occupy a Tokio runtime thread. The blocking worker owns the single-flight
    // permit, so dropping a caller cannot start a competing credential write.
    let (account, launch_error, permit) = ag_diag::blocking(move || {
        if auth_mode == AntigravityDesktopAuthMode::SystemCredential {
            let (account, launch_error) = modules::antigravity_shared_switch::switch(
                &account,
                modules::antigravity_shared_switch::SwitchTarget::Desktop,
                launch_on_switch,
                reload,
                shared_ide,
                &launch_proxy,
            )?;
            return Ok::<_, String>((account, launch_error, permit));
        }
        if launch_on_switch {
            modules::process::ensure_antigravity_legacy_launch_path_configured()?;
        }
        let preserved_debug_args = std::cell::Cell::new(Vec::new());
        let (account, launch_error) = complete_desktop_switch(
            || {
                if launch_on_switch {
                    let default_dir = legacy_antigravity_user_data_dir()?
                        .to_string_lossy()
                        .to_string();
                    preserved_debug_args.set(modules::process::capture_antigravity_restart_debug_args(
                        modules::process::AntigravityRestartClient::Desktop,
                        &default_dir,
                    ));
                    ag_diag::event(format_args!("stage=close desktop=legacy"));
                    modules::process::close_antigravity_legacy_instances(
                        &[default_dir.clone()],
                        &default_dir,
                        20,
                        modules::process::AntigravityCloseMode::Restart,
                    )?;
                    let _ = modules::antigravity_legacy_instance::update_default_pid(None);
                }
                ag_diag::event(format_args!("stage=write store=desktop_db"));
                let db_path = legacy_antigravity_state_db_path()?;
                modules::db::inject_account_token_to_path(&db_path, &account).map(|_| ())
            },
            || {
                let switched_account = modules::account::commit_switched_account(&account.id)?;
                if let Err(error) = modules::antigravity_legacy_instance::update_default_settings(
                    Some(Some(account.id.clone())),
                    None,
                    Some(false),
                ) {
                    // Preserve the UI's existing best-effort binding behavior.
                    modules::logger::log_warn(&format!(
                        "更新 Antigravity 默认实例绑定账号失败: {error}"
                    ));
                }
                Ok(switched_account)
            },
            launch_on_switch,
            || {
                let settings = modules::antigravity_legacy_instance::load_default_settings()?;
                let args = modules::process::merge_antigravity_restart_debug_args(
                    modules::process::parse_extra_args(&settings.extra_args),
                    preserved_debug_args.take(),
                );
                let pid = modules::process::start_antigravity_legacy_with_args_proxy(
                    "",
                    &args,
                    &launch_proxy,
                )?;
                if let Err(error) =
                    modules::antigravity_legacy_instance::update_default_pid(Some(pid))
                {
                    modules::logger::log_warn(&format!(
                        "更新 Antigravity 默认实例 PID 失败: {}",
                        error
                    ));
                }
                Ok(())
            },
        )?;
        ag_diag::event(format_args!("stage=desktop_db written=true launch_requested={launch_on_switch} launch_failed={}", launch_error.is_some()));
        if launch_on_switch && launch_error.is_none() {
            ag_diag::launched(&account);
        }
        Ok::<_, String>((account, launch_error, permit))
    })
    .await
    .map_err(|error| format!("Antigravity 桌面切号任务失败: {}", error))??;

    modules::websocket::broadcast_account_switched(&account.id, &account.email);
    #[cfg(target_os = "windows")]
    super::antigravity_legacy_instance::emit_usage_changed();
    Ok((account, launch_error, permit))
}
