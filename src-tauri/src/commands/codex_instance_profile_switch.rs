use super::*;

pub(super) fn provider_binding_for_switch(bind_account_id: &str) -> Option<String> {
    modules::codex_account::load_account(bind_account_id)
        .filter(modules::codex_local_access::account_requires_provider_gateway)
        .and_then(|account| modules::codex_instance::provider_gateway_bind_account_id(&account.id))
}

// Called while the switch owns the profile and the desktop is stopped. A launch
// performs history maintenance separately, after finalizing its provider config.
pub(crate) async fn prepare_project_state_after_switch(
    instance_id: String,
    data_dir: PathBuf,
    previous_provider: Option<String>,
    desktop: bool,
    launch_after_switch: bool,
) -> bool {
    if !desktop {
        return false;
    }
    let result = tauri::async_runtime::spawn_blocking(move || {
        use modules::codex_session_visibility;

        if let Some(previous) = previous_provider.filter(|_| !launch_after_switch) {
            if codex_session_visibility::read_target_provider(&data_dir)? != previous {
                return codex_session_visibility::repair_session_visibility_for_instance(
                    &instance_id, &instance_id, &data_dir, true,
                    modules::config::get_user_config().codex_automatic_session_repair,
                ).map(|summary| summary.local_project_recovery_deferred);
            }
        }
        codex_session_visibility::prepare_desktop_project_state_after_switch(
            &instance_id, &data_dir,
        )
        .map(|_| false)
        .map_err(|error| format!("instance_id={instance_id}, error={error}"))
    })
    .await;
    match result {
        Ok(Ok(deferred)) => deferred,
        Ok(Err(error)) => {
            modules::logger::log_warn(&format!("[Codex Switch] desktop state preparation deferred: {error}"));
            true
        }
        Err(error) => {
            modules::logger::log_warn(&format!("[Codex Switch] desktop state preparation task failed: {error}"));
            true
        }
    }
}

#[tauri::command]
pub async fn codex_switch_instance_account(
    instance_id: String,
    bind_account_id: String,
    app_speed: Option<CodexAppSpeed>,
    launch_mode: Option<InstanceLaunchMode>,
    working_dir: Option<String>,
    model_routing: Option<CodexInstanceModelRouting>,
) -> Result<bool, String> {
    let mut target = resolve_codex_instance_start_target(&instance_id)?;
    if let Some(mode) = &launch_mode { target.launch_mode = mode.clone(); }
    let profile = &target.user_data_dir;
    let _lease = modules::codex_account::try_acquire_profile_mutation_lease(profile, "instance-switch")?;
    let previous_provider = modules::codex_session_visibility::read_target_provider(profile).ok();
    let bind_account_id = effective_provider_bind_account_id(&bind_account_id);
    let binding = provider_binding_for_switch(&bind_account_id)
        .unwrap_or_else(|| bind_account_id.into_owned());
    let routing = validate_instance_model_routing(
        Some(&binding), &target.launch_mode, model_routing.as_ref().or(target.model_routing.as_ref()),
    )?;
    let pending = CodexLaunchSwitch {
        bind_account_id: binding.clone(),
        app_speed: app_speed.clone(),
        launch_mode,
        working_dir,
        previous_routing: target.model_routing.clone(),
        model_routing: model_routing.and(routing.clone()),
        previous: if target.is_default {
            modules::codex_instance::load_default_settings()?.bind_account_id
        } else {
            target.bind_account_id.clone()
        },
        disable_routing: routing.is_some_and(|value| !value.enabled),
    };

    if let Some(oauth_id) = modules::codex_local_access::profile_binding_oauth(Some(&binding), profile) {
        modules::codex_account::prepare_account_for_instance_launch_preflight(&oauth_id)
            .await
            .map_err(|error| modules::codex_account::format_account_switch_error(&oauth_id, error))?;
    }
    if launch_mode_uses_desktop_runtime(&target.launch_mode) {
        let snapshot =
            modules::codex_app_injection::capture_before_profile_switch(&instance_id).await;
        modules::codex_app_injection::stop_for_profile(profile);
        let is_default = target.is_default;
        let profile = profile.to_string_lossy().into_owned();
        stop_runtime_for_start(StartRuntimeState::NeedsStop, move || {
            if is_default {
                modules::process::close_codex_default(20)
            } else {
                modules::process::close_codex_instances(&[profile], 20)
            }
        })
        .await?;
        modules::codex_app_injection::record_after_desktop_stop(&instance_id, snapshot).await;
    }
    modules::codex_account::preserve_profile_oauth_before_replacement(
        profile,
        target.bind_account_id.as_deref(),
    )
    .await?;
    restore_mixed_model_gateway_when_disabled(profile, None).await?;
    let (write, credentials_changed) = modules::codex_account::observe_switch_auth_write(
        profile, inject_preflighted_bound_account_to_profile(profile, &binding),
    ).await;
    if write.is_ok() || credentials_changed {
        modules::codex_instance::commit_launch_switch(&instance_id, &pending)?;
    }
    write?;
    if launch_mode_uses_desktop_runtime(&target.launch_mode) {
        if target.is_default {
            modules::codex_instance::update_default_pid(None)?;
        } else {
            modules::codex_instance::update_instance_pid(&instance_id, None)?;
        }
    }
    if let Some(speed) = app_speed.filter(|_| !modules::codex_config_format::client_initializes_config(profile)) {
        modules::codex_speed::write_app_speed_for_dir(profile, speed)?;
    }
    let gateway_account_id = modules::codex_instance::parse_provider_gateway_bind_account_id(&binding);
    if let Some(account_id) = gateway_account_id {
        modules::codex_cli_daemon::after_provider_gateway_profile_write(profile, &account_id);
    }
    Ok(prepare_project_state_after_switch(
        instance_id, target.user_data_dir, previous_provider,
        launch_mode_uses_desktop_runtime(&target.launch_mode), false,
    ).await)
}
