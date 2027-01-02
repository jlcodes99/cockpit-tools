use super::*;
use crate::models::codex::CodexExperimentalModelDefinition;

// A mixed picker is temporary. Its allowed provider IDs come from the live
// routes, never from the profile's (potentially much wider) API Service list.
fn mixed_profile_catalog(
    available: &[(String, String)],
    settings: &[CodexExperimentalModelDefinition],
    collection: &CodexLocalAccessCollection,
    key: &CodexLocalAccessApiKey,
    accounts: &[CodexAccount],
) -> Result<Value, String> {
    let mut definitions = Vec::new();
    let mut routed: HashMap<_, _> = available
        .iter()
        .filter(|(id, _)| id.contains('/'))
        .map(|(id, _)| (id.to_ascii_lowercase(), id))
        .collect();
    for model in settings {
        let id = &model.model_id;
        let slug = if id.contains('/') {
            let Some(active) = routed.remove(&id.to_ascii_lowercase()) else {
                continue;
            };
            active
        } else {
            id
        };
        definitions.push((
            slug.clone(),
            model.display_name.clone(),
            model.reasoning_efforts.clone(),
        ));
    }
    for (id, name) in available {
        if settings.is_empty() || routed.contains_key(&id.to_ascii_lowercase()) {
            definitions.push((id.clone(), name.clone(), None));
        }
    }
    let mut catalog =
        codex_protocol::build_codex_client_models_response_with_model_definitions_and_reasoning(
            &definitions,
        );
    if profile_catalog_allows_reserve(&catalog) {
        codex_protocol::ensure_codex_reserve_fallback(&mut catalog);
    }
    native_apply_profile_catalog_capabilities(&mut catalog, collection, Some(key), accounts);
    if settings.is_empty() {
        apply_profile_model_ordering(&mut catalog);
    } else {
        codex_account::apply_model_context_config_to_catalog(&mut catalog, settings);
        codex_account::apply_model_reasoning_config_to_catalog(&mut catalog, settings)?;
        codex_account::apply_saved_model_order_to_catalog(&mut catalog, settings);
    }
    for model in catalog["models"].as_array_mut().into_iter().flatten() {
        model["prefer_websockets"] = json!(false);
    }
    codex_protocol::ensure_client_model_auto_compact_limits(&mut catalog);
    crate::modules::codex_model_catalog_capabilities::supplement(&mut catalog)?;
    Ok(catalog)
}

pub(super) fn publish(
    profile: &Path,
    routing: &CodexInstanceModelRouting,
    available: &[(String, String)],
    collection: &CodexLocalAccessCollection,
    key: &CodexLocalAccessApiKey,
    accounts: &[CodexAccount],
) -> Result<(), String> {
    let base = codex_account::read_enabled_profile_model_definitions(profile)?;
    let edits = routing.catalog.as_ref().filter(|_| !base.is_empty());
    let settings = edits.map_or(base.as_slice(), |catalog| catalog.models.as_slice());
    let catalog = mixed_profile_catalog(available, settings, collection, key, accounts)?;
    let doc =
        crate::modules::codex_config_format::load_codex_config_doc(&profile_config_path(profile))?;
    let current = doc.get("model").and_then(|item| item.as_str());
    let preferred = edits
        .and_then(|catalog| catalog.default_model_id.as_deref())
        .or(current);
    let mut choices = catalog["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["visibility"] != "hide")
        .filter_map(|row| row["slug"].as_str());
    let default = choices
        .clone()
        .find(|id| preferred.is_some_and(|p| p.eq_ignore_ascii_case(id)))
        .or_else(|| choices.next())
        .ok_or("EXPERIMENTAL_MODEL_CATALOG_MODELS_REQUIRED")?;
    let content = serde_json::to_string_pretty(&catalog).map_err(|e| e.to_string())?;
    publish_profile_model_catalog(profile, &content)?;
    if current != Some(default) {
        write_local_access_profile_model_override(profile, default)?;
    }
    Ok(())
}

#[cfg(test)]
mod mixed_profile_catalog_tests {
    use super::*;

    #[test]
    fn mixed_catalog_round_trip_keeps_the_profile_catalog_and_default() {
        let temp = tempfile::tempdir().unwrap();
        let profile = temp.path();
        let service = json!([
            {"model_id":"workbuddy/model", "display_name":"Pool default",
             "context_window":516000, "auto_compact_token_limit":464400},
            {"model_id":"gpt-6.3-astra", "display_name":"My GPT"},
            {"model_id":"team/vendor/model", "display_name":"Pool only"}
        ]);
        let settings = serde_json::from_value(service).unwrap();
        codex_account::save_model_catalog_for_base_dir_preserving_context(
            profile,
            true,
            settings,
            Some("workbuddy/model".into()),
        )
        .unwrap();
        let path = profile.join(".cockpit-experimental-model-catalog-config.json");
        let saved = std::fs::read(&path).unwrap();
        let mut collection: CodexLocalAccessCollection = serde_json::from_value(json!({
            "enabled":true, "port":1455, "apiKey":"fixture", "accountIds":[],
            "apiKeys":[{"id":"route", "key":"fixture", "label":"test",
                "modelRouting":{"defaultRoute":"oauth","failurePolicy":"strict","routes":[
                    {"id":"route","namespace":"other","providerAccountId":"provider",
                     "providerGateway":{"baseUrl":"http://127.0.0.1:1/v1","apiKey":"fixture",
                        "upstreamModel":"unselected","upstreamModels":["model"]}}
                ]}}],
            "createdAt":1, "updatedAt":1
        }))
        .unwrap();
        collection.gateway_mode = CodexLocalAccessGatewayMode::Native;
        let mut routing: CodexInstanceModelRouting =
            serde_json::from_value(json!({"enabled":true,"version":1,"routes":[]})).unwrap();
        let render = |routing: &CodexInstanceModelRouting| {
            let key = &collection.api_keys[0];
            let available = mixed_model_catalog_definitions(key.model_routing.as_ref().unwrap());
            publish(profile, routing, &available, &collection, key, &[]).unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), saved);
            let data = std::fs::read(profile.join(CODEX_MANAGED_MODEL_CATALOG_FILE)).unwrap();
            let catalog: Value = serde_json::from_slice(&data).unwrap();
            let rows = catalog["models"].as_array().unwrap();
            assert!(rows.iter().any(|model| model["slug"] == "other/model"));
            assert!(!rows.iter().any(|model| matches!(
                model["slug"].as_str(),
                Some(
                    "workbuddy/model" | "team/vendor/model" | "removed/model" | "other/unselected"
                )
            )));
            catalog
        };
        // A mixed provider may use the same namespace as a pool integration.
        let key = &collection.api_keys[0];
        let collision = mixed_profile_catalog(
            &[("workbuddy/route-only".into(), "Route only".into())],
            &[],
            &collection,
            key,
            &[],
        )
        .unwrap();
        assert_eq!(collision["models"][0]["slug"], "workbuddy/route-only");
        let first_launch = render(&routing);
        assert_eq!(first_launch, render(&routing));
        let config_path = profile_config_path(profile);
        let config =
            || crate::modules::codex_config_format::load_codex_config_doc(&config_path).unwrap();
        assert_ne!(config()["model"].as_str(), Some("workbuddy/model"));
        routing.catalog = Some(serde_json::from_value(json!({
            "models":[
                {"model_id":"other/model","display_name":"Route only","context_window":64000,
                 "auto_compact_token_limit":51000,"reasoning_efforts":["low","high"],"default_reasoning_effort":"high"},
                {"model_id":"removed/model","display_name":"Stale"},
                {"model_id":"gpt-6.3-astra","display_name":"Mixed GPT"}
            ],
            "defaultModelId":"other/model"
        })).unwrap());
        let reopened = serde_json::from_value(serde_json::to_value(&routing).unwrap()).unwrap();
        let catalog = render(&reopened);
        assert_eq!(catalog, render(&reopened));
        let first = &catalog["models"][0];
        assert_eq!(first["slug"], "other/model");
        assert_eq!(first["context_window"], 64000);
        assert_eq!(first["auto_compact_token_limit"], 51000);
        assert_eq!(first["default_reasoning_level"], "high");
        assert_eq!(config()["model"].as_str(), Some("other/model"));
        codex_account::reapply_experimental_model_policy_if_enabled(profile).unwrap();
        assert_eq!(config()["model"].as_str(), Some("workbuddy/model"));
        assert_eq!(std::fs::read(&path).unwrap(), saved);
        let restored: Value = serde_json::from_slice(
            &std::fs::read(profile.join(CODEX_MANAGED_MODEL_CATALOG_FILE)).unwrap(),
        )
        .unwrap();
        assert!(restored["models"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["slug"] == "workbuddy/model" && m["context_window"] == 516000));
        assert!(!restored["models"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["slug"] == "other/model"));
    }
}
