const ANTIGRAVITY_ACP_PREFIX: &str = "antigravity/";
const ANTIGRAVITY_ACP_SOURCE_PREFIX: &str = "antigravity-oauth:";
const WORKBUDDY_ACP_PREFIX: &str = "workbuddy/";
pub(crate) const ACP_CODEX_INSTRUCTIONS: &str = "You are a coding assistant in Codex. Follow the user and project instructions. Use Codex tools for local workspace actions. Codex handles permissions and approvals.

For substantial multi-step tasks, send a brief progress message in the user's language before the first tool call explaining what you will check or do. \
As work progresses, share useful findings, changes of plan, or a short update during longer stretches of work. \
Use ordinary assistant text between tool calls and continue working without waiting for a reply. \
Summarize verified progress and the next step. Group related actions and avoid narrating each command, repeating updates, or exposing private reasoning. \
Skip progress messages for simple requests, strict output formats, or when the user asks for only the final answer.";

fn antigravity_acp_model_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 160
        && !matches!(
            value,
            "auto" | "default" | "enabled" | "antigravity-default"
        )
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-._/:".contains(&byte))
}

async fn load_antigravity_acp_source(id: &str) -> Result<crate::models::Account, String> {
    if !antigravity_acp_model_id(id) || id.contains(['/', ':']) {
        return Err("ANTIGRAVITY_ACP_SOURCE_UNAVAILABLE".into());
    }
    let account_id = id.to_owned();
    tokio::task::spawn_blocking(move || crate::modules::account::load_account(&account_id))
        .await
        .map_err(|_| "ANTIGRAVITY_ACP_SOURCE_UNAVAILABLE")?
        .map_err(|_| "ANTIGRAVITY_ACP_SOURCE_UNAVAILABLE".to_owned())
        .and_then(|source| {
            if source.id != id
                || source.pending_oauth
                || source.disabled
                || source.token.refresh_token.trim().is_empty()
            {
                Err("ANTIGRAVITY_ACP_SOURCE_UNAVAILABLE".to_owned())
            } else {
                Ok(source)
            }
        })
}

async fn select_antigravity_source(
    source_id: &str,
    model_id: &str,
    shared_catalog: bool,
) -> Result<native_contract::WorkbuddyDelegateSelection, native_contract::ServiceError> {
    let model = model_id
        .strip_prefix(ANTIGRAVITY_ACP_PREFIX)
        .ok_or_else(|| {
            native_error(
                403,
                "model_not_allowed",
                "Select a model from this Antigravity account",
            )
        })?;
    let source = load_antigravity_acp_source(source_id).await.map_err(|_| {
        native_error(
            401,
            "antigravity_acp_source_unavailable",
            "The selected Antigravity account requires authorization",
        )
    })?;
    let generation = workbuddy_delegate_hash(
        &json!([
            source.id,
            source.email,
            source.storage_generation,
            source.token.project_id
        ])
        .to_string(),
    );
    let account_id = format!("{ANTIGRAVITY_ACP_SOURCE_PREFIX}{source_id}");
    Ok(native_contract::WorkbuddyDelegateSelection {
        image_generation: false,
        acp_tools: Default::default(),
        route: native_contract::Route {
            account_id: account_id.clone(),
            session_affinity: None,
            continuity_account_id: None,
            owner_id: account_id,
            installation_profile: None,
            transport_identity: None,
            official_authorization_revision: None,
            official_registration_id: None,
            client_tool_search: None,
            official_fallback_registration_id: None,
            official_fallback_authorization_revision: None,
            authorization_scope_fingerprint: None,
            official_fallback_failure: None,
            base_url: "antigravity-acp://native".into(),
            model: model.into(),
            headers: reqwest::header::HeaderMap::new(),
            client: reqwest::Client::new(),
            proxy_url: None,
            proxy_route: None,
            chatgpt: false,
            chatgpt_plan: false,
            wire_api: native_contract::WireApi::Responses,
            compact_endpoint: None,
            websocket_endpoint: None,
            default_service_tier: None,
            permit: None,
        },
        source_generation: generation,
        access_token: String::new(),
        standalone_cli: None,
        domestic: false,
        effort: String::new(),
        shared_model_catalog: shared_catalog,
        antigravity_source: Some(source),
    })
}

use crate::models::codex_local_access::AcpPoolModel;

async fn probe_antigravity_pool_member(
    member_id: &str,
) -> Result<Vec<AcpPoolModel>, String> {
    probe_antigravity_acp_models(member_id, false).await
}

async fn probe_antigravity_acp_models(
    member_id: &str,
    prefer_current: bool,
) -> Result<Vec<AcpPoolModel>, String> {
    let source_id = member_id
        .strip_prefix(ANTIGRAVITY_ACP_SOURCE_PREFIX)
        .ok_or("ANTIGRAVITY_ACP_SOURCE_UNAVAILABLE")?;
    let source = load_antigravity_acp_source(source_id).await?;
    let raw = timeout(
        Duration::from_secs(45),
        native_api::antigravity_delegate_catalog(source, true),
    )
    .await
    .map_err(|_| "ANTIGRAVITY_ACP_MODEL_DISCOVERY_TIMEOUT".to_owned())??;
    let mut entries = crate::modules::t3code_provider_bindings::build_antigravity_models_from_session(&raw);
    if prefer_current {
        entries.sort_by_key(|entry| entry["isDefault"] != true);
    }
    let native_models: std::collections::HashMap<_, _> = raw["models"]["availableModels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|model| Some((model["modelId"].as_str()?, model)))
        .collect();
    let models = entries
            .into_iter()
            .filter_map(|entry| {
                let id = entry["slug"]
                    .as_str()
                    .filter(|id| antigravity_acp_model_id(id))?;
                let option = &raw["modelThinkingOptions"][id];
                let reasoning_efforts = option["options"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|item| item["value"].as_str())
                    .filter(|effort| {
                        crate::models::codex_local_access::CodexReasoningLevel::parse(effort)
                            .is_some()
                    })
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                let default_reasoning_effort = option["currentValue"]
                    .as_str()
                    .filter(|value| reasoning_efforts.iter().any(|effort| effort == *value))
                    .map(str::to_owned);
                let native_model = native_models.get(id).copied().unwrap_or(&entry);
                Some(AcpPoolModel {
                    context_window: AcpPoolModel::advertised_window(native_model),
                    tool_capabilities: acp_model_tool_capabilities(&raw, native_model),
                    id: id.into(),
                    name: entry["name"].as_str()?.into(),
                    reasoning_efforts,
                    default_reasoning_effort,
                    supports_images: raw["promptCapabilities"]["image"] == true,
                    supports_embedded_context: raw["promptCapabilities"]["embeddedContext"] == true,
                })
            })
            .collect::<Vec<_>>();
    if models.is_empty() {
        return Err("ANTIGRAVITY_ACP_NO_MODELS".into());
    }
    Ok(models)
}

fn acp_pool_models<'a>(
    collection: &'a CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
) -> Vec<(String, &'a str, &'a AcpPoolModel)> {
    acp_pool_models_for_members(collection, key, native_api::workbuddy_cli::eligible_member)
}

fn acp_pool_models_for_members<'a>(
    collection: &'a CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    workbuddy_eligible: impl Fn(&str) -> bool,
) -> Vec<(String, &'a str, &'a AcpPoolModel)> {
    if collection.gateway_mode != CodexLocalAccessGatewayMode::Native
        || key.is_some_and(|key| {
            key.workbuddy_delegate.is_some()
                || key.provider_gateway.is_some()
                || key.model_routing.is_some()
        })
    {
        return Vec::new();
    }
    apply_account_usage_priority(
        native_scoped_account_ids(collection, key),
        &collection.custom_routing_rules,
    )
    .into_iter()
    .filter(|member| collection.account_ids.contains(member))
    .filter(|member| {
        !key.is_some_and(|key| is_antigravity_api_key_id(&key.id))
            || member.starts_with(ANTIGRAVITY_ACP_SOURCE_PREFIX)
    })
    .filter_map(|member| {
        if member.starts_with(WORKBUDDY_ACP_SOURCE_PREFIX) {
            if !workbuddy_eligible(&member) {
                return None;
            }
            collection.workbuddy_account_models.get_key_value(&member)
                .map(|(id, models)| (id, models, WORKBUDDY_ACP_PREFIX))
        } else {
            collection.antigravity_account_models.get_key_value(&member)
                .map(|(id, models)| (id, models, ANTIGRAVITY_ACP_PREFIX))
        }
    })
    .flat_map(|(member, models, prefix)| models.iter().map(move |model| (member.as_str(), model, prefix)))
    .filter_map(|(member, model, prefix)| {
        let id = format!("{prefix}{}", model.id);
        if native_excluded(&collection.excluded_models, &model.id)
            || native_excluded(&collection.excluded_models, &id)
            || key.is_some_and(|key| {
                native_excluded(&key.excluded_models, &model.id)
                    || native_excluded(&key.excluded_models, &id)
            })
            || collection.account_model_rules.iter().any(|rule| {
                rule.account_id == member
                    && (native_excluded(&rule.excluded_models, &model.id)
                        || native_excluded(&rule.excluded_models, &id))
            })
        {
            return None;
        }
        let exposed = key
            .and_then(|key| key.model_prefix.as_deref())
            .filter(|prefix| !prefix.is_empty())
            .map(|prefix| format!("{}/{id}", prefix.trim_end_matches('/')))
            .unwrap_or_else(|| id.clone());
        (native_model_for_key(collection, key, &exposed).ok()? == id)
            .then_some((exposed, member, model))
    })
    .collect()
}

// Group only the display list. Request scheduling still uses acp_pool_models
// in account priority order, including when the API key adds a namespace.
fn acp_pool_display_models<'a>(
    collection: &'a CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
) -> Vec<(String, &'a str, &'a AcpPoolModel)> {
    let mut models = acp_pool_models(collection, key);
    models.sort_by_key(|(_, member, _)| member.starts_with(WORKBUDDY_ACP_SOURCE_PREFIX));
    models
}

include!("codex_local_access_acp_scheduler.rs");

async fn native_acp_pool_selection(
    host: &NativeHostBridge,
    caller: &native_contract::Caller,
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    public_model: &str,
    pinned_member: Option<&str>,
    member_required: bool,
    requested_effort: Option<&str>,
    excluded_members: &[String],
) -> Option<Result<native_contract::WorkbuddyDelegateSelection, native_contract::ServiceError>> {
    if !is_acp_pool_model(public_model, key) {
        return None;
    }
    let workbuddy = !key.is_some_and(|key| is_antigravity_api_key_id(&key.id))
        && (public_model.starts_with(WORKBUDDY_ACP_PREFIX) || public_model.contains("/workbuddy/"));
    let limit = key.and_then(|key| key.max_reasoning_effort.as_ref());
    let allowed_effort = |effort: &str| {
        limit.is_none_or(|limit| {
            crate::models::codex_local_access::CodexReasoningLevel::parse(effort)
                .is_some_and(|level| &level <= limit)
        })
    };
    if requested_effort.is_some_and(|effort| !allowed_effort(effort)) {
        return Some(Err(native_error(
            403,
            "reasoning_effort_exceeds_key_limit",
            "The requested reasoning effort exceeds this API key's maximum",
        )));
    }
    let mut candidates: Vec<_> = acp_pool_models(collection, key).into_iter()
        .filter(|(exposed, member, _)| exposed == public_model
            && (!member_required || Some(*member) == pinned_member))
        .collect();
    // A broken opt-in binding hides all WorkBuddy entries. Report the
    // configuration failure instead of suggesting the model was removed.
    if workbuddy && candidates.is_empty() {
        if let Err(error) = native_api::workbuddy_cli::configured() {
            return Some(Err(error));
        }
    }
    // A busy or rejected member does not change the model's effort contract.
    let requested_effort = acp_requested_effort(
        requested_effort,
        candidates.iter().any(|(_, _, model)| !model.reasoning_efforts.is_empty()),
    );
    candidates.retain(|(_, member, _)| !excluded_members.iter().any(|id| id == member));
    let namespace = native_routing_namespace(caller, public_model, &native_scoped_account_ids(collection, key), None);
    let metrics = match acp_member_metrics(collection, &candidates, pinned_member).await {
        Ok(metrics) => metrics,
        Err(error) => return Some(Err(error)),
    };
    order_acp_members(host, collection, key, &namespace, &mut candidates, pinned_member, &metrics);

    let mut last_error = native_error(
        403,
        if workbuddy { "workbuddy_acp_model_unavailable" } else { "antigravity_acp_model_unavailable" },
        "This model has no active account in this API key's pool",
    );
    for (_, member, model) in candidates {
        if requested_effort
            .is_some_and(|effort| !model.reasoning_efforts.iter().any(|value| value == effort))
        {
            last_error = native_error(
                400,
                if workbuddy { "workbuddy_acp_effort_unavailable" } else { "antigravity_acp_effort_unavailable" },
                "The selected model does not support this reasoning effort",
            );
            continue;
        }
        let default = model.default_reasoning_effort.as_deref().filter(|effort| allowed_effort(effort))
            .or_else(|| model.reasoning_efforts.iter().rev().find(|effort| allowed_effort(effort)).map(String::as_str));
        let selected = if workbuddy {
            let effort = requested_effort.or(default).unwrap_or_default();
            if effort.is_empty() && !model.reasoning_efforts.is_empty() {
                last_error = native_error(403, "reasoning_effort_exceeds_key_limit", "No WorkBuddy reasoning level is available for this key");
                continue;
            }
            select_workbuddy_acp_source(member, &model.id, effort.to_owned(), true).await
        } else {
            let source = member.strip_prefix(ANTIGRAVITY_ACP_SOURCE_PREFIX)?;
            let mut selection = select_antigravity_source(source, &format!("{ANTIGRAVITY_ACP_PREFIX}{}", model.id), true).await;
            if let Some(effort) = requested_effort {
                if let Ok(route) = &mut selection { route.effort = effort.to_owned(); }
            } else if limit.is_some() {
                let Some(default) = default else {
                    last_error = native_error(403, "reasoning_effort_unverifiable", "No verified Antigravity reasoning effort is available");
                    continue;
                };
                if let Ok(route) = &mut selection { route.effort = default.to_owned(); }
            }
            selection
        };
        match selected {
            Ok(mut selection) => {
                selection.acp_tools = model.tool_capabilities;
                return Some(Ok(selection));
            }
            Err(error) => last_error = error,
        }
    }
    Some(Err(last_error))
}

#[cfg(test)]
#[path = "codex_local_access/standalone_workbuddy_tests.rs"]
mod standalone_workbuddy_acp_instance_tests;
#[cfg(test)]
pub(crate) use standalone_workbuddy_acp_instance_tests::{standalone_cli_test_route, standalone_fixture_route, StandaloneTestPool};

fn is_acp_pool_model(slug: &str, key: Option<&CodexLocalAccessApiKey>) -> bool {
    let bare = key
        .and_then(|key| key.model_prefix.as_deref())
        .filter(|prefix| !prefix.is_empty())
        .and_then(|prefix| slug.strip_prefix(prefix.trim_end_matches('/')))
        .and_then(|suffix| suffix.strip_prefix('/'))
        .unwrap_or(slug);
    bare.starts_with(ANTIGRAVITY_ACP_PREFIX) || bare.starts_with(WORKBUDDY_ACP_PREFIX)
}

fn append_acp_pool_catalog(
    catalog: &mut Value,
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
) {
    for (list, field) in [("models", "slug"), ("data", "id")] {
        if let Some(models) = catalog[list].as_array_mut() {
            models.retain(|model| {
                !model[field]
                    .as_str()
                    .is_some_and(|slug| is_acp_pool_model(slug, key))
            });
        }
    }
    let mut models_by_slug = Vec::<(String, AcpPoolModel, bool)>::new();
    let mut slug_indices = HashMap::<String, usize>::new();
    for (slug, account, model) in acp_pool_display_models(collection, key) {
        let window = acp_windows::effective(account, model);
        if let Some(&index) = slug_indices.get(&slug) {
            let existing = &mut models_by_slug[index].1;
            // The same slug can land on any eligible member. Use the smallest
            // known limit within this key's scope, independent of route order.
            existing.context_window = existing.context_window.into_iter().chain(window).min();
            for effort in &model.reasoning_efforts {
                if !existing.reasoning_efforts.contains(effort) {
                    existing.reasoning_efforts.push(effort.clone());
                }
            }
            existing.tool_capabilities.parallel &= model.tool_capabilities.parallel;
            existing.tool_capabilities.web_search &= model.tool_capabilities.web_search;
            existing.supports_images |= model.supports_images;
            existing.supports_embedded_context |= model.supports_embedded_context;
        } else {
            slug_indices.insert(slug.clone(), models_by_slug.len());
            let mut metadata = model.clone();
            metadata.context_window = window;
            models_by_slug.push((slug, metadata, account.starts_with(WORKBUDDY_ACP_SOURCE_PREFIX)));
        }
    }
    let first_acp = catalog["models"].as_array().map_or(0, Vec::len);
    for (slug, model, workbuddy) in models_by_slug {
        let mut efforts = model
            .reasoning_efforts
            .iter()
            .filter(|effort| {
                key.and_then(|key| key.max_reasoning_effort.as_ref())
                    .is_none_or(|limit| {
                        crate::models::codex_local_access::CodexReasoningLevel::parse(effort)
                            .is_some_and(|level| &level <= limit)
                    })
            })
            .cloned()
            .collect::<Vec<_>>();
        efforts.sort_by_key(|effort| {
            crate::models::codex_local_access::CodexReasoningLevel::parse(effort)
        });
        let platform = if workbuddy { "WorkBuddy" } else { "Antigravity" };
        let name = format!("{platform} · {}", model.name);
        let definition = [(slug.clone(), name.clone(), Some(efforts.clone()))];
        let mut item = codex_protocol::build_codex_client_models_response_with_model_definitions_and_reasoning(&definition)
            ["models"][0].clone();
        // An empty override otherwise inherits the generic GPT template levels.
        if efforts.is_empty() {
            item["supported_reasoning_levels"] = json!([]);
        }
        apply_acp_window(&mut item, model.context_window);
        // Retain Codex's user, project and developer messages. ACP supplies its own
        // agent prompt and tool protocol instead of the generic OpenAI model prompt.
        item["model_messages"] = json!({"instructions_template":ACP_CODEX_INSTRUCTIONS});
        item["base_instructions"] = json!(ACP_CODEX_INSTRUCTIONS);
        item["prefer_websockets"] = json!(false);
        item["supports_search_tool"] = json!(true);
        item["input_modalities"] = if model.supports_images {
            json!(["text", "image"])
        } else {
            json!(["text"])
        };
        item["tool_mode"] = json!("direct");
        item["supports_parallel_tool_calls"] = json!(model.tool_capabilities.parallel);
        item["supports_web_search"] = json!(model.tool_capabilities.web_search);
        item["supports_reasoning_summaries"] = json!(true);
        item["default_reasoning_level"] = json!(model
            .default_reasoning_effort
            .as_ref()
            .filter(|effort| efforts.contains(effort))
            .or_else(|| efforts.last()));
        if let Some(models) = catalog.get_mut("models").and_then(Value::as_array_mut) {
            models.push(item);
        }
        if let Some(data) = catalog.get_mut("data").and_then(Value::as_array_mut) {
            let mut entry = json!({"id":slug,"object":"model","created":0,"owned_by":if workbuddy { "workbuddy" } else { "antigravity" },
                "display_name":name,"capabilities":["completion","tools"],"supported_endpoints":["responses"],
                "supports_websockets":true,"supports_images":model.supports_images,"supported_reasoning_levels":efforts,
                "supports_web_search":model.tool_capabilities.web_search,"supports_parallel_tool_calls":model.tool_capabilities.parallel});
            apply_acp_window(&mut entry, model.context_window);
            data.push(entry);
        }
    }
    if let Some(models) = catalog.get_mut("models").and_then(Value::as_array_mut) {
        assign_acp_catalog_priorities(models, first_acp);
    }
}

#[cfg(test)]
mod antigravity_pool_tests {
    use super::*;

    #[test]
    fn acp_pool_display_order_ignores_template_priority_and_preserves_platform_order() {
        let mut pool = new_empty_local_access_collection().unwrap();
        pool.gateway_mode = CodexLocalAccessGatewayMode::Native;
        let wb = "workbuddy-oauth:one".to_owned();
        let ag = "antigravity-oauth:two".to_owned();
        pool.account_ids = vec![wb.clone(), ag.clone()];
        let mut models = acp_instance_tests::fixture(AcpLaunchPlatform::Workbuddy).acp_models;
        models[0].reasoning_efforts.clear();
        models[0].default_reasoning_effort = None;
        models[1].id = "deepseek-v4-pro".into();
        models[1].name = "DeepSeek-V4-Pro".into();
        pool.workbuddy_account_models.insert(wb, models);
        pool.antigravity_account_models.insert(
            ag,
            acp_instance_tests::fixture(AcpLaunchPlatform::Antigravity).acp_models,
        );
        let mut key = build_local_access_api_key(None);
        key.model_prefix = Some("team".into());
        let mut catalog = json!({
            "models":[{"slug":"gpt-6.2-astra","priority":2},{"slug":"gpt-6.1-terra","priority":3},
                {"slug":"gpt-reserve","priority":11},{"slug":"team/workbuddy/deepseek-v4-pro","priority":2}],
            "data":[{"id":"gpt-6.2-astra"},{"id":"gpt-6.1-terra"},{"id":"gpt-reserve"}]
        });
        native_api::workbuddy_cli::TEST_PROFILES.sync_scope(
            vec![native_api::workbuddy_cli::Binding::fixture("workbuddy-oauth:one")],
            || append_acp_pool_catalog(&mut catalog, &pool, Some(&key)),
        );
        let expected = [
            "gpt-6.2-astra", "gpt-6.1-terra", "gpt-reserve",
            "team/antigravity/alpha", "team/antigravity/beta",
            "team/workbuddy/alpha", "team/workbuddy/deepseek-v4-pro",
        ];
        let models = catalog["models"].as_array().unwrap();
        assert_eq!(models.iter().map(|m| m["slug"].as_str().unwrap()).collect::<Vec<_>>(), expected);
        assert_eq!(catalog["data"].as_array().unwrap().iter()
            .map(|m| m["id"].as_str().unwrap()).collect::<Vec<_>>(), expected);
        assert!(models.windows(2).all(|m| m[0]["priority"].as_i64().unwrap() < m[1]["priority"].as_i64().unwrap()));
        assert_eq!(models[2]["priority"], 11);
        assert_eq!(models[5]["supported_reasoning_levels"], json!([]));
        assert_eq!(models[5]["default_reasoning_level"], Value::Null);
        assert_eq!(catalog["data"][5]["supported_reasoning_levels"], json!([]));
        assert_eq!(models[6]["default_reasoning_level"], "low");
        for model in &models[..3] {
            assert!(model.get("base_instructions").is_none());
            assert!(model.get("model_messages").is_none());
        }
        for model in &models[3..] {
            assert_eq!(model["base_instructions"], ACP_CODEX_INSTRUCTIONS);
            assert_eq!(model["model_messages"]["instructions_template"], ACP_CODEX_INSTRUCTIONS);
        }
        let previous = catalog.clone();
        native_api::workbuddy_cli::TEST_PROFILES.sync_scope(
            vec![native_api::workbuddy_cli::Binding::fixture("workbuddy-oauth:one")],
            || append_acp_pool_catalog(&mut catalog, &pool, Some(&key)),
        );
        assert_eq!(catalog, previous);
    }

    #[test]
    fn custom_profile_catalog_hides_unselected_acp_models_without_changing_the_pool() {
        let mut catalog = json!({
            "models": [{"slug":"workbuddy/selected"},{"slug":"workbuddy/other"},{"slug":"antigravity/other"},{"slug":"gpt-image-2"}],
            "data": [{"id":"workbuddy/selected"},{"id":"workbuddy/other"},{"id":"antigravity/other"}],
        });
        let original = catalog.clone();
        let selected = [crate::models::codex::CodexExperimentalModelDefinition {
            model_id: "workbuddy/selected".into(),
            display_name: "Selected".into(),
            reasoning_efforts: None,
            default_reasoning_effort: None,
            ultra_reasoning_effort: None,
            context_window: None,
            auto_compact_token_limit: None,
        }];
        retain_custom_profile_acp_models(&mut catalog, None, &selected);
        assert_eq!(catalog["models"], json!([{"slug":"workbuddy/selected"},{"slug":"gpt-image-2"}]));
        assert_eq!(catalog["data"], json!([{"id":"workbuddy/selected"}]));
        assert_eq!(original["data"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn antigravity_pool_catalog_respects_existing_key_scope_and_model_efforts() {
        let mut collection = new_empty_local_access_collection().unwrap();
        collection.gateway_mode = CodexLocalAccessGatewayMode::Native;
        let first = "antigravity-oauth:account-one".to_owned();
        let second = "antigravity-oauth:account-two".to_owned();
        collection.account_ids = vec![first.clone(), second.clone()];
        let model = AcpPoolModel {
            context_window: Some(128_000),
            tool_capabilities: Default::default(),
            id: "gemini-4-carbon".into(),
            name: "Gemini 4 Carbon".into(),
            reasoning_efforts: vec!["low".into(), "medium".into(), "high".into()],
            default_reasoning_effort: Some("high".into()),
            supports_images: true,
            supports_embedded_context: false,
        };
        collection
            .antigravity_account_models
            .insert(first.clone(), vec![model.clone()]);
        collection
            .antigravity_account_models
            .insert(second.clone(), vec![model]);
        let mut catalog = json!({"models":[{"slug":"gpt-6"}],"data":[{"id":"gpt-6"}]});
        append_acp_pool_catalog(&mut catalog, &collection, None);
        assert_eq!(catalog["models"].as_array().unwrap().len(), 2);
        assert_eq!(catalog["models"][1]["slug"], "antigravity/gemini-4-carbon");
        assert_eq!(catalog["models"][1]["context_window"], 128000);
        assert_eq!(catalog["models"][1]["auto_compact_token_limit"], 115200);
        assert_eq!(catalog["models"][1]["supports_parallel_tool_calls"], true);
        assert_eq!(catalog["models"][1]["supports_search_tool"], true);
        assert_eq!(
            catalog["models"][1]["supported_reasoning_levels"][1]["effort"],
            "medium"
        );
        assert_eq!(catalog["models"][1]["default_reasoning_level"], "high");
        collection.antigravity_account_models.get_mut(&second).unwrap()[0]
            .tool_capabilities.web_search = false;
        append_acp_pool_catalog(&mut catalog, &collection, None);
        assert_eq!(catalog["models"][1]["supports_web_search"], false);
        assert_eq!(catalog["models"][1]["supports_search_tool"], true);
        let mut key = build_local_access_api_key(None);
        key.inherit_account_pool = Some(false);
        key.account_ids = vec![first.clone()];
        append_acp_pool_catalog(&mut catalog, &collection, Some(&key));
        assert_eq!(catalog["models"][1]["supports_web_search"], true);
        key.account_ids = vec!["unrelated".into()];
        append_acp_pool_catalog(&mut catalog, &collection, Some(&key));
        assert_eq!(catalog["models"].as_array().unwrap().len(), 1);
        key.account_ids = vec![second.clone()];
        collection.paused_account_ids.push(second);
        append_acp_pool_catalog(&mut catalog, &collection, Some(&key));
        assert_eq!(catalog["models"].as_array().unwrap().len(), 1);
    }
}
