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

#[tokio::test]
async fn workbuddy_native_route_bypasses_http_identity_and_proxy_setup() {
    let mut account = linked_account();
    // ACP owns its transport. Generic account proxy preparation must not run.
    account.egress_proxy_url = Some("not-an-http-proxy".into());
    let collection = collection();
    let host = NativeHostBridge::for_collection(collection.clone());
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(
        AUTHORIZATION,
        HeaderValue::from_static("Bearer dummy-source-token"),
    );
    let permit: Arc<dyn Send + Sync> = Arc::new(());
    let route = native_route_for_prepared_account(
        &host,
        &collection,
        (
            account,
            headers,
            codex_account::WORKBUDDY_ACP_BASE_URL.into(),
            None,
        ),
        "workbuddy-default".into(),
        Some(permit.clone()),
        false,
    )
    .await
    .unwrap();

    // This exact marker is the existing ACP executor's dispatch key. No HTTP
    // normalization, fake key, installation profile, or source token is needed.
    assert_eq!(route.base_url, codex_account::WORKBUDDY_ACP_BASE_URL);
    assert_eq!(route.model, "workbuddy-default");
    assert_eq!(route.account_id, "workbuddy-route-fixture");
    assert_eq!(route.wire_api, native_contract::WireApi::Responses);
    assert!(route.headers.is_empty());
    assert!(route.installation_profile.is_none());
    assert!(route.transport_identity.is_none());
    assert!(route.proxy_url.is_none());
    assert!(route.proxy_route.is_none());
    assert!(route.compact_endpoint.is_none());
    assert!(route.websocket_endpoint.is_none());
    assert!(!route.chatgpt);
    assert!(!route.chatgpt_plan);
    assert!(Arc::ptr_eq(route.permit.as_ref().unwrap(), &permit));
    assert!(!host.identity_fixture.path().exists());
    assert!(host.clients.lock().unwrap().entries.is_empty());
}

#[tokio::test]
async fn workbuddy_native_route_requires_exact_stored_and_prepared_marker() {
    let collection = collection();
    let host = NativeHostBridge::for_collection(collection.clone());
    for marker in [
        "workbuddy-acp://native/",
        "workbuddy-acp://other",
        "workbuddy-acp://native?token=dummy",
        "https://example.invalid/v1",
    ] {
        let mut account = linked_account();
        account.api_base_url = Some(marker.into());
        // Exercise the production entry point: invalid stored references must
        // fail before it can load any real WorkBuddy source from disk.
        let error = native_route_for_reserved_account(
            &host,
            &collection,
            account,
            "workbuddy-default".into(),
            false,
            None,
            false,
        )
        .await
        .err()
        .expect("a linked account cannot replace its internal marker");
        assert_eq!(error.code, "invalid_workbuddy_account", "{marker}");

        let error = native_route_for_prepared_account(
            &host,
            &collection,
            (
                linked_account(),
                axum::http::HeaderMap::new(),
                marker.into(),
                None,
            ),
            "workbuddy-default".into(),
            None,
            false,
        )
        .await
        .err()
        .expect("prepared credentials cannot replace the internal marker");
        assert_eq!(error.code, "invalid_upstream", "{marker}");
    }
    assert!(!host.identity_fixture.path().exists());
}

#[tokio::test]
async fn workbuddy_marker_does_not_relax_ordinary_http_url_security() {
    let collection = collection();
    let host = NativeHostBridge::for_collection(collection.clone());
    for url in [
        codex_account::WORKBUDDY_ACP_BASE_URL,
        "file:///tmp/workbuddy-fixture",
        "https://user@example.invalid/v1",
        "https://user:password@example.invalid/v1",
        "https://example.invalid/v1?credential=dummy",
        "https://example.invalid/v1#fragment",
    ] {
        let mut account = linked_account();
        account.api_credential_kind = None;
        account.api_credential_ref = None;
        account.openai_api_key = Some("dummy-ordinary-api-key".into());
        account.api_base_url = Some(url.into());
        let error = native_route_for_reserved_account(
            &host,
            &collection,
            account,
            "workbuddy-default".into(),
            false,
            None,
            false,
        )
        .await
        .err()
        .expect("ordinary API accounts must retain HTTP URL validation");
        assert_eq!(error.code, "invalid_upstream", "{url}");
    }
    assert!(!host.identity_fixture.path().exists());
    assert!(host.clients.lock().unwrap().entries.is_empty());
}

#[test]
fn workbuddy_native_route_requires_a_nonempty_typed_account_reference() {
    let account = linked_account();
    assert!(native_workbuddy::validate_reference(&account).is_ok());
    for reference in [None, Some(""), Some("   ")] {
        let mut invalid = account.clone();
        invalid.api_credential_ref = reference.map(str::to_string);
        assert!(native_workbuddy::validate_reference(&invalid).is_err());
    }
    let mut invalid = account.clone();
    invalid.api_credential_kind = Some("ordinary-api-key".into());
    assert!(native_workbuddy::validate_reference(&invalid).is_err());
    let mut invalid = account;
    invalid.auth_mode = crate::models::codex::CodexAuthMode::OAuth;
    assert!(native_workbuddy::validate_reference(&invalid).is_err());
}

#[test]
fn workbuddy_native_routes_only_accept_text_responses_not_auxiliary_operations() {
    let account = linked_account();
    assert!(native_auxiliary_eligible(&account, None));
    for operation in [
        "responses.websocket",
        "audio.transcriptions",
        "audio.translations",
        "audio.speech",
        "search",
        "realtime",
        "compact",
    ] {
        assert!(
            !native_auxiliary_eligible(&account, Some(operation)),
            "{operation}"
        );
    }
    let mut ordinary = account;
    ordinary.api_credential_kind = None;
    ordinary.api_credential_ref = None;
    assert!(native_auxiliary_eligible(
        &ordinary,
        Some("responses.websocket")
    ));
    assert!(native_auxiliary_eligible(&ordinary, Some("audio.speech")));
}

#[test]
fn workbuddy_image_inputs_are_not_silently_downgraded_to_text() {
    let account = linked_account();
    let collection = collection();
    let plan = NativeModelRoutePlan {
        model: "workbuddy-default".into(),
        full_model: "workbuddy-default".into(),
        account_ids: vec![account.id.clone()],
        oauth_only: false,
        provider: true,
        automatic: false,
        gateway: None,
        xai: false,
        codex_catalog: NativeRouteCodexCatalog::default(),
    };
    assert_eq!(
        native_operation_model(&collection, &plan, &account, None, false).as_deref(),
        Some("workbuddy-default")
    );
    assert!(native_operation_model(&collection, &plan, &account, None, true).is_none());
}
