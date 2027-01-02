use crate::models::codex_local_access::{AcpDesktopCatalog, CodexReasoningLevel};
use crate::modules::codex_native_api::desktop_effort::{
    workbuddy_flash_display_effort, WORKBUDDY_EFFORT_HEADER, WORKBUDDY_FLASH_MODEL,
};

const ACP_DESKTOP_CATALOG: &str = "cockpit-acp-models.json";
const ACP_DESKTOP_EFFORT_FORMAT: &str = "_cockpit_workbuddy_effort_order";

fn acp_desktop_display_models(
    platform: AcpLaunchPlatform,
    mut models: Vec<AcpPoolModel>,
) -> Vec<AcpPoolModel> {
    if let Some(model) = models.iter_mut().find(|model| {
        WORKBUDDY_FLASH_MODEL.strip_prefix(platform.model_prefix()) == Some(model.id.as_str())
    }) {
        model.reasoning_efforts = model
            .reasoning_efforts
            .iter()
            .filter_map(|effort| workbuddy_flash_display_effort(effort).map(str::to_owned))
            .collect();
        model.default_reasoning_effort = model
            .default_reasoning_effort
            .as_deref()
            .and_then(workbuddy_flash_display_effort)
            .map(str::to_owned)
            .or_else(|| model.reasoning_efforts.last().cloned());
    }
    models
}

async fn discover_acp_desktop_models(
    platform: AcpLaunchPlatform,
    source_id: &str,
) -> Result<Vec<AcpPoolModel>, String> {
    match platform {
        AcpLaunchPlatform::Workbuddy => {
            let raw = timeout(
                Duration::from_secs(45),
                load_workbuddy_delegate_catalog(source_id.to_owned(), None),
            )
            .await
            .map_err(|_| "WORKBUDDY_DELEGATE_CATALOG_UNAVAILABLE")??;
            Ok(workbuddy_desktop_models(&raw))
        }
        AcpLaunchPlatform::Antigravity => {
            probe_antigravity_acp_models(&format!("{}{source_id}", platform.source_prefix()), true)
                .await
        }
    }
}

fn acp_model_tool_capabilities(
    raw: &Value,
    entry: &Value,
) -> crate::models::codex_local_access::AcpToolCapabilities {
    let available = |field: &str| {
        entry["_meta"][field] != false
            && entry[field] != false
            && raw["promptCapabilities"][field] != false
    };
    crate::models::codex_local_access::AcpToolCapabilities {
        parallel: available("supportsParallelToolCalls"),
        web_search: available("supportsWebSearch"),
    }
}

fn workbuddy_desktop_models(raw: &Value) -> Vec<AcpPoolModel> {
    let current = raw
        .pointer("/models/currentModelId")
        .and_then(Value::as_str);
    let active = workbuddy_delegate_parse_catalog(raw).ok();
    let mut models = Vec::new();
    let mut seen = HashSet::new();
    for entry in raw
        .pointer("/models/availableModels")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(id) = entry["modelId"]
            .as_str()
            .filter(|id| antigravity_acp_model_id(id))
        else {
            continue;
        };
        if !seen.insert(id.to_ascii_lowercase()) {
            continue;
        }
        let mut efforts = entry
            .pointer("/_meta/effortOptions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|option| option.as_str().or_else(|| option["value"].as_str()))
            .filter(|value| CodexReasoningLevel::parse(value).is_some())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let mut preferred = entry
            .pointer("/_meta/defaultEffort")
            .and_then(Value::as_str);
        if let Some(active) = active
            .as_ref()
            .filter(|active| active.current_model_id == id)
        {
            efforts.retain(|effort| active.reasoning_efforts.contains(effort));
            preferred = active.current_reasoning_effort.as_deref().or(preferred);
        }
        efforts.sort_by_key(|effort| CodexReasoningLevel::parse(effort));
        efforts.dedup();
        let default_reasoning_effort = preferred
            .and_then(|value| efforts.iter().find(|effort| effort.as_str() == value))
            .or_else(|| efforts.last())
            .cloned();
        models.push(AcpPoolModel {
            context_window: AcpPoolModel::advertised_window(entry),
            tool_capabilities: acp_model_tool_capabilities(raw, entry),
            id: id.into(),
            name: entry["name"].as_str().unwrap_or(id).into(),
            reasoning_efforts: efforts,
            default_reasoning_effort,
            supports_images: raw["promptCapabilities"]["image"] == true
                && entry["_meta"]["supportsImages"] == true,
            supports_embedded_context: raw["promptCapabilities"]["embeddedContext"] == true,
        });
    }
    models.sort_by_key(|model| current != Some(model.id.as_str()));
    models
}

fn acp_desktop_model_prefix(config: &CodexLocalAccessWorkbuddyDelegate) -> &'static str {
    if config
        .provider_account_id
        .starts_with(ANTIGRAVITY_ACP_SOURCE_PREFIX)
    {
        ANTIGRAVITY_ACP_PREFIX
    } else {
        WORKBUDDY_ACP_PREFIX
    }
}

fn acp_desktop_effort_allowed(key: &CodexLocalAccessApiKey, effort: &str) -> bool {
    CodexReasoningLevel::parse(effort).is_some_and(|level| {
        key.max_reasoning_effort
            .as_ref()
            .is_none_or(|limit| &level <= limit)
    })
}

fn acp_requested_effort(requested: Option<&str>, has_levels: bool) -> Option<&str> {
    requested.filter(|value| has_levels || CodexReasoningLevel::parse(value).is_none())
}

fn acp_desktop_select_effort(
    key: &CodexLocalAccessApiKey,
    model: &AcpPoolModel,
    requested: Option<&str>,
) -> Result<String, native_contract::ServiceError> {
    let requested = acp_requested_effort(requested, !model.reasoning_efforts.is_empty());
    if model.reasoning_efforts.is_empty() && requested.is_none() {
        return Ok(String::new());
    }
    if let Some(effort) = requested {
        if !model.reasoning_efforts.iter().any(|item| item == effort) {
            return Err(native_error(
                400,
                "acp_effort_unavailable",
                "The selected model does not support this reasoning effort",
            ));
        }
        if !acp_desktop_effort_allowed(key, effort) {
            return Err(native_error(
                403,
                "reasoning_effort_exceeds_key_limit",
                "The requested reasoning effort exceeds this API key's maximum",
            ));
        }
        return Ok(effort.to_owned());
    }
    model
        .default_reasoning_effort
        .iter()
        .chain(model.reasoning_efforts.iter().rev())
        .find(|effort| acp_desktop_effort_allowed(key, effort))
        .cloned()
        .ok_or_else(|| {
            native_error(
                403,
                "reasoning_effort_unverifiable",
                "This API key does not allow any of the model's reasoning levels",
            )
        })
}

fn acp_desktop_visible_models(
    collection: &CodexLocalAccessCollection,
    key: &CodexLocalAccessApiKey,
    config: &CodexLocalAccessWorkbuddyDelegate,
) -> Result<Vec<AcpPoolModel>, native_contract::ServiceError> {
    let prefix = acp_desktop_model_prefix(config);
    let mut visible = Vec::new();
    for item in key
        .acp_desktop_catalog
        .iter()
        .flat_map(|catalog| &catalog.models)
    {
        let slug = format!("{prefix}{}", item.id);
        match workbuddy_delegate_validate_key_scope(collection, key, config, &slug) {
            Ok(()) => {}
            Err(error) if error.code == "model_not_allowed" => continue,
            Err(error) => return Err(error),
        }
        let Ok(default) = acp_desktop_select_effort(key, item, None) else {
            continue;
        };
        let mut item = item.clone();
        item.context_window = acp_windows::effective(&config.provider_account_id, &item);
        item.default_reasoning_effort = (!default.is_empty()).then_some(default);
        item.reasoning_efforts
            .retain(|effort| acp_desktop_effort_allowed(key, effort));
        visible.push(item);
    }
    Ok(visible)
}

fn apply_acp_window(model: &mut Value, capacity: Option<i64>) {
    if let Some(window) = capacity.filter(|w| *w > 0) {
        // ACP reports its usable capacity. Codex otherwise applies a second
        // 95% reduction even though auto-compaction already has its own margin.
        model["effective_context_window_percent"] = json!(100);
        model["context_window"] = json!(window);
        model["max_context_window"] = json!(window);
        model["auto_compact_token_limit"] = json!(codex_protocol::derived_auto_compact_token_limit(window));
    }
}

// Codex sorts by priority. A provider template (e.g. DeepSeek V4 Pro) may
// carry a rank from its own catalog, unrelated to this instance's model order.
fn assign_acp_catalog_priorities(models: &mut [Value], first_acp: usize) {
    let (existing, acp) = models.split_at_mut(first_acp);
    if acp.is_empty() {
        return;
    }
    let mut next = existing.iter()
        .filter_map(|model| model["priority"].as_i64())
        .max()
        .unwrap_or_default()
        .saturating_add(1)
        .max(1000);
    for model in acp {
        model["priority"] = json!(next);
        next = next.saturating_add(1);
    }
}

fn acp_desktop_model_catalog(prefix: &str, models: &[AcpPoolModel]) -> Value {
    let definitions = models
        .iter()
        .map(|model| (format!("{prefix}{}", model.id), model.name.clone(), None))
        .collect::<Vec<_>>();
    let mut catalog =
        codex_protocol::build_codex_client_models_response_with_model_definitions_and_reasoning(
            &definitions,
        );
    if let Some(items) = catalog["models"].as_array_mut() {
        assign_acp_catalog_priorities(items, 0);
        for (model, metadata) in items.iter_mut().zip(models) {
            apply_acp_window(model, metadata.context_window);
            model["model_messages"] = json!({"instructions_template": ACP_CODEX_INSTRUCTIONS});
            model["base_instructions"] = json!(ACP_CODEX_INSTRUCTIONS);
            model["prefer_websockets"] = json!(false);
            model["supports_search_tool"] = json!(true);
            model["input_modalities"] = if metadata.supports_images {
                json!(["text", "image"])
            } else {
                json!(["text"])
            };
            model["tool_mode"] = json!("direct");
            model["supports_parallel_tool_calls"] = json!(metadata.tool_capabilities.parallel);
            model["supports_web_search"] = json!(metadata.tool_capabilities.web_search);
            model["supports_reasoning_summaries"] = json!(true);
            model["default_reasoning_level"] = json!(metadata.default_reasoning_effort);
            model["supported_reasoning_levels"] = Value::Array(
                metadata
                    .reasoning_efforts
                    .iter()
                    .map(|effort| codex_protocol::canonical_reasoning_level_entry(effort))
                    .collect(),
            );
        }
    }
    catalog
}

fn acp_desktop_api_catalog(
    config: &CodexLocalAccessWorkbuddyDelegate,
    models: &[AcpPoolModel],
) -> Value {
    let prefix = acp_desktop_model_prefix(config);
    let owner = prefix.trim_end_matches('/');
    let mut catalog = acp_desktop_model_catalog(prefix, models);
    let data = models.iter().map(|model| {
        let mut item = json!({
        "id":format!("{prefix}{}", model.id), "object":"model", "created":0, "owned_by":owner,
        "display_name":model.name, "capabilities":["completion","tools"],
        "supported_endpoints":["responses"], "supports_websockets":true,
        "supports_images":model.supports_images, "supports_hosted_tools":false,
        "supports_web_search":model.tool_capabilities.web_search,"supports_parallel_tool_calls":model.tool_capabilities.parallel,
        "model_info":{"upstream_id":model.id,"supported_reasoning_efforts":model.reasoning_efforts,
            "default_reasoning_effort":model.default_reasoning_effort}
        });
        apply_acp_window(&mut item, model.context_window);
        item
    }).collect();
    catalog["object"] = json!("list");
    catalog["data"] = Value::Array(data);
    catalog
}

#[cfg(test)]
mod acp_desktop_tests {
    use super::*;

    #[test]
    fn acp_desktop_order_follows_the_provider_even_for_recognized_deepseek_models() {
        let models = workbuddy_desktop_models(&json!({"models":{"availableModels":[
            {"modelId":"first"}, {"modelId":"deepseek-v4-pro"}, {"modelId":"deepseek-v4.1-flash"}
        ]}}));
        for prefix in [WORKBUDDY_ACP_PREFIX, ANTIGRAVITY_ACP_PREFIX] {
            let catalog = acp_desktop_model_catalog(prefix, &models);
            let entries = catalog["models"].as_array().unwrap();
            assert_eq!(entries.len(), 3);
            assert_eq!(entries[1]["slug"], format!("{prefix}deepseek-v4-pro"));
            assert!(entries.windows(2).all(|pair|
                pair[0]["priority"].as_i64().unwrap() < pair[1]["priority"].as_i64().unwrap()
            ));
        }
    }

    #[test]
    fn acp_desktop_respects_agent_capability_overrides() {
        let models = workbuddy_desktop_models(&json!({"models":{"availableModels":[
            {"modelId":"model-a","_meta":{"supportsParallelToolCalls":false,"supportsWebSearch":false}},
            {"modelId":"model-b","_meta":{"contextWindow":64000}}
        ]}}));
        let catalog = acp_desktop_model_catalog(WORKBUDDY_ACP_PREFIX, &models);
        assert_eq!(catalog["models"][1]["context_window"], 64000);
        assert_eq!(catalog["models"][1]["auto_compact_token_limit"], 57600);
        for key in ["supports_web_search", "supports_parallel_tool_calls"] {
            assert_eq!(catalog["models"][0][key], false);
            assert_eq!(catalog["models"][1][key], true);
        }
        assert_eq!(catalog["models"][0]["supports_search_tool"], true);
    }

    #[test]
    fn workbuddy_flash_desktop_shows_first_three_efforts_and_migrates_the_saved_default() {
        let platform = AcpLaunchPlatform::Workbuddy;
        let raw = workbuddy_desktop_models(&json!({
            "promptCapabilities":{"image":true,"embeddedContext":true},
            "models": {
                "currentModelId":"fixture-model",
                "availableModels":[
                    {"modelId":"fixture-model","name":"Fixture","_meta":{"effortOptions":["low"],"supportsImages":true}},
                    {"modelId":"deepseek-v4.1-flash","name":"DeepSeek-V4.1-Flash","_meta":{"effortOptions":["low","high","max"]}}
                ]
            },
            "configOptions":[{"id":"thinking","currentValue":"low","options":[{"value":"low"}]}]
        }));
        let visible = acp_desktop_display_models(platform, raw.clone());
        assert_eq!(visible[0], raw[0]);
        assert!(visible[0].supports_images && visible[0].supports_embedded_context);
        assert!(!visible[1].supports_images);
        assert_eq!(visible[1].reasoning_efforts, ["low", "medium", "high"]);
        assert_eq!(visible[1].default_reasoning_effort.as_deref(), Some("high"));
    }

    fn fixture_models() -> Vec<AcpPoolModel> {
        workbuddy_desktop_models(&json!({
            "models": {
                "currentModelId": "fixture-model",
                "availableModels": [
                    {"modelId":"other-model","name":"Other Model","_meta":{"effortOptions":["medium","high"]}},
                    {"modelId":"fixture-model","name":"Fixture Model","_meta":{"effortOptions":["low","high","enabled"]}},
                    {"modelId":"plain-model","name":"Plain Model"}
                ]
            },
            "configOptions":[{"id":"thinking","currentValue":"low","options":[{"value":"low"}]}]
        }))
    }

    #[test]
    fn scoped_catalog_upgrade_keeps_the_exact_source_and_survives_stale_saves() {
        let mut stale = new_empty_local_access_collection().unwrap();
        stale.gateway_mode = CodexLocalAccessGatewayMode::Native;
        let config = CodexLocalAccessWorkbuddyDelegate {
            provider_account_id: "workbuddy-oauth:fixture".into(),
            public_model: "workbuddy/fixture-model".into(),
            model_id: "fixture-model".into(),
            reasoning_effort: "low".into(),
        };
        let mut key = build_local_access_api_key(None);
        key.inherit_account_pool = Some(false);
        key.account_ids = vec![config.provider_account_id.clone()];
        key.allowed_models = vec![config.public_model.clone()];
        key.workbuddy_delegate = Some(config.clone());
        stale.api_keys = vec![key.clone()];
        assert!(workbuddy_delegate_validate_key_scope(
            &stale,
            &key,
            &config,
            "workbuddy/other-model"
        )
        .is_err());

        let models = fixture_models();
        key.allowed_models = models
            .iter()
            .map(|model| format!("workbuddy/{}", model.id))
            .collect();
        key.acp_desktop_catalog = Some(AcpDesktopCatalog {
            revision: 1,
            models,
        });
        merge_workbuddy_delegate_revocations(&mut stale, &[key], &[]);
        let key = &stale.api_keys[0];
        use crate::modules::codex_native_api::workbuddy_cli::{Binding, TEST_PROFILES};
        let visible = TEST_PROFILES.sync_scope(
            vec![Binding::fixture(&config.provider_account_id)],
            || acp_desktop_visible_models(&stale, key, &config).unwrap(),
        );
        assert_eq!(
            acp_desktop_api_catalog(&config, &visible)["data"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        assert_eq!(
            acp_desktop_select_effort(key, &visible[1], Some("medium")).unwrap(),
            "medium"
        );
        assert!(acp_desktop_select_effort(key, &visible[1], Some("low")).is_err());
        assert_eq!(acp_desktop_select_effort(key, &visible[2], Some("xhigh")).unwrap(), "");
        assert!(acp_desktop_select_effort(key, &visible[2], Some("invalid")).is_err());
        assert_eq!(
            acp_desktop_select_effort(key, &visible[2], Some("none")).unwrap(),
            ""
        );
        assert!(workbuddy_delegate_validate_key_scope(
            &stale,
            key,
            &config,
            "antigravity/other-model"
        )
        .is_err());
        assert!(workbuddy_delegate_validate_key_scope(
            &stale,
            key,
            &config,
            "workbuddy/undeclared"
        )
        .is_err());
    }
}
