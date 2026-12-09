use super::*;

fn linked_account() -> CodexAccount {
    let mut account = CodexAccount::new_api_key(
        "workbuddy-route-fixture".into(),
        "fixture@example.invalid".into(),
        String::new(),
        crate::models::codex::CodexApiProviderMode::Custom,
        Some(codex_account::WORKBUDDY_ACP_BASE_URL.into()),
        Some("workbuddy_acp".into()),
        Some("WorkBuddy".into()),
        vec!["workbuddy-default".into()],
    );
    account.openai_api_key = None;
    account.api_credential_kind = Some(codex_account::WORKBUDDY_ACP_PROVIDER_KIND.into());
    account.api_credential_ref = Some("dummy-workbuddy-source".into());
    account
}

fn collection() -> CodexLocalAccessCollection {
    serde_json::from_value(json!({
        "enabled": true, "port": 0, "apiKey": "dummy-local-key",
        "accountIds": ["workbuddy-route-fixture"], "createdAt": 1, "updatedAt": 1
    }))
    .unwrap()
}

fn legacy_provider_key(account: &CodexAccount) -> CodexLocalAccessApiKey {
    serde_json::from_value(json!({
        "id": provider_gateway_api_key_id(&account.id), "label":"legacy", "key":"synthetic-key",
        "enabled":true, "inheritAccountPool":false, "accountIds":[account.id],
        "providerGateway": {"baseUrl":codex_account::WORKBUDDY_ACP_BASE_URL, "apiKey":"",
            "upstreamModel":"workbuddy-default", "upstreamModels":["workbuddy-default"], "wireApi":"responses"}
    })).unwrap()
}

#[tokio::test]
async fn workbuddy_request_preparation_preserves_provider_and_official_scope_checks() {
    let mut account = linked_account();
    account.workbuddy_model_catalog_scope = Some("fixture-workbuddy-tenant-scope".into());
    let mut route = native_workbuddy::route(
        &account,
        codex_account::WORKBUDDY_ACP_BASE_URL,
        "chosen-model".into(),
        None,
    )
    .unwrap();
    let mut host = NativeHostBridge::for_collection(collection());
    host.account_overrides.insert(account.id.clone(), account);
    let caller = native_contract::Caller {
        id: NATIVE_PRIMARY_CALLER.into(),
        label: "fixture".into(),
    };
    let headers = axum::http::HeaderMap::new();
    let body = json!({"model":"chosen-model","input":"hello"});
    let prepared = native_contract::Host::prepare_body(
        &host, &caller, &route, &headers, body.clone(), false, false,
    )
    .await
    .expect("WorkBuddy tenant scope is checked by its own adapter");
    assert_eq!(prepared["model"], "chosen-model");
    assert_eq!(
        route.authorization_scope_fingerprint.as_deref(),
        Some("fixture-workbuddy-tenant-scope")
    );

    route.base_url = "https://example.invalid/v1".into();
    route.authorization_scope_fingerprint = Some("stale-official-scope".into());
    for is_plan in [true, false] {
        route.chatgpt_plan = is_plan;
        route.official_fallback_registration_id = (!is_plan).then(|| "fixture-grant".into());
        let error = native_contract::Host::prepare_body(
            &host, &caller, &route, &headers, body.clone(), false, false,
        )
        .await
        .unwrap_err();
        assert_eq!(error.status, 409);
        assert_eq!(error.code, "official_fallback_authorization_changed");
        assert_eq!(
            error.local_rejected_account_id.as_deref(),
            Some("workbuddy-route-fixture"),
            "pre-send authorization rejections must name the rejected account"
        );
        assert!(error.upstream_not_sent);
        assert!(
            !error.message.contains("workbuddy-route-fixture"),
            "the public rejection message must not include the internal account ID: {}",
            error.message
        );
    }
}

#[test]
fn workbuddy_refreshed_directory_is_selectable_and_preserves_exact_upstream_ids() {
    let mut account = linked_account();
    account.api_model_catalog = vec!["vendor/model-A".into(), "chosen-model".into()];
    let collection = collection();
    let catalog = native_catalog(&collection, None, &[account.clone()]).unwrap();
    let ids = catalog["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|entry| entry["id"].as_str())
        .collect::<Vec<_>>();
    let slots = automatic_api_service_account_model_slots(&account);
    assert_eq!(slots.len(), 2);
    for (client, upstream) in slots {
        // Keep account-derived directory values out of failure diagnostics.
        assert!(
            ids.contains(&client.as_str()),
            "refreshed model must be present in the public catalog"
        );
        let plan = native_model_route_plan(&collection, None, &client).unwrap();
        assert!(
            native_plan_account_model(&plan, &account).as_deref() == Some(upstream.as_str()),
            "selected model must preserve its exact upstream ID"
        );
        assert!(!catalog["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["id"] == client)
            .unwrap()["input_modalities"]
            .as_array()
            .is_some_and(|values| values.iter().any(|value| value == "image")));
    }
}

#[test]
fn workbuddy_legacy_instance_snapshot_refreshes_without_rebuilding_or_widening_grants() {
    let mut account = linked_account();
    account.api_model_catalog = vec!["chosen-model".into(), "second-model".into()];
    let mut collection = collection();
    let key = legacy_provider_key(&account);
    collection.api_keys = vec![key];
    let original = serde_json::to_value(&collection).unwrap();
    native_workbuddy::project_managed_catalogs(&mut collection, &[account.clone()]);
    let key = &collection.api_keys[0];
    assert_eq!(
        native_gateway_models(key.provider_gateway.as_ref().unwrap()),
        account.api_model_catalog
    );
    let catalog = native_catalog(&collection, Some(key), &[account.clone()]).unwrap();
    assert_eq!(catalog["data"].as_array().unwrap().len(), 2);
    let plan = native_model_route_plan(&collection, Some(key), "second-model").unwrap();
    assert_eq!(
        native_plan_account_model(&plan, &account).as_deref(),
        Some("second-model")
    );
    // Projection is per-read, and a second application is idempotent.
    let projected = serde_json::to_value(&collection).unwrap();
    native_workbuddy::project_managed_catalogs(&mut collection, &[account.clone()]);
    assert_eq!(serde_json::to_value(&collection).unwrap(), projected);
    collection.api_keys[0].allowed_models = vec!["chosen-model".into()];
    collection.api_keys[0].excluded_models = vec!["second-model".into()];
    assert!(
        native_model_for_key(&collection, Some(&collection.api_keys[0]), "second-model").is_err()
    );
    assert_eq!(original["port"], projected["port"]);
    assert_eq!(
        original["apiKeys"][0]["key"],
        projected["apiKeys"][0]["key"]
    );
    // A listener keeps the original collection snapshot. Every request must
    // project the latest saved directory, including additions and removals.
    account.api_model_catalog = vec![
        "chosen-model".into(),
        "replacement-model".into(),
        "workbuddy-default".into(),
    ];
    assert!(native_plan_account_model(&plan, &account).is_none());
    collection.api_keys[0].allowed_models.clear();
    collection.api_keys[0].excluded_models.clear();
    native_workbuddy::project_managed_catalogs(&mut collection, &[account.clone()]);
    let key = &collection.api_keys[0];
    assert!(native_model_route_plan(&collection, Some(key), "second-model").is_err());
    let plan = native_model_route_plan(&collection, Some(key), "replacement-model").unwrap();
    assert_eq!(
        native_plan_account_model(&plan, &account).as_deref(),
        Some("replacement-model")
    );
    let default = native_model_route_plan(&collection, Some(key), "workbuddy-default").unwrap();
    assert_eq!(
        native_plan_account_model(&default, &account).as_deref(),
        Some("chosen-model")
    );
    collection.excluded_models.push("chosen-model".into());
    assert!(!native_model_visible(
        &collection,
        Some(&collection.api_keys[0]),
        &default,
        &account
    ));
    collection.excluded_models.clear();
    account.api_model_catalog.clear();
    account.workbuddy_model_catalog_scope = Some("scope-awaiting-refresh".into());
    native_workbuddy::project_managed_catalogs(&mut collection, &[account.clone()]);
    assert!(
        native_gateway_models(collection.api_keys[0].provider_gateway.as_ref().unwrap()).is_empty()
    );
    assert!(!native_eligible(&account));
}

#[test]
fn workbuddy_projection_leaves_explicit_mixed_and_dedicated_scopes_unchanged() {
    let mut account = linked_account();
    account.api_model_catalog = vec!["chosen-model".into()];
    let mut collection = collection();
    let mut explicit = legacy_provider_key(&account);
    explicit.id = "user-maintained-key".into();
    explicit.provider_gateway.as_mut().unwrap().upstream_model = "manual-model".into();
    explicit.provider_gateway.as_mut().unwrap().upstream_models = vec!["manual-model".into()];
    collection.api_keys = vec![explicit];
    let original = serde_json::to_value(&collection).unwrap();
    native_workbuddy::project_managed_catalogs(&mut collection, &[account.clone()]);
    assert_eq!(serde_json::to_value(&collection).unwrap(), original);
    let mut key = legacy_provider_key(&account);
    let gateway = key.provider_gateway.take().unwrap();
    key.model_routing = Some(
        serde_json::from_value(json!({"defaultRoute":"oauth", "failurePolicy":"strict",
        "routes":[{"id":"selected", "namespace":"wb", "providerAccountId":account.id,
            "providerGateway":gateway, "nativeProvider":"workbuddy_acp"}]}))
        .unwrap(),
    );
    collection.api_keys = vec![key];
    let original = serde_json::to_value(&collection).unwrap();
    native_workbuddy::project_managed_catalogs(&mut collection, &[account.clone()]);
    assert_eq!(serde_json::to_value(&collection).unwrap(), original);
    let mut key = legacy_provider_key(&account);
    key.workbuddy_delegate = Some(serde_json::from_value(json!({"providerAccountId":account.id,
        "publicModel":"workbuddy/chosen-model", "modelId":"chosen-model", "reasoningEffort":"high"})).unwrap());
    collection.api_keys = vec![key];
    let original = serde_json::to_value(&collection).unwrap();
    native_workbuddy::project_managed_catalogs(&mut collection, &[account]);
    assert_eq!(serde_json::to_value(&collection).unwrap(), original);
}
