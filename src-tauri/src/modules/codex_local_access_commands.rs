// Codex Local Access：Public local-access state, account and routing command implementations。
// 通过 include! 保持原 modules::codex_local_access 作用域和私有调用关系。
fn new_local_access_collection() -> Result<CodexLocalAccessCollection, String> {
    let now = now_ms();
    Ok(CodexLocalAccessCollection {
        antigravity_account_models: HashMap::new(),
        workbuddy_account_models: HashMap::new(),

        enabled: false,
        port: allocate_initial_local_port(CODEX_LOCAL_ACCESS_LOCALHOST_BIND_HOST)?,
        api_key: generate_local_api_key(),
        api_keys: Vec::new(),
        workbuddy_delegate_revoked_key_ids: Vec::new(),
        account_pools: Vec::new(),
        account_pool_revision: 0,
        access_scope: CodexLocalAccessScope::Localhost,
        client_base_url_host: CodexLocalAccessClientBaseUrlHost::default(),
        image_generation_mode: CodexLocalAccessImageGenerationMode::default(),
        image_generation_model: DEFAULT_CODEX_IMAGE_GENERATION_MODEL.to_string(),
        image_generation_models: crate::models::codex_local_access::default_image_generation_models(
        ),
        image_generation_deleted_models: Vec::new(),
        image_generation_model_catalog_revision: 0,
        image_generation_main_model: None,
        image_generation_account_policies: HashMap::new(),
        chatgpt_plan_codex_image_policies: HashMap::new(),
        chatgpt_plan_service_revision: 0,
        paused_account_ids: Vec::new(),
        official_account_source_ids: HashMap::new(),
            official_account_bindings: HashMap::new(),
        service_account_identity_fingerprints: HashMap::new(),
        image_generation_account_ids: Vec::new(),
        image_generation_account_models: HashMap::new(),
        gateway_mode: CodexLocalAccessGatewayMode::default(),
        capability_fallback: Default::default(),
        multi_agent: Default::default(),
        acp_limits: Default::default(),
        native_gateway_default_migrated: true,
        upstream_proxy_url: None,
        routing_strategy: CodexLocalAccessRoutingStrategy::default(),
        custom_routing_rules: Vec::new(),
        account_model_rules: Vec::new(),
        account_quota_floors: HashMap::new(),
        account_speeds: HashMap::new(),
        account_concurrency_limits: HashMap::new(),
        model_aliases: Vec::new(),
        compaction_model: None,
        suppress_oauth_model_alias: false,
        model_pricing_version: DEFAULT_MODEL_PRICING_VERSION,
        model_pricings: Vec::new(),
        excluded_models: Vec::new(),
        session_affinity: true,
        session_identity_mapping_enabled: true,
        session_affinity_ttl_ms: DEFAULT_SESSION_AFFINITY_TTL_MS,
        session_affinity_default_enabled_migrated: true,
        responses_websockets_enabled: false,
        chat_client_tool_search: false,
        chat_skip_old_reasoning: false,
        switch_notice_mode: Default::default(),
        max_retry_credentials: 0,
        max_retry_interval_ms: DEFAULT_MAX_RETRY_INTERVAL_MS,
        availability_defaults_v1_migrated: true,
        timeouts: CodexLocalAccessTimeouts::default(),
        active_timeout_preset_id: BUILTIN_TIMEOUT_PRESET_LONG_WAIT_ID.to_string(),
        timeout_presets: Vec::new(),
        disable_cooling: false,
        debug_logs: true,
        request_payload_logging: false,
        auto_remove_reauth_accounts: false,
        immediate_sse_response: false,
        max_concurrent_image_requests: 1,
        max_account_concurrency: DEFAULT_MAX_ACCOUNT_CONCURRENCY,
        account_concurrency_default_migrated: true,
        account_concurrency_wait_ms: DEFAULT_ACCOUNT_CONCURRENCY_WAIT_MS,
        bound_oauth_account_id: None,
        bound_oauth_quota_reserve: None,
        account_ids: Vec::new(),
        created_at: now,
        updated_at: now,
    })
}

fn append_eligible_local_access_account_ids(
    current_account_ids: &[String],
    requested_account_ids: Vec<String>,
    accounts: &[CodexAccount],
    has_acp_catalog: impl Fn(&str) -> bool,
) -> (
    Vec<String>,
    Vec<String>,
    Vec<String>,
    Vec<CodexLocalAccessAppendAccountSkipped>,
) {
    let account_by_id: HashMap<&str, &CodexAccount> = accounts
        .iter()
        .map(|account| (account.id.as_str(), account))
        .collect();
    let mut next_account_ids = current_account_ids.to_vec();
    let mut current_ids: HashSet<String> = current_account_ids.iter().cloned().collect();
    let mut requested_seen = HashSet::new();
    let mut synced_account_ids = Vec::new();
    let mut added_account_ids = Vec::new();
    let mut skipped_accounts = Vec::new();

    for account_id in requested_account_ids {
        let account_id = account_id.trim().to_string();
        if account_id.is_empty() || !requested_seen.insert(account_id.clone()) {
            continue;
        }
        let reason = if has_acp_catalog(&account_id) {
            None
        } else {
            account_by_id
                .get(account_id.as_str())
                .map_or(Some("not_found"), |account| local_access_ineligible_reason(account))
        };
        if let Some(reason) = reason {
            skipped_accounts.push(CodexLocalAccessAppendAccountSkipped {
                account_id,
                reason: reason.to_string(),
            });
            continue;
        }

        synced_account_ids.push(account_id.clone());
        if current_ids.insert(account_id.clone()) {
            next_account_ids.push(account_id.clone());
            added_account_ids.push(account_id);
        }
    }

    (
        next_account_ids,
        synced_account_ids,
        added_account_ids,
        skipped_accounts,
    )
}

fn apply_account_usage_priority_ids(
    collection: &mut CodexLocalAccessCollection,
    backup_account_ids: Option<&[String]>,
    preferred_account_ids: Option<&[String]>,
) {
    let account_set: HashSet<&str> = collection.account_ids.iter().map(String::as_str).collect();
    let normalize_ids = |account_ids: &[String]| {
        account_ids
            .iter()
            .map(|id| id.trim().to_string())
            .filter(|id| !id.is_empty() && account_set.contains(id.as_str()))
            .collect::<HashSet<String>>()
    };
    let backup_set = backup_account_ids.map(normalize_ids);
    let preferred_set = preferred_account_ids.map(normalize_ids);

    let mut seen = HashSet::new();
    for rule in &mut collection.custom_routing_rules {
        if !account_set.contains(rule.account_id.as_str()) {
            continue;
        }
        if let Some(backup_set) = backup_set.as_ref() {
            rule.is_backup = backup_set.contains(rule.account_id.as_str());
            if rule.is_backup {
                rule.is_preferred = false;
            }
        }
        if let Some(preferred_set) = preferred_set.as_ref() {
            rule.is_preferred = preferred_set.contains(rule.account_id.as_str());
            if rule.is_preferred {
                rule.is_backup = false;
            }
        }
        seen.insert(rule.account_id.clone());
    }

    for account_id in &collection.account_ids {
        if seen.contains(account_id) {
            continue;
        }
        let is_backup = backup_set
            .as_ref()
            .is_some_and(|ids| ids.contains(account_id.as_str()));
        let is_preferred = preferred_set
            .as_ref()
            .is_some_and(|ids| ids.contains(account_id.as_str()));
        if !is_backup && !is_preferred {
            continue;
        }
        collection
            .custom_routing_rules
            .push(CodexLocalAccessCustomRoutingRule {
                account_id: account_id.clone(),
                priority: CUSTOM_ROUTING_PRIORITY_MIN,
                weight: CUSTOM_ROUTING_WEIGHT_MIN,
                is_backup: is_backup && !is_preferred,
                is_preferred,
            });
        seen.insert(account_id.clone());
    }

    collection.custom_routing_rules = normalize_custom_routing_rules(
        collection.custom_routing_rules.clone(),
        &collection.account_ids,
    );
}

pub async fn append_local_access_accounts(
    account_ids: Vec<String>,
) -> Result<CodexLocalAccessAppendAccountsResult, String> {
    ensure_runtime_loaded_without_start().await?;
    let account_ids = normalize_account_id_list(account_ids);
    let AcpMemberCatalogs {
        antigravity: antigravity_models, workbuddy: workbuddy_models, skipped,
    } = if account_ids.iter().any(|id| {
        id.starts_with(ANTIGRAVITY_ACP_SOURCE_PREFIX) || id.starts_with(WORKBUDDY_ACP_SOURCE_PREFIX)
    }) {
        let snapshot = gateway_runtime().lock().await.collection.clone();
        prepare_acp_pool_members(snapshot.as_ref(), &account_ids, probe_acp_pool_member).await?
    } else {
        AcpMemberCatalogs::default()
    };
    if account_ids.len() == 1 {
        if let Some(failure) = skipped.first() {
            return Err(failure.reason.clone());
        }
    }
    let failed: HashSet<_> = skipped.iter().map(|item| &item.account_id).collect();
    let account_ids = account_ids.into_iter().filter(|id| !failed.contains(id)).collect();

    // Read the latest collection so an append never overwrites other pool edits.
    let update_guard = image_configuration_update_lock().lock().await;
    let existing_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };
    if existing_collection.as_ref().is_some_and(|collection| {
        collection.gateway_mode != CodexLocalAccessGatewayMode::Native
    }) {
        if !antigravity_models.is_empty() {
            return Err("ANTIGRAVITY_ACP_NATIVE_REQUIRED".into());
        }
        if !workbuddy_models.is_empty() {
            return Err("WORKBUDDY_DELEGATE_NATIVE_SERVICE_REQUIRED".into());
        }
    }
    let accounts = tokio::task::spawn_blocking(codex_account::list_accounts_checked)
        .await.map_err(|_| "CODEX_ACCOUNT_LOAD_FAILED".to_string())??;
    let current_account_ids = existing_collection
        .as_ref()
        .map(|collection| collection.account_ids.as_slice())
        .unwrap_or(&[]);
    let (next_account_ids, synced_account_ids, added_account_ids, mut skipped_accounts) =
        append_eligible_local_access_account_ids(
            current_account_ids,
            account_ids,
            &accounts,
            |id| {
                antigravity_models.contains_key(id) || workbuddy_models.contains_key(id)
                    || existing_collection.as_ref().is_some_and(|collection| {
                        collection.antigravity_account_models.contains_key(id)
                            || collection.workbuddy_account_models.contains_key(id)
                    })
            },
        );

    skipped_accounts.extend(skipped);
    if !added_account_ids.is_empty() || !antigravity_models.is_empty() || !workbuddy_models.is_empty() {
        let mut collection = match existing_collection {
            Some(collection) => collection,
            None => new_local_access_collection()?,
        };
        collection.account_ids = next_account_ids;
        for (id, models) in antigravity_models {
            collection.antigravity_account_models.entry(id).or_insert(models);
        }
        for (id, models) in workbuddy_models {
            collection.workbuddy_account_models.entry(id).or_insert(models);
        }
        collection.chatgpt_plan_service_revision = collection
            .chatgpt_plan_service_revision
            .checked_add(1)
            .ok_or("CHATGPT_PLAN_SERVICE_CHANGED")?;
        collection.updated_at = now_ms();
        let (changed, _) = sanitize_collection_with_accounts(&mut collection, &accounts)?;
        if changed {
            collection.updated_at = now_ms();
        }
        save_collection_to_disk(&collection)?;

        let should_reload_gateway = collection.enabled;
        {
            let mut runtime = gateway_runtime().lock().await;
            sync_runtime_collection(&mut runtime, collection);
            sync_runtime_quota_cooldowns(&mut runtime, &accounts, now_ms());
        }
        if should_reload_gateway {
            trigger_gateway_reload_in_background("导入账号同步加入 API 服务");
        }
    }

    drop(update_guard);
    Ok(CodexLocalAccessAppendAccountsResult {
        state: snapshot_state_without_gateway_reload().await?,
        synced_account_ids,
        added_account_ids,
        skipped_accounts,
    })
}

#[cfg(test)]
#[test]
fn append_accepts_both_acp_catalogs_without_codex_launch_cards() {
    let workbuddy = "workbuddy-oauth:fixture".to_owned();
    let antigravity = "antigravity-oauth:fixture".to_owned();
    let already_selected = "codex-existing".to_owned();
    let unprepared = "antigravity-oauth:missing".to_owned();
    let (next, synced, added, skipped) = append_eligible_local_access_account_ids(
        std::slice::from_ref(&already_selected),
        vec![workbuddy.clone(), workbuddy.clone(), antigravity.clone(), unprepared.clone()],
        &[],
        |id| id == workbuddy || id == antigravity,
    );
    assert_eq!(next, [already_selected, workbuddy.clone(), antigravity.clone()]);
    assert_eq!(synced, [workbuddy.clone(), antigravity.clone()]);
    assert_eq!(added, [workbuddy, antigravity]);
    assert_eq!(skipped.len(), 1);
    assert_eq!(skipped[0].account_id, unprepared);
    assert_eq!(skipped[0].reason, "not_found");
}

pub async fn update_local_access_routing_strategy(
    strategy: CodexLocalAccessRoutingStrategy,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;

    let maybe_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };

    let Some(mut collection) = maybe_collection else {
        return Err("本地接入集合尚未创建".to_string());
    };

    if collection.routing_strategy == strategy {
        return snapshot_state().await;
    }

    collection.routing_strategy = strategy;
    collection.updated_at = now_ms();
    save_collection_to_disk(&collection)?;

    {
        let mut runtime = gateway_runtime().lock().await;
        sync_runtime_collection(&mut runtime, collection);
    }

    ensure_gateway_matches_runtime().await?;
    snapshot_state().await
}

pub async fn update_local_access_custom_routing(
    rules: Vec<CodexLocalAccessCustomRoutingRule>,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;

    let maybe_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };

    let Some(mut collection) = maybe_collection else {
        return Err("本地接入集合尚未创建".to_string());
    };

    collection.custom_routing_rules =
        normalize_custom_routing_rules(rules, &collection.account_ids);
    collection.routing_strategy = CodexLocalAccessRoutingStrategy::Custom;
    collection.updated_at = now_ms();
    save_collection_to_disk(&collection)?;

    let should_reload_gateway = collection.enabled;
    {
        let mut runtime = gateway_runtime().lock().await;
        sync_runtime_collection(&mut runtime, collection);
    }

    if should_reload_gateway {
        reload_gateway_in_background("更新 API 服务自定义路由", ensure_gateway_matches_runtime());
    }
    snapshot_state_without_gateway_reload().await
}

pub async fn update_local_access_account_model_rules(
    rules: Vec<CodexLocalAccessAccountModelRule>,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;

    let maybe_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };

    let Some(mut collection) = maybe_collection else {
        return Err("本地接入集合尚未创建".to_string());
    };

    let rules = normalize_account_model_rules(rules, &collection.account_ids);
    let refresh_catalogs = collection.enabled && collection.account_model_rules != rules;
    collection.account_model_rules = rules;
    collection.updated_at = now_ms();
    save_collection_to_disk(&collection)?;

    {
        let mut runtime = gateway_runtime().lock().await;
        sync_runtime_collection(&mut runtime, collection);
    }

    ensure_gateway_matches_runtime().await?;
    if refresh_catalogs {
        schedule_account_rule_catalog_refresh();
    }
    snapshot_state().await
}

pub async fn update_local_access_account_quota_floor(
    account_id: String,
    floors: CodexLocalAccessQuotaFloors,
) -> Result<CodexLocalAccessState, String> {
    if [floors.hourly_percent, floors.weekly_percent].into_iter().flatten().any(|floor| !(1..=100).contains(&floor)) {
        return Err("CODEX_LOCAL_ACCESS_INVALID_QUOTA_FLOOR".into());
    }
    ensure_runtime_loaded_without_start().await?;
    let _update = image_configuration_update_lock().lock().await;
    let path = local_access_file_path()?;
    let (published, account) = tokio::task::spawn_blocking(move || {
        let account = codex_account::load_account(&account_id);
        if !floors.is_empty() && account.as_ref().is_none_or(|account| {
            account.is_api_key_auth() || account.is_agent_identity_auth() || account.is_web_session_auth()
        }) {
            return Err("CODEX_LOCAL_ACCESS_QUOTA_FLOOR_ACCOUNT_UNAVAILABLE".into());
        }
        let collection = persist_account_quota_floor(&path, &account_id, floors)?;
        Ok::<_, String>((collection, account))
    }).await.map_err(|error| error.to_string())??;
    {
        let mut runtime = gateway_runtime().lock().await;
        if let Some(collection) = &mut runtime.collection {
            collection.account_quota_floors = published.account_quota_floors;
            prune_account_quota_floors(collection);
            if let Ok(mut coordinator) = quota_reserve_coordinator().lock() {
                coordinator.sync_pool_floors(collection);
            }
            collection.updated_at = collection.updated_at.max(published.updated_at);
        }
        if let Some(account) = account {
            sync_runtime_quota_cooldowns(&mut runtime, &[account], now_ms());
        }
    }
    emit_local_access_state_updated();
    snapshot_state_without_gateway_reload().await
}

pub async fn update_local_access_account_speed(
    account_id: String,
    speed: Option<CodexAppSpeed>,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;
    let _update = image_configuration_update_lock().lock().await;
    let path = local_access_file_path()?;
    let published = tokio::task::spawn_blocking(move || persist_account_speed(&path, &account_id, speed))
        .await.map_err(|error| error.to_string())??;
    {
        let mut runtime = gateway_runtime().lock().await;
        if let Some(collection) = &mut runtime.collection {
            collection.account_speeds = published.account_speeds;
            collection.updated_at = collection.updated_at.max(published.updated_at);
        }
    }
    emit_local_access_state_updated();
    snapshot_state_without_gateway_reload().await
}

pub async fn update_local_access_account_concurrency_limit(
    account_id: String,
    max_concurrency: Option<u16>,
) -> Result<CodexLocalAccessState, String> {
    if max_concurrency.is_some_and(|limit| limit > MAX_ACCOUNT_CONCURRENCY_LIMIT) {
        return Err("CODEX_LOCAL_ACCESS_INVALID_CONCURRENCY_LIMIT".into());
    }
    ensure_runtime_loaded_without_start().await?;
    let _update = image_configuration_update_lock().lock().await;
    {
        let runtime = gateway_runtime().lock().await;
        let collection = runtime.collection.as_ref().ok_or("本地接入集合尚未创建")?;
        if !collection.account_ids.contains(&account_id) {
            return Err("CODEX_LOCAL_ACCESS_CONCURRENCY_LIMIT_ACCOUNT_UNAVAILABLE".into());
        }
    }
    let published = tokio::task::spawn_blocking(move || {
        persist_account_concurrency_limit(&local_access_file_path()?, &account_id, max_concurrency)
    }).await.map_err(|error| error.to_string())??;
    {
        let mut runtime = gateway_runtime().lock().await;
        if let Some(collection) = &mut runtime.collection {
            collection.account_concurrency_limits = published.account_concurrency_limits;
            normalize_account_concurrency_limits(collection);
            collection.updated_at = collection.updated_at.max(published.updated_at);
        }
        if let (Some(handle), Some(current)) = (&runtime.native_handle, &runtime.collection) {
            handle.set_acp_limits(current);
        }
    }
    emit_local_access_state_updated();
    snapshot_state_without_gateway_reload().await
}

// The launch preview and model rules editor can be open at the same time.
// Only patch submitted fields, under the same path lock as other collection writers.
fn persist_model_rules_at_path(
    path: &Path,
    model_aliases: Option<Vec<CodexLocalAccessModelAlias>>,
    excluded_models: Option<Vec<String>>,
    compaction_model: Option<String>,
) -> Result<CodexLocalAccessCollection, String> {
    let mut published = None;
    update_string_atomic(path, |current| {
        let mut fields: serde_json::Map<String, Value> =
            serde_json::from_str(current.ok_or("本地接入集合尚未创建")?)
                .map_err(|error| error.to_string())?;
        if let Some(aliases) = model_aliases {
            fields.insert("modelAliases".into(), json!(normalize_model_aliases(aliases)));
        }
        if let Some(excluded) = excluded_models {
            fields.insert("excludedModels".into(), json!(normalize_model_rule_list(excluded)));
        }
        // Missing keeps the current choice. An explicit empty ID restores inheritance.
        if let Some(model) = compaction_model {
            let model = model.trim();
            if model.is_empty() {
                fields.remove("compactionModel");
            } else {
                fields.insert("compactionModel".into(), json!(model));
            }
        }
        let updated = fields.get("updatedAt").and_then(Value::as_i64).unwrap_or_default();
        fields.insert("updatedAt".into(), json!(updated.max(now_ms())));
        let content = serde_json::to_string_pretty(&fields).map_err(|error| error.to_string())?;
        published = Some(serde_json::from_value(Value::Object(fields))
            .map_err(|error| error.to_string())?);
        Ok(content)
    })?;
    published.ok_or_else(|| "本地接入集合尚未创建".to_string())
}

pub async fn update_local_access_model_rules(
    model_aliases: Option<Vec<CodexLocalAccessModelAlias>>,
    excluded_models: Option<Vec<String>>,
    compaction_model: Option<String>,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;
    let aliases_changed = model_aliases.is_some();
    let exclusions_changed = excluded_models.is_some();
    let compaction_changed = compaction_model.is_some();
    {
        // Serialize disk publication and in-memory publication, never hold the
        // gateway runtime lock across file I/O.
        let _update = image_configuration_update_lock().lock().await;
        let published = tokio::task::spawn_blocking(move || {
            persist_model_rules_at_path(
                &local_access_file_path()?, model_aliases, excluded_models, compaction_model,
            )
        }).await.map_err(|error| error.to_string())??;
        let mut runtime = gateway_runtime().lock().await;
        let current = runtime.collection.as_mut().ok_or("本地接入集合尚未创建")?;
        if aliases_changed {
            current.model_aliases = published.model_aliases;
        }
        if exclusions_changed {
            current.excluded_models = published.excluded_models;
        }
        if compaction_changed {
            current.compaction_model = published.compaction_model;
        }
        current.updated_at = current.updated_at.max(published.updated_at);
    }
    emit_local_access_state_updated();
    // Native requests take a fresh execution policy. Changing only the
    // compaction model does not require restarting or starting the gateway.
    if aliases_changed || exclusions_changed {
        ensure_gateway_matches_runtime().await?;
    }
    snapshot_state_without_gateway_reload().await
}

pub async fn update_local_access_model_pricings(
    app: AppHandle,
    model_pricings: Vec<CodexLocalAccessModelPricing>,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;

    let maybe_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };

    let Some(mut collection) = maybe_collection else {
        return Err("本地接入集合尚未创建".to_string());
    };

    let normalized_model_pricings = normalize_model_pricings(model_pricings);
    let previous_model_pricings = collection.model_pricings.clone();
    if normalized_model_pricings != collection.model_pricings {
        collection.model_pricing_version = collection
            .model_pricing_version
            .max(DEFAULT_MODEL_PRICING_VERSION)
            .saturating_add(1);
    } else {
        collection.model_pricing_version = collection
            .model_pricing_version
            .max(DEFAULT_MODEL_PRICING_VERSION);
    }
    collection.model_pricings = normalized_model_pricings;
    let changed_model_ids =
        changed_model_pricing_ids(&previous_model_pricings, &collection.model_pricings);
    collection.updated_at = now_ms();
    save_collection_to_disk(&collection)?;
    let reprice_collection = collection.clone();

    {
        let mut runtime = gateway_runtime().lock().await;
        sync_runtime_collection(&mut runtime, collection);
    }

    if !changed_model_ids.is_empty() {
        queue_model_pricing_reprice(app, reprice_collection, changed_model_ids).await;
    }
    snapshot_state_without_gateway_reload().await
}

pub async fn reprice_local_access_request_logs() -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;

    let collection = {
        let runtime = gateway_runtime().lock().await;
        runtime
            .collection
            .clone()
            .ok_or_else(|| "本地接入集合尚未创建".to_string())?
    };

    let mut conn = open_local_access_logs_db()
        .map_err(|e| format!("打开 API 服务请求日志数据库失败: {}", e))?;
    let updated_count = reprice_request_logs_for_collection(&mut conn, &collection)?;
    drop(conn);

    let loaded_stats = rebuild_stats_from_request_logs()?;
    save_stats_to_disk(&loaded_stats)?;

    {
        let mut runtime = gateway_runtime().lock().await;
        runtime.stats = loaded_stats;
        runtime.stats_snapshot_pending = false;
        runtime.stats_dirty = false;
        runtime.stats_revision = runtime.stats_revision.wrapping_add(1);
        runtime.stats_flush_inflight = false;
    }

    logger::log_codex_api_info(&format!(
        "API 服务请求日志价格重算完成: updated_rows={}, pricing_version={}",
        updated_count,
        collection
            .model_pricing_version
            .max(DEFAULT_MODEL_PRICING_VERSION)
    ));

    snapshot_state_without_gateway_reload().await
}

pub async fn update_local_access_routing_options(
    session_affinity: bool,
    session_affinity_ttl_ms: i64,
    responses_websockets_enabled: bool,
    max_retry_credentials: u16,
    max_retry_interval_ms: u64,
    disable_cooling: bool,
    immediate_sse_response: bool,
    max_concurrent_image_requests: u16,
    max_account_concurrency: u16,
    account_concurrency_wait_ms: u64,
    chat_client_tool_search: Option<bool>,
    chat_skip_old_reasoning: Option<bool>,
    session_identity_mapping_enabled: Option<bool>,
    switch_notice_mode: Option<crate::models::codex_local_access::SwitchNoticeMode>,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;

    let maybe_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };

    let Some(mut collection) = maybe_collection else {
        return Err("本地接入集合尚未创建".to_string());
    };

    let search_changed = chat_client_tool_search.is_some_and(|enabled| enabled != collection.chat_client_tool_search);
    if let Some(enabled) = chat_skip_old_reasoning { collection.chat_skip_old_reasoning = enabled; }
    if let Some(enabled) = chat_client_tool_search {
        collection.chat_client_tool_search = enabled;
    }
    let responses_websockets_changed =
        collection.responses_websockets_enabled != responses_websockets_enabled;
    if let Some(mode) = switch_notice_mode {
        collection.switch_notice_mode = mode;
    }
    collection.session_affinity = session_affinity;
    if let Some(enabled) = session_identity_mapping_enabled {
        collection.session_identity_mapping_enabled = enabled;
    }
    collection.session_affinity_default_enabled_migrated = true;
    collection.session_affinity_ttl_ms =
        session_affinity_ttl_ms.clamp(SESSION_AFFINITY_TTL_MIN_MS, SESSION_AFFINITY_TTL_MAX_MS);
    collection.responses_websockets_enabled = responses_websockets_enabled;
    collection.max_retry_credentials =
        max_retry_credentials.min(MAX_RETRY_CREDENTIALS_PER_REQUEST as u16);
    collection.max_retry_interval_ms =
        max_retry_interval_ms.clamp(MAX_RETRY_INTERVAL_MIN_MS, MAX_RETRY_INTERVAL_MAX_MS);
    collection.disable_cooling = disable_cooling;
    collection.immediate_sse_response = immediate_sse_response;
    collection.max_concurrent_image_requests =
        max_concurrent_image_requests.clamp(1, MAX_CONCURRENT_IMAGE_REQUESTS_PER_ACCOUNT);
    collection.max_account_concurrency = max_account_concurrency.min(MAX_ACCOUNT_CONCURRENCY_LIMIT);
    collection.account_concurrency_default_migrated = true;
    collection.account_concurrency_wait_ms = account_concurrency_wait_ms.clamp(
        ACCOUNT_CONCURRENCY_WAIT_MIN_MS,
        ACCOUNT_CONCURRENCY_WAIT_MAX_MS,
    );
    collection.updated_at = now_ms();
    save_collection_to_disk(&collection)?;

    {
        let mut runtime = gateway_runtime().lock().await;
        sync_runtime_collection(&mut runtime, collection);
    }

    ensure_gateway_matches_runtime().await?;
    if search_changed {
        schedule_account_rule_catalog_refresh();
    }
    if responses_websockets_changed {
        let collection = gateway_runtime().lock().await.collection.clone();
        if let Some(collection) = collection.as_ref().filter(|collection| collection.enabled) {
            maintain_local_access_takeover_dirs(
                collect_local_access_routing_sync_dirs(collection),
                collection,
            )
            .await?;
        }
    }
    // Only a change to the client WebSocket setting needs a profile write.
    if responses_websockets_changed && !account::is_dev_profile() {
        tokio::task::spawn_blocking(|| {
            let collection = gateway_runtime().blocking_lock().collection.clone();
            if let Some(collection) = collection {
                sync_owned_oauth_profile_websockets(&codex_account::get_codex_home(), &collection)?;
            }
            Ok::<(), String>(())
        })
        .await
        .map_err(|error| format!("Codex WebSocket 配置同步失败: {error}"))??;
    }
    snapshot_state().await
}

pub async fn update_local_access_timeouts(
    timeouts: CodexLocalAccessTimeouts,
    active_timeout_preset_id: Option<String>,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;

    let maybe_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };

    let Some(mut collection) = maybe_collection else {
        return Err("本地接入集合尚未创建".to_string());
    };

    collection.timeouts = timeouts;
    normalize_timeouts(&mut collection.timeouts);
    if let Some(preset_id) = active_timeout_preset_id {
        collection.active_timeout_preset_id = preset_id;
        normalize_active_timeout_preset_id(&mut collection);
    }
    collection.updated_at = now_ms();
    save_collection_to_disk(&collection)?;
    {
        let mut runtime = gateway_runtime().lock().await;
        sync_runtime_collection(&mut runtime, collection);
    }

    snapshot_state_without_gateway_reload().await
}

pub async fn update_local_access_timeout_presets(
    timeout_presets: Vec<CodexLocalAccessTimeoutPreset>,
    active_timeout_preset_id: Option<String>,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;

    let maybe_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };

    let Some(mut collection) = maybe_collection else {
        return Err("本地接入集合尚未创建".to_string());
    };

    collection.timeout_presets = timeout_presets;
    normalize_timeout_presets(&mut collection.timeout_presets);
    if let Some(preset_id) = active_timeout_preset_id {
        collection.active_timeout_preset_id = preset_id;
    }
    normalize_active_timeout_preset_id(&mut collection);
    collection.updated_at = now_ms();
    save_collection_to_disk(&collection)?;

    {
        let mut runtime = gateway_runtime().lock().await;
        sync_runtime_collection(&mut runtime, collection);
    }

    snapshot_state().await
}

pub async fn update_local_access_upstream_proxy_config(
    upstream_proxy_url: Option<String>,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;
    let normalized_upstream_proxy_url = validate_upstream_proxy_config(upstream_proxy_url)?;

    let maybe_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };

    let Some(mut collection) = maybe_collection else {
        return Err("本地接入集合尚未创建".to_string());
    };

    if collection.upstream_proxy_url == normalized_upstream_proxy_url {
        return snapshot_state().await;
    }

    collection.upstream_proxy_url = normalized_upstream_proxy_url;
    collection.updated_at = now_ms();
    save_collection_to_disk(&collection)?;

    {
        let mut runtime = gateway_runtime().lock().await;
        sync_runtime_collection(&mut runtime, collection);
    }

    ensure_gateway_matches_runtime().await?;
    snapshot_state().await
}

pub async fn update_local_access_debug_logs(
    debug_logs: bool,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;

    let maybe_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };

    let Some(mut collection) = maybe_collection else {
        return Err("本地接入集合尚未创建".to_string());
    };

    if collection.debug_logs == debug_logs {
        return snapshot_state().await;
    }

    collection.debug_logs = debug_logs;
    collection.updated_at = now_ms();
    save_collection_to_disk(&collection)?;

    {
        let mut runtime = gateway_runtime().lock().await;
        sync_runtime_collection(&mut runtime, collection);
    }

    ensure_gateway_matches_runtime().await?;
    snapshot_state().await
}

fn normalize_image_generation_main_model(model: Option<String>) -> Result<Option<String>, String> {
    let normalized = model.unwrap_or_default().trim().to_string();
    if normalized.is_empty() {
        return Ok(None);
    }
    if normalized.chars().count() > 200
        || normalized
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Err("codex.localAccess.imageGenerationMainModel.invalid".to_string());
    }
    Ok(Some(effective_image_generation_main_model(Some(&normalized)).to_owned()))
}

pub async fn update_local_access_image_generation_main_model(
    model: Option<String>,
) -> Result<CodexLocalAccessState, String> {
    let normalized = normalize_image_generation_main_model(model)?;
    save_image_generation_models(None, Some(normalized)).await
}

pub async fn update_local_access_image_generation_model(
    image_generation_model: String,
) -> Result<CodexLocalAccessState, String> {
    let normalized_model = normalize_image_model_id(&image_generation_model)?;
    save_image_generation_models(Some(normalized_model), None).await
}

async fn save_image_generation_models(
    tool_model: Option<String>,
    main_model: Option<Option<String>>,
) -> Result<CodexLocalAccessState, String> {
    let _update_guard = image_configuration_update_lock().lock().await;
    ensure_runtime_loaded_without_start().await?;

    let maybe_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };
    let collection = maybe_collection
        .map(Ok)
        .unwrap_or_else(new_local_access_collection)?;
    let update_main = main_model.is_some();
    let path = local_access_file_path()?;
    let published = tauri::async_runtime::spawn_blocking(move || {
        persist_image_model_settings(&path, &collection, tool_model, main_model, None)
    })
    .await
    .map_err(|error| format!("保存生图模型配置任务失败: {}", error))??;
    {
        let mut runtime = gateway_runtime().lock().await;
        if runtime.collection.is_none() {
            sync_runtime_collection(&mut runtime, published.clone());
        }
        publish_image_model_settings(&mut runtime, &published, update_main);
    }
    ensure_gateway_matches_runtime().await?;
    snapshot_state().await
}

/// 更新 API 服务的生图转发账号池。
///
/// 生图转发账号池接收带 refresh_token 的 OAuth 或匹配当前图片模型的 API Key；
/// 设置后图片生成 / 图片编辑请求只交给这些账号执行，对话请求仍按服务账号池调度。
pub async fn update_local_access_image_generation_accounts(
    account_ids: Vec<String>,
) -> Result<CodexLocalAccessState, String> {
    update_local_access_image_generation_accounts_with_models(account_ids, None).await
}

pub async fn update_local_access_image_generation_accounts_with_models(
    account_ids: Vec<String>,
    image_generation_account_models: Option<HashMap<String, String>>,
) -> Result<CodexLocalAccessState, String> {
    let _update_guard = image_configuration_update_lock().lock().await;
    ensure_runtime_loaded_without_start().await?;

    let maybe_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };
    let Some(mut collection) = maybe_collection else {
        return Err("本地接入集合尚未创建".to_string());
    };

    let mut image_models = image_generation_account_models
        .unwrap_or_else(|| collection.image_generation_account_models.clone())
        .into_iter()
        .map(|(id, model)| (id.trim().to_string(), model.trim().to_string()))
        .filter(|(id, _)| !id.is_empty())
        .collect::<HashMap<_, _>>();
    let accounts = tauri::async_runtime::spawn_blocking(codex_account::list_accounts_checked)
        .await
        .map_err(|error| format!("读取生图来源账号任务失败: {}", error))??;
    let mut next_account_ids: Vec<String> = Vec::new();
    let mut source_models = Vec::new();
    for raw_id in account_ids {
        let account_id = raw_id.trim();
        if account_id.is_empty() || next_account_ids.iter().any(|item| item == account_id) {
            continue;
        }
        let Some(account) = accounts.iter().find(|item| item.id == account_id) else {
            // A partial account read must not silently replace the saved image scope.
            return Err("codex.localAccess.imageAccounts.sourceUnavailable".to_string());
        };
        if !is_image_generation_source_for_model(account, &collection.image_generation_model) {
            return Err("codex.localAccess.imageAccounts.sourceUnavailable".to_string());
        }
        let actual = resolve_image_generation_source_model(
            account,
            &collection,
            image_models.get(account_id).map(String::as_str),
        )
        .ok_or_else(|| "codex.localAccess.imageAccounts.modelRequired".to_string())?;
        source_models.push(actual);
        next_account_ids.push(account_id.to_string());
    }

    let fallback = collection.clone();
    let path = local_access_file_path()?;
    let published = tauri::async_runtime::spawn_blocking(move || {
        persist_image_model_settings_with_sources(
            &path,
            &fallback,
            None,
            None,
            None,
            Some(source_models),
        )
    })
    .await
    .map_err(|error| format!("记录生图来源型号任务失败: {}", error))??;
    copy_image_model_catalog_fields(&mut collection, &published);
    {
        let mut runtime = gateway_runtime().lock().await;
        publish_image_model_settings(&mut runtime, &published, false);
    }
    image_models.retain(|id, _| next_account_ids.contains(id));
    if apply_image_generation_source_selection(
        &mut collection,
        next_account_ids,
        image_models,
        &accounts,
    ) {
        collection.updated_at = now_ms();
        let collection_to_save = collection.clone();
        tauri::async_runtime::spawn_blocking(move || save_collection_to_disk(&collection_to_save))
            .await
            .map_err(|error| format!("保存生图转发账号任务失败: {}", error))??;
        {
            let mut runtime = gateway_runtime().lock().await;
            sync_runtime_collection(&mut runtime, collection);
        }
    }
    ensure_gateway_matches_runtime().await?;
    snapshot_state().await
}

pub async fn update_local_access_scope(
    access_scope: CodexLocalAccessScope,
) -> Result<CodexLocalAccessState, String> {
    update_gateway_endpoint(EndpointChange::Scope(access_scope)).await
}

pub async fn update_local_access_client_base_url_host(
    client_base_url_host: CodexLocalAccessClientBaseUrlHost,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded().await?;

    let maybe_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };

    let Some(mut collection) = maybe_collection else {
        return Err("本地接入集合尚未创建".to_string());
    };

    if collection.client_base_url_host == client_base_url_host {
        return snapshot_state().await;
    }

    collection.client_base_url_host = client_base_url_host;
    collection.updated_at = now_ms();
    save_collection_to_disk(&collection)?;
    let next_collection = collection.clone();

    {
        let mut runtime = gateway_runtime().lock().await;
        sync_runtime_collection(&mut runtime, collection);
    }

    ensure_gateway_matches_runtime().await?;
    if next_collection.enabled {
        ensure_local_access_profile_takeovers(&next_collection).await?;
    }
    snapshot_state().await
}

pub async fn remove_local_access_account(
    account_id: &str,
) -> Result<CodexLocalAccessState, String> {
    remove_local_access_accounts(&[account_id.to_string()]).await
}

pub async fn remove_deleted_accounts_from_local_access_pool(
    account_ids: &[String],
) -> Result<(), String> {
    let remove_ids = account_ids
        .iter()
        .map(|id| id.trim())
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .collect::<HashSet<_>>();
    if remove_ids.is_empty() {
        return Ok(());
    }

    let Some(mut collection) = load_collection_from_disk()? else {
        return Ok(());
    };

    let removed_account_ids = collection
        .account_ids
        .iter()
        .filter(|account_id| remove_ids.contains(*account_id))
        .cloned()
        .collect::<Vec<_>>();
    if !removed_account_ids.is_empty() {
        restore_removed_local_access_accounts(&removed_account_ids).await;
    }

    if !remove_account_refs_from_collection(&mut collection, &remove_ids) {
        return Ok(());
    }

    collection.updated_at = now_ms();
    save_collection_to_disk(&collection)?;

    let runtime_loaded = {
        let mut runtime = gateway_runtime().lock().await;
        if runtime.loaded {
            sync_runtime_collection(&mut runtime, collection);
            true
        } else {
            false
        }
    };
    if runtime_loaded {
        reload_gateway_in_background(
            "删除账号后同步 API 服务账号池",
            ensure_gateway_matches_runtime(),
        );
    }

    Ok(())
}

pub async fn remove_local_access_accounts(
    account_ids: &[String],
) -> Result<CodexLocalAccessState, String> {
    remove_local_access_accounts_inner(account_ids, false).await.map(|(state, _)| state)
}

pub(crate) async fn remove_local_access_members(
    account_ids: &[String],
) -> Result<(CodexLocalAccessState, Vec<String>), String> {
    remove_local_access_accounts_inner(account_ids, true).await
}

async fn remove_local_access_accounts_inner(
    account_ids: &[String],
    only_members: bool,
) -> Result<(CodexLocalAccessState, Vec<String>), String> {
    let update_guard = image_configuration_update_lock().lock().await;
    ensure_runtime_loaded_without_start().await?;

    let maybe_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };

    let Some(mut collection) = maybe_collection else {
        drop(update_guard);
        return Ok((snapshot_state().await?, Vec::new()));
    };

    let mut remove_ids = account_ids
        .iter()
        .map(|id| id.trim())
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .collect::<HashSet<_>>();
    if only_members {
        let member_ids: HashSet<&str> = collection.account_ids.iter().map(String::as_str).collect();
        remove_ids.retain(|id| member_ids.contains(id.as_str()));
    }
    if remove_ids.is_empty() {
        drop(update_guard);
        return Ok((snapshot_state().await?, Vec::new()));
    }

    let removed_account_ids = collection
        .account_ids
        .iter()
        .filter(|account_id| remove_ids.contains(*account_id))
        .cloned()
        .collect::<Vec<_>>();
    crate::modules::chatgpt_plan_service::remember_modes_before_removal(&collection.account_ids, &removed_account_ids).await?;
    if !removed_account_ids.is_empty() {
        restore_removed_local_access_accounts(&removed_account_ids).await;
    }

    let pools_before = collection.account_pools.clone();
    let refs_changed = remove_account_refs_from_collection(&mut collection, &remove_ids);
    let (changed, _) = sanitize_collection(&mut collection)?;
    if !refs_changed && !changed {
        drop(update_guard);
        return Ok((snapshot_state().await?, Vec::new()));
    }
    if collection.account_pools != pools_before {
        collection.account_pool_revision = collection
            .account_pool_revision
            .checked_add(1)
            .ok_or("ACCOUNT_POOL_REVISION_EXHAUSTED")?;
    }
    collection.chatgpt_plan_service_revision = collection
        .chatgpt_plan_service_revision
        .checked_add(1)
        .ok_or("CHATGPT_PLAN_SERVICE_CHANGED")?;
    collection.updated_at = now_ms();
    save_collection_to_disk(&collection)?;

    {
        let mut runtime = gateway_runtime().lock().await;
        sync_runtime_collection(&mut runtime, collection);
    }

    drop(update_guard);
    ensure_gateway_matches_runtime().await?;
    Ok((snapshot_state().await?, removed_account_ids))
}

// Managed profiles pin the original local key in their ownership marker.
// Generic rotation must not strand the profile before its key can be revoked.
fn ensure_local_access_api_key_rotation_allowed(
    api_key: &CodexLocalAccessApiKey,
) -> Result<(), String> {
    if api_key.workbuddy_delegate.is_some() {
        return Err("WORKBUDDY_DELEGATE_KEY_ROTATION_UNSUPPORTED".into());
    }
    Ok(())
}

pub async fn rotate_local_access_api_key() -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;

    let maybe_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };

    let Some(mut collection) = maybe_collection else {
        return Err("本地接入集合尚未创建".to_string());
    };

    normalize_collection_api_keys(&mut collection);
    let now = now_ms();
    let primary_id = collection
        .api_keys
        .iter()
        .find(|item| item.enabled)
        .or_else(|| collection.api_keys.first())
        .map(|item| item.id.clone());
    if let Some(primary_id) = primary_id {
        if let Some(api_key) = collection
            .api_keys
            .iter_mut()
            .find(|item| item.id == primary_id)
        {
            ensure_local_access_api_key_rotation_allowed(api_key)?;
            api_key.key = generate_local_api_key();
            api_key.updated_at = now;
            api_key.last_used_at = None;
            collection.api_key = api_key.key.clone();
        }
    } else {
        collection.api_key = generate_local_api_key();
    }
    collection.updated_at = now_ms();
    save_collection_to_disk(&collection)?;

    {
        let mut runtime = gateway_runtime().lock().await;
        sync_runtime_collection(&mut runtime, collection);
    }

    ensure_gateway_matches_runtime().await?;
    snapshot_state().await
}

pub async fn create_local_access_api_key(
    label: Option<String>,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;
    let maybe_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };
    let Some(mut collection) = maybe_collection else {
        return Err("本地接入集合尚未创建".to_string());
    };
    normalize_collection_api_keys(&mut collection);
    collection
        .api_keys
        .push(build_local_access_api_key(label.as_deref()));
    collection.updated_at = now_ms();
    save_collection_to_disk(&collection)?;
    {
        let mut runtime = gateway_runtime().lock().await;
        sync_runtime_collection(&mut runtime, collection);
    }
    ensure_gateway_matches_runtime().await?;
    snapshot_state().await
}

pub async fn set_local_access_api_key_account_priority(
    api_key_id: String,
    account_id: String,
    pinned: bool,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;
    let maybe_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };
    let Some(mut collection) = maybe_collection else {
        return Err("本地接入集合尚未创建".to_string());
    };
    normalize_collection_api_keys(&mut collection);
    let api_key_id = api_key_id.trim();
    let Some(index) = collection
        .api_keys
        .iter()
        .position(|item| item.id == api_key_id)
    else {
        return Err("API Key 不存在".to_string());
    };

    let api_key = &collection.api_keys[index];
    if api_key_inherits_account_pool(api_key)
        || api_key_has_fixed_account_scope(&collection, api_key)
    {
        return Err("仅自定义账号池的 API Key 支持置顶账号".to_string());
    }
    let account_id = normalize_optional_account_ref(Some(&account_id))
        .ok_or_else(|| "请选择要置顶的账号".to_string())?;
    if pinned
        && !api_key
            .account_ids
            .iter()
            .any(|selected_id| selected_id == &account_id)
    {
        return Err("置顶账号不在当前 API Key 的自定义账号池中".to_string());
    }

    let api_key = &mut collection.api_keys[index];
    let mut priority_account_ids = normalize_account_id_list(api_key.priority_account_ids.clone());
    priority_account_ids.retain(|priority_account_id| priority_account_id != &account_id);
    if pinned {
        priority_account_ids.insert(0, account_id);
    }
    api_key.priority_account_ids = priority_account_ids;
    api_key.preferred_account_id = None;
    api_key.updated_at = now_ms();
    collection.updated_at = now_ms();
    save_collection_to_disk(&collection)?;
    if collection.gateway_mode == CodexLocalAccessGatewayMode::Sidecar {
        let base_dir = local_access_sidecar_dir()?;
        std::fs::create_dir_all(&base_dir)
            .map_err(|error| format!("创建 API 服务 sidecar 目录失败: {}", error))?;
        write_sidecar_api_key_priority_state_in_dir(&collection, &base_dir)?;
    }
    {
        let mut runtime = gateway_runtime().lock().await;
        sync_runtime_collection(&mut runtime, collection);
    }
    snapshot_state().await
}

pub async fn update_local_access_api_key(
    api_key_id: String, label: Option<String>, enabled: Option<bool>, model_prefix: Option<String>,
    allowed_models: Option<Vec<String>>, excluded_models: Option<Vec<String>>, token_limit: Option<u64>,
    account_ids: Option<Vec<String>>, inherit_account_pool: Option<bool>,
) -> Result<CodexLocalAccessState, String> {
    update_local_access_api_key_with_budget(api_key_id, label, enabled, model_prefix, allowed_models,
        excluded_models, token_limit, account_ids, inherit_account_pool, None, None, None).await
}

pub async fn update_local_access_api_key_with_budget(
    api_key_id: String,
    label: Option<String>,
    enabled: Option<bool>,
    model_prefix: Option<String>,
    allowed_models: Option<Vec<String>>,
    excluded_models: Option<Vec<String>>,
    token_limit: Option<u64>,
    account_ids: Option<Vec<String>>,
    inherit_account_pool: Option<bool>,
    budget: Option<CodexApiKeyBudget>,
    max_reasoning_effort: Option<String>,
    switch_notice_mode: Option<String>,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;
    let (maybe_collection, historical_token_used) = {
        let runtime = gateway_runtime().lock().await;
        let historical_token_used = runtime
            .stats
            .api_keys
            .iter()
            .find(|item| item.api_key_id == api_key_id.trim())
            .map(|item| item.usage.total_tokens)
            .unwrap_or_default();
        (runtime.collection.clone(), historical_token_used)
    };
    let Some(mut collection) = maybe_collection else {
        return Err("本地接入集合尚未创建".to_string());
    };
    normalize_collection_api_keys(&mut collection);
    let api_key_id = api_key_id.trim();
    let Some(index) = collection
        .api_keys
        .iter()
        .position(|item| item.id == api_key_id)
    else {
        return Err("API Key 不存在".to_string());
    };
    if let Some(budget) = budget {
        validate_key_budget(&budget)?;
        collection.api_keys[index].budget = budget;
    }
    if model_prefix.is_some() {
        collection.api_keys[index].model_prefix = normalize_model_prefix_value(model_prefix);
    }
    if let Some(allowed_models) = allowed_models {
        collection.api_keys[index].allowed_models = normalize_model_rule_list(allowed_models);
    }
    if let Some(excluded_models) = excluded_models {
        collection.api_keys[index].excluded_models = normalize_model_rule_list(excluded_models);
    }
    if let Some(mode) = switch_notice_mode {
        collection.api_keys[index].switch_notice_mode = match mode.as_str() {
            "inherit" => None,
            _ => Some(serde_json::from_value(serde_json::Value::String(mode))
                .map_err(|e| e.to_string())?),
        };
    }
    if let Some(value) = max_reasoning_effort {
        collection.api_keys[index].max_reasoning_effort = if value.is_empty() {
            None
        } else {
            Some(crate::models::codex_local_access::CodexReasoningLevel::parse(&value)
                .ok_or("Unsupported maximum reasoning effort")?)
        };
    }
    if let Some(token_limit) = token_limit {
        if token_limit > 0 && collection.api_keys[index].token_limit.is_none() {
            collection.api_keys[index].token_used = collection.api_keys[index]
                .token_used
                .max(historical_token_used);
        }
        collection.api_keys[index].token_limit = (token_limit > 0).then_some(token_limit);
    }
    apply_local_access_key_settings(
        &mut collection, index, label, enabled, account_ids, inherit_account_pool,
    )?;
    save_collection_to_disk(&collection)?;
    {
        let mut runtime = gateway_runtime().lock().await;
        sync_runtime_collection(&mut runtime, collection);
    }
    ensure_gateway_matches_runtime().await?;
    snapshot_state().await
}

fn apply_local_access_key_settings(
    collection: &mut CodexLocalAccessCollection,
    index: usize,
    label: Option<String>,
    enabled: Option<bool>,
    account_ids: Option<Vec<String>>,
    inherit_account_pool: Option<bool>,
) -> Result<(), String> {
    let account_ids = account_ids.map(normalize_account_id_list);
    validate_api_key_account_scope_update(
        collection, &collection.api_keys[index], account_ids.as_deref(), inherit_account_pool,
    )?;
    let key = &mut collection.api_keys[index];
    if let Some(label) = label {
        key.label = normalize_api_key_label(Some(&label), "API Key");
    }
    if let Some(enabled) = enabled {
        key.enabled = enabled;
    }
    let inherit = inherit_account_pool.or_else(|| account_ids.as_ref().map(Vec::is_empty));
    let scope_changed = account_ids.as_ref().is_some_and(|ids| ids != &key.account_ids)
        || inherit.is_some_and(|value| value != api_key_inherits_account_pool(key));
    if let Some(ids) = account_ids {
        key.account_ids = ids;
    }
    if let Some(inherit) = inherit {
        key.inherit_account_pool = Some(inherit);
    }
    key.updated_at = now_ms();
    normalize_collection_api_keys(collection);
    // Unrelated key edits (especially revocation) must work even if the account index is unreadable.
    if scope_changed {
        sanitize_collection(collection)?;
    }
    collection.updated_at = now_ms();
    Ok(())
}

#[cfg(test)]
mod api_service_key_tests {
    use super::*;
    use native_contract::Host;

    fn fixture() -> CodexLocalAccessCollection {
        serde_json::from_value(json!({
            "enabled": true, "port": 1455, "apiKey": "fixture-key",
            "accountIds": ["workbuddy-oauth:wb"], "createdAt": 1, "updatedAt": 1,
            "apiKeys": [{"id": "fixture", "label": "Local", "key": "fixture-key",
                         "inheritAccountPool": false, "accountIds": ["workbuddy-oauth:wb"]}]
        })).unwrap()
    }

    #[tokio::test]
    async fn api_service_key_last_disabled_survives_reload_and_can_resume() {
        let mut collection = fixture();
        apply_local_access_key_settings(&mut collection, 0, None, Some(false), None, None).unwrap();
        let mut restored: CodexLocalAccessCollection =
            serde_json::from_value(serde_json::to_value(collection).unwrap()).unwrap();
        normalize_collection_api_keys(&mut restored);
        assert_eq!(restored.api_keys.len(), 1);
        assert!(!restored.api_keys[0].enabled);
        let token = restored.api_key.clone();
        assert_eq!(token, "fixture-key");
        assert!(resolve_collection_api_key(&restored, &token).is_none());
        assert!(injection_account_ids_for_bearer(&restored, &token).is_none());
        assert!(sidecar_api_key_manifest_values(&restored).is_empty());
        let host = NativeHostBridge::for_collection(restored.clone());
        assert_eq!(host.authorize(&token).await.unwrap_err().status, 401);
        // A disabled client can still read its own status, never run a model.
        let caller = host.authorize_management(&token).await.unwrap();
        assert_eq!(caller.id, "fixture");
        assert_eq!(native_caller_key(&restored, &caller).unwrap_err().status, 401);
        apply_local_access_key_settings(&mut restored, 0, None, Some(true), None, None).unwrap();
        assert_eq!(
            resolve_collection_api_key(&restored, &token).unwrap().account_ids,
            ["workbuddy-oauth:wb"]
        );
        let host = NativeHostBridge::for_collection(restored);
        assert_eq!(host.authorize(&token).await.unwrap().id, "fixture");
    }

    #[test]
    fn api_service_key_metadata_edits_leave_account_settings_untouched() {
        let mut collection = fixture();
        collection.api_keys.push(build_local_access_api_key(Some("Other")));
        let other = collection.api_keys[1].key.clone();
        // A full account cleanup would prune this unrelated pending image mapping.
        collection.image_generation_account_models.insert("unavailable".into(), "model".into());
        apply_local_access_key_settings(
            &mut collection, 0, Some("Renamed".into()), Some(false),
            Some(vec!["workbuddy-oauth:wb".into()]), Some(false),
        ).unwrap();
        assert_eq!(collection.api_keys[0].label, "Renamed");
        assert!(!collection.api_keys[0].enabled);
        assert_eq!(collection.api_keys[0].account_ids, ["workbuddy-oauth:wb"]);
        assert_eq!(collection.image_generation_account_models["unavailable"], "model");
        assert_eq!(collection.api_key, other);
    }

    #[test]
    fn api_service_key_legacy_primary_requires_an_empty_key_list() {
        let mut collection = fixture();
        collection.api_key = "old-key".into();
        assert!(resolve_collection_api_key(&collection, "old-key").is_none());
        assert!(!legacy_api_key_is_active(&collection));
        collection.api_keys.clear();
        assert!(legacy_api_key_is_active(&collection));
        assert_eq!(resolve_collection_api_key(&collection, "old-key").unwrap().id, "legacy");
    }
}

pub async fn rotate_local_access_named_api_key(
    api_key_id: String,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;
    let maybe_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };
    let Some(mut collection) = maybe_collection else {
        return Err("本地接入集合尚未创建".to_string());
    };
    normalize_collection_api_keys(&mut collection);
    let api_key_id = api_key_id.trim();
    let Some(api_key) = collection
        .api_keys
        .iter_mut()
        .find(|item| item.id == api_key_id)
    else {
        return Err("API Key 不存在".to_string());
    };
    ensure_local_access_api_key_rotation_allowed(api_key)?;
    api_key.key = generate_local_api_key();
    api_key.updated_at = now_ms();
    api_key.last_used_at = None;
    normalize_collection_api_keys(&mut collection);
    collection.updated_at = now_ms();
    save_collection_to_disk(&collection)?;
    {
        let mut runtime = gateway_runtime().lock().await;
        sync_runtime_collection(&mut runtime, collection);
    }
    ensure_gateway_matches_runtime().await?;
    snapshot_state().await
}

pub async fn delete_local_access_api_key(
    api_key_id: String,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;
    let maybe_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };
    let Some(mut collection) = maybe_collection else {
        return Err("本地接入集合尚未创建".to_string());
    };
    normalize_collection_api_keys(&mut collection);
    if collection.api_keys.len() <= 1 {
        return Err("至少保留一个 API Key".to_string());
    }
    let api_key_id = api_key_id.trim();
    let before_len = collection.api_keys.len();
    collection.api_keys.retain(|item| item.id != api_key_id);
    if collection.api_keys.len() == before_len {
        return Err("API Key 不存在".to_string());
    }
    normalize_collection_api_keys(&mut collection);
    collection.updated_at = now_ms();
    save_collection_to_disk(&collection)?;
    {
        let mut runtime = gateway_runtime().lock().await;
        sync_runtime_collection(&mut runtime, collection);
    }
    ensure_gateway_matches_runtime().await?;
    snapshot_state().await
}

pub async fn update_local_access_bound_oauth_account(
    bound_oauth_account_id: Option<String>,
    bound_oauth_quota_reserve: Option<CodexLocalAccessQuotaReserve>,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;

    let maybe_collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    };

    let Some(mut collection) = maybe_collection else {
        return Err("本地接入集合尚未创建".to_string());
    };
    let previous_collection = collection.clone();

    let normalized_bound_id = normalize_optional_account_ref(bound_oauth_account_id.as_deref());
    let has_bound_oauth = normalized_bound_id.is_some();
    let bound_oauth_quota_reserve =
        validate_bound_oauth_quota_reserve(bound_oauth_quota_reserve, has_bound_oauth)?;
    if let Some(bound_id) = normalized_bound_id {
        let bound_account = validate_local_access_bound_oauth_account(&bound_id)?;
        // API Service 绑定动作复用客户端启动的 OAuth 预检：仅在 access_token
        // 不可用时使用 refresh_token 换取最新链，刷新失败则由统一错误协议进入重新授权流程。
        let bound_account =
            match codex_account::prepare_account_for_instance_launch_preflight(&bound_account.id)
                .await
            {
                Ok(account) => account,
                Err(error) => {
                    return Err(codex_account::format_account_switch_error(&bound_id, error));
                }
            };
        collection.bound_oauth_account_id = Some(bound_account.id);
        collection.bound_oauth_quota_reserve = bound_oauth_quota_reserve;
    } else {
        collection.bound_oauth_account_id = None;
        collection.bound_oauth_quota_reserve = None;
    }
    // 绑定 OAuth：改前逻辑，默认全开生图，不启用本地网关 ImagesOnly 绕路。
    collection.image_generation_mode = CodexLocalAccessImageGenerationMode::Enabled;
    collection.updated_at = now_ms();
    save_collection_to_disk(&collection)?;
    let bound_account_id_for_quota_reserve = collection.bound_oauth_account_id.clone();
    let next_collection = collection.clone();

    {
        let mut runtime = gateway_runtime().lock().await;
        sync_runtime_collection(&mut runtime, collection);
        if let Some(bound_account_id) = bound_account_id_for_quota_reserve.as_deref() {
            runtime.prepared_accounts.remove(bound_account_id);
        }
    }

    ensure_gateway_matches_runtime().await?;
    refresh_owned_takeovers_after_explicit_oauth_binding(
        collect_local_access_profile_takeover_dirs(),
        &previous_collection,
        &next_collection,
    )
    .await?;
    let state = snapshot_state().await?;
    crate::modules::t3code_provider_bindings::schedule_codex_proxy_sync();
    Ok(state)
}

pub async fn clear_local_access_stats() -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;
    let identity_store = {
        let runtime = gateway_runtime().lock().await;
        runtime
            .native_handle
            .as_ref()
            .map(native_api::Handle::identity_store)
    };
    let identity_path = native_global_identity_path().ok();
    tauri::async_runtime::spawn_blocking(move || {
        clear_local_access_usage_events_db()?;
        let compact_result = if let Some(store) = identity_store {
            store.clear_archived_history_and_compact().map(Some)
        } else if let Some(path) = identity_path {
            native_api::identity::IdentityStore::compact_path_if_exists(&path)
        } else {
            Ok(None)
        };
        match compact_result {
            Ok(Some(report)) => {
                logger::log_info(&format!(
                    "[API服务] 清空统计并压缩 identity.sqlite 完成: history={}, partial={}, checkpoints={}, items={}, vacuumed={}",
                    report.deleted_history_rows,
                    report.deleted_partial_rows,
                    report.deleted_checkpoint_rows,
                    report.deleted_item_rows,
                    report.vacuumed,
                ));
            }
            Ok(None) => {}
            Err(error) => {
                logger::log_warn(&format!(
                    "[API服务] 压缩 identity.sqlite 失败（已清空统计日志）: {error}"
                ));
            }
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|error| format!("清空 API 服务请求日志任务失败: {error}"))??;

    let cleared = empty_stats_snapshot();
    {
        let mut runtime = gateway_runtime().lock().await;
        runtime.stats = cleared;
        runtime.stats_snapshot_pending = false;
        runtime.stats_dirty = true;
        runtime.stats_revision = runtime.stats_revision.wrapping_add(1);
    }
    schedule_stats_flush_if_needed().await;

    snapshot_state().await
}

#[derive(Default)]
struct UpdateGatewayRecovery {
    main: bool,
    instance_keys: HashSet<String>,
}

static UPDATE_GATEWAY_RECOVERY: std::sync::LazyLock<TokioMutex<UpdateGatewayRecovery>> =
    std::sync::LazyLock::new(|| TokioMutex::new(UpdateGatewayRecovery::default()));

pub async fn prepare_local_access_gateway_for_restart() -> Result<CodexLocalAccessState, String> {
    let mut recovery = UPDATE_GATEWAY_RECOVERY.lock().await;
    ensure_runtime_loaded_without_start().await?;
    stop_all_sidecar_processes_for_app_shutdown(Some(&mut recovery)).await?;

    drop(recovery);
    snapshot_state_without_gateway_reload().await
}

pub async fn resume_local_access_after_failed_update() -> Result<(), String> {
    let mut pending = UPDATE_GATEWAY_RECOVERY.lock().await;
    let recovery = std::mem::take(&mut *pending);
    let mut errors = Vec::new();
    if recovery.main {
        if let Err(error) = ensure_gateway_matches_runtime().await {
            errors.push(format!("恢复 API 服务失败: {error}"));
        }
    }
    if !recovery.instance_keys.is_empty() {
        let processes = process::collect_codex_process_entries();
        if let Err(error) =
            restore_instance_gateways_after_failed_update(&recovery.instance_keys, &processes).await
        {
            errors.push(error);
        }
    }
    if recovery.main || !recovery.instance_keys.is_empty() {
        emit_local_access_state_updated();
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

/// 仅重启当前 API 服务 Sidecar，保留账号集合、API Key 和持久化配置。
/// Sidecar 进程内的连接、会话和调度临时状态会随进程退出而清理。
pub async fn restart_local_access_sidecar() -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;

    let collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    }
    .ok_or_else(|| "API 服务集合尚未创建".to_string())?;

    if !local_access_gateway_should_run(&collection) {
        return Err("API 服务当前未启用，无法重启 Sidecar".to_string());
    }

    logger::log_codex_api_info("[CodexLocalAccess] 执行 API 服务 Sidecar 兜底重启");
    stop_gateway().await;
    ensure_gateway_matches_runtime().await?;
    snapshot_state().await
}

pub async fn kill_local_access_port_processes() -> Result<CodexLocalAccessPortCleanupResult, String> {
    ensure_runtime_loaded_without_start().await?;
    let lifecycle = gateway_lifecycle_lock().lock().await;
    let collection = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.clone()
    }
    .ok_or_else(|| "API 服务集合尚未创建".to_string())?;

    {
        let _stop_request = GatewayStopRequestGuard::begin();
        advance_gateway_lifecycle_generation();
        stop_gateway_locked_checked("explicit_port_cleanup").await.1?;
    }
    let config_path = sidecar_config_path(&local_access_sidecar_dir()?);
    let killed_count =
        cleanup_managed_sidecar_port_processes(collection.port, config_path).await?? as u32;
    if local_access_gateway_should_run(&collection) {
        ensure_gateway_matches_runtime_once_locked().await?;
    } else {
        wait_for_gateway_port_release(bind_host_for_collection(&collection), collection.port).await?;
    }
    drop(lifecycle);

    let state = snapshot_state().await?;
    Ok(CodexLocalAccessPortCleanupResult {
        killed_count,
        state,
    })
}

pub async fn change_random_local_access_port() -> Result<CodexLocalAccessState, String> {
    update_gateway_endpoint(EndpointChange::Random).await
}

pub async fn update_local_access_port(port: u16) -> Result<CodexLocalAccessState, String> {
    update_gateway_endpoint(EndpointChange::Port(port)).await
}

#[derive(Clone, Copy)]
enum EndpointChange {
    Port(u16),
    Scope(CodexLocalAccessScope),
    Random,
}

// Only touch endpoint fields, including on rollback. Another settings command
// may have updated the pool or key usage while the listener was being replaced.
async fn publish_gateway_endpoint(port: u16, scope: CodexLocalAccessScope) -> Result<(), String> {
    let updated = now_ms();
    tokio::task::spawn_blocking(move || {
        update_string_atomic(&local_access_file_path()?, |current| {
            let mut value: Value = serde_json::from_str(current.ok_or("本地接入集合尚未创建")?)
                .map_err(|error| error.to_string())?;
            let object = value.as_object_mut().ok_or("本地接入集合尚未创建")?;
            object.insert("port".into(), json!(port));
            object.insert("accessScope".into(), json!(scope));
            object.insert("updatedAt".into(), json!(updated));
            serde_json::to_string_pretty(&value).map_err(|error| error.to_string())
        })
    }).await.map_err(|error| error.to_string())??;
    let mut runtime = gateway_runtime().lock().await;
    let current = runtime.collection.as_mut().ok_or("本地接入集合尚未创建")?;
    current.port = port;
    current.access_scope = scope;
    current.updated_at = current.updated_at.max(updated);
    Ok(())
}

fn endpoint_change_needed(
    saved: (u16, CodexLocalAccessScope),
    live: Option<(u16, CodexLocalAccessScope)>,
    requested: (u16, CodexLocalAccessScope),
    should_run: bool,
    busy: bool,
) -> Result<bool, String> {
    if saved == requested && (!should_run || live == Some(requested)) {
        return Ok(false);
    }
    if busy && live != Some(requested) {
        return Err("NATIVE_API_BUSY".into());
    }
    Ok(true)
}

async fn update_gateway_endpoint(change: EndpointChange) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;
    let lifecycle = gateway_lifecycle_lock().lock().await;
    let (saved, live, should_run, busy) = {
        let runtime = gateway_runtime().lock().await;
        let current = runtime.collection.as_ref().ok_or("本地接入集合尚未创建")?;
        let handle = runtime.native_handle.as_ref().filter(|h| !h.is_finished());
        let live = handle.map(|h| (h.addr.port(), if h.addr.ip().is_loopback() {
            CodexLocalAccessScope::Localhost
        } else {
            CodexLocalAccessScope::Lan
        }));
        ((current.port, current.access_scope), live, local_access_gateway_should_run(current),
            handle.is_some_and(|h| h.active_requests() > 0))
    };
    let previous = live.unwrap_or(saved);
    let (port, scope) = match change {
        EndpointChange::Port(port) => (port, saved.1),
        EndpointChange::Scope(scope) => (saved.0, scope),
        EndpointChange::Random => (
            allocate_random_local_port_excluding(bind_host_for_access_scope(saved.1), Some(previous.0))?,
            saved.1,
        ),
    };
    // A previous failed change can have the desired address on disk but an
    // older listener. Only skip a retry when the actual endpoint agrees.
    if !endpoint_change_needed(saved, live, (port, scope), should_run, busy)? {
        drop(lifecycle);
        return snapshot_state().await;
    }
    if matches!(change, EndpointChange::Port(_)) {
        ensure_local_port_available(bind_host_for_access_scope(scope), port, Some(previous.0))?;
    }
    publish_gateway_endpoint(port, scope).await?;
    // pause_if_idle checks again under the lifecycle lock in case a request
    // started during persistence. Never stop that request to force a reload.
    let applied = match change {
        // Scope changes keep the existing bind-conflict recovery. A user-entered
        // port must either bind exactly or leave the previous listener usable.
        EndpointChange::Scope(_) => ensure_gateway_matches_runtime_locked().await,
        _ => ensure_gateway_matches_runtime_once_locked().await,
    };
    if let Err(error) = applied {
        publish_gateway_endpoint(previous.0, previous.1).await.map_err(|restore| format!("{error}; {restore}"))?;
        if live.is_some() && !gateway_runtime().lock().await.running {
            ensure_gateway_matches_runtime_once_locked().await.map_err(|restore| format!("{error}; {restore}"))?;
        }
        return Err(error);
    }
    drop(lifecycle);
    emit_local_access_state_updated();
    if matches!(change, EndpointChange::Random) {
        ensure_local_access_profile_takeovers_from_runtime().await?;
    } else if let Some(current) = gateway_runtime().lock().await.collection.as_ref() {
        if current.enabled && current.port != previous.0 {
            schedule_owned_port_sync(previous.0);
        }
    }
    snapshot_state().await
}

fn local_access_enable_transition_lock() -> &'static TokioMutex<()> {
    static LOCK: std::sync::OnceLock<TokioMutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| TokioMutex::new(()))
}

fn finish_local_access_disable(
    gateway_result: Result<(), String>,
    restore_profiles: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let restore_result = restore_profiles();
    match (gateway_result, restore_result) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(stop_error), Ok(())) => Err(stop_error),
        (Ok(()), Err(restore_error)) => Err(restore_error),
        (Err(stop_error), Err(restore_error)) => Err(format!(
            "{}; 恢复 Codex 配置时也失败: {}",
            stop_error, restore_error
        )),
    }
}

pub(crate) async fn check_active_acp_runtimes() {
    let runtime = gateway_runtime().lock().await;
    let Some(collection) = runtime.collection.as_ref().filter(|c| c.enabled) else { return };
    for platform in [AcpLaunchPlatform::Workbuddy, AcpLaunchPlatform::Antigravity] {
        if collection.account_ids.iter().any(|id| {
            id.starts_with(platform.source_prefix()) && !service_account_paused(collection, id)
        }) {
            native_api::acp_runtime::check_on_launch(platform);
        }
    }
}

pub async fn set_local_access_enabled(enabled: bool) -> Result<CodexLocalAccessState, String> {
    // Concurrent entry points must not duplicate file restoration or overwrite a newer toggle.
    let _transition_guard = local_access_enable_transition_lock()
        .try_lock()
        .map_err(|_| "API 服务正在启停，请稍后重试".to_string())?;
    let mut result = async {
        if enabled {
            advance_gateway_lifecycle_generation();
            ensure_runtime_loaded_without_start_with_profile_restore(false).await?;
            ensure_bound_oauth_quota_monitor_started();
        } else {
            ensure_runtime_loaded_without_start().await?;
        }

        let maybe_collection = {
            let runtime = gateway_runtime().lock().await;
            runtime.collection.clone()
        };

        let Some(mut collection) = maybe_collection else {
            return Err("本地接入集合尚未创建".to_string());
        };

        collection.enabled = enabled;
        collection.updated_at = now_ms();
        let persisted = collection.clone();
        tauri::async_runtime::spawn_blocking(move || save_collection_to_disk(&persisted))
            .await
            .map_err(|error| format!("保存 API 服务配置失败: {error}"))??;
        let next_collection = collection.clone();

        {
            let mut runtime = gateway_runtime().lock().await;
            sync_runtime_collection(&mut runtime, collection);
        }

        if enabled {
            ensure_gateway_matches_runtime().await?;
            check_active_acp_runtimes().await;
            schedule_service_profile_maintenance(None);
            trigger_bound_oauth_quota_refresh_in_background(
                "API service quota monitor", BOUND_OAUTH_QUOTA_RESERVE_REFRESH_INTERVAL,
            );
            snapshot_state().await
        } else {
            let gateway_result = stop_gateway_and_wait_for_release(
                bind_host_for_collection(&next_collection),
                next_collection.port,
            )
            .await;
            let generation = current_gateway_lifecycle_generation();
            let restore_deadline = Instant::now() + Duration::from_secs(30);
            let restore_worker = tauri::async_runtime::spawn_blocking(move || {
                restore_takeover_profiles_after_disable_with_projects(&next_collection, || {
                    if Instant::now() >= restore_deadline
                        || gateway_lifecycle_generation_changed(generation)
                    {
                        return Err("恢复客户端配置已超时或被新的启停操作替代，请重试".to_string());
                    }
                    Ok(())
                }, true)
            });
            let restore_result = match timeout(Duration::from_secs(30), restore_worker).await {
                Ok(result) => result
                    .map_err(|error| format!("恢复客户端配置失败: {error}"))
                    .and_then(|result| result),
                Err(_) => Err("恢复客户端配置超时，请重试".to_string()),
            };
            let project_state_deferred = restore_result.as_ref().copied().unwrap_or(false);
            finish_local_access_disable(gateway_result, || restore_result.map(|_| ()))?;
            let mut state = snapshot_state_without_gateway_reload().await?;
            state.project_state_deferred = project_state_deferred;
            Ok(state)
        }
    }
    .await;

    let mut runtime = gateway_runtime().lock().await;
    match &mut result {
        Ok(state) => {
            runtime.last_error = None;
            state.last_error = None;
        }
        Err(error) => runtime.last_error = Some(error.clone()),
    }
    drop(runtime);
    emit_local_access_state_updated();
    if result.is_ok() {
        crate::modules::t3code_provider_bindings::schedule_codex_proxy_sync();
    }
    result
}

pub async fn restore_local_access_gateway() {
    if let Err(err) = ensure_runtime_loaded_for_app_startup().await {
        let mut runtime = gateway_runtime().lock().await;
        runtime.last_error = Some(err.clone());
        logger::log_codex_api_warn(&format!("[CodexLocalAccess] 初始化失败: {}", err));
    } else {
        wsl::resume_pending();
        schedule_monthly_token_alert_check();
        crate::modules::t3code_provider_bindings::schedule_codex_proxy_sync();
    }
}

// Upgrade cleanup only: retired Go processes can be stopped, never started.
#[cfg(target_os = "windows")]
fn retired_sidecar_binary_file_names() -> Vec<String> {
    let target = env!("COCKPIT_RUST_TARGET");
    if cfg!(target_os = "windows") {
        vec![
            format!("{CODEX_LOCAL_ACCESS_SIDECAR_BIN_NAME}.exe"),
            format!("{CODEX_LOCAL_ACCESS_SIDECAR_BIN_NAME}-{target}.exe"),
        ]
    } else {
        vec![
            CODEX_LOCAL_ACCESS_SIDECAR_BIN_NAME.to_string(),
            format!("{CODEX_LOCAL_ACCESS_SIDECAR_BIN_NAME}-{target}"),
        ]
    }
}

#[cfg(target_os = "windows")]
fn push_retired_sidecar_binary_candidates(candidates: &mut Vec<PathBuf>, dir: &Path) {
    for name in retired_sidecar_binary_file_names() {
        let path = dir.join(name);
        if !candidates.iter().any(|candidate| candidate == &path) {
            candidates.push(path);
        }
    }
}

#[cfg(target_os = "windows")]
fn retired_sidecar_binary_candidates() -> Result<Vec<PathBuf>, String> {
    let exe = std::env::current_exe().map_err(|e| format!("读取当前程序路径失败: {}", e))?;
    let parent = exe
        .parent()
        .ok_or_else(|| format!("当前程序路径缺少父目录: {}", exe.display()))?;
    let mut candidates = Vec::new();
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let dev_sidecar_dir = manifest_dir.join("../sidecars/cockpit-cliproxy/bin");

    if cfg!(debug_assertions) {
        push_retired_sidecar_binary_candidates(&mut candidates, &dev_sidecar_dir);
    }
    push_retired_sidecar_binary_candidates(&mut candidates, parent);
    if let Some(contents_dir) = parent.parent() {
        push_retired_sidecar_binary_candidates(&mut candidates, &contents_dir.join("Resources"));
    }
    if !cfg!(debug_assertions) {
        push_retired_sidecar_binary_candidates(&mut candidates, &dev_sidecar_dir);
    }
    Ok(candidates)
}

#[cfg(target_os = "windows")]
fn close_installed_sidecar_processes_by_path(timeout_secs: u64) -> Result<usize, String> {
    let candidates = retired_sidecar_binary_candidates()?
        .into_iter()
        .filter(|path| path.exists())
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        return Ok(0);
    }
    let closed = process::close_processes_by_exact_exe_paths(&candidates, timeout_secs)?;
    if closed > 0 {
        logger::log_codex_api_info(&format!(
            "[CodexLocalAccess][sidecar] Windows 更新前已关闭安装目录 sidecar 残留进程: count={}",
            closed
        ));
    }
    Ok(closed)
}

async fn stop_all_sidecar_processes_for_app_shutdown(
    mut update_recovery: Option<&mut UpdateGatewayRecovery>,
) -> Result<(), String> {
    let mut errors = Vec::new();
    #[cfg(target_os = "windows")]
    let preserve_running_mixed_gateway = has_running_persisted_mixed_model_gateway();

    if let Some(recovery) = update_recovery.as_deref_mut() {
        recovery.main |= GATEWAY_PREPARING.load(Ordering::SeqCst);
    }
    let stopped_endpoint = stop_gateway().await;
    if let Some(endpoint) = stopped_endpoint {
        if let Some(recovery) = update_recovery.as_deref_mut() {
            recovery.main = true;
        }
        if let Err(error) = wait_for_gateway_port_release(&endpoint.bind_host, endpoint.port).await
        {
            errors.push(format!("等待 API 服务 sidecar 释放端口失败: {}", error));
        }
    }

    let provider_endpoints = stop_all_provider_gateways_for_app_shutdown(
        update_recovery.map(|recovery| &mut recovery.instance_keys),
    ).await;
    for endpoint in provider_endpoints {
        if let Err(error) = wait_for_gateway_port_release(&endpoint.bind_host, endpoint.port).await
        {
            errors.push(format!(
                "等待 provider gateway sidecar 释放端口失败: bind={}:{} error={}",
                endpoint.bind_host, endpoint.port, error
            ));
        }
    }

    #[cfg(target_os = "windows")]
    {
        if !preserve_running_mixed_gateway {
            if let Err(error) = close_installed_sidecar_processes_by_path(5) {
                errors.push(format!("关闭安装目录 sidecar 残留进程失败: {}", error));
            }
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

pub async fn shutdown_local_access_gateway_for_app_exit() {
    if let Err(error) = stop_all_sidecar_processes_for_app_shutdown(None).await {
        logger::log_codex_api_warn(&format!(
            "[CodexLocalAccess] 应用退出时关闭 sidecar 失败: {}",
            error
        ));
    }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|index| index + 4)
}
