fn native_scoped_image_account_ids(
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    profile_scoped: bool,
) -> Vec<String> {
    if collection.image_generation_account_ids.is_empty() {
        return native_scoped_account_ids(collection, key);
    }
    if !profile_scoped {
        if let Some(key) = key.filter(|key| {
            key.provider_gateway.is_none()
                && key.workbuddy_delegate.is_none()
                && !key
                    .inherit_account_pool
                    .unwrap_or(key.account_ids.is_empty())
        }) {
            let allowed = native_scoped_account_ids(collection, Some(key));
            return collection
                .image_generation_account_ids
                .iter()
                .filter(|id| allowed.contains(*id))
                .cloned()
                .collect();
        }
    }
    collection.image_generation_account_ids.clone()
}

// The explicit image source pool is independent of text/provider routes, as in
// the saved host configuration. Credentials and per-account limits are shared.
async fn native_image_route(
    host: &NativeHostBridge,
    caller: &native_contract::Caller,
    request: native_contract::ImageRouteRequest,
) -> Result<native_contract::ImageRoute, native_contract::ServiceError> {
    let mut cooldown = None;
    let first = native_image_route_once(host, caller, request.clone(), &mut cooldown).await;
    let Err(error) = &first else {
        return first;
    };
    let configured = Duration::from_millis(host.collection().await?.max_retry_interval_ms);
    let max_wait = native_contract::recoverable_route_cooldown_wait_limit(configured);
    let wait = match cooldown {
        Some(candidate) => candidate.within(configured, max_wait),
        None => error.retry_after.filter(|wait| *wait <= configured),
    };
    if let Some(wait) = wait.filter(|wait| !wait.is_zero()) {
        tokio::time::sleep(wait).await;
        return native_image_route_once(host, caller, request, &mut cooldown).await;
    }
    first
}

async fn native_image_route_once(
    host: &NativeHostBridge,
    caller: &native_contract::Caller,
    request: native_contract::ImageRouteRequest,
    cooldown: &mut Option<NativeRetryWait>,
) -> Result<native_contract::ImageRoute, native_contract::ServiceError> {
    let collection = host.routing_collection().await?;
    if is_antigravity_api_key_id(&caller.id) {
        return Err(native_error(403, "image_generation_disabled", "This API key does not support image generation"));
    }
    let key = native_caller_key(&collection, caller)?;
    if let Some(key) = key { check_key_budget(key, now_ms(), true)?; }
    if collection.image_generation_mode == CodexLocalAccessImageGenerationMode::Disabled {
        return Err(native_error(
            403,
            "image_generation_disabled",
            "Image generation is disabled for this service",
        ));
    }
    let responses_model = request
        .responses_model
        .as_deref()
        .map(|model| native_model_for_key(&collection, key, model))
        .transpose()?;
    if request.responses_model.is_some()
        && collection.image_generation_mode == CodexLocalAccessImageGenerationMode::ImagesOnly
    {
        return Err(native_error(
            403,
            "image_generation_disabled",
            "Hosted image tools are disabled for Responses requests",
        ));
    }
    // The per-instance ACP grant limits conversation models. Image access
    // comes from that profile's separate, explicit image source list.
    let acp_image = host.profile_dir.is_some() && key.is_some_and(|k| k.workbuddy_delegate.is_some())
        && !collection.image_generation_account_ids.is_empty();
    let image_key = key.filter(|_| !acp_image);
    let key = image_key;
    let model = native_image_requested_model(&collection, key, &request)?;
    let client_image_model = native_image_public_requested_model(&collection, key, &request);
    let ids = if caller.id == NATIVE_INTERNAL_CALLER {
        let id = request.target_account_id.as_ref().ok_or_else(|| {
            native_error(
                400,
                "missing_account",
                "Internal image request requires a target account",
            )
        })?;
        if !internal_api_account_ids().contains(id) {
            return Err(native_error(
                403,
                "account_not_allowed",
                "Target account is not registered",
            ));
        }
        vec![id.clone()]
    } else {
        if request.target_account_id.is_some() {
            return Err(native_error(
                403,
                "account_not_allowed",
                "Target account header is reserved for internal callers",
            ));
        }
        native_scoped_image_account_ids(&collection, key, host.profile_dir.is_some())
    };
    // The conversation catalog only identifies a declared fallback model. It
    // never adds an account to the independently selected image source pool.
    let mut catalog_ids = ids.clone();
    for id in native_scoped_account_ids(&collection, key) {
        if !catalog_ids.contains(&id) {
            catalog_ids.push(id);
        }
    }
    let accounts = host.load_routing_accounts(catalog_ids, false).await?;
    let use_configured_main = acp_image || request.responses_model.is_none()
        || !matches!(
            collection.image_generation_model.trim(),
            "gpt-image-2" | "gpt-image-2.5"
        )
        || ids.iter().any(|id| {
            accounts
                .iter()
                .find(|account| &account.id == id)
                .is_none_or(CodexAccount::is_api_key_auth)
        });
    let selection = if !collection.image_generation_account_ids.is_empty()
        && native_image_known_conversation_model(&collection, key, &model, &accounts)
    {
        collection.image_generation_model.trim()
    } else {
        native_image_selection_model(&collection, &model)
    };
    let mut frozen_compatible = false;
    let mut active_compatible = false;
    let mut retained = Vec::with_capacity(accounts.len());
    for account in accounts {
        let paused = caller.id != NATIVE_INTERNAL_CALLER
            && service_account_paused(&collection, &account.id);
        let frozen = caller.id != NATIVE_INTERNAL_CALLER && account.frozen;
        let compatible = ids.contains(&account.id)
            && !paused
            && request
                .preferred_account_id
                .as_ref()
                .is_none_or(|id| id == &account.id)
            && !account.is_web_session_auth()
            && !request.excluded_account_ids.contains(&account.id)
            && !account.is_agent_identity_auth()
            && codex_account::api_account_auth_allows_routing(&account)
            && native_quota_allows(&collection, &account)
            && native_image_source_allowed(&collection, &account, selection)
            && native_image_model_allowed_for_selection(
                &collection,
                key,
                &account,
                &model,
                selection,
            )
            && !collection.account_model_rules.iter().any(|rule| {
                rule.account_id == account.id
                    && native_excluded(&rule.excluded_models, client_image_model)
            })
            && (account.is_api_key_auth()
                || (request.responses_model.is_none()
                    && native_image_source_model(&collection, &account, selection).is_some_and(
                        |model| crate::models::codex_local_access::is_codex_oauth_image_model(&model),
                    ))
                || native_image_main_model_allowed(
                    &collection,
                    key,
                    &account,
                    &native_image_main_model(
                        &collection,
                        responses_model.as_deref(),
                        use_configured_main,
                    ),
                ));
        if !compatible {
            continue;
        }
        if frozen {
            frozen_compatible = true;
        } else {
            active_compatible = true;
            retained.push(account);
        }
    }
    let mut accounts = retained;
    let mut closest_cooldown = None;
    {
        let cooldowns = host.cooldowns.lock().map_err(|_| {
            native_error(503, "service_unavailable", "Account state is unavailable")
        })?;
        accounts.retain(|account| {
            let upstream = native_image_source_model(&collection, account, selection)
                .unwrap_or_else(|| model.clone());
            let (quota, soft) = native_cooldown_waits(
                &cooldowns,
                &account.id,
                &upstream,
                collection.disable_cooling,
                Instant::now(),
            );
            let wait = quota.max(soft);
            if request
                .preferred_account_id
                .as_ref()
                .is_none_or(|id| id == &account.id)
            {
                if wait.is_some() {
                    let candidate = NativeRetryWait::new(quota.unwrap_or_default(), soft.unwrap_or_default());
                    closest_cooldown = Some(closest_cooldown.map_or(candidate, |current: NativeRetryWait| current.earlier(candidate)));
                }
            }
            wait.is_none()
        });
    }
    let routing_namespace =
        native_routing_namespace(caller, &model, &ids, request.target_account_id.as_deref());
    native_sort_accounts_scoped(host, &mut accounts, &collection, key, &routing_namespace);
    if accounts.is_empty() {
        if frozen_compatible && !active_compatible {
            return Err(native_frozen_no_available_account_error());
        }
        *cooldown = closest_cooldown;
        return Err(native_error(
            404,
            "image_source_unavailable",
            "No selected image source supports this model",
        )
        .with_retry_after(closest_cooldown.map(|wait| wait.delay)));
    }
    let (position, account_permit, image_permit) =
        native_acquire_image_source_permits(host, &collection, &accounts).await?;
    let account = accounts.swap_remove(position);
    let image_model =
        native_image_source_model(&collection, &account, selection).ok_or_else(|| {
            native_error(
                404,
                "image_model_unavailable",
                "The selected image model is unavailable",
            )
        })?;
    check_budget_pricing(&collection, key, &image_model)?;
    let direct = request.responses_model.is_none()
        && crate::models::codex_local_access::is_codex_oauth_image_model(&image_model);
    let main_model = (!account.is_api_key_auth() && !direct).then(|| {
        native_image_main_model(&collection, responses_model.as_deref(), use_configured_main)
    });
    let oauth_id = (!account.is_api_key_auth() && !request.force_refresh)
        .then(|| account.id.clone());
    let mut route = native_route_for_reserved_account(
        host,
        &collection,
        account,
        main_model.clone().unwrap_or_else(|| image_model.clone()),
        request.force_refresh,
        account_permit,
        false,
    )
    .await.map_err(|error| match oauth_id {
        Some(id) if error.oauth_preparation_failed() => error.with_local_rejected_account(id),
        _ => error,
    })?;
    native_commit_routing_cursor(host, &routing_namespace, &route.account_id);
    if let Some(permit) = image_permit {
        route.permit = Some(Arc::new((route.permit.take(), permit)));
    }
    Ok(native_contract::ImageRoute {
        route,
        image_model,
        main_model,
    })
}

fn native_image_requested_model(
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    request: &native_contract::ImageRouteRequest,
) -> Result<String, native_contract::ServiceError> {
    let requested = request
        .model
        .as_deref()
        .unwrap_or(&collection.image_generation_model);
    native_image_model_for_public_name(
        collection,
        key,
        requested,
        request.responses_model.is_some() || request.model.is_none(),
    )
}

fn native_image_model_for_public_name(
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    requested: &str,
    unprefixed: bool,
) -> Result<String, native_contract::ServiceError> {
    // Namespaces belong to the public top-level model. A server default or the
    // nested Responses image tool model remains an actual image model ID.
    let mut scoped_key = key.cloned();
    if unprefixed {
        if let Some(key) = scoped_key.as_mut() {
            key.model_prefix = None;
        }
    }
    if let Some(key) = scoped_key.as_mut() {
        let client_model = match key
            .model_prefix
            .as_deref()
            .filter(|prefix| !prefix.is_empty())
        {
            Some(prefix) => requested.strip_prefix(&format!("{}/", prefix.trim_end_matches('/'))),
            None => Some(requested),
        };
        // As in Go, an allowed configured image model authorizes its bare
        // compatibility names. Keep namespace and exclusion checks intact;
        // the actual account model is checked separately after resolution.
        if let Some(model @ ("gpt-image-2" | "gpt-image-2.5")) = client_model {
            if native_excluded(
                &key.allowed_models,
                collection.image_generation_model.trim(),
            ) {
                key.allowed_models.push(model.to_owned());
            }
        }
    }
    native_model_for_key(collection, scoped_key.as_ref(), requested)
}

fn native_image_slot_gate(
    host: &NativeHostBridge,
    account: &str,
    limit: u16,
) -> Result<Option<Arc<Semaphore>>, native_contract::ServiceError> {
    if limit == 0 {
        return Ok(None);
    }
    let mut gates = host
        .gates
        .lock()
        .map_err(|_| native_error(503, "service_unavailable", "Image limiter is unavailable"))?;
    Ok(Some(
        gates
            .entry(format!("image:account:{account}:{limit}"))
            .or_insert_with(|| Arc::new(Semaphore::new(limit as usize)))
            .clone(),
    ))
}

async fn native_acquire_image_source_permits(
    host: &NativeHostBridge,
    collection: &CodexLocalAccessCollection,
    accounts: &[CodexAccount],
) -> Result<
    (
        usize,
        Option<Arc<dyn Send + Sync>>,
        Option<tokio::sync::OwnedSemaphorePermit>,
    ),
    native_contract::ServiceError,
> {
    let limit = collection.max_concurrent_image_requests;
    if limit == 0 {
        let (index, permit) =
            native_acquire_account_permit(host, collection, accounts, true).await?;
        return Ok((index, permit, None));
    }
    let mut immediate = collection.clone();
    immediate.account_concurrency_wait_ms = 0;
    loop {
        let mut candidates = accounts
            .iter()
            .enumerate()
            .map(|(index, account)| {
                native_image_slot_gate(host, &account.id, limit).map(|gate| (index, gate.unwrap()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        candidates
            .sort_by_key(|(_, gate)| usize::from(limit).saturating_sub(gate.available_permits()));
        let mut image_busy = Vec::new();
        for (index, gate) in candidates {
            let account_permit = match native_acquire_account_permit(
                host,
                &immediate,
                &accounts[index..index + 1],
                true,
            )
            .await
            {
                Ok((_, permit)) => permit,
                Err(error) if matches!(error.code, "account_busy" | "quota_reserved") => continue,
                Err(error) => return Err(error),
            };
            if let Ok(image_permit) = gate.try_acquire_owned() {
                return Ok((index, account_permit, Some(image_permit)));
            }
            drop(account_permit);
            image_busy.push(accounts[index].clone());
        }
        if !image_busy.is_empty() {
            // Wait only on image sources whose account gate was available.
            // Release the wake-up reservation and recheck both gates together.
            let (_, permit) = native_wait_image_source_permit(host, &image_busy, limit).await?;
            drop(permit);
            continue;
        }
        // All account gates are busy. Keep their existing configured wait and
        // never broaden the candidate set of a protected/pinned request.
        let (index, account_permit) =
            native_acquire_account_permit(host, collection, accounts, true).await?;
        let (_, image_permit) =
            native_wait_image_source_permit(host, &accounts[index..index + 1], limit).await?;
        return Ok((index, account_permit, image_permit));
    }
}

async fn native_wait_image_source_permit(
    host: &NativeHostBridge,
    accounts: &[CodexAccount],
    limit: u16,
) -> Result<(usize, Option<tokio::sync::OwnedSemaphorePermit>), native_contract::ServiceError> {
    if limit == 0 {
        return Ok((0, None));
    }
    let mut gates = accounts
        .iter()
        .enumerate()
        .map(|(index, account)| {
            native_image_slot_gate(host, &account.id, limit).map(|gate| (index, gate.unwrap()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    // Go spreads image work by the number already running on each account.
    gates.sort_by_key(|(_, gate)| usize::from(limit).saturating_sub(gate.available_permits()));
    for (index, gate) in &gates {
        if let Ok(permit) = gate.clone().try_acquire_owned() {
            return Ok((*index, Some(permit)));
        }
    }
    // Preparation's stop/deadline scope bounds this wait. Do not return a
    // service-global 429 while another image account may soon release a slot.
    let mut waiting: futures_util::stream::FuturesUnordered<_> = gates
        .into_iter()
        .map(|(index, gate)| async move { (index, gate.acquire_owned().await) })
        .collect();
    let (index, permit) = waiting.next().await.ok_or_else(|| {
        native_error(
            503,
            "image_source_unavailable",
            "No image source is available",
        )
    })?;
    let permit =
        permit.map_err(|_| native_error(503, "service_unavailable", "Image limiter stopped"))?;
    Ok((index, Some(permit)))
}

fn native_image_model_allowed(
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    account: &CodexAccount,
    model: &str,
) -> bool {
    native_image_model_allowed_for_selection(
        collection,
        key,
        account,
        model,
        native_image_selection_model(collection, model),
    )
}

fn native_image_model_allowed_for_selection(
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    account: &CodexAccount,
    model: &str,
    selected: &str,
) -> bool {
    let Some(actual) = native_image_source_model(collection, account, selected) else {
        return false;
    };
    ![model, selected, actual.as_str()].iter().any(|model| {
        native_excluded(&collection.excluded_models, model)
            || key.is_some_and(|key| native_excluded(&key.excluded_models, model))
    }) && !key.is_some_and(|key| {
        !key.allowed_models.is_empty() && !native_excluded(&key.allowed_models, &actual)
    }) && !collection.account_model_rules.iter().any(|rule| {
        rule.account_id == account.id
            && (native_excluded(&rule.excluded_models, model)
                || native_excluded(&rule.excluded_models, selected)
                || native_excluded(&rule.excluded_models, &actual))
    })
}

include!("codex_local_access_native_image_fallback.rs");

fn native_prepare_image_body(
    collection: &CodexLocalAccessCollection,
    account: &CodexAccount,
    headers: &axum::http::HeaderMap,
    mut body: Value,
    dedicated_image: bool,
    compact: bool,
) -> Value {
    // The independent plan wire validates unsupported tools itself; do not
    // silently remove a requested capability before that validation runs.
    if native_is_chatgpt_plan_account(account) {
        return body;
    }
    let override_mode = headers
        .get("x-agtools-disable-image-generation")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let disabled = collection.image_generation_mode
        == CodexLocalAccessImageGenerationMode::Disabled
        || matches!(override_mode.as_str(), "true" | "all" | "disabled");
    let images_only = collection.image_generation_mode
        == CodexLocalAccessImageGenerationMode::ImagesOnly
        || matches!(
            override_mode.as_str(),
            "chat" | "images_only" | "images-only"
        )
        || headers.contains_key("x-openai-internal-codex-responses-lite");
    let allowed = if dedicated_image {
        !disabled
            && collection
                .image_generation_account_policies
                .get(&account.id)
                != Some(&CodexLocalAccessImageGenerationPolicy::Disabled)
    } else {
        !disabled
            && !images_only
            && native_image_allows(collection, account)
            && !is_free_plan_type(account.plan_type.as_deref())
    };
    if !allowed || native_image_tool_conflict(&body) {
        let dedicated_image_available = !collection.image_generation_account_ids.is_empty()
            && collection.image_generation_account_ids.iter().any(|id| {
                !service_account_paused(collection, id)
                    && !codex_account::is_account_frozen(id)
                    && collection.image_generation_account_policies.get(id)
                        != Some(&CodexLocalAccessImageGenerationPolicy::Disabled)
            });
        let account_disabled = collection.image_generation_account_policies.get(&account.id)
            == Some(&CodexLocalAccessImageGenerationPolicy::Disabled);
        let strip_functions =
            disabled || (account_disabled && (dedicated_image || !dedicated_image_available));
        native_strip_image_tools(&mut body, strip_functions);
    } else if !compact && !dedicated_image && !account.is_api_key_auth() {
        let model = body
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        if !model.is_empty()
            && !model.to_ascii_lowercase().ends_with("spark")
            && !codex_protocol::codex_model_uses_responses_lite(model)
            && !native_contains_image_tool(&body)
        {
            if let Some(object) = body.as_object_mut() {
                let tools = object.entry("tools").or_insert_with(|| json!([]));
                if tools.is_null() {
                    *tools = json!([]);
                }
                if let Some(tools) = tools.as_array_mut() {
                    tools.push(json!({"type":"image_generation","output_format":"png"}));
                }
            }
        }
    }
    body
}

fn native_tool_groups(body: &Value) -> Vec<&Value> {
    let mut groups = vec![body];
    if let Some(input) = body.get("input").and_then(Value::as_array) {
        for item in input
            .iter()
            .filter(|item| item.get("type").and_then(Value::as_str) == Some("additional_tools"))
        {
            groups.extend(native_tool_groups(item));
        }
    }
    if let Some(response) = body.get("response").filter(|value| value.is_object()) {
        groups.extend(native_tool_groups(response));
    }
    groups
}

fn native_contains_image_tool(body: &Value) -> bool {
    native_tool_groups(body).into_iter().any(|group| {
        group
            .get("tools")
            .and_then(Value::as_array)
            .is_some_and(|tools| {
                tools.iter().any(|tool| {
                    tool.get("type").and_then(Value::as_str) == Some("image_generation")
                })
            })
    })
}

fn native_image_function(tool: &Value, inherited: bool) -> bool {
    let namespace = inherited || tool["namespace"].as_str()
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("image_gen"));
    [tool.as_str(), tool["name"].as_str(), tool.pointer("/function/name").and_then(Value::as_str)]
        .into_iter().flatten().any(|name| {
            name.trim().eq_ignore_ascii_case("image_gen.imagegen")
                || (namespace && name.trim().eq_ignore_ascii_case("imagegen"))
        })
}

fn native_image_namespace(tool: &Value) -> bool {
    ["name", "namespace"].iter().any(|key| tool[*key].as_str()
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("image_gen")))
}

fn native_image_tool_conflict(body: &Value) -> bool {
    native_tool_groups(body).into_iter()
        .filter_map(|group| group["tools"].as_array()).flatten()
        .any(|tool| native_image_function(tool, false)
            || (native_image_namespace(tool) && tool["tools"].as_array()
                .is_some_and(|children| children.iter().any(|child| native_image_function(child, true)))))
}

// When hosted generation conflicts with a client function, keep the client
// function unless generation itself is disabled for the selected route.
fn native_keep_non_image_tool(tool: &mut Value, disabled: bool) -> bool {
    if tool["type"] == "image_generation"
        || (disabled && tool["type"] == "tool" && tool["name"] == "image_generation")
    {
        return false;
    }
    if disabled && native_image_namespace(tool) {
        if let Some(children) = tool.get_mut("tools").and_then(Value::as_array_mut) {
            children.retain(|child| !native_image_function(child, true));
            return !children.is_empty();
        }
    }
    !disabled || !native_image_function(tool, false)
}

fn native_strip_image_tools(body: &mut Value, disabled: bool) {
    let Some(object) = body.as_object_mut() else {
        return;
    };
    if let Some(tools) = object.get_mut("tools").and_then(Value::as_array_mut) {
        tools.retain_mut(|tool| native_keep_non_image_tool(tool, disabled));
    }
    let mut drop_choice = false;
    if let Some(choice) = object.get_mut("tool_choice") {
        drop_choice = (disabled && native_image_function(choice, false))
            || choice.as_str() == Some("image_generation")
            || choice.get("type").and_then(Value::as_str) == Some("image_generation")
            || (choice.get("type").and_then(Value::as_str) == Some("tool")
                && choice.get("name").and_then(Value::as_str) == Some("image_generation"));
        if choice.get("type").and_then(Value::as_str) == Some("allowed_tools") {
            if let Some(tools) = choice.get_mut("tools").and_then(Value::as_array_mut) {
                tools.retain_mut(|tool| native_keep_non_image_tool(tool, disabled));
                drop_choice |= tools.is_empty();
            }
        }
    }
    if drop_choice {
        object.remove("tool_choice");
    }
    if let Some(input) = object.get_mut("input").and_then(Value::as_array_mut) {
        for item in input
            .iter_mut()
            .filter(|item| item.get("type").and_then(Value::as_str) == Some("additional_tools"))
        {
            native_strip_image_tools(item, disabled);
        }
        input.retain(|item| {
            item.get("type").and_then(Value::as_str) != Some("additional_tools")
                || item
                    .get("tools")
                    .and_then(Value::as_array)
                    .is_none_or(|tools| !tools.is_empty())
        });
    }
    if let Some(response) = object.get_mut("response") {
        native_strip_image_tools(response, disabled);
    }
    if body.get("tool_choice").and_then(Value::as_str) == Some("required")
        && !native_tool_groups(body).into_iter().any(|group| {
            group
                .get("tools")
                .and_then(Value::as_array)
                .is_some_and(|tools| !tools.is_empty())
        })
    {
        body.as_object_mut().unwrap().remove("tool_choice");
    }
}

fn native_image_source_allowed(
    collection: &CodexLocalAccessCollection,
    account: &CodexAccount,
    model: &str,
) -> bool {
    if native_is_chatgpt_plan_account(account)
        || codex_account::acp_source(account).is_some()
    {
        return false;
    }
    let policy = collection
        .image_generation_account_policies
        .get(&account.id)
        .copied()
        .unwrap_or_default();
    if policy == CodexLocalAccessImageGenerationPolicy::Disabled {
        return false;
    }
    if account.is_api_key_auth()
        && policy != CodexLocalAccessImageGenerationPolicy::Enabled
        && !crate::modules::codex_remote_service::for_routing_account(account).is_some_and(|remote| remote.capabilities.images)
        && !collection
            .image_generation_account_ids
            .contains(&account.id)
    {
        return false;
    }
    native_image_source_model(collection, account, model).is_some()
}

fn native_image_source_model(
    collection: &CodexLocalAccessCollection,
    account: &CodexAccount,
    requested: &str,
) -> Option<String> {
    let requested = native_image_selection_model(collection, requested);
    let selected = collection.image_generation_model.trim();
    if !image_model_matches_selection(requested, selected) {
        return None;
    }
    let configured = collection
        .image_generation_account_models
        .get(&account.id)
        .map(String::as_str);
    let explicit = if requested == selected {
        configured
    } else {
        Some(requested)
    };
    let actual = resolve_image_generation_source_model(account, collection, explicit)?;
    // OAuth sources execute only the exact configured native image ID.
    if !account.is_api_key_auth() && requested != actual {
        return None;
    }
    Some(actual)
}

fn native_image_selection_model<'a>(
    collection: &'a CodexLocalAccessCollection,
    requested: &'a str,
) -> &'a str {
    // Go's Images relay uses the saved model for either bare GPT image name.
    // Explicit variants and custom IDs retain their existing exact matching.
    match requested {
        "gpt-image-2" | "gpt-image-2.5" => collection.image_generation_model.trim(),
        _ => requested,
    }
}

#[cfg(test)]
#[test]
fn regression_image_choice_and_nested_declarations() {
    let original = json!({"response":{
        "tools":[{"type":"function","function":{"name":"image_gen.imagegen"}},
            {"type":"function","name":"imagegen","namespace":"other"},
            {"type":"image_generation"}],
        "tool_choice":{"type":"allowed_tools","tools":[
            {"name":"image_gen.imagegen"},{"name":"inspect"}]}
    }});
    let mut enabled = original.clone();
    native_strip_image_tools(&mut enabled, false);
    assert_eq!(enabled["response"]["tools"].as_array().unwrap().len(), 2);
    assert!(native_image_tool_conflict(&enabled));
    let mut disabled = original;
    native_strip_image_tools(&mut disabled, true);
    assert!(!native_image_tool_conflict(&disabled));
    assert_eq!(disabled["response"]["tools"][0]["namespace"], "other");
    assert_eq!(disabled["response"]["tool_choice"]["tools"], json!([{"name":"inspect"}]));
}
