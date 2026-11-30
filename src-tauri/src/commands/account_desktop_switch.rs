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
    let permit =
        modules::account::try_begin_antigravity_switch(&modules::account::ANTIGRAVITY_SWITCH_GATE)?;
    if !launch_on_switch {
        modules::account::ensure_antigravity_proxy_no_restart_switch(&account_id).await?;
    }
    modules::logger::log_info(&format!(
        "[Antigravity] 开始桌面切号: account_id={}, launch={}",
        account_id, launch_on_switch
    ));
    let account = tokio::time::timeout(
        Duration::from_secs(60),
        modules::account::prepare_account_for_injection(&account_id),
    )
    .await
    .map_err(|_| "ANTIGRAVITY_SWITCH_PREPARATION_TIMEOUT".to_string())??;
    // Fail before closing a working client or injecting credentials if its route is unavailable.
    let egress_proxy_url = modules::antigravity_proxy::launch_url(&account.id).await?;
    let auth_mode = tokio::task::spawn_blocking(resolve_antigravity_desktop_auth_mode)
        .await
        .map_err(|error| error.to_string())??;
    let rollback_egress_proxy_url: Result<Option<String>, String> =
        if auth_mode == AntigravityDesktopAuthMode::SystemCredential
            && modules::antigravity_shared_switch::needs_rollback_egress_proxy(
                modules::antigravity_shared_switch::SwitchTarget::Desktop,
                launch_on_switch,
            )
        {
            modules::antigravity_shared_switch::resolve_shared_rollback_egress_proxy_url(
                modules::antigravity_shared_switch::SwitchTarget::Desktop,
                &account.id,
                &egress_proxy_url,
            )
            .await
        } else {
            Ok(None)
        };

    // Version probes, process control, credential access and disk writes must not
    // occupy a Tokio runtime thread. The blocking worker owns the single-flight
    // permit, so dropping a caller cannot start a competing credential write.
    let (account, launch_error, _permit) = tokio::task::spawn_blocking(move || {
        if auth_mode == AntigravityDesktopAuthMode::SystemCredential {
            let rollback_proxy_ref = match rollback_egress_proxy_url.as_ref() {
                Ok(url) => Ok(url.as_deref()),
                Err(error) => Err(error.as_str()),
            };
            let (account, launch_error) =
                modules::antigravity_shared_switch::switch_with_rollback_proxy(
                    &account,
                    modules::antigravity_shared_switch::SwitchTarget::Desktop,
                    launch_on_switch,
                    crate::commands::system::antigravity_ide_uses_shared_credentials(),
                    egress_proxy_url.as_deref(),
                    rollback_proxy_ref,
                )?;
            return Ok::<_, String>((account, launch_error, permit));
        }
        let prepared_desktop = if launch_on_switch {
            let default_dir = legacy_antigravity_user_data_dir()?
                .to_string_lossy()
                .to_string();
            let default_settings = modules::antigravity_legacy_instance::load_default_settings()?;
            let target = modules::antigravity_shared_switch::SwitchTarget::Desktop;
            let extra_args = modules::process::parse_extra_args(&default_settings.extra_args);
            let resolved_profile = modules::process::resolve_antigravity_launch_profile(
                target,
                "",
                &default_dir,
                &extra_args,
                false,
                true,
            )?;
            let closing_pid = modules::process::resolve_antigravity_legacy_pid(
                default_settings.last_pid,
                Some(&resolved_profile.effective_dir),
            );
            let preserved = closing_pid
                .map(|pid| {
                    modules::process::snapshot_antigravity_restart_debug_args(
                        target,
                        &resolved_profile.snapshot_profile,
                        pid,
                    )
                })
                .unwrap_or_default();
            let merged_args = modules::process::merge_preserved_debug_args_for_launch(
                target,
                &resolved_profile.snapshot_profile,
                &extra_args,
                &preserved,
                false,
            );
            let prepared = modules::process::prepare_antigravity_launch(
                target,
                "",
                &merged_args,
                egress_proxy_url.as_deref(),
                false,
            )?;
            Some((default_dir, prepared))
        } else {
            None
        };
        let (account, launch_error) = complete_desktop_switch(
            || {
                if let Some((default_dir, _)) = prepared_desktop.as_ref() {
                    modules::process::close_antigravity_legacy_instances(
                        std::slice::from_ref(default_dir),
                        default_dir,
                        20,
                        modules::process::AntigravityCloseMode::Restart,
                    )?;
                    let _ = modules::antigravity_legacy_instance::update_default_pid(None);
                }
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
                let (_, prepared) = prepared_desktop
                    .as_ref()
                    .ok_or_else(|| "缺少已校验的 Antigravity 启动计划".to_string())?;
                let pid = modules::process::start_antigravity_prepared(prepared)?;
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
        Ok::<_, String>((account, launch_error, permit))
    })
    .await
    .map_err(|error| format!("Antigravity 桌面切号任务失败: {}", error))??;

    modules::websocket::broadcast_account_switched(&account.id, &account.email);
    if let Some(error) = launch_error {
        if error.starts_with("APP_PATH_NOT_FOUND:") {
            return Err(error.replacen("APP_PATH_NOT_FOUND:", "APP_PATH_MISSING_AFTER_SWITCH:", 1));
        }
        return Err(format!("账号已切换，但启动 Antigravity 失败: {}", error));
    }
    Ok(account)
}

#[cfg(test)]
#[path = "account_desktop_switch_tests.rs"]
mod desktop_switch_tests;
