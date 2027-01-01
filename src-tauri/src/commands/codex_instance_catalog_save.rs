fn read_instance_quick_config(
    target: &CodexInstanceStartTarget,
    api_service_preview: Option<bool>,
    preview_account_id: Option<String>,
) -> Result<CodexInstanceQuickConfig, String> {
    let base_dir = &target.user_data_dir;
    let binding = preview_account_id
        .as_deref()
        .or(target.bind_account_id.as_deref());
    let mut preview_account_catalog_modes = None;
    let api_service_instance = api_service_preview.unwrap_or(false)
        || (!target.is_default
            && binding.is_some_and(modules::codex_instance::is_api_service_bind_account_id));
    let mut config = modules::codex_account::read_quick_config_from_config_toml(base_dir)?;
    if api_service_instance {
        // 启动预览属于 API 服务时，清单直接按账号池能力计算，
        // 这样实例尚未接管也能看到本次真正会渲染的模型。
        if let Some(models) =
            modules::codex_local_access::api_service_preview_model_definitions(base_dir)
        {
            config.experimental_model_catalog_reset_default_model_id =
                models.first().map(|model| model.model_id.clone());
            config.experimental_model_catalog_reset_models = models.clone();
            if !config.experimental_model_catalog_enabled
                || !modules::codex_account::has_saved_experimental_model_definitions(base_dir)
            {
                config.experimental_model_catalog_models = models;
            }
        }
    } else if preview_account_id.is_some()
        || !target
            .model_routing
            .as_ref()
            .is_some_and(|routing| routing.enabled)
    {
        let account = binding.and_then(|id| {
            let provider_id = modules::codex_instance::parse_provider_gateway_bind_account_id(id);
            modules::codex_account::load_account(provider_id.as_deref().unwrap_or(id))
        });
        if preview_account_id.is_some() {
            let selected = account.as_ref().ok_or("CODEX_PREVIEW_ACCOUNT_MISSING")?;
            preview_account_catalog_modes = Some(resolve_preview_account_catalog_modes(selected));
        }
        if let Some(account) = account.filter(|account| {
            account.is_api_key_auth()
                && modules::codex_local_access::account_requires_provider_gateway(account)
        }) {
            modules::codex_local_access::apply_provider_gateway_catalog_reset_defaults(
                base_dir,
                &account,
                &mut config,
            )?;
        }
    }
    if let Some(draft) = read_pending_model_catalog(base_dir)? {
        draft.apply_to_view(&mut config);
    }
    Ok(CodexInstanceQuickConfig {
        config,
        preview_account_catalog_modes,
    })
}

// Run the entire file transaction, including profile resolution, lease acquisition,
// pending edits, rollbacks and lease drop, off the async runtime threads.
async fn with_instance_catalog_lease<T: Send + 'static>(
    instance_id: String,
    purpose: &'static str,
    save: impl FnOnce(&CodexInstanceStartTarget) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let target = resolve_codex_instance_start_target(&instance_id)?;
        let _lease = modules::codex_account::try_acquire_profile_mutation_lease(
            &target.user_data_dir,
            purpose,
        )?;
        save(&target)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn instance_catalog_used_by_api_service(target: &CodexInstanceStartTarget) -> bool {
    target.is_default
        || target
            .bind_account_id
            .as_deref()
            .is_some_and(modules::codex_instance::is_api_service_bind_account_id)
}

#[tauri::command]
pub async fn codex_save_instance_quick_config(
    instance_id: String,
    model_context_window: Option<i64>,
    auto_compact_token_limit: Option<i64>,
    experimental_model_catalog_enabled: Option<bool>,
    experimental_model_catalog_models: Option<
        Vec<crate::models::codex::CodexExperimentalModelDefinition>,
    >,
    experimental_model_catalog_default_model_id: Option<String>,
) -> Result<crate::models::codex::CodexQuickConfig, String> {
    with_instance_catalog_lease(instance_id, "save-instance-model-settings", move |target| {
        save_instance_quick_config_under_lease(
            target,
            model_context_window,
            auto_compact_token_limit,
            experimental_model_catalog_enabled,
            experimental_model_catalog_models,
            experimental_model_catalog_default_model_id,
        )
    })
    .await
}

fn save_instance_quick_config_under_lease(
    target: &CodexInstanceStartTarget,
    model_context_window: Option<i64>,
    auto_compact_token_limit: Option<i64>,
    experimental_model_catalog_enabled: Option<bool>,
    experimental_model_catalog_models: Option<
        Vec<crate::models::codex::CodexExperimentalModelDefinition>,
    >,
    experimental_model_catalog_default_model_id: Option<String>,
) -> Result<crate::models::codex::CodexQuickConfig, String> {
    let affects_api_service = instance_catalog_used_by_api_service(target);
    let base_dir = &target.user_data_dir;
    let saved = super::codex_instance_model_catalog::save_instance_quick_config_with_pending(
        base_dir,
        model_context_window,
        auto_compact_token_limit,
        experimental_model_catalog_enabled,
        experimental_model_catalog_models,
        experimental_model_catalog_default_model_id,
    )?;
    if affects_api_service && experimental_model_catalog_enabled.is_some() {
        modules::codex_local_access::refresh_api_service_experimental_model_ids();
        modules::codex_local_access::trigger_gateway_reload_in_background("实验模型目录已更新");
    }
    Ok(saved)
}

#[tauri::command]
pub async fn codex_save_instance_model_catalog(
    instance_id: String,
    experimental_model_catalog_enabled: bool,
    experimental_model_catalog_models: Vec<crate::models::codex::CodexExperimentalModelDefinition>,
    experimental_model_catalog_default_model_id: Option<String>,
) -> Result<crate::models::codex::CodexQuickConfig, String> {
    with_instance_catalog_lease(instance_id, "save-instance-model-settings", move |target| {
        save_instance_model_catalog_under_lease(
            target,
            experimental_model_catalog_enabled,
            experimental_model_catalog_models,
            experimental_model_catalog_default_model_id,
        )
    })
    .await
}

fn save_instance_model_catalog_under_lease(
    target: &CodexInstanceStartTarget,
    experimental_model_catalog_enabled: bool,
    experimental_model_catalog_models: Vec<crate::models::codex::CodexExperimentalModelDefinition>,
    experimental_model_catalog_default_model_id: Option<String>,
) -> Result<crate::models::codex::CodexQuickConfig, String> {
    let affects_api_service = instance_catalog_used_by_api_service(target);
    let base_dir = &target.user_data_dir;
    if read_pending_model_catalog(base_dir)?.is_some() {
        return save_pending_model_catalog(
            base_dir,
            experimental_model_catalog_enabled,
            experimental_model_catalog_models,
            experimental_model_catalog_default_model_id,
        );
    }
    let saved = modules::codex_account::save_model_catalog_for_base_dir_preserving_context(
        base_dir,
        experimental_model_catalog_enabled,
        experimental_model_catalog_models,
        experimental_model_catalog_default_model_id,
    )?;
    if affects_api_service {
        modules::codex_local_access::refresh_api_service_experimental_model_ids();
        modules::codex_local_access::trigger_gateway_reload_in_background("实验模型目录已更新");
    }
    Ok(saved)
}

/// Save the instance record and its managed model catalog as one compensated transaction.
/// The quick-config write happens first because `codex_update_instance` already rolls its own
/// routing changes back. If the instance update fails, this command restores the old catalog.
#[tauri::command]
pub async fn codex_save_instance_configuration(
    instance_id: String,
    name: Option<String>,
    working_dir: Option<String>,
    extra_args: Option<String>,
    bind_account_id: Option<Option<String>>,
    model_routing: Option<Option<CodexInstanceModelRouting>>,
    follow_local_account: Option<bool>,
    launch_mode: Option<InstanceLaunchMode>,
    app_speed: Option<CodexAppSpeed>,
    auto_sync_threads: Option<bool>,
    defer_bind_account_application: Option<bool>,
    update_context_override: Option<bool>,
    model_context_window: Option<i64>,
    auto_compact_token_limit: Option<i64>,
    experimental_model_catalog_enabled: bool,
    experimental_model_catalog_models: Vec<CodexExperimentalModelDefinition>,
    experimental_model_catalog_default_model_id: Option<String>,
) -> Result<CodexInstanceConfigurationSaveResult, String> {
    let runtime = tokio::runtime::Handle::current();
    with_instance_catalog_lease(instance_id, "save-instance-configuration", move |target| {
        let profile = &target.user_data_dir;
        let instance_id = &target.instance_id;
        let previous_quick_config = read_instance_quick_config(target, None, None)?.config;
        if defer_bind_account_application == Some(true) && model_routing.is_some() {
            let previous_pending_catalog = read_pending_model_catalog(profile)?;
            let mut quick_config = save_pending_model_catalog(
                profile,
                experimental_model_catalog_enabled,
                experimental_model_catalog_models,
                experimental_model_catalog_default_model_id,
            )?;
            if update_context_override == Some(true) {
                let context_result =
                    modules::codex_account::save_quick_config_for_base_dir_with_default(
                        profile,
                        model_context_window,
                        auto_compact_token_limit,
                        None,
                        None,
                        None,
                    );
                match context_result {
                    Ok(saved_context) => {
                        quick_config.detected_model_context_window =
                            saved_context.detected_model_context_window;
                        quick_config.detected_auto_compact_token_limit =
                            saved_context.detected_auto_compact_token_limit;
                        quick_config.context_window_1m = saved_context.context_window_1m;
                        quick_config.auto_compact_token_limit =
                            saved_context.auto_compact_token_limit;
                    }
                    Err(error) => {
                        restore_pending_model_catalog(profile, previous_pending_catalog.as_ref())?;
                        return Err(error);
                    }
                }
            }
            let result = runtime.block_on(codex_update_instance(
                instance_id.clone(),
                name,
                working_dir,
                extra_args,
                bind_account_id,
                model_routing,
                follow_local_account,
                launch_mode,
                app_speed,
                auto_sync_threads,
                Some(true),
            ));
            return match result {
                Ok(instance) => Ok(CodexInstanceConfigurationSaveResult {
                    instance,
                    quick_config,
                }),
                Err(error) => {
                    let context_rollback = if update_context_override == Some(true) {
                        save_instance_quick_config_under_lease(
                            target,
                            previous_quick_config.detected_model_context_window,
                            previous_quick_config.detected_auto_compact_token_limit,
                            None,
                            None,
                            None,
                        )
                        .map(|_| ())
                    } else {
                        Ok(())
                    };
                    let pending_rollback =
                        restore_pending_model_catalog(profile, previous_pending_catalog.as_ref());
                    match (context_rollback, pending_rollback) {
                        (Ok(()), Ok(())) => Err(error),
                        (context_result, pending_result) => Err(format!(
                            "{}; 恢复配置失败: context={:?}, pending={:?}",
                            error,
                            context_result.err(),
                            pending_result.err()
                        )),
                    }
                }
            };
        }
        let saved_quick_config = if update_context_override == Some(true) {
            save_instance_quick_config_under_lease(
                target,
                model_context_window,
                auto_compact_token_limit,
                Some(experimental_model_catalog_enabled),
                Some(experimental_model_catalog_models),
                experimental_model_catalog_default_model_id,
            )?
        } else {
            save_instance_model_catalog_under_lease(
                target,
                experimental_model_catalog_enabled,
                experimental_model_catalog_models,
                experimental_model_catalog_default_model_id,
            )?
        };

        let update_result = runtime.block_on(codex_update_instance(
            instance_id.clone(),
            name,
            working_dir,
            extra_args,
            bind_account_id,
            model_routing,
            follow_local_account,
            launch_mode,
            app_speed,
            auto_sync_threads,
            defer_bind_account_application,
        ));

        match update_result {
            Ok(instance) => Ok(CodexInstanceConfigurationSaveResult {
                instance,
                quick_config: saved_quick_config,
            }),
            Err(update_error) => {
                let rollback_result = save_instance_quick_config_under_lease(
                    target,
                    previous_quick_config.detected_model_context_window,
                    previous_quick_config.detected_auto_compact_token_limit,
                    Some(previous_quick_config.experimental_model_catalog_enabled),
                    Some(previous_quick_config.experimental_model_catalog_models),
                    previous_quick_config.experimental_model_catalog_default_model_id,
                );
                match rollback_result {
                    Ok(_) => Err(update_error),
                    Err(rollback_error) => Err(format!(
                        "{}；恢复原 Codex 可见模型配置失败: {}",
                        update_error, rollback_error
                    )),
                }
            }
        }
    })
    .await
}
