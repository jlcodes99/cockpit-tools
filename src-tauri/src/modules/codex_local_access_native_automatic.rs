// Reuse the host's public routing/catalog policy, while keeping native wire execution independent.

fn native_xai_base_denied(
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    plan: &NativeModelRoutePlan,
    account: &CodexAccount,
) -> bool {
    if !plan.xai && !codex_account::is_grok_upstream_provider(account) {
        return false;
    }
    let Ok((base, _)) = native_api::grok_thinking::parse_model(&plan.full_model) else {
        return true;
    };
    let upstream_base = base.rsplit('/').next().unwrap_or(&base);
    let excluded =
        |rules: &[String]| native_excluded(rules, &base) || native_excluded(rules, upstream_base);
    excluded(&collection.excluded_models)
        || key.is_some_and(|key| {
            excluded(&key.excluded_models)
                || (!key.allowed_models.is_empty() && !native_excluded(&key.allowed_models, &base))
        })
        || collection
            .account_model_rules
            .iter()
            .any(|rule| rule.account_id == account.id && excluded(&rule.excluded_models))
}

fn native_automatic_route_models(
    collection: &CodexLocalAccessCollection,
    account: &CodexAccount,
) -> Vec<Value> {
    let mut fallback = api_service_supported_codex_model_ids();
    if !fallback.iter().any(|model| native_is_reserve_model(model)) {
        fallback.push(CODEX_GPT_RESERVE_MODEL_ID.into());
    }
    automatic_api_service_route_models(collection, account, &fallback)
}

fn native_automatic_upstream_models(
    collection: &CodexLocalAccessCollection,
    account: &CodexAccount,
) -> Vec<String> {
    native_automatic_route_models(collection, account)
        .iter()
        .filter_map(|entry| entry["upstreamModel"].as_str().map(str::to_owned))
        .collect()
}

fn native_gateway_vision_fallback(
    gateway: &CodexLocalAccessProviderGateway,
    account: &CodexAccount,
) -> Option<String> {
    let models = native_gateway_models(gateway);
    if let Some(explicit) = gateway
        .vision_routing_model
        .as_deref()
        .or(account.api_vision_routing_model.as_deref())
        .filter(|model| !model.trim().is_empty())
    {
        let matched = models
            .iter()
            .find(|model| model.eq_ignore_ascii_case(explicit.trim()))?;
        return (native_model_vision_capability(Some(gateway), account, matched) == Some(true))
            .then(|| matched.clone());
    }
    let mut supported = models
        .into_iter()
        .filter(|model| native_model_vision_capability(Some(gateway), account, model) == Some(true));
    let selected = supported.next()?;
    supported.next().is_none().then_some(selected)
}

fn native_account_model_vision(account: &CodexAccount, model: &str) -> bool {
    native_account_vision_capability(account, model) == Some(true)
}

fn native_account_vision_capability(account: &CodexAccount, model: &str) -> Option<bool> {
    native_model_vision_capability(None, account, model)
}

fn native_model_vision_capability(
    gateway: Option<&CodexLocalAccessProviderGateway>,
    account: &CodexAccount,
    model: &str,
) -> Option<bool> {
    let model = model.trim();
    gateway
        .and_then(|gateway| {
            gateway.model_capabilities.iter()
                .find(|(name, _)| name.trim().eq_ignore_ascii_case(model))
                .map(|(_, capability)| capability.supports_vision)
        })
        .or_else(|| {
            account.api_model_vision_support.iter()
                .find(|(name, _)| name.trim().eq_ignore_ascii_case(model))
                .map(|(_, vision)| *vision)
        })
        .or_else(|| {
            (gateway.is_some_and(|gateway| gateway.supports_vision)
                || account.api_supports_vision
                || automatic_api_service_account_model_vision(account, model))
                .then_some(true)
        })
        .or_else(|| {
            // The exact bundled DeepSeek IDs explicitly declare their modalities.
            // Future IDs only have a generic template and keep unknown capability.
            if !codex_protocol::is_known_deepseek_model(model) {
                return None;
            }
            codex_protocol::deepseek_model_template(model)?
                .get("input_modalities")?
                .as_array()
                .map(|modalities| modalities.iter().any(|value| value == "image"))
        })
}

fn native_automatic_vision_fallback(
    collection: &CodexLocalAccessCollection,
    account: &CodexAccount,
) -> Option<String> {
    let models = native_automatic_upstream_models(collection, account);
    let mut capabilities = account.clone();
    for model in &models {
        if let Some(supports_vision) = native_account_vision_capability(account, model) {
            capabilities.api_model_vision_support.insert(model.clone(), supports_vision);
        }
    }
    let selected = automatic_api_service_vision_routing_model(&capabilities, &models)?;
    native_account_model_vision(account, &selected).then_some(selected)
}

fn native_plan_vision_model(
    collection: &CodexLocalAccessCollection,
    plan: &NativeModelRoutePlan,
    account: &CodexAccount,
    model: &str,
) -> String {
    if plan.xai || codex_account::is_grok_upstream_provider(account) {
        return model.to_owned();
    }
    if let Some(gateway) = plan.gateway.as_ref() {
        if native_model_vision_capability(Some(gateway), account, model) == Some(false) {
            if let Some(vision) = native_gateway_vision_fallback(gateway, account) {
                return vision;
            }
        }
    } else if plan.automatic
        && native_account_vision_capability(account, model) == Some(false)
        && automatic_api_service_provider_route_eligible(
            account,
            || native_automatic_upstream_models(collection, account),
        )
    {
        if let Some(vision) = native_automatic_vision_fallback(collection, account) {
            return vision;
        }
    }
    model.to_owned()
}

fn native_catalog_vision(
    collection: &CodexLocalAccessCollection,
    plan: &NativeModelRoutePlan,
    account: &CodexAccount,
    upstream: &str,
) -> bool {
    if let Some(gateway) = plan.gateway.as_ref() {
        return match native_model_vision_capability(Some(gateway), account, upstream) {
            Some(true) => true,
            Some(false) => native_gateway_vision_fallback(gateway, account).is_some(),
            None => false,
        };
    }
    if plan.automatic && account.is_api_key_auth() {
        return match native_account_vision_capability(account, upstream) {
            Some(true) => true,
            Some(false) => {
                automatic_api_service_provider_route_eligible(account, || {
                    native_automatic_upstream_models(collection, account)
                }) && native_automatic_vision_fallback(collection, account).is_some()
            }
            None => false,
        };
    }
    account
        .api_model_vision_support
        .iter()
        .find(|(model, _)| model.eq_ignore_ascii_case(upstream))
        .map(|(_, vision)| *vision)
        .unwrap_or(account.api_supports_vision)
}

fn native_prepare_provider_vision_body(
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    account: &CodexAccount,
    mut body: Value,
) -> Value {
    if crate::modules::codex_remote_service::is_known_account(account) {return body;}
    if codex_account::is_grok_upstream_provider(account) {
        return body;
    }
    let model = body["model"].as_str().unwrap_or_default();
    let gateway = key
        .and_then(|key| key.provider_gateway.as_ref())
        .or_else(|| {
            key.and_then(|key| key.model_routing.as_ref())
                .and_then(|routing| {
                    routing
                        .routes
                        .iter()
                        .find(|route| {
                            route.provider_account_id == account.id
                                && native_gateway_models(&route.provider_gateway)
                                    .iter()
                                    .any(|candidate| candidate.eq_ignore_ascii_case(model))
                        })
                        .map(|route| &route.provider_gateway)
                })
        });
    let unsupported = if let Some(gateway) = gateway {
        native_model_vision_capability(Some(gateway), account, model) == Some(false)
    } else {
        key.is_none_or(|key| key.model_routing.is_none() && key.provider_gateway.is_none())
            && native_account_vision_capability(account, model) == Some(false)
            && automatic_api_service_provider_route_eligible(account, || {
                native_automatic_upstream_models(collection, account)
            })
    };
    if unsupported {
        let text_type = if body.get("messages").is_some() {
            "text"
        } else {
            "input_text"
        };
        for field in ["input", "messages", "response"] {
            if let Some(content) = body.get_mut(field) {
                native_omit_vision_content(content, text_type);
            }
        }
    }
    body
}

fn native_omit_vision_content(value: &mut Value, text_type: &str) {
    match value {
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| native_omit_vision_content(item, text_type)),
        Value::Object(item) => {
            if item
                .get("type")
                .and_then(Value::as_str)
                .is_some_and(|kind| {
                    matches!(
                        kind.trim().to_ascii_lowercase().as_str(),
                        "input_image" | "image_url" | "image"
                    )
                })
            {
                *value = json!({"type":text_type,"text":"[Image omitted because the current model does not support image input.]"});
            } else {
                for field in ["content", "parts", "input", "messages", "response"] {
                    if let Some(content) = item.get_mut(field) {
                        native_omit_vision_content(content, text_type);
                    }
                }
            }
        }
        _ => {}
    }
}
