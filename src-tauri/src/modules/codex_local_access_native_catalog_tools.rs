// The API pool may refine the credential default for a particular upstream
// model. This never grants hosted search, private transport, or model access.
fn responses_tool_declaration(
    collection: &CodexLocalAccessCollection,
    account: &CodexAccount,
    upstream: &str,
) -> (Option<native_contract::ResponsesSearch>, bool) {
    use native_contract::ResponsesSearch::{Disabled, FunctionFallback, Native};
    if !account.is_api_key_auth()
        || native_is_chatgpt_plan_account(account)
        || provider_gateway_wire_api_for_account(account) != "responses"
        || codex_account::is_grok_upstream_provider(account)
        || crate::modules::codex_remote_service::is_known_account(account)
    {
        return (None, false);
    }
    let declared = |id| native_capability_support(collection, account, upstream, id)
        .map(|value| value == CodexLocalAccessCapabilitySupport::Supported);
    let mode = account.api_responses_tools.as_deref();
    let code = declared("code_mode_only").unwrap_or(mode == Some("code_mode_only"));
    // Existing tool_search_client declarations are Chat adapter settings.
    // They must not opt a converted Responses route into native wire support.
    let search = declared("responses_tool_search")
        .or_else(|| (code || matches!(mode, Some("search" | "code_mode_only"))).then_some(true));
    if let Some(enabled) = search {
        return (Some(if enabled { Native } else { Disabled }), code && enabled);
    }
    // A Chat setting alone must not change a converted Responses route.
    // Outside verified defaults, require both client discovery and
    // ordinary functions to be explicitly supported on this account/model.
    let client = declared("tool_search_client");
    let function = declared("function");
    let bridge_default = upstream.eq_ignore_ascii_case("k3.2-flash")
        || (upstream.eq_ignore_ascii_case("k3.1-pro")
            && account.api_base_url.as_deref().is_some_and(|url| {
                url.trim().trim_end_matches('/') == "https://api.kimi.ai/coding/v1"
            }));
    let bridge = (client == Some(true) && function == Some(true))
        || (bridge_default && client != Some(false) && function != Some(false));
    if !bridge || collection.gateway_mode != CodexLocalAccessGatewayMode::Native
        || codex_account::is_official_deepseek_base_url(
            account.api_base_url.as_deref().unwrap_or_default(),
        )
        || official_catalog_model(&crate::modules::codex_model_catalog::snapshot(), upstream).is_some()
    {
        return (None, false);
    }
    (Some(FunctionFallback), false)
}

// Share routing-derived capabilities between /models and managed on-disk catalogs.
fn native_apply_catalog_route_contract(
    model: &mut Value,
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    plan: &NativeModelRoutePlan,
    accounts: &[CodexAccount],
    remote_templates: &HashMap<(String, String), Value>,
) {
    let requires_mapping = native_plan_requires_account_mapping(plan, accounts);
    let mut routed = false;
    let mut all_official = plan.gateway.is_none();
    let mut supports_lite = true;
    let mut code_compatible = true;
    // Empty public Responses catalogs are generic pass-through routes, not
    // evidence about an official model. Keep them routable, and still evaluate
    // them for relay-only pools and when their capability was declared.
    let official_primary = plan.automatic && plan.gateway.is_none()
        && accounts.iter().any(|a| !a.is_api_key_auth()
            && !native_is_chatgpt_plan_account(a)
            && (!requires_mapping || native_account_mapped_model(a, &plan.model).is_some())
            && native_model_visible(collection, key, plan, a));
    let mut search = None;
    for account in accounts {
        if (requires_mapping && native_account_mapped_model(account, &plan.model).is_none())
            || !native_model_visible(collection, key, plan, account)
        {
            continue;
        }
        let Some(upstream) = native_plan_account_model(plan, account) else {
            continue;
        };
        routed = true;
        let official = !account.is_api_key_auth() && !native_is_chatgpt_plan_account(account);
        all_official &= official;
        if official {
            supports_lite &= codex_protocol::codex_model_uses_responses_lite(&upstream);
        }
        let (policy, code) = responses_tool_declaration(collection, account, &upstream);
        let declared = policy.map(|mode| mode != native_contract::ResponsesSearch::Disabled);
        if official_primary && account.is_api_key_auth()
            && provider_gateway_wire_api_for_account(account) == "responses"
            && account.api_model_catalog.is_empty() && account.api_model_mappings.is_empty()
            && !native_is_chatgpt_plan_account(account)
            && !codex_account::is_grok_upstream_provider(account)
            && !crate::modules::codex_remote_service::is_known_account(account)
            && declared.is_none()
        {
            continue;
        }
        code_compatible &= official || code;
        // Any of these routes can be selected for the next turn. Never let the
        // first account's metadata mask an incompatible member of this key's pool.
        if search != Some(false) {
            if let Some(flag) = declared.or_else(|| native_route_tool_search(collection, plan, account, &upstream, remote_templates))
            {
                search = Some(flag);
            }
        }
    }
    if let Some(flag) = search {
        model["supports_search_tool"] = json!(flag);
        if flag && !all_official && model["tool_mode"].is_null() {
            model["tool_mode"] = json!("direct");
        }
    }
    if !routed || !all_official {
        codex_protocol::project_public_responses_model(model);
        if !routed || !code_compatible || search != Some(true) {
            return;
        }
    } else {
        model["use_responses_lite"] = json!(supports_lite);
    }
    // A managed profile may still contain the projection from a previous relay.
    if model["tool_mode"] == "direct"
        && model["slug"]
            .as_str()
            .and_then(codex_protocol::known_codex_model_template)
            .is_some_and(|template| template["tool_mode"] == "code_mode_only")
    {
        model["tool_mode"] = json!("code_mode_only");
    }
}

fn native_apply_catalog_tool_capabilities(
    model: &mut Value,
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    plan: &NativeModelRoutePlan,
    accounts: &[CodexAccount],
    remote_templates: &HashMap<(String, String), Value>,
) {
    native_apply_catalog_route_contract(model, collection, key, plan, accounts, remote_templates);
    if model["visibility"] != "hide" {
        model["multi_agent_version"] = json!("v2");
    }
}

fn provider_tool_search(base: &str, key: &str, protocol: &str, upstream: &str) -> Option<bool> {
    if crate::modules::codex_remote_service::is_known(base, key) {
        return None; // The remote Cockpit catalog carries its own negotiated flag.
    }
    match protocol {
        "anthropic" => Some(true),
        "chat_completions" | "responses" => Some(
            crate::modules::codex_provider_tool_search::supported(base, key, protocol, upstream),
        ),
        _ => Some(false),
    }
}

fn native_route_tool_search(
    collection: &CodexLocalAccessCollection,
    plan: &NativeModelRoutePlan,
    account: &CodexAccount,
    upstream: &str,
    remote_templates: &HashMap<(String, String), Value>,
) -> Option<bool> {
    if let Some(gateway) = plan.gateway.as_ref() {
        return provider_tool_search(
            &gateway.base_url,
            &gateway.api_key,
            gateway.wire_api.as_deref().unwrap_or("responses"),
            upstream,
        )
        .or_else(|| {
            remote_templates
                .get(&(account.id.clone(), upstream.to_owned()))
                .and_then(|row| row["supports_search_tool"].as_bool())
        });
    }
    if !account.is_api_key_auth()
        || native_is_chatgpt_plan_account(account)
        || codex_account::is_grok_upstream_provider(account)
    {
        let catalog = crate::modules::codex_model_catalog::snapshot();
        return official_catalog_model(&catalog, upstream)
            .and_then(|model| model["supports_search_tool"].as_bool());
    }
    if let Some(row) = remote_templates.get(&(account.id.clone(), upstream.to_owned())) {
        return row["supports_search_tool"].as_bool();
    }
    // Client tool search is converted to ordinary function calls on this
    // route. This never enables hosted search or changes Responses passthrough.
    if account.api_wire_api.as_deref() == Some("chat_completions")
        && collection.gateway_mode == CodexLocalAccessGatewayMode::Native
    {
        if let Some(declared) = native_capability_support(collection, account, upstream, "tool_search_client") {
            return Some(declared == CodexLocalAccessCapabilitySupport::Supported);
        }
        if collection.chat_client_tool_search {
            return Some(true);
        }
    }
    provider_tool_search(
        account.api_base_url.as_deref().unwrap_or_default(),
        account.openai_api_key.as_deref().unwrap_or_default(),
        account.api_wire_api.as_deref().unwrap_or("responses"),
        upstream,
    )
}

fn apply_provider_catalog_image_input(model: &mut Value, vision: bool) {
    model["input_modalities"] = if vision {
        json!(["text", "image"])
    } else {
        json!(["text"])
    };
    // Accepting image input does not imply support for Codex's original-detail flag.
    model["supports_image_detail_original"] = json!(false);
}

fn apply_catalog_audio_input(model: &mut Value, declared: Option<bool>) {
    let Some(audio) = declared else { return };
    if !model["input_modalities"].is_array() {
        model["input_modalities"] = json!(["text"]);
    }
    if let Some(inputs) = model["input_modalities"].as_array_mut() {
        inputs.retain(|input| input != "audio");
        if audio {
            inputs.push(json!("audio"));
        }
    }
}

// Pool overrides are more specific than the credential's default. This is
// catalog metadata only and never authorizes replaying an audio request.
fn native_catalog_audio_input(
    collection: &CodexLocalAccessCollection, account: &CodexAccount, upstream: &str,
) -> Option<bool> {
    native_capability_support(collection, account, upstream, "audio_input")
        .map(|support| support == CodexLocalAccessCapabilitySupport::Supported)
        .or_else(|| codex_account::provider_audio_input(account, upstream))
}

fn native_catalog_remote_templates(accounts: &[CodexAccount]) -> HashMap<(String, String), Value> {
    accounts
        .iter()
        .filter_map(|account| {
            remote_catalog_for_account(account).map(|catalog| (&account.id, catalog))
        })
        .flat_map(|(id, mut catalog)| {
            catalog["models"]
                .as_array_mut()
                .map(std::mem::take)
                .unwrap_or_default()
                .into_iter()
                .filter_map(move |entry| {
                    let slug = entry["slug"].as_str()?.to_owned();
                    Some(((id.clone(), slug), entry))
                })
        })
        .collect()
}

fn native_apply_oauth_mapping_metadata(
    model: &mut Value,
    account: &CodexAccount,
    requested: &str,
    upstream: &str,
) {
    if !native_is_oauth_authorization_account(account)
        || native_account_mapped_model(account, requested).is_none()
    {
        return;
    }
    let Some(template) = codex_protocol::known_codex_model_template(upstream) else { return };
    for field in [
        "input_modalities",
        "supports_image_detail_original",
        "context_window",
        "max_context_window",
        "auto_compact_token_limit",
        "supported_reasoning_levels",
        "default_reasoning_level",
    ] {
        if let Some(value) = template.get(field) {
            model[field] = value.clone();
        }
    }
}

fn native_apply_catalog_account_metadata(
    model: &mut Value,
    collection: &CodexLocalAccessCollection,
    account: &CodexAccount,
    requested: &str,
    upstream: &str,
) {
    if let (Some(Value::Object(template)), Some(entry)) = (
        bailian_token_plan_model_template(account, upstream),
        model.as_object_mut(),
    ) {
        entry.extend(template);
    }
    if account.is_api_key_auth() && codex_account::account_wire_api_is_responses(account) {
        apply_catalog_audio_input(model, native_catalog_audio_input(collection, account, upstream));
    }
    let windows = &account.api_model_context_windows;
    let lookup = |name: &str| windows.get(name).copied().or_else(|| {
        windows.iter().find_map(|(id, window)| id.eq_ignore_ascii_case(name).then_some(*window))
    }).filter(|window| *window > 0);
    let requested_window = if native_is_oauth_authorization_account(account) {
        lookup(requested)
    } else {
        None
    };
    let Some(window) = requested_window.or_else(|| lookup(upstream))
    else {
        return;
    };
    model["context_window"] = json!(window);
    model["max_context_window"] = json!(window);
    model["auto_compact_token_limit"] =
        json!(codex_protocol::derived_auto_compact_token_limit(window));
}

// Only an eligible official route can restore a previously downgraded
// official template. Explicit provider gateways own their own capabilities.
fn native_official_vision(plan: &NativeModelRoutePlan, account: &CodexAccount) -> bool {
    plan.automatic && !account.is_api_key_auth()
        && native_plan_account_model(plan, account)
            .and_then(|id| codex_protocol::known_codex_model_template(&id))
            .is_some_and(|template| template["input_modalities"].as_array()
                .is_some_and(|modes| modes.iter().any(|mode| mode == "image")))
}

fn native_restore_pool_inputs(
    model: &mut Value,
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    plan: &NativeModelRoutePlan,
    accounts: &[CodexAccount],
    remote_templates: &HashMap<(String, String), Value>,
) {
    if !plan.automatic {
        return;
    }
    let requires_mapping = native_plan_requires_account_mapping(plan, accounts);
    let mut original = model["supports_image_detail_original"] == true;
    let mut modes = model["input_modalities"].as_array().cloned().unwrap_or_else(|| vec![json!("text")]);
    let mut audio = false;
    let mut official_templates = HashMap::new();
    for account in accounts {
        if (requires_mapping && native_account_mapped_model(account, &plan.model).is_none())
            || !native_model_visible(collection, key, plan, account)
        {
            continue;
        }
        let Some(id) = native_plan_account_model(plan, account) else { continue };
        let declared = native_catalog_audio_input(collection, account, &id);
        let template = if account.is_api_key_auth() {
            remote_templates.get(&(account.id.clone(), id.clone()))
        } else {
            official_templates.entry(id).or_insert_with_key(|name| codex_protocol::known_codex_model_template(name)).as_ref()
        };
        let supports = |mode: &str| template.as_ref().and_then(|t| t["input_modalities"].as_array())
            .is_some_and(|items| items.iter().any(|v| v == mode));
        audio |= declared.unwrap_or_else(|| supports("audio"));
        if !account.is_api_key_auth() && supports("image") {
            if !modes.iter().any(|mode| mode == "image") { modes.push(json!("image")); }
            original |= template.as_ref().is_some_and(|t| t["supports_image_detail_original"] == true);
        }
        if original && audio { break; }
    }
    modes.retain(|mode| mode != "audio");
    if audio { modes.push(json!("audio")); }
    model["input_modalities"] = Value::Array(modes);
    model["supports_image_detail_original"] = json!(original);
}

fn native_apply_catalog_route_metadata(
    model: &mut Value,
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    plan: &NativeModelRoutePlan,
    accounts: &[CodexAccount],
    remote_templates: &HashMap<(String, String), Value>,
) {
    let Some(account) = native_catalog_model_account(collection, key, plan, accounts)
        .filter(|account| account.is_api_key_auth()
            || native_account_mapped_model(account, &plan.model).is_some())
    else {
        native_restore_pool_inputs(model, collection, key, plan, accounts, remote_templates);
        return;
    };
    let Some(upstream) = native_plan_account_model(plan, account) else {
        return;
    };
    if account.is_api_key_auth() {
        apply_provider_catalog_image_input(
            model,
            native_catalog_vision(collection, plan, account, &upstream),
        );
    }
    // Known remote services expose their own protocol-level capabilities, just
    // as they do in native_catalog. This uses the existing local metadata cache.
    native_apply_oauth_mapping_metadata(model, account, &plan.model, &upstream);
    if let Some(template) = remote_templates.get(&(account.id.clone(), upstream.clone())) {
        for field in [
            "input_modalities", "supports_image_detail_original", "context_window",
            "max_context_window", "auto_compact_token_limit",
        ] {
            if let Some(value) = template.get(field) {
                model[field] = value.clone();
            }
        }
    }
    native_apply_catalog_account_metadata(model, collection, account, &plan.model, &upstream);
    native_restore_pool_inputs(model, collection, key, plan, accounts, remote_templates);
}

fn native_apply_profile_catalog_capabilities(
    catalog: &mut Value,
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    accounts: &[CodexAccount],
) {
    let remote_templates = native_catalog_remote_templates(accounts);
    codex_protocol::project_public_responses_catalog(catalog);
    if let Some(models) = catalog.get_mut("models").and_then(Value::as_array_mut) {
        for model in models {
            let Some(slug) = model["slug"].as_str() else {
                continue;
            };
            let Ok(public) = native_model_for_key(collection, key, slug) else {
                continue;
            };
            let Ok(plan) = native_model_route_plan(collection, key, &public) else {
                continue;
            };
            native_apply_catalog_tool_capabilities(model, collection, key, &plan, accounts, &remote_templates);
            native_apply_catalog_route_metadata(
                model,
                collection,
                key,
                &plan,
                accounts,
                &remote_templates,
            );
        }
    }
    if !collection.antigravity_account_models.is_empty() || !collection.workbuddy_account_models.is_empty() {
        acp_windows::restore();
    }
    // A mixed gateway owns its namespaces, including names shared with ACP.
    if key.is_none_or(|key| key.model_routing.is_none()) {
        append_acp_pool_catalog(catalog, collection, key);
    }
}

fn profile_catalog_account_ids(
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
) -> Vec<String> {
    let mut ids = native_scoped_account_ids(collection, key);
    if let Some(routing) = key.and_then(|key| key.model_routing.as_ref()) {
        ids.extend(
            routing
                .routes
                .iter()
                .map(|route| route.provider_account_id.clone()),
        );
    }
    let mut seen = HashSet::new();
    ids.retain(|id| seen.insert(id.clone()));
    ids
}

fn retain_custom_profile_acp_models(
    catalog: &mut Value,
    key: Option<&CodexLocalAccessApiKey>,
    models: &[crate::models::codex::CodexExperimentalModelDefinition],
) {
    let allowed: HashSet<_> = models.iter().map(|model| model.model_id.to_ascii_lowercase()).collect();
    for (list, id_field) in [("models", "slug"), ("data", "id")] {
        if let Some(entries) = catalog[list].as_array_mut() {
            entries.retain(|entry| entry[id_field].as_str().is_none_or(|id|
                !is_acp_pool_model(id, key) || allowed.contains(&id.to_ascii_lowercase())));
        }
    }
}

fn attached_catalog_connection(doc: &Document) -> Option<(&str, &str)> {
    let provider = doc
        .get("model_providers")?
        .as_table()?
        .get(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID)?
        .as_table()?;
    Some((
        provider.get("base_url")?.as_str()?,
        provider.get("experimental_bearer_token")?.as_str()?,
    ))
}

/// Apply the actual key's route capabilities when the user saves model management
/// or the versioned catalog is rebuilt. Never borrow another profile/key's scope.
/// Runs in the existing blocking catalog writer, without starting a gateway.
pub(crate) fn apply_attached_catalog_route_capabilities(
    doc: &Document,
    catalog: &mut Value,
    custom_models: Option<&[crate::models::codex::CodexExperimentalModelDefinition]>,
) -> Result<(), String> {
    let provider_id = doc.get("model_provider").and_then(|item| item.as_str()).map(str::trim);
    if provider_id != Some(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID) {
        let openai_base_url_override = doc
            .get("openai_base_url")
            .and_then(|item| item.as_str())
            .is_some_and(|url| !url.trim().is_empty());
        if openai_base_url_override || provider_id.is_some_and(|id| !id.is_empty() && id != "openai") {
            codex_protocol::project_public_responses_catalog(catalog);
        }
        return Ok(());
    }
    // The active scoped route may establish support below. Without a matching
    // listener and key, do not inherit a private protocol from a model slug.
    codex_protocol::project_public_responses_catalog(catalog);
    let Some((base_url, token)) = attached_catalog_connection(doc) else {
        return Ok(());
    };
    let Some(content) = read_optional_profile_file(&local_access_file_path()?)? else {
        return Ok(());
    };
    let collection: CodexLocalAccessCollection =
        serde_json::from_str(&content).map_err(|error| error.to_string())?;
    if !profile_base_url_matches(Some(base_url), &build_collection_base_url(&collection)) {
        return Ok(());
    }
    let Some(resolved_key) = resolve_collection_api_key(&collection, token) else {
        return Ok(());
    };
    let key = collection
        .api_keys
        .iter()
        .find(|key| key.enabled && key.key == token.trim());
    let accounts = profile_catalog_account_ids(&collection, key)
        .iter()
        .filter_map(|id| codex_account::load_account(id))
        .collect::<Vec<_>>();
    if collection.gateway_mode == CodexLocalAccessGatewayMode::Native {
        for account in &accounts { crate::modules::codex_provider_tool_search::warm(account); }
        let remote_templates = native_catalog_remote_templates(&accounts);
        if let Some(models) = catalog["models"].as_array_mut() {
            for model in models {
                let Some(slug) = model["slug"].as_str() else {
                    continue;
                };
                let Ok(public) = native_model_for_key(&collection, key, slug) else {
                    continue;
                };
                let Ok(plan) = native_model_route_plan(&collection, key, &public) else {
                    continue;
                };
                native_apply_catalog_route_contract(model, &collection, key, &plan, &accounts, &remote_templates);
                native_apply_catalog_route_metadata(
                    model,
                    &collection,
                    key,
                    &plan,
                    &accounts,
                    &remote_templates,
                );
            }
        }
        if !collection.antigravity_account_models.is_empty() || !collection.workbuddy_account_models.is_empty() {
            acp_windows::restore();
        }
        append_acp_pool_catalog(catalog, &collection, key);
        if let Some(models) = custom_models {
            retain_custom_profile_acp_models(catalog, key, models);
        }
    } else {
        let capabilities =
            automatic_api_service_profile_extra_models(&collection, &resolved_key, &accounts)
                .into_iter()
                .map(|(model, vision)| (model.to_ascii_lowercase(), vision))
                .collect::<HashMap<_, _>>();
        if let Some(models) = catalog["models"].as_array_mut() {
            for model in models {
                if let Some(vision) = model["slug"]
                    .as_str()
                    .and_then(|id| capabilities.get(&id.to_ascii_lowercase()))
                {
                    apply_provider_catalog_image_input(model, *vision);
                }
            }
        }
    }
    Ok(())
}

// A profile can spend up to 30 seconds loading accounts. Saving a rule should
// not wait on every attached profile. Coalesce saves and read the latest rules
// again if a change arrives while the current pass is writing.
fn schedule_account_rule_catalog_refresh() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static PENDING: AtomicUsize = AtomicUsize::new(0);
    if PENDING.fetch_add(1, Ordering::AcqRel) != 0 {
        return;
    }
    tauri::async_runtime::spawn(async {
        loop {
            let batch = PENDING.load(Ordering::Acquire);
            let result = tokio::task::spawn_blocking(move || {
                let Some(collection) = gateway_runtime().blocking_lock().collection.clone() else {
                    return;
                };
                if !collection.enabled
                    || collection.gateway_mode != CodexLocalAccessGatewayMode::Native
                {
                    return;
                }
                for profile in collect_local_access_routing_sync_dirs(&collection) {
                    if PENDING.load(Ordering::Acquire) != batch {
                        break;
                    }
                    if let Err(error) = refresh_account_rule_catalog(&profile, &collection) {
                        logger::log_codex_api_warn(&format!(
                            "[CodexLocalAccess] 刷新账号模型规则目录失败: {}: {error}",
                            profile.display()
                        ));
                    }
                }
            })
            .await;
            if let Err(error) = result {
                logger::log_codex_api_warn(&format!(
                    "[CodexLocalAccess] 模型目录刷新任务失败: {error}"
                ));
            }
            if PENDING.fetch_sub(batch, Ordering::AcqRel) == batch {
                break;
            }
        }
    });
}

// A rule save must not rebind the profile to the service's default key.
fn refresh_account_rule_catalog(
    profile: &Path,
    collection: &CodexLocalAccessCollection,
) -> Result<(), String> {
    if !collection.enabled || !profile.join(CODEX_MANAGED_MODEL_CATALOG_FILE).is_file() {
        return Ok(());
    }
    let _lease = codex_account::try_acquire_profile_mutation_lease(profile, "api-model-rules")?;
    let Some(text) = read_optional_profile_file(&profile_config_path(profile))? else {
        return Ok(());
    };
    let doc = crate::modules::codex_config_format::read_codex_config_doc_from_str(&text)?;
    if doc.get("model_provider").and_then(|v| v.as_str())
        != Some(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID)
        || !doc
            .get("model_catalog_json")
            .and_then(|v| v.as_str())
            .is_some_and(|path| {
                codex_account::catalog_ref_targets_profile_file(
                    path,
                    profile,
                    CODEX_MANAGED_MODEL_CATALOG_FILE,
                )
            })
    {
        return Ok(());
    }
    let Some((base_url, token)) = attached_catalog_connection(&doc) else {
        return Ok(());
    };
    if !profile_base_url_matches(Some(base_url), &build_collection_base_url(collection))
        || resolve_collection_api_key(collection, token).is_none()
    {
        return Ok(());
    }
    tokio::runtime::Handle::current().block_on(native_sync_profile_catalog_tool_capabilities(
        profile, collection, token, &[],
    ))
}

async fn native_profile_catalog_accounts(
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    known_accounts: &[CodexAccount],
) -> Result<Vec<CodexAccount>, String> {
    let mut ids = profile_catalog_account_ids(collection, key);
    ids.retain(|id| !known_accounts.iter().any(|account| &account.id == id));
    let mut accounts = timeout(Duration::from_secs(30), native_load_accounts(ids))
        .await
        .map_err(|_| "NATIVE_CATALOG_ACCOUNTS_TIMEOUT".to_string())?
        .map_err(|error| error.message)?;
    accounts.extend_from_slice(known_accounts);
    Ok(accounts)
}

/// Runs after existing catalog/experimental writers. Reading credentials uses
/// the established bounded worker pool; this path does not start a listener or
/// call any upstream service. The actual file update stays on a blocking worker.
async fn native_sync_profile_catalog_tool_capabilities(
    profile: &Path,
    collection: &CodexLocalAccessCollection,
    api_key: &str,
    known_accounts: &[CodexAccount],
) -> Result<(), String> {
    if collection.gateway_mode != CodexLocalAccessGatewayMode::Native {
        return Ok(());
    }
    let key = collection
        .api_keys
        .iter()
        .find(|key| key.enabled && key.key.trim() == api_key.trim());
    let accounts = native_profile_catalog_accounts(collection, key, known_accounts).await?;
    let collection = collection.clone();
    let key = key.cloned();
    let path = profile.join(CODEX_MANAGED_MODEL_CATALOG_FILE);
    let profile = profile.to_path_buf();
    tokio::task::spawn_blocking(move || {
        if !path.exists() {
            return Ok(());
        }
        let profile_models = codex_account::read_enabled_profile_model_definitions(&profile)?;
        let mut changed = false;
        update_string_atomic(&path, |current| {
            let content = current.ok_or_else(|| "NATIVE_CATALOG_FILE_CHANGED".to_string())?;
            let mut catalog: Value =
                serde_json::from_str(content).map_err(|error| error.to_string())?;
            let original = catalog.clone();
            native_apply_profile_catalog_capabilities(
                &mut catalog,
                &collection,
                key.as_ref(),
                &accounts,
            );
            if !profile_models.is_empty() && codex_account::has_saved_experimental_model_definitions(&profile) {
                retain_custom_profile_acp_models(&mut catalog, key.as_ref(), &profile_models);
            }
            codex_account::apply_model_context_config_to_catalog(&mut catalog, &profile_models);
            changed = catalog != original;
            if changed {
                serde_json::to_string_pretty(&catalog).map_err(|error| error.to_string())
            } else {
                Ok(content.to_owned())
            }
        })?;
        if changed {
            invalidate_codex_model_cache(&profile)?;
            crate::modules::codex_managed_model_catalog_version::write_managed_catalog_meta(&path)?;
        }
        Ok(())
    })
    .await
    .map_err(|_| "NATIVE_CATALOG_WRITE_FAILED".to_string())?
}

#[cfg(test)]
#[test]
fn provider_windows_tool_search_tracks_only_current_astra_routes() {
    let mut pool: CodexLocalAccessCollection = serde_json::from_value(json!({
        "enabled":true, "port":1455, "apiKey":"fixture", "accountIds":["oauth","chat"],
        "createdAt":1, "updatedAt":1
    }))
    .unwrap();
    pool.gateway_mode = CodexLocalAccessGatewayMode::Native;
    let model = "gpt-6.3-astra";
    let official = CodexAccount::new(
        "oauth".into(),
        "fixture@example.invalid".into(),
        crate::models::codex::CodexTokens {
            access_token: "fixture".into(),
            refresh_token: None,
            id_token: "fixture".into(),
        },
    );
    let mut chat = official.clone();
    chat.id = "chat".into();
    chat.auth_mode = CodexAuthMode::Apikey;
    chat.openai_api_key = Some("fixture".into());
    chat.api_wire_api = Some("chat_completions".into());
    chat.api_base_url = Some("http://127.0.0.1:1/v1".into());
    chat.api_model_catalog = vec![model.into()];
    let mut catalog = codex_protocol::build_codex_client_models_response(&[model.to_owned()]);
    let mut check = |accounts: &[CodexAccount], expected: bool| {
        native_apply_profile_catalog_capabilities(&mut catalog, &pool, None, accounts);
        let row = &catalog["models"][0];
        assert_eq!(row["context_window"], 272_000);
        assert_eq!(row["supports_search_tool"], expected);
    };
    check(std::slice::from_ref(&official), true);
    check(&[official.clone(), chat.clone()], false);
    check(&[], false);
    check(std::slice::from_ref(&official), true);
    chat.api_wire_api = Some("responses".into());
    check(&[official.clone(), chat.clone()], false);
    chat.api_model_catalog = vec!["different-model".into()];
    check(&[official, chat], true);
}

#[cfg(test)]
#[test]
fn provider_search_catalog_negotiates_per_model_and_only_with_eligible_members() {
    let mut pool: CodexLocalAccessCollection = serde_json::from_value(json!({
        "enabled":true, "port":1455, "apiKey":"fixture", "accountIds":["first","second"],
        "createdAt":1, "updatedAt":1
    }))
    .unwrap();
    pool.gateway_mode = CodexLocalAccessGatewayMode::Native;
    let id = "gpt-6.3-astra";
    let other = "gpt-6.2-astra";
    let base = "http://127.0.0.1:1/v1";
    let mut account = CodexAccount::new_api_key(
        "first".into(),
        "fixture@example.invalid".into(),
        "first-key".into(),
        CodexApiProviderMode::Custom,
        Some(base.into()),
        None,
        None,
        vec![id.into(), other.into()],
    );
    account.api_wire_api = Some("responses".into());
    crate::modules::codex_provider_tool_search::fixture(
        base,
        "first-key",
        "responses",
        json!({"models":[{"slug":id,"supports_search_tool":true},{"slug":other,"supports_search_tool":false}]}),
    );
    let mut second = account.clone();
    second.id = "second".into();
    second.openai_api_key = Some("second-key".into());
    let check = |members: &[CodexAccount], expected: bool| {
        let mut disk =
            codex_protocol::build_codex_client_models_response(&[id.into(), other.into()]);
        native_apply_profile_catalog_capabilities(&mut disk, &pool, None, members);
        let live = native_catalog(&pool, None, members).unwrap();
        for source in [&disk, &live] {
            let rows = source["models"].as_array().unwrap();
            for (slug, flag) in [(id, expected), (other, false)] {
                let entry = rows.iter().find(|v| v["slug"] == slug).unwrap();
                assert_eq!(entry["supports_search_tool"], flag, "{slug}");
            }
        }
    };
    check(std::slice::from_ref(&account), true);
    check(&[account.clone(), second.clone()], false);
    check(&[second.clone(), account.clone()], false);
    second.api_model_catalog = vec![other.into()];
    check(&[account, second], true);
}

#[cfg(test)]
#[test]
fn responses_audio_declaration_matches_disk_model_list_picker_and_native_pool() {
    const MODEL: &str = "gpt-6.3-astra";
    let mut pool: CodexLocalAccessCollection = serde_json::from_value(json!({
        "enabled":true, "port":1455, "apiKey":"fixture", "accountIds":["audio"],
        "createdAt":1, "updatedAt":1
    })).unwrap();
    let mut account = CodexAccount::new_api_key(
        "audio".into(), "fixture@example.invalid".into(), "fixture-audio".into(),
        CodexApiProviderMode::Custom, Some("http://127.0.0.1:1/v1".into()),
        None, None, vec![MODEL.into()],
    );
    account.api_wire_api = Some("responses".into());
    account.api_model_vision_support.insert(MODEL.into(), false);
    let mut key = build_local_access_api_key(None);
    key.provider_gateway = Some(serde_json::from_value(json!({
        "apiKey":"fixture-audio", "baseUrl":"http://127.0.0.1:1/v1",
        "upstreamModel":MODEL, "wireApi":"responses"
    })).unwrap());
    let slots = allocate_provider_model_slots(&account.api_model_catalog);
    let mut dedicated = pool.clone();
    apply_provider_gateway_model_slots(&mut dedicated, slots.clone());
    let has_audio = |modes: &Value| modes.as_array().unwrap().iter().any(|mode| mode == "audio");
    let check = |account: &CodexAccount, service: &CodexLocalAccessCollection,
                 key: Option<&CodexLocalAccessApiKey>, id: &str, expected: bool| {
        let accounts = std::slice::from_ref(account);
        let mut managed = codex_protocol::build_codex_client_models_response(&[id.to_string()]);
        native_apply_profile_catalog_capabilities(&mut managed, service, key, accounts);
        let live = native_catalog(service, key, accounts).unwrap();
        for catalog in [&managed, &live] {
            let row = catalog["models"].as_array().unwrap().iter()
                .find(|row| row["slug"] == id).unwrap();
            assert_eq!(has_audio(&row["input_modalities"]), expected, "{id} {:?}", row["input_modalities"]);
        }
        let public = live["data"].as_array().unwrap().iter().find(|row| row["id"] == id).unwrap();
        assert_eq!(has_audio(&public["model_info"]["input_modalities"]), expected);
    };
    for enabled in [true, false] {
        account.api_model_audio_support.insert(MODEL.into(), enabled);
        let picker = codex_account::provider_injection_model_payload(&account);
        assert_eq!(picker["models"][0]["audio"], enabled);
        assert_eq!(picker["models"][0]["vision"], false);
        let raw = build_provider_model_catalog_json(&slots).unwrap();
        let disk: Value = serde_json::from_str(
            &decorate_account_catalog_context_windows(&raw, &slots, &account, None).unwrap(),
        ).unwrap();
        let id = &slots[0].client_model;
        let entry = disk["models"].as_array().unwrap().iter().find(|row| row["slug"] == *id).unwrap();
        assert_eq!(has_audio(&entry["input_modalities"]), enabled);
        check(&account, &dedicated, Some(&key), id, enabled);
        check(&account, &pool, None, MODEL, enabled);
    }
    account.api_model_audio_support.insert(MODEL.into(), true);
    pool.capability_fallback.overrides = serde_json::from_value(json!([
        {"accountId":"audio","model":MODEL,"capabilities":{"audio_input":"unsupported"}}
    ])).unwrap();
    check(&account, &pool, None, MODEL, false);
    pool.capability_fallback.overrides.clear();
    account.api_wire_api = Some("chat_completions".into());
    check(&account, &pool, None, MODEL, false);
    account.api_wire_api = Some("responses".into());
    account.api_model_audio_support.clear();
    account.api_model_audio_support.insert(format!("vendor/{MODEL}"), true);
    check(&account, &pool, None, MODEL, false);
}

#[test]
fn regression_mixed_vision_and_disabled_image_tools() {
    let mut pool: CodexLocalAccessCollection = serde_json::from_value(json!({
        "enabled":true, "port":1455, "apiKey":"fixture", "accountIds":["oauth","chat"],
        "createdAt":1, "updatedAt":1
    }))
    .unwrap();
    pool.gateway_mode = CodexLocalAccessGatewayMode::Native;
    let model = "gpt-6.3-astra";
    let official = CodexAccount::new(
        "oauth".into(),
        "fixture@example.invalid".into(),
        crate::models::codex::CodexTokens {
            access_token: "fixture".into(),
            refresh_token: None,
            id_token: "fixture".into(),
        },
    );
    let mut chat = official.clone();
    chat.id = "chat".into();
    chat.auth_mode = CodexAuthMode::Apikey;
    chat.openai_api_key = Some("fixture".into());
    chat.api_wire_api = Some("chat_completions".into());
    chat.api_base_url = Some("http://127.0.0.1:1/v1".into());
    chat.api_model_catalog = vec![model.into()];

    let plan = native_model_route_plan(&pool, None, model).unwrap();
    assert!(!native_selected_catalog_missing(&plan, &chat));
    let mut missing = chat.clone();
    missing.api_model_catalog = vec!["gpt-6.2-sol".into()];
    assert!(native_selected_catalog_missing(&plan, &missing));
    assert_ne!(model_provider_gateway_test_models(model, &missing.api_model_catalog), missing.api_model_catalog);
    assert!(!native_selected_catalog_missing(&plan, &official));
    chat.api_model_vision_support.insert(model.into(), false);
    pool.image_generation_mode = CodexLocalAccessImageGenerationMode::Enabled;
    pool.image_generation_account_policies.insert(chat.id.clone(), CodexLocalAccessImageGenerationPolicy::Disabled);
    let body = json!({"tools":[{"type":"namespace","name":"image_gen","tools":[{"name":"imagegen"},{"name":"inspect"}]}],
        "input":[{"type":"additional_tools","tools":[{"name":"image_gen.imagegen"}]},{"type":"input_image"}],
        "tool_choice":{"type":"function","namespace":"image_gen","name":"imagegen"}});
    let result = native_prepare_image_body(&pool, &chat, &Default::default(), body, false, false);
    assert_eq!(result["tools"][0]["tools"], json!([{"name":"inspect"}]));
    assert_eq!(result["input"], json!([{"type":"input_image"}]));
    assert!(result.get("tool_choice").is_none());
    pool.account_ids.reverse();
    let mut catalog = codex_protocol::build_codex_client_models_response(&[model.to_owned()]);
    let accounts = [chat, official];
    for (excluded, vision) in [("oauth", false), ("chat", true), ("", true)] {
        pool.account_model_rules = normalize_account_model_rules(vec![CodexLocalAccessAccountModelRule {
            account_id: excluded.into(), excluded_models: vec![model.into()],
        }], &pool.account_ids);
        let saved: CodexLocalAccessCollection = serde_json::from_value(serde_json::to_value(&pool).unwrap()).unwrap();
        native_apply_profile_catalog_capabilities(&mut catalog, &saved, None, &accounts);
        let live = native_catalog(&saved, None, &accounts).unwrap();
        for source in [&catalog, &live] {
            let row = source["models"].as_array().unwrap().iter().find(|row| row["slug"] == model).unwrap();
            assert_eq!(row["input_modalities"].as_array().unwrap().iter().any(|v| v == "image"), vision, "excluded={excluded}");
            assert_eq!(row["input_modalities"].as_array().unwrap().iter().any(|v| v == "audio"), excluded != "oauth", "audio excluded={excluded}");
            assert_eq!(row["supports_image_detail_original"], json!(excluded != "oauth"));
            let public = live["data"].as_array().unwrap().iter().find(|r| r["id"] == model).unwrap();
            assert_eq!(public["model_info"]["input_modalities"], row["input_modalities"]);
        }
    }
}

#[test]
fn native_prepare_image_body_preserves_client_image_function_for_chat_images_only_and_lite() {
    let mut pool: CodexLocalAccessCollection = serde_json::from_value(json!({
        "enabled": true, "port": 1455, "apiKey": "fixture-key",
        "accountIds": ["oauth"], "createdAt": 1, "updatedAt": 1
    }))
    .unwrap();
    let mut account = CodexAccount::new(
        "oauth".into(),
        "fixture@example.invalid".into(),
        crate::models::codex::CodexTokens {
            access_token: "fixture".into(),
            refresh_token: None,
            id_token: "fixture".into(),
        },
    );
    account.plan_type = Some("plus".into());
    pool.image_generation_mode = CodexLocalAccessImageGenerationMode::Enabled;

    let body = json!({
        "model": "gpt-6.3-astra",
        "tools": [
            {"type": "image_generation", "output_format": "png"},
            {"type": "namespace", "name": "image_gen", "tools": [{"name": "imagegen"}, {"name": "inspect"}]},
            {"type": "function", "name": "shell"}
        ],
        "input": [
            {"type": "additional_tools", "tools": [{"name": "image_gen.imagegen"}, {"name": "helper"}]},
            {"type": "input_text", "text": "edit image"}
        ],
        "tool_choice": {"type": "function", "namespace": "image_gen", "name": "imagegen"}
    });

    // 1. Default x-agtools-disable-image-generation: chat strips hosted tool but keeps client image_gen.imagegen
    let mut chat_headers = axum::http::HeaderMap::new();
    chat_headers.insert(
        axum::http::HeaderName::from_static("x-agtools-disable-image-generation"),
        axum::http::HeaderValue::from_static("chat"),
    );
    let result = native_prepare_image_body(&pool, &account, &chat_headers, body.clone(), false, false);
    assert_eq!(result["tools"], json!([
        {"type": "namespace", "name": "image_gen", "tools": [{"name": "imagegen"}, {"name": "inspect"}]},
        {"type": "function", "name": "shell"}
    ]));
    assert_eq!(result["input"][0]["tools"], json!([{"name": "image_gen.imagegen"}, {"name": "helper"}]));
    assert_eq!(result["tool_choice"], body["tool_choice"]);

    // 2. ImagesOnly mode & Responses Lite header also keep client image_gen.imagegen
    let mut images_only_pool = pool.clone();
    images_only_pool.image_generation_mode = CodexLocalAccessImageGenerationMode::ImagesOnly;
    let res_only = native_prepare_image_body(&images_only_pool, &account, &Default::default(), body.clone(), false, false);
    assert!(res_only["tools"].as_array().unwrap().iter().all(|t| t["type"] != "image_generation"));
    assert_eq!(res_only["tools"][0]["tools"], json!([{"name": "imagegen"}, {"name": "inspect"}]));
    assert_eq!(res_only["tool_choice"], body["tool_choice"]);

    let mut lite_headers = axum::http::HeaderMap::new();
    lite_headers.insert(
        axum::http::HeaderName::from_static("x-openai-internal-codex-responses-lite"),
        axum::http::HeaderValue::from_static("true"),
    );
    let res_lite = native_prepare_image_body(&pool, &account, &lite_headers, body.clone(), false, false);
    assert!(res_lite["tools"].as_array().unwrap().iter().all(|t| t["type"] != "image_generation"));
    assert_eq!(res_lite["tools"][0]["tools"], json!([{"name": "imagegen"}, {"name": "inspect"}]));
    assert_eq!(res_lite["tool_choice"], body["tool_choice"]);

    // 3. Global disabled (mode or header) strips both hosted and client image functions + tool_choice
    let mut disabled_pool = pool.clone();
    disabled_pool.image_generation_mode = CodexLocalAccessImageGenerationMode::Disabled;
    let res_disabled = native_prepare_image_body(&disabled_pool, &account, &Default::default(), body.clone(), false, false);
    assert_eq!(res_disabled["tools"], json!([
        {"type": "namespace", "name": "image_gen", "tools": [{"name": "inspect"}]},
        {"type": "function", "name": "shell"}
    ]));
    assert_eq!(res_disabled["input"][0]["tools"], json!([{"name": "helper"}]));
    assert!(res_disabled.get("tool_choice").is_none());

    let mut disable_headers = axum::http::HeaderMap::new();
    disable_headers.insert(
        axum::http::HeaderName::from_static("x-agtools-disable-image-generation"),
        axum::http::HeaderValue::from_static("true"),
    );
    let res_header_disabled = native_prepare_image_body(&pool, &account, &disable_headers, body.clone(), false, false);
    assert_eq!(res_header_disabled["tools"][0]["tools"], json!([{"name": "inspect"}]));
    assert!(res_header_disabled.get("tool_choice").is_none());

    // 4. Chat account Disabled with separate dedicated image source keeps client image_gen.imagegen on chat turn
    let mut split_pool = pool.clone();
    split_pool.account_ids = vec!["chat".into(), "oauth".into()];
    split_pool.image_generation_account_ids = vec!["oauth".into()];
    split_pool.image_generation_account_policies.insert("chat".into(), CodexLocalAccessImageGenerationPolicy::Disabled);
    split_pool.image_generation_account_policies.insert("oauth".into(), CodexLocalAccessImageGenerationPolicy::Enabled);
    let mut chat_account = account.clone();
    chat_account.id = "chat".into();
    let res_split = native_prepare_image_body(&split_pool, &chat_account, &chat_headers, body.clone(), false, false);
    assert!(res_split["tools"].as_array().unwrap().iter().all(|t| t["type"] != "image_generation"));
    assert_eq!(res_split["tools"][0]["tools"], json!([{"name": "imagegen"}, {"name": "inspect"}]));
    assert_eq!(res_split["tool_choice"], body["tool_choice"]);
}

#[test]
fn chat_discovery_uses_client_declarations_for_live_and_attached_catalogs() {
    let mut pool: CodexLocalAccessCollection = serde_json::from_value(json!({
        "enabled":true, "port":1455, "apiKey":"fixture", "accountIds":["chat"],
        "createdAt":1, "updatedAt":1,
        "capabilityFallback":{"overrides":[
            {"accountId":"chat","model":"*","capabilities":{"tool_search_client":"supported"}},
            {"accountId":"chat","model":"glm-5.3","capabilities":{"tool_search_client":"unsupported"}}
        ]}
    })).unwrap();
    pool.gateway_mode = CodexLocalAccessGatewayMode::Native;
    let mut chat = CodexAccount::new_api_key(
        "chat".into(), "fixture@example.invalid".into(), "chat-declared-key".into(),
        CodexApiProviderMode::Custom, Some("http://127.0.0.1:1/v1".into()),
        None, None, vec!["glm-5.4".into(), "glm-5.3".into()],
    );
    chat.api_wire_api = Some("chat_completions".into());
    let mut disk = codex_protocol::build_codex_client_models_response(&chat.api_model_catalog);
    let mut check = |pool: &CodexLocalAccessCollection, chat: &CodexAccount, enabled: bool| {
        let accounts = std::slice::from_ref(chat);
        let live = native_catalog(pool, None, accounts).unwrap();
        native_apply_profile_catalog_capabilities(&mut disk, pool, None, accounts);
        for source in [&disk, &live] {
            for (model, expected) in [("glm-5.4", enabled), ("glm-5.3", false)] {
                let row = source["models"].as_array().unwrap().iter()
                    .find(|row| row["slug"] == model).unwrap();
                assert_eq!(row["supports_search_tool"], expected, "{model}");
                if expected { assert_eq!(row["tool_mode"], "direct"); }
            }
        }
    };
    check(&pool, &chat, true);
    chat.api_wire_api = Some("responses".into());
    check(&pool, &chat, false);
    let mut responses = pool.clone();
    responses.capability_fallback.overrides[0].capabilities.insert(
        "function".into(), CodexLocalAccessCapabilitySupport::Supported);
    check(&responses, &chat, true);
    use native_contract::ResponsesSearch::{Disabled, FunctionFallback, Native};
    let policy = |pool: &CodexLocalAccessCollection, model: &str| {
        responses_tool_declaration(pool, &chat, model).0
    };
    assert_eq!(policy(&responses, "glm-5.4"), Some(FunctionFallback));
    assert_eq!(policy(&responses, "glm-5.3"), None);
    assert_eq!(policy(&responses, "gpt-6.3-astra"), None);
    assert_eq!(policy(&pool, "k3.2-flash"), Some(FunctionFallback));
    assert_eq!(policy(&pool, "k3.1-pro"), None);
    let mut kimi = chat.clone();
    kimi.api_base_url = Some("https://api.kimi.ai/coding/v1/".into());
    let mut auto = pool.clone();
    auto.capability_fallback.overrides.clear();
    assert_eq!(responses_tool_declaration(&auto, &kimi, "k3.1-pro").0, Some(FunctionFallback));
    assert_eq!(responses_tool_declaration(&auto, &kimi, "other-model").0, None);
    for capability in ["function", "tool_search_client"] {
        let mut opt_out = pool.clone();
        opt_out.capability_fallback.overrides[0].capabilities.insert(
            capability.into(), CodexLocalAccessCapabilitySupport::Unsupported);
        assert_eq!(responses_tool_declaration(&opt_out, &kimi, "k3.1-pro").0, None);
    }
    for (support, expected) in [
        (CodexLocalAccessCapabilitySupport::Unsupported, Disabled),
        (CodexLocalAccessCapabilitySupport::Supported, Native),
    ] {
        responses.capability_fallback.overrides[0].capabilities.insert(
            "responses_tool_search".into(), support);
        assert_eq!(policy(&responses, "glm-5.4"), Some(expected));
    }
    chat.api_wire_api = Some("chat_completions".into());
    pool.capability_fallback.overrides.remove(0);
    check(&pool, &chat, false);
    pool.chat_client_tool_search = true;
    let restored = serde_json::from_value(serde_json::to_value(&pool).unwrap()).unwrap();
    check(&restored, &chat, true);
    pool.gateway_mode = CodexLocalAccessGatewayMode::Sidecar;
    check(&pool, &chat, false);
}

#[cfg(test)]
#[test]
fn mixed_official_tools_depend_on_declared_routes_not_an_empty_relay() {
    let mut pool: CodexLocalAccessCollection = serde_json::from_value(json!({
        "enabled":true, "port":1455, "apiKey":"fixture", "accountIds":["official","relay"],
        "createdAt":1, "updatedAt":1
    })).unwrap();
    pool.gateway_mode = CodexLocalAccessGatewayMode::Native;
    let model = "gpt-6.3-astra";
    let official = CodexAccount::new(
        "official".into(), "fixture@example.invalid".into(),
        crate::models::codex::CodexTokens {
            access_token:"test".into(), refresh_token:None, id_token:"test".into(),
        },
    );
    let mut relay = CodexAccount::new_api_key(
        "relay".into(), "relay@example.invalid".into(), "tools-test-key".into(),
        CodexApiProviderMode::Custom, Some("https://relay.invalid/v1".into()),
        None, None, vec![],
    );
    relay.api_wire_api = Some("responses".into());
    let check = |pool: &CodexLocalAccessCollection, members: &[CodexAccount], search: bool, mode: &str| {
        let mut disk = codex_protocol::build_codex_client_models_response(&[model.to_string()]);
        native_apply_profile_catalog_capabilities(&mut disk, pool, None, members);
        let live = native_catalog(pool, None, members).unwrap();
        for catalog in [&disk, &live] {
            let entry = catalog["models"].as_array().unwrap().iter()
                .find(|row| row["slug"] == model).unwrap();
            assert_eq!(entry["supports_search_tool"], search);
            assert_eq!(entry["tool_mode"], mode);
            // Private lite transport cannot be assumed on a public relay.
            assert_eq!(entry["use_responses_lite"], false);
        }
    };
    check(&pool, &[official.clone(), relay.clone()], true, "code_mode_only");
    check(&pool, &[relay.clone(), official.clone()], true, "code_mode_only");
    relay.api_model_catalog = vec![model.into()];
    check(&pool, &[official.clone(), relay.clone()], false, "direct");
    pool.capability_fallback.overrides = serde_json::from_value(json!([
        {"accountId":"relay","model":"*","capabilities":{"responses_tool_search":"supported"}},
        {"accountId":"relay","model":model,"capabilities":{"code_mode_only":"supported"}}
    ])).unwrap();
    check(&pool, &[official.clone(), relay.clone()], true, "code_mode_only");
    pool.capability_fallback.overrides[1].capabilities.insert(
        "responses_tool_search".into(), CodexLocalAccessCapabilitySupport::Unsupported);
    check(&pool, &[official, relay], false, "direct");
}
