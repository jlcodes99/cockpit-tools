use crate::modules::antigravity_switch_diagnostics as ag_diag;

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
    crate::commands::system::antigravity_client_version::desktop().await?;
    if !launch_on_switch {
        modules::account::ensure_antigravity_proxy_no_restart_switch(&account_id).await?;
    }
    let shared_ide =
        ag_diag::blocking(crate::commands::system::antigravity_ide_uses_shared_credentials)
            .await
            .map_err(|error| error.to_string())?;
    let reload = launch_on_switch && modules::account::prefer_service_reload(&account_id).await?;
    let account = modules::account::prepare_antigravity_switch(&account_id).await?;
    // Fail before closing a working client or injecting credentials if its route is unavailable.
    let launch_proxy = modules::antigravity_proxy::launch_proxy(&account.id).await?;

    // Version probes, process control, credential access and disk writes must not
    // occupy a Tokio runtime thread. The blocking worker owns the single-flight
    // permit, so dropping a caller cannot start a competing credential write.
    let (account, launch_error, permit) = ag_diag::blocking(move || {
        let (account, launch_error) = modules::antigravity_shared_switch::switch(
            &account,
            modules::antigravity_shared_switch::SwitchTarget::Desktop,
            launch_on_switch,
            reload,
            shared_ide,
            &launch_proxy,
        )?;
        Ok::<_, String>((account, launch_error, permit))
    })
    .await
    .map_err(|error| format!("Antigravity 桌面切号任务失败: {}", error))??;

    modules::websocket::broadcast_account_switched(&account.id, &account.email);
    #[cfg(target_os = "windows")]
    super::antigravity_legacy_instance::emit_usage_changed();
    if modules::config::get_user_config().antigravity_powertools_auto_sync {
        let sync_result =
            tokio::task::spawn_blocking(modules::agy_powertools_sync::sync_accounts)
                .await
                .map_err(|error| error.to_string())
                .and_then(|res| res);
        if let Err(error) = sync_result {
            modules::logger::log_warn(&format!(
                "[PowertoolsSync] 切号后自动同步失败: {error}"
            ));
        }
    }
    Ok((account, launch_error, permit))
}
