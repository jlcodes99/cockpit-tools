// Included in native_host_tests; no real account directories or services are used.

fn native_test_collection() -> CodexLocalAccessCollection {
    serde_json::from_value(json!({
        "enabled": true,
        "port": 1455,
        "apiKey": "fixture-primary-key",
        "accountIds": ["pool-a", "pool-b"],
        "createdAt": 1,
        "updatedAt": 2
    }))
    .expect("valid minimal collection")
}

fn native_test_key() -> CodexLocalAccessApiKey {
    serde_json::from_value(json!({
        "id": "fixture-key-id",
        "label": "Fixture key",
        "key": "fixture-secret"
    }))
    .expect("valid minimal API key")
}

fn native_test_caller(id: &str) -> native_contract::Caller {
    native_contract::Caller {
        id: id.into(),
        label: "Fixture caller".into(),
    }
}

fn native_test_account() -> CodexAccount {
    CodexAccount::new(
        "fixture-account".into(),
        "fixture@example.invalid".into(),
        crate::models::codex::CodexTokens {
            access_token: "fixture-access".into(),
            refresh_token: Some("fixture-refresh".into()),
            id_token: "fixture-id".into(),
        },
    )
}

#[tokio::test]
async fn reasoning_policy_storage_defaults_to_unlimited_and_resolves_only_the_current_key() {
    use crate::models::codex_local_access::CodexReasoningLevel as Level;
    let mut key = native_test_key();
    assert!(key.max_reasoning_effort.is_none());
    key.max_reasoning_effort = Some(Level::Medium);
    let json = serde_json::to_value(&key).unwrap();
    assert_eq!(json["maxReasoningEffort"], "medium");
    let mut collection = native_test_collection();
    let mut other = native_test_key();
    other.id = "other-key".into();
    collection.api_keys = vec![serde_json::from_value(json).unwrap(), other];
    let host = NativeHostBridge::for_collection(collection);
    let restricted = native_test_caller(&key.id);
    let unrestricted = native_test_caller("other-key");
    assert_eq!(native_contract::Host::reasoning_ceiling(&host, &restricted).await.unwrap(), Some(Level::Medium));
    assert_eq!(native_contract::Host::reasoning_ceiling(&host, &unrestricted).await.unwrap(), None);
}

#[test]
fn native_public_keys_are_rechecked_for_revocation_disable_and_limits() {
    let mut collection = native_test_collection();
    let mut key = native_test_key();
    let caller = native_test_caller(&key.id);
    collection.api_keys = vec![key.clone()];
    assert_eq!(
        native_caller_key(&collection, &caller).unwrap().unwrap().id,
        key.id
    );

    collection.api_keys[0].enabled = false;
    let error = native_caller_key(&collection, &caller).unwrap_err();
    assert_eq!((error.status, error.code), (401, "invalid_api_key"));
    collection.api_keys.clear();
    assert_eq!(
        native_caller_key(&collection, &caller).unwrap_err().status,
        401
    );

    key.token_limit = Some(100);
    key.token_used = 99;
    collection.api_keys = vec![key];
    assert!(native_caller_key(&collection, &caller).is_ok());
    for used in [100, 101] {
        collection.api_keys[0].token_used = used;
        let error = native_caller_key(&collection, &caller).unwrap_err();
        assert_eq!((error.status, error.code), (429, "token_limit_reached"));
    }
    collection.api_keys[0].token_limit = None;
    assert!(native_caller_key(&collection, &caller).is_ok());
    collection.enabled = false;
    let error = native_caller_key(&collection, &caller).unwrap_err();
    assert_eq!((error.status, error.code), (503, "service_disabled"));
}

#[test]
fn native_primary_key_compatibility_does_not_bypass_configured_key_policies() {
    let mut collection = native_test_collection();
    let primary = native_test_caller(NATIVE_PRIMARY_CALLER);
    assert!(native_caller_key(&collection, &primary).unwrap().is_none());
    collection.api_keys.push(native_test_key());
    assert_eq!(
        native_caller_key(&collection, &primary).unwrap_err().status,
        401
    );

    let caller = native_test_caller("fixture-key-id");
    collection.api_keys[0].model_routing = Some(
        serde_json::from_value(json!({
            "defaultRoute": "provider-a", "failurePolicy": "fail", "routes": []
        }))
        .unwrap(),
    );
    assert!(native_caller_key(&collection, &caller).is_ok());
    assert!(native_model_route_plan(&collection, Some(&collection.api_keys[0]), "model").is_err());
    collection.api_keys[0].model_routing = None;
    collection.api_keys[0].provider_gateway = Some(
        serde_json::from_value(json!({
            "baseUrl": "https://upstream.example.invalid/v1",
            "apiKey": "fixture-upstream-key", "upstreamModel": "gpt-fixture"
        }))
        .unwrap(),
    );
    assert!(native_caller_key(&collection, &caller).is_ok());
}

#[test]
fn native_model_namespace_is_exact_and_deny_rules_override_allow_rules() {
    let mut collection = native_test_collection();
    let mut key = native_test_key();
    key.model_prefix = Some("team/".into());
    key.allowed_models = vec!["gpt-*".into()];
    key.excluded_models = vec!["gpt-private*".into()];
    collection.excluded_models = vec!["gpt-global-denied".into()];
    assert_eq!(
        native_model_for_key(&collection, Some(&key), "team/gpt-fixture").unwrap(),
        "gpt-fixture"
    );
    for model in [
        "gpt-fixture",
        "other/gpt-fixture",
        "teamish/gpt-fixture",
        "team/not-gpt",
        "team/gpt-private",
        "team/gpt-global-denied",
    ] {
        let error = native_model_for_key(&collection, Some(&key), model).unwrap_err();
        assert_eq!(
            (error.status, error.code),
            (403, "model_not_allowed"),
            "{model}"
        );
    }
    key.allowed_models.clear();
    assert_eq!(
        native_model_for_key(&collection, Some(&key), "team/other-model").unwrap(),
        "other-model"
    );
}

#[test]
fn native_deepseek_legacy_model_ids_resolve_only_on_the_bound_instance() {
    let collection = native_test_collection();
    let mut key = native_test_key();
    key.account_ids = vec!["deepseek-account".into()];
    key.provider_gateway = Some(serde_json::from_value(json!({
        "baseUrl":"https://api.deepseek.com",
        "apiKey":"fixture",
        "upstreamModel":"deepseek-v4-flash",
        "upstreamModels":["deepseek-v4-flash","deepseek-v4-pro"],
        "wireApi":"responses"
    })).unwrap());
    assert_eq!(
        native_model_for_key(&collection, Some(&key), "gpt-5.6-luna").unwrap(),
        "gpt-5.6-luna"
    );
    key.id = provider_gateway_api_key_id("deepseek-account");
    for (requested, upstream) in [
        ("gpt-5.6-luna", "deepseek-v4-flash"),
        ("gpt-5.6-sol", "deepseek-v4-pro"),
        ("deepseek-v4-pro", "deepseek-v4-pro"),
    ] {
        let model = native_model_for_key(&collection, Some(&key), requested).unwrap();
        let plan = native_model_route_plan(&collection, Some(&key), &model).unwrap();
        assert_eq!(plan.model, upstream);
    }
    key.excluded_models = vec!["deepseek-v4-pro".into()];
    assert!(native_model_for_key(&collection, Some(&key), "gpt-5.6-sol").is_err());
}

#[test]
fn native_model_aliases_do_not_bypass_the_public_alias_allowlist() {
    let mut collection = native_test_collection();
    let mut key = native_test_key();
    key.model_prefix = Some("team".into());
    key.allowed_models = vec!["public-model".into()];
    collection.model_aliases = vec![serde_json::from_value(json!({
        "alias": "public-model", "sourceModel": "upstream-model"
    }))
    .unwrap()];
    assert_eq!(
        native_model_for_key(&collection, Some(&key), "team/public-model").unwrap(),
        "upstream-model"
    );
    assert_eq!(
        native_model_for_key(&collection, Some(&key), "team/upstream-model")
            .unwrap_err()
            .status,
        403
    );
    key.excluded_models.push("public-model".into());
    assert_eq!(
        native_model_for_key(&collection, Some(&key), "team/public-model")
            .unwrap_err()
            .status,
        403
    );
}

#[test]
fn native_aliases_cannot_bypass_global_or_key_canonical_model_denials() {
    let mut collection = native_test_collection();
    let mut key = native_test_key();
    key.model_prefix = Some("team".into());
    key.allowed_models = vec!["public-model".into()];
    collection.model_aliases = vec![serde_json::from_value(json!({
        "alias": "public-model", "sourceModel": "restricted-model"
    }))
    .unwrap()];
    assert_eq!(
        native_model_for_key(&collection, Some(&key), "team/public-model").unwrap(),
        "restricted-model"
    );

    for deny_pattern in ["restricted-model", "restricted-*"] {
        collection.excluded_models = vec![deny_pattern.into()];
        let error = native_model_for_key(&collection, Some(&key), "team/public-model").unwrap_err();
        assert_eq!((error.status, error.code), (403, "model_not_allowed"));
        // The primary key also respects global exclusions after resolving an alias.
        assert_eq!(
            native_model_for_key(&collection, None, "public-model")
                .unwrap_err()
                .status,
            403
        );

        collection.excluded_models.clear();
        key.excluded_models = vec![deny_pattern.into()];
        let error = native_model_for_key(&collection, Some(&key), "team/public-model").unwrap_err();
        assert_eq!((error.status, error.code), (403, "model_not_allowed"));
        key.excluded_models.clear();
    }
}

#[test]
fn native_wildcards_are_anchored_and_other_metacharacters_stay_literal() {
    for (pattern, model, expected) in [
        ("", "", false),
        ("", "a", false),
        ("*", "", false),
        ("*", "gpt-model", true),
        ("gpt-*", "gpt-", true),
        ("gpt-*", "prefix/gpt-model", false),
        ("gpt", "gpt-model", false),
        ("*gpt", "model-gpt", true),
        ("*gpt", "model-gpt-tail", false),
        ("gpt-**-x*", "gpt-model-x1", true),
        ("gpt-*-x", "gpt-model-y", false),
        ("gpt.[ab]", "gpt.[ab]", true),
        ("gpt.[ab]", "gptXa", false),
        ("gpt-?", "gpt-x", false),
        ("模型-*", "模型-甲", true),
    ] {
        assert_eq!(
            native_pattern_matches(pattern, model),
            expected,
            "{pattern:?} vs {model:?}"
        );
    }
}

#[test]
fn native_account_routes_require_responses_and_preserve_full_upstream_models() {
    let mut account = native_test_account();
    assert!(native_eligible(&account));
    account.requires_reauth = true;
    assert!(!native_eligible(&account));
    account.requires_reauth = false;
    account.upstream_grok_account_id = Some("fixture-grok".into());
    assert!(!native_eligible(&account));
    account.upstream_grok_account_id = None;
    account.auth_mode = crate::models::codex::CodexAuthMode::Apikey;
    account.api_wire_api = Some("chat".into());
    assert!(!native_eligible(&account));
    account.api_wire_api = Some("responses".into());
    assert!(native_eligible(&account));
    account.api_model_catalog = vec!["public-model".into()];
    account.api_model_mappings = vec![crate::models::codex::CodexApiModelMapping {
        client_model: "public-model".into(),
        upstream_model: "vendor/model-version".into(),
    }];
    assert_eq!(
        native_account_model(&account, "public-model"),
        Some("vendor/model-version".into())
    );
    assert_eq!(native_account_model(&account, "vendor/model"), None);
    account.api_model_catalog.clear();
    account.api_model_mappings.clear();
    assert_eq!(
        native_account_model(&account, "custom-model"),
        Some("custom-model".into())
    );
}

#[test]
fn native_key_account_scopes_preserve_explicit_empty_and_legacy_fixed_pools() {
    let collection = native_test_collection();
    let mut key = native_test_key();
    assert_eq!(
        native_scoped_account_ids(&collection, None),
        collection.account_ids
    );
    assert_eq!(
        native_scoped_account_ids(&collection, Some(&key)),
        collection.account_ids
    );
    key.account_ids = vec!["scoped-account".into()];
    assert_eq!(
        native_scoped_account_ids(&collection, Some(&key)),
        key.account_ids
    );
    key.inherit_account_pool = Some(true);
    assert_eq!(
        native_scoped_account_ids(&collection, Some(&key)),
        collection.account_ids
    );
    key.inherit_account_pool = Some(false);
    assert_eq!(
        native_scoped_account_ids(&collection, Some(&key)),
        key.account_ids
    );
    key.account_ids.clear();
    assert!(native_scoped_account_ids(&collection, Some(&key)).is_empty());
}

#[test]
fn native_mode_patch_preserves_latest_unrelated_fields_and_rejects_nonobjects() {
    let original = json!({
        "gatewayMode": "sidecar", "updatedAt": 1, "port": 18455,
        "enabled": false, "requestPayloadLogging": true,
        "apiKeys": [{"id": "key-latest", "tokenUsed": 456}],
        "accountIds": ["latest-account"],
        "futureField": {"preserve": [1, 2, 3]}
    });
    let patched: Value = serde_json::from_str(
        &native_patch_mode(&original.to_string(), CodexLocalAccessGatewayMode::Native).unwrap(),
    )
    .unwrap();
    assert_eq!(patched["gatewayMode"], "native");
    assert!(patched["updatedAt"].as_i64().unwrap() > 1);
    for key in [
        "port",
        "enabled",
        "requestPayloadLogging",
        "apiKeys",
        "accountIds",
        "futureField",
    ] {
        assert_eq!(patched[key], original[key], "{key}");
    }
    for invalid in ["", "{", "null", "[]", "42", "\"string\""] {
        assert!(native_patch_mode(invalid, CodexLocalAccessGatewayMode::Native).is_err());
    }
}

#[test]
fn native_engine_selection_cannot_be_reverted_by_stale_stats() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("collection.json");
    let mut stale_sidecar = native_test_collection();
    stale_sidecar.gateway_mode = CodexLocalAccessGatewayMode::Sidecar;
    std::fs::write(&path, serde_json::to_vec(&stale_sidecar).unwrap()).unwrap();
    let native = native_patch_mode(
        &std::fs::read_to_string(&path).unwrap(),
        CodexLocalAccessGatewayMode::Native,
    )
    .unwrap();
    std::fs::write(&path, native).unwrap();
    stale_sidecar.port = 15555;
    save_collection_to_path(&path, &stale_sidecar).unwrap();
    let mut stale_native: CodexLocalAccessCollection =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        stale_native.gateway_mode,
        CodexLocalAccessGatewayMode::Native
    );
    assert_eq!(stale_native.port, 15555);
    let sidecar = native_patch_mode(
        &std::fs::read_to_string(&path).unwrap(),
        CodexLocalAccessGatewayMode::Sidecar,
    )
    .unwrap();
    std::fs::write(&path, sidecar).unwrap();
    stale_native.port = 16666;
    save_collection_to_path(&path, &stale_native).unwrap();
    let latest: CodexLocalAccessCollection =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(latest.gateway_mode, CodexLocalAccessGatewayMode::Native);
    assert_eq!(latest.port, 16666);
}

fn native_test_account_with_quota(hourly: i32, weekly: i32) -> CodexAccount {
    let mut account = native_test_account();
    account.usage_updated_at = Some(chrono::Utc::now().timestamp());
    account.quota = Some(
        serde_json::from_value(json!({
            "hourly_percentage": hourly,
            "weekly_percentage": weekly,
            "hourly_window_present": true,
            "weekly_window_present": true
        }))
        .unwrap(),
    );
    account
}

#[test]
fn native_quota_reservation_applies_only_to_bound_account_and_present_windows() {
    let account_with_quota = |hourly, weekly| {
        let mut account = native_test_account_with_quota(hourly, weekly);
        account.id = "quota-reservation-present-windows".into();
        account
    };
    let mut collection = native_test_collection();
    collection.bound_oauth_account_id = Some("quota-reservation-present-windows".into());
    collection.bound_oauth_quota_reserve = Some(CodexLocalAccessQuotaReserve {
        hourly_percent: 20,
        weekly_percent: 10,
        strict: false, safety_margin_percent: 3,
});
    let available = account_with_quota(24, 14);
    {
        let mut runtime = quota_reserve_coordinator().lock().unwrap();
        runtime.accounts.entry(available.id.clone()).or_default();
    }
    confirm_gateway_quota_refresh(&available.id, available.quota.as_ref().unwrap(), Instant::now());
    assert!(native_quota_allows(&collection, &available));
    let hourly_blocked = account_with_quota(23, 14);
    confirm_gateway_quota_refresh(&hourly_blocked.id, hourly_blocked.quota.as_ref().unwrap(), Instant::now());
    assert!(!native_quota_allows(&collection, &hourly_blocked));
    let weekly_blocked = account_with_quota(24, 13);
    confirm_gateway_quota_refresh(&weekly_blocked.id, weekly_blocked.quota.as_ref().unwrap(), Instant::now());
    assert!(!native_quota_allows(&collection, &weekly_blocked));
    let mut unrelated = account_with_quota(5, 5);
    unrelated.id = "unrelated-account".into();
    assert!(native_quota_allows(&collection, &unrelated));
    let mut absent_window = account_with_quota(0, 14);
    absent_window.quota.as_mut().unwrap().hourly_window_present = Some(false);
    confirm_gateway_quota_refresh(&absent_window.id, absent_window.quota.as_ref().unwrap(), Instant::now());
    assert!(native_quota_allows(&collection, &absent_window));
    collection.bound_oauth_quota_reserve = None;
    assert!(native_quota_allows(
        &collection,
        &account_with_quota(5, 5)
    ));
    assert!(!native_quota_allows(
        &collection,
        &account_with_quota(0, 5)
    ));
}

#[test]
fn native_reserved_quota_fails_closed_for_missing_stale_or_invalid_evidence() {
    let mut collection = native_test_collection();
    collection.bound_oauth_account_id = Some("fixture-account".into());
    collection.bound_oauth_quota_reserve = Some(CodexLocalAccessQuotaReserve {
        hourly_percent: 20,
        weekly_percent: 10,
        strict: false, safety_margin_percent: 3,
});
    assert!(!native_quota_allows(&collection, &native_test_account()));
    let now = chrono::Utc::now().timestamp();
    for timestamp in [None, Some(0), Some(now - 181), Some(now + 60)] {
        let mut account = native_test_account_with_quota(90, 90);
        account.usage_updated_at = timestamp;
        assert!(
            !native_quota_allows(&collection, &account),
            "timestamp={timestamp:?}"
        );
    }
    let mut error_account = native_test_account_with_quota(90, 90);
    error_account.quota_error = Some(crate::models::codex::CodexQuotaErrorInfo {
        code: Some("quota_refresh_failed".into()),
        message: "fixture failure".into(),
        timestamp: now,
    });
    assert!(!native_quota_allows(&collection, &error_account));
    for (hourly, weekly) in [(101, 90), (90, 101), (-1, 90), (90, -1)] {
        assert!(!native_quota_allows(
            &collection,
            &native_test_account_with_quota(hourly, weekly)
        ));
    }
}

#[test]
fn native_hosted_image_policy_obeys_service_and_account_controls() {
    let mut collection = native_test_collection();
    let mut account = native_test_account();
    assert!(native_image_allows(&collection, &account));
    collection.image_generation_account_policies.insert(
        account.id.clone(),
        CodexLocalAccessImageGenerationPolicy::Disabled,
    );
    assert!(!native_image_allows(&collection, &account));
    collection.image_generation_account_policies.clear();
    account.auth_mode = crate::models::codex::CodexAuthMode::Apikey;
    assert!(!native_image_allows(&collection, &account));
    collection.image_generation_account_policies.insert(
        account.id.clone(),
        CodexLocalAccessImageGenerationPolicy::Enabled,
    );
    assert!(native_image_allows(&collection, &account));
    for mode in [
        CodexLocalAccessImageGenerationMode::Disabled,
        CodexLocalAccessImageGenerationMode::ImagesOnly,
    ] {
        collection.image_generation_mode = mode;
        assert!(!native_image_allows(&collection, &account));
    }
}

#[test]
fn native_owner_tracks_api_credentials_but_keeps_oauth_refresh_stable() {
    let mut account = native_test_account();
    account.user_id = Some("user-one".into());
    account.account_id = Some("workspace-one".into());
    let endpoint = "https://example.invalid/v1";
    let oauth_owner = native_account_owner(&account, endpoint);
    account.tokens.access_token = "refreshed-access".into();
    account.tokens.refresh_token = Some("refreshed-refresh".into());
    account.token_generation += 1;
    assert_eq!(oauth_owner, native_account_owner(&account, endpoint));
    account.account_id = Some("workspace-two".into());
    assert_ne!(oauth_owner, native_account_owner(&account, endpoint));

    account.auth_mode = CodexAuthMode::Apikey;
    account.openai_api_key = Some("first-api-principal".into());
    let api_owner = native_account_owner(&account, endpoint);
    assert!(!api_owner.contains("first-api-principal"));
    account.openai_api_key = Some("second-api-principal".into());
    assert_ne!(api_owner, native_account_owner(&account, endpoint));

    account.auth_mode = CodexAuthMode::OAuth;
    account.agent_identity = Some(
        serde_json::from_value(json!({
            "agent_runtime_id": "runtime", "agent_private_key": "private-fixture",
            "task_id": "task-one", "account_id": "workspace", "chatgpt_user_id": "user"
        }))
        .unwrap(),
    );
    let agent_owner = native_account_owner(&account, endpoint);
    assert!(!agent_owner.contains("private-fixture"));
    account.agent_identity.as_mut().unwrap().task_id = Some("task-two".into());
    assert_ne!(agent_owner, native_account_owner(&account, endpoint));
}

fn native_test_route_request(session: &str) -> native_contract::RouteRequest {
    native_contract::RouteRequest {
        model: "gpt-fixture".into(),
        session_id: Some(session.into()),
        thread_id: Some(session.into()),
        parent_thread_id: None,
        preferred_account_id: None,
        soft_preferred_account_id: None,
        target_account_id: None,
        force_refresh: false,
        image_generation_requested: false,
        image_input: false,
        excluded_account_ids: vec![],
        requires_permit: true,
        auxiliary: None,
        required_capabilities: Vec::new(),
        capability_fallback_from: None,
    }
}

fn native_test_routing_host() -> NativeHostBridge {
    let mut collection = native_test_collection();
    collection.max_account_concurrency = 1;
    collection.account_concurrency_wait_ms = 0;
    collection.session_affinity = true;
    let mut host = NativeHostBridge::for_collection(collection);
    for id in ["pool-a", "pool-b"] {
        let mut account = native_test_account();
        account.id = id.into();
        account.auth_mode = CodexAuthMode::Apikey;
        account.openai_api_key = Some(format!("fixture-key-{id}"));
        account.api_base_url = Some("https://example.invalid/v1".into());
        account.api_wire_api = Some("responses".into());
        account.api_model_catalog = vec!["gpt-fixture".into()];
        account.egress_proxy_disabled = true;
        host.account_overrides.insert(id.into(), account);
    }
    host
}

#[tokio::test]
async fn native_spark_requests_require_available_model_quota_inside_the_key_scope() {
    let mut host = native_test_routing_host();
    let collection = host.collection_override.as_mut().unwrap();
    collection.custom_routing_rules = vec![serde_json::from_value(json!({
        "accountId": "pool-a", "priority": 0, "weight": 1, "isPreferred": true,
    }))
    .unwrap()];
    let mut key = native_test_key();
    key.enabled = true;
    key.inherit_account_pool = Some(false);
    key.account_ids = vec!["pool-a".into(), "pool-b".into()];
    key.model_routing = Some(serde_json::from_value(json!({
        "defaultRoute": "oauth", "failurePolicy": "strict", "routes": []
    })).unwrap());
    let caller = native_test_caller(&key.id);
    collection.api_keys = vec![key];
    for (id, plan, raw) in [
        ("pool-a", "plus", json!({"additional_rate_limits": []})),
        (
            "pool-b",
            "pro",
            json!({"additional_rate_limits": [{
                "limit_name": "GPT-5.3-Codex-Spark", "metered_feature": "codex_spark",
                "rate_limit": {"allowed": true}
            }]}),
        ),
    ] {
        let mut account = native_test_account_with_quota(100, 100);
        account.id = id.into();
        account.plan_type = Some(plan.into());
        account.tokens.access_token = format!("at-fixture-{id}");
        account.tokens.refresh_token = None;
        account.egress_proxy_disabled = true;
        account.quota.as_mut().unwrap().raw_data = Some(raw);
        host.account_overrides.insert(account.id.clone(), account);
    }
    let mut spark = native_test_route_request("spark");
    spark.model = CODEX_SPARK_MODEL_ID.into();
    spark.requires_permit = false;
    let route = native_select_route(&host, &caller, spark.clone())
        .await
        .unwrap();
    assert_eq!(route.account_id, "pool-b");
    assert_eq!(route.model, CODEX_SPARK_MODEL_ID);

    host.account_overrides
        .get_mut("pool-b")
        .unwrap()
        .quota
        .as_mut()
        .unwrap()
        .raw_data =
        Some(json!({"additionalRateLimits": {"codex_spark": {"rateLimit": {"allowed": false}}}}));
    let unavailable = native_select_route(&host, &caller, spark.clone())
        .await
        .err()
        .unwrap();
    assert_eq!(unavailable.status, 503);
    assert_eq!(unavailable.code, "no_available_account");

    host.account_overrides
        .get_mut("pool-b")
        .unwrap()
        .quota
        .as_mut()
        .unwrap()
        .raw_data =
        Some(json!({"additionalRateLimits": {"codex_spark": {"rateLimit": {"allowed": true}}}}));
    let route = native_select_route(&host, &caller, spark.clone())
        .await
        .unwrap();
    assert_eq!(route.account_id, "pool-b");
    host.collection_override.as_mut().unwrap().api_keys[0].account_ids = vec!["pool-a".into()];
    let out_of_scope = native_select_route(&host, &caller, spark.clone())
        .await
        .err()
        .unwrap();
    assert_eq!(out_of_scope.code, "no_available_account");

    spark.model = "gpt-6.1-sol".into();
    let ordinary = native_select_route(&host, &caller, spark).await.unwrap();
    assert_eq!(ordinary.account_id, "pool-a");
}

#[tokio::test]
async fn native_alpha_search_prefers_oauth_and_falls_back_only_within_the_key_scope() {
    let mut host = native_test_routing_host();
    let mut oauth = native_test_account_with_quota(100, 100);
    oauth.id = "pool-b".into();
    oauth.tokens.access_token = "at-synthetic-search".into();
    oauth.tokens.refresh_token = None;
    oauth.egress_proxy_disabled = true;
    host.account_overrides.insert(oauth.id.clone(), oauth);

    let mut key = native_test_key();
    key.enabled = true;
    key.inherit_account_pool = Some(false);
    key.account_ids = vec!["pool-a".into(), "pool-b".into()];
    let caller = native_test_caller(&key.id);
    host.collection_override.as_mut().unwrap().api_keys = vec![key];
    let mut request = native_test_route_request("search");
    request.auxiliary = Some("search".into());
    request.requires_permit = false;

    let selected = native_select_route(&host, &caller, request.clone())
        .await
        .unwrap();
    assert_eq!(selected.account_id, "pool-b");
    assert!(selected.chatgpt);

    host.collection_override.as_mut().unwrap().api_keys[0].account_ids = vec!["pool-a".into()];
    let selected = native_select_route(&host, &caller, request.clone())
        .await
        .unwrap();
    assert_eq!(selected.account_id, "pool-a");
    assert_eq!(
        selected.headers["authorization"],
        "Bearer fixture-key-pool-a"
    );

    request.excluded_account_ids.push("pool-a".into());
    let failure = native_select_route(&host, &caller, request)
        .await
        .err()
        .unwrap();
    assert_eq!(failure.code, "no_available_account");
}

#[tokio::test]
async fn native_automatic_and_search_routes_use_oauth_backup_only_when_regular_relay_is_unavailable() {
    let mut host = native_test_routing_host();
    let regular = host.account_overrides.get_mut("pool-a").unwrap();
    regular.api_wire_api = Some("chat_completions".into());
    regular.api_model_catalog = vec!["gpt-5.6-sol".into()];

    let mut backup = native_test_account_with_quota(100, 100);
    backup.id = "pool-b".into();
    backup.tokens.access_token = "at-synthetic-backup".into();
    backup.tokens.refresh_token = None;
    backup.egress_proxy_disabled = true;
    host.account_overrides.insert(backup.id.clone(), backup);
    let mut key = native_test_key();
    key.enabled = true;
    key.inherit_account_pool = Some(false);
    key.account_ids = vec!["pool-a".into(), "pool-b".into()];
    let caller = native_test_caller(&key.id);
    let collection = host.collection_override.as_mut().unwrap();
    collection.api_keys = vec![key];
    collection.custom_routing_rules = vec![serde_json::from_value(json!({
        "accountId": "pool-b", "priority": 0, "weight": 1, "isBackup": true,
    })).unwrap()];

    for operation in [None, Some("search")] {
        let mut request = native_test_route_request(operation.unwrap_or("responses"));
        request.model = "gpt-5.6-sol".into();
        request.auxiliary = operation.map(str::to_owned);
        request.requires_permit = false;
        let route = native_select_route(&host, &caller, request.clone()).await.unwrap();
        assert_eq!(route.account_id, "pool-a", "operation: {operation:?}");

        request.excluded_account_ids.push("pool-a".into());
        let route = native_select_route(&host, &caller, request.clone()).await.unwrap();
        assert_eq!(route.account_id, "pool-b", "operation: {operation:?}");

        request.excluded_account_ids.clear();
        let route = native_select_route(&host, &caller, request).await.unwrap();
        assert_eq!(route.account_id, "pool-a", "operation: {operation:?}");
    }
}

#[tokio::test]
async fn native_quota_retry_uses_only_backups_in_the_active_key_scope() {
    let mut host = native_test_routing_host();
    let mut key = native_test_key();
    key.enabled = true;
    key.inherit_account_pool = Some(false);
    key.account_ids = vec!["pool-a".into()];
    let caller = native_test_caller(&key.id);
    host.collection_override.as_mut().unwrap().api_keys = vec![key];

    let mut retry = native_test_route_request("quota-retry");
    // The first account already returned quota exhaustion before output.
    retry.excluded_account_ids.push("pool-a".into());
    let error = native_select_route(&host, &caller, retry.clone())
        .await
        .err()
        .expect("the ready account belongs to a different scope");
    assert_eq!(error.code, "no_available_account");

    host.collection_override.as_mut().unwrap().api_keys[0]
        .account_ids
        .push("pool-b".into());
    let route = native_select_route(&host, &caller, retry).await.unwrap();
    assert_eq!(route.account_id, "pool-b");
}

#[tokio::test]
async fn native_grok_control_rechecks_current_source_owner_and_revokes_changed_team() {
    use native_contract::Host;
    let _env = crate::modules::test_support::env_lock().lock().unwrap_or_else(|error| error.into_inner());
    let _data = super::native_capability_integration_tests::NativeInstallationTestData::new();
    let save_source = |team: &str, token: &str| {
        crate::modules::grok_account::import_from_json(&json!({
            "id":"control-source","email":"control@example.invalid","auth_mode":"oauth",
            "access_token":token,"principal_id":"current-principal","team_id":team,
            "expires_at":4102444800_i64,"created_at":1,"last_used":1
        }).to_string()).unwrap().remove(0)
    };
    let source = save_source("current-team", "fixture-token");
    let mut host = native_test_routing_host();
    host.collection_override.as_mut().unwrap().account_ids = vec!["pool-a".into()];
    host.collection_override.as_mut().unwrap().responses_websockets_enabled = true;
    let account = host.account_overrides.get_mut("pool-a").unwrap();
    account.upstream_grok_account_id = Some(source.id.clone());
    account.api_base_url = Some(codex_account::GROK_CLI_CHAT_PROXY_BASE_URL.into());
    account.api_model_catalog = vec!["grok-4.7".into()];
    account.api_supports_websockets = true;
    account.openai_api_key = None;
    account.user_id = Some("stale-principal".into());
    account.account_id = Some("stale-team".into());
    let caller = native_test_caller(NATIVE_PRIMARY_CALLER);
    let mut request = native_test_route_request("grok-control");
    request.model = "grok-4.7".into();
    let route = native_select_route(&host, &caller, request.clone()).await.unwrap();
    assert_ne!(native_account_owner(&host.account_overrides["pool-a"], &route.base_url), route.owner_id);
    host.validate_websocket_control(&caller, &route, &request).await.unwrap();
    save_source("current-team", "rotated-fixture-token");
    host.validate_websocket_control(&caller, &route, &request).await.unwrap();
    save_source("changed-team", "rotated-fixture-token");
    assert_eq!(host.validate_websocket_control(&caller, &route, &request).await.unwrap_err().code, "websocket_control_denied");
}

#[tokio::test]
async fn native_free_agent_identity_keeps_pool_eligibility_without_bypassing_restrictions() {
    let mut host = native_test_routing_host();
    host.collection_override.as_mut().unwrap().account_ids = vec!["pool-a".into()];
    host.collection_override
        .as_mut()
        .unwrap()
        .restrict_free_accounts = true;
    let mut agent = native_test_account();
    agent.id = "pool-a".into();
    agent.plan_type = Some("free".into());
    agent.tokens.access_token.clear();
    agent.tokens.id_token.clear();
    agent.tokens.refresh_token = None;
    agent.agent_identity = Some(serde_json::from_value(json!({
        "agent_runtime_id":"fixture-runtime","agent_private_key":"unused-fixture-key",
        "task_id":"fixture-task","account_id":"fixture-workspace","chatgpt_user_id":"fixture-user"
    })).unwrap());
    assert!(is_local_access_eligible_account(&agent));
    host.account_overrides
        .insert(agent.id.clone(), agent.clone());
    let collection = host.collection().await.unwrap();
    // Stop at the real concurrency gate after selection, before signing or any
    // credential I/O. The account must be busy, rather than absent from the pool.
    let (_, _busy) = native_acquire_account_permit(&host, &collection, &[agent.clone()], true)
        .await
        .unwrap();
    let caller = native_test_caller(NATIVE_PRIMARY_CALLER);
    let mut request = native_test_route_request("free-agent-eligibility");
    // OAuth/Agent automatic routes accept the official model catalog, rather
    // than the API-key fixture model used by native_test_routing_host.
    request.model = api_service_routable_codex_model_ids()
        .into_iter()
        .find(|model| !native_is_reserve_model(model))
        .unwrap();
    let error = native_select_route(&host, &caller, request.clone())
        .await
        .err()
        .unwrap();
    assert_eq!((error.status, error.code), (429, "account_busy"));
    let mut reauth = agent.clone();
    reauth.requires_reauth = true;
    let mut web_session = agent.clone();
    web_session.token_source_mode = "chatgpt_web_session".into();
    for denied in [reauth, web_session] {
        host.account_overrides.insert(denied.id.clone(), denied);
        assert_eq!(
            native_select_route(&host, &caller, request.clone())
                .await
                .err()
                .unwrap()
                .code,
            "no_available_account"
        );
    }
    host.account_overrides
        .insert(agent.id.clone(), agent.clone());
    let mut excluded = request.clone();
    excluded.excluded_account_ids = vec![agent.id.clone()];
    assert_eq!(
        native_select_route(&host, &caller, excluded)
            .await
            .err()
            .unwrap()
            .code,
        "no_available_account"
    );
    assert!(host.bindings.lock().await.is_empty());
}

#[tokio::test]
async fn native_bound_children_spill_to_an_idle_account_and_wait_across_a_busy_pool() {
    let mut host = native_test_routing_host();
    host.collection_override.as_mut().unwrap().account_concurrency_wait_ms = 1_000;
    let caller = native_test_caller(NATIVE_PRIMARY_CALLER);
    let first = native_select_route(&host, &caller, native_test_route_request("root-a"))
        .await
        .unwrap();
    assert_eq!(first.account_id, "pool-a");

    let mut child = native_test_route_request("child-a");
    child.parent_thread_id = Some("root-a".into());
    let spillover = tokio::time::timeout(
        Duration::from_millis(300),
        native_select_route(&host, &caller, child.clone()),
    )
    .await
    .expect("idle backup must be used immediately")
    .unwrap();
    assert_eq!(spillover.account_id, "pool-b");

    // When both accounts are occupied, freeing the parent account must wake
    // the request even while the previously selected backup remains busy.
    let mut queued = Box::pin(native_select_route(&host, &caller, child));
    native_test_wait_for_account_queue(&host, &mut queued).await;
    drop(first);
    let resumed = tokio::time::timeout(Duration::from_millis(300), queued)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(resumed.account_id, "pool-a");
    drop((spillover, resumed));
}

#[tokio::test]
async fn native_account_wait_uses_first_freed_candidate_and_releases_losing_waiters() {
    let mut host = native_test_routing_host();
    host.collection_override
        .as_mut()
        .unwrap()
        .account_concurrency_wait_ms = 500;
    let collection = host.collection().await.unwrap();
    let accounts: Vec<_> = ["pool-a", "pool-b"]
        .iter()
        .map(|id| host.account_overrides[*id].clone())
        .collect();
    let (_, busy_a) = native_acquire_account_permit(&host, &collection, &accounts[..1], true)
        .await
        .unwrap();
    let (_, busy_b) = native_acquire_account_permit(&host, &collection, &accounts[1..], true)
        .await
        .unwrap();
    let releaser = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(20)).await;
        drop(busy_b);
    });
    let (selected, acquired) = native_acquire_account_permit(&host, &collection, &accounts, true)
        .await
        .unwrap();
    assert_eq!(selected, 1);
    releaser.await.unwrap();
    drop(busy_a);
    let (_, available_a) = native_acquire_account_permit(&host, &collection, &accounts[..1], true)
        .await
        .unwrap();
    assert!(available_a.is_some());
    drop((available_a, acquired));
}

#[test]
fn native_account_wait_budget_preserves_saved_duration_and_host_validation_bound() {
    let mut collection = native_test_collection();
    assert_eq!(
        native_account_concurrency_wait(&collection),
        Duration::from_secs(120)
    );
    collection.account_concurrency_wait_ms = 300_000;
    assert_eq!(
        native_account_concurrency_wait(&collection),
        Duration::from_secs(300)
    );
    collection.account_concurrency_wait_ms = 25;
    assert_eq!(
        native_account_concurrency_wait(&collection),
        Duration::from_millis(25)
    );
    collection.account_concurrency_wait_ms = 0;
    assert_eq!(native_account_concurrency_wait(&collection), Duration::ZERO);
    collection.account_concurrency_wait_ms = u64::MAX;
    assert_eq!(
        native_account_concurrency_wait(&collection),
        Duration::from_secs(30 * 60)
    );
}

#[test]
fn native_selection_gate_budget_uses_execution_remaining_without_shrinking_saved_fallbacks() {
    let mut collection = native_test_collection();
    collection.timeouts.legacy_request_read_timeout_ms = 20;
    collection.account_concurrency_wait_ms = 120_000;
    assert_eq!(
        native_selection_wait_budget(&collection, None),
        Duration::from_secs(120)
    );
    collection.timeouts.legacy_request_read_timeout_ms = 300_000;
    assert_eq!(
        native_selection_wait_budget(&collection, None),
        Duration::from_secs(300)
    );
    assert_eq!(
        native_selection_wait_budget(&collection, Some(Duration::from_millis(35))),
        Duration::from_millis(35)
    );
    assert_eq!(
        native_selection_wait_budget(&collection, Some(Duration::ZERO)),
        Duration::ZERO
    );
    collection.timeouts.legacy_request_read_timeout_ms = 20;
    collection.account_concurrency_wait_ms = 45;
    assert_eq!(
        native_selection_wait_budget(&collection, None),
        Duration::from_millis(45)
    );
    collection.timeouts.legacy_request_read_timeout_ms = u64::MAX;
    collection.account_concurrency_wait_ms = 0;
    assert_eq!(
        native_selection_wait_budget(&collection, None),
        Duration::from_secs(10 * 60)
    );
}

#[tokio::test]
async fn native_failed_route_preparation_does_not_publish_affinity_or_keep_permit() {
    let mut host = native_test_routing_host();
    host.account_overrides
        .get_mut("pool-a")
        .unwrap()
        .api_base_url = Some("not-a-url".into());
    let caller = native_test_caller(NATIVE_PRIMARY_CALLER);
    let error = native_select_route(&host, &caller, native_test_route_request("failed-root"))
        .await
        .err()
        .unwrap();
    assert_eq!(error.code, "invalid_upstream");
    assert!(host.bindings.lock().await.is_empty());
    host.account_overrides
        .get_mut("pool-a")
        .unwrap()
        .api_base_url = Some("https://example.invalid/v1".into());
    host.routing_sequence.store(0, Ordering::Relaxed);
    let route = native_select_route(&host, &caller, native_test_route_request("failed-root"))
        .await
        .unwrap();
    assert_eq!(route.account_id, "pool-a");
}

#[test]
fn native_route_order_matches_plan_quota_expiry_and_global_priority_controls() {
    let host = NativeHostBridge::default();
    let mut collection = native_test_collection();
    let mut pro = native_test_account_with_quota(20, 20);
    pro.id = "pro".into();
    pro.plan_type = Some("pro".into());
    pro.subscription_active_until = Some("2000000000".into());
    let mut plus = native_test_account_with_quota(90, 90);
    plus.id = "plus".into();
    plus.plan_type = Some("plus".into());
    plus.subscription_active_until = Some("1900000000000".into());

    for (strategy, expected) in [
        (CodexLocalAccessRoutingStrategy::Auto, "pro"),
        (CodexLocalAccessRoutingStrategy::PlanHighFirst, "pro"),
        (CodexLocalAccessRoutingStrategy::PlanLowFirst, "plus"),
        (CodexLocalAccessRoutingStrategy::QuotaHighFirst, "plus"),
        (CodexLocalAccessRoutingStrategy::QuotaLowFirst, "pro"),
        (CodexLocalAccessRoutingStrategy::ExpirySoonFirst, "plus"),
    ] {
        collection.routing_strategy = strategy;
        let mut accounts = vec![plus.clone(), pro.clone()];
        native_sort_accounts(&host, &mut accounts, &collection, None);
        assert_eq!(accounts[0].id, expected, "{strategy:?}");
        collection.custom_routing_rules = vec![serde_json::from_value(json!({
            "accountId": "plus", "priority": 0, "weight": 1, "isPreferred": true,
        }))
        .unwrap()];
        native_sort_accounts(&host, &mut accounts, &collection, None);
        assert_eq!(accounts[0].id, "plus", "preferred with {strategy:?}");
        collection.custom_routing_rules = vec![serde_json::from_value(json!({
            "accountId": "plus", "priority": 0, "weight": 1, "isBackup": true,
        }))
        .unwrap()];
        native_sort_accounts(&host, &mut accounts, &collection, None);
        assert_eq!(accounts[0].id, "pro", "backup with {strategy:?}");
        collection.custom_routing_rules.clear();
    }
}

#[test]
fn native_models_publish_consistent_image_input_for_the_selected_route() {
    let collection = native_test_collection();
    let mut oauth = native_test_account();
    oauth.id = "pool-b".into();
    oauth.plan_type = Some("pro".into());
    oauth.api_model_mappings = serde_json::from_value(json!([
        {"client_model": "vision-alias", "upstream_model": "gpt-5.6-sol"}
    ])).unwrap();
    let oauth_catalog = native_catalog(&collection, None, &[oauth]).unwrap();
    for id in ["gpt-5.6-sol", "vision-alias"] {
        let client = oauth_catalog["models"].as_array().unwrap().iter()
            .find(|entry| entry["slug"] == id).expect("client model");
        let public = oauth_catalog["data"].as_array().unwrap().iter()
            .find(|entry| entry["id"] == id).expect("public model");
        assert_eq!(client["input_modalities"], json!(["text", "image"]), "{id}");
        assert_eq!(public["model_info"]["input_modalities"], client["input_modalities"], "{id}");
        assert!(public["capabilities"].as_array().unwrap().contains(&json!("vision")), "{id}");
    }

    let mut relay = CodexAccount::new_api_key(
        "pool-a".into(), "relay@example.invalid".into(), "fixture".into(),
        crate::models::codex::CodexApiProviderMode::Custom,
        Some("https://example.invalid/v1".into()), None, None, vec!["gpt-5.6-sol".into()],
    );
    relay.api_wire_api = Some("responses".into());
    relay.api_model_vision_support.insert("gpt-5.6-sol".into(), false);
    let relay_catalog = native_catalog(&collection, None, &[relay]).unwrap();
    let client = relay_catalog["models"].as_array().unwrap().iter()
        .find(|entry| entry["slug"] == "gpt-5.6-sol").expect("relay client model");
    let public = relay_catalog["data"].as_array().unwrap().iter()
        .find(|entry| entry["id"] == "gpt-5.6-sol").expect("relay public model");
    assert_eq!(client["input_modalities"], json!(["text"]));
    assert_eq!(public["model_info"]["input_modalities"], client["input_modalities"]);
    assert!(!public["capabilities"].as_array().unwrap().contains(&json!("vision")));
}

#[tokio::test]
async fn oauth_account_model_mapping_is_scoped_and_used_for_routing() {
    let mut oauth = native_test_account();
    oauth.id = "pool-b".into();
    oauth.plan_type = Some("pro".into());
    oauth.tokens.access_token = "at-fixture-oauth-model-mapping".into();
    oauth.tokens.refresh_token = None;
    oauth.egress_proxy_disabled = true;
    let mut other = oauth.clone();
    other.id = "pool-a".into();
    oauth.api_model_mappings = serde_json::from_value(json!([
        {"client_model": "preferred-model", "upstream_model": "gpt-5.6-sol"},
        {"client_model": "invalid-model", "upstream_model": "not-an-official-model"}
    ])).unwrap();
    oauth.api_model_context_windows.insert("preferred-model".into(), 120_000);
    let mut collection = native_test_collection();
    collection.session_affinity = false;
    let accounts = [other, oauth];
    let catalog = native_catalog(&collection, None, &accounts).unwrap();
    let models = catalog["models"].as_array().unwrap();
    let alias = models.iter().find(|model| model["slug"] == "preferred-model").unwrap();
    assert_eq!(alias["context_window"], 120_000);
    assert!(models.iter().any(|model| model["slug"] == "gpt-5.6-sol"));
    assert!(!models.iter().any(|model| model["slug"] == "invalid-model"));
    let resolved_key = resolve_collection_api_key(&collection, &collection.api_key).unwrap();
    let profile_models = automatic_api_service_profile_extra_models(&collection, &resolved_key, &accounts);
    assert!(profile_models.iter().any(|(model, _)| model == "preferred-model"));
    assert!(!profile_models.iter().any(|(model, _)| model == "invalid-model"));

    let mut key = native_test_key();
    key.enabled = true;
    key.inherit_account_pool = Some(false);
    key.account_ids = vec!["pool-a".into()];
    key.model_routing = Some(serde_json::from_value(json!({
        "defaultRoute": "oauth", "failurePolicy": "strict", "routes": []
    })).unwrap());
    let isolated = native_catalog(&collection, Some(&key), &accounts).unwrap();
    assert!(!isolated["models"].as_array().unwrap().iter().any(|model| model["slug"] == "preferred-model"));
    key.account_ids.push("pool-b".into());
    collection.api_keys = vec![key.clone()];

    let mut host = NativeHostBridge::for_collection(collection);
    for account in accounts {
        host.account_overrides.insert(account.id.clone(), account);
    }
    let mut request = native_test_route_request("oauth-model-mapping");
    request.model = "preferred-model".into();
    request.requires_permit = false;
    let route = native_select_route(&host, &native_test_caller(&key.id), request).await.unwrap();
    assert_eq!(route.account_id, "pool-b");
    assert_eq!(route.model, "gpt-5.6-sol");
}

#[tokio::test]
async fn binding_oauth_profile_keeps_the_existing_responses_history_owner() {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};

    let caller = native_test_caller(NATIVE_PRIMARY_CALLER);
    let mut owner = None;
    for bound_account_id in [None, Some("pool-a".to_string())] {
        let mut collection = native_test_collection();
        collection.bound_oauth_account_id = bound_account_id;
        collection.bound_oauth_quota_reserve = None;
        let mut host = NativeHostBridge::for_collection(collection);
        for id in ["pool-a", "pool-b"] {
            let mut account = native_test_account_with_quota(90, 90);
            account.id = id.to_string();
            account.plan_type = Some("pro".to_string());
            let claims = json!({"exp": chrono::Utc::now().timestamp() + 3600});
            account.tokens.access_token = format!("e30.{}.fixture", URL_SAFE_NO_PAD.encode(claims.to_string()));
            account.tokens.refresh_token = None;
            account.egress_proxy_disabled = true;
            host.account_overrides.insert(account.id.clone(), account);
        }
        let mut request = native_test_route_request("thread-owned-before-binding");
        request.model = "gpt-5.6-sol".to_string();
        request.preferred_account_id = Some("pool-a".to_string());
        request.requires_permit = false;
        let route = native_select_route(&host, &caller, request).await.unwrap();
        assert_eq!(route.account_id, "pool-a");
        assert_eq!(route.wire_api, native_contract::WireApi::Responses);
        if let Some(previous) = owner.replace(route.owner_id) {
            assert_eq!(owner.as_ref(), Some(&previous));
        }
    }
}

use native_contract::{Caller, ExecutionPolicy, Host, RequestReport, Route, RouteRequest, ServiceError};

// Use the real account selection and retry policy, then send only to a local fixture.
struct LoopbackUpstream {
    bridge: NativeHostBridge,
    origin: String,
}

impl Host for LoopbackUpstream {
    fn authorize<'a>(&'a self, bearer: &'a str) -> futures_util::future::BoxFuture<'a, Result<Caller, ServiceError>> {
        self.bridge.authorize(bearer)
    }

    fn route<'a>(
        &'a self,
        caller: &'a Caller,
        request: RouteRequest,
    ) -> futures_util::future::BoxFuture<'a, Result<Route, ServiceError>> {
        Box::pin(async move {
            let mut route = self.bridge.route(caller, request).await?;
            assert!(route.chatgpt);
            route.base_url = format!("{}/{}", self.origin, route.account_id);
            Ok(route)
        })
    }

    fn models<'a>(&'a self, caller: &'a Caller) -> futures_util::future::BoxFuture<'a, Result<Value, ServiceError>> {
        self.bridge.models(caller)
    }

    fn execution_policy(&self) -> futures_util::future::BoxFuture<'_, Result<ExecutionPolicy, ServiceError>> {
        self.bridge.execution_policy()
    }

    fn route_quota_exhausted<'a>(
        &'a self,
        route: &'a Route,
        status: u16,
        retry_after: Option<Duration>,
    ) -> futures_util::future::BoxFuture<'a, ()> {
        self.bridge.route_quota_exhausted(route, status, retry_after)
    }

    fn record(&self, _report: RequestReport) -> futures_util::future::BoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

#[tokio::test]
async fn binding_oauth_profile_preserves_incremental_http_history_after_restart() {
    use axum::{extract::Path as AxumPath, routing::post, Json, Router};
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};

    let received = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new().route(
        "/{account}/responses",
        post({
            let received = received.clone();
            move |AxumPath(account): AxumPath<String>, Json(body): Json<Value>| {
                let received = received.clone();
                async move {
                    let mut received = received.lock().unwrap();
                    received.push((account, body));
                    Json(json!({"id":format!("resp-bound-{}", received.len()),"status":"completed","output":[
                        {"type":"reasoning","id":"reason-fixture","encrypted_content":"synthetic-owner-cipher"},
                        {"type":"message","id":"message-fixture","role":"assistant","content":[
                            {"type":"output_text","text":"fixture reply"}
                        ]}
                    ]}))
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let upstream = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let root = tempfile::tempdir().unwrap();
    let identity_path = root.path().join("identity.sqlite");
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();

    for (bound, response_id, remove_owner) in [
        (None, None, false),
        (Some("pool-a"), Some("resp-bound-1"), false),
        (None, Some("resp-bound-2"), true),
    ] {
        let mut collection = native_test_collection();
        collection.bound_oauth_account_id = bound.map(str::to_owned);
        collection.bound_oauth_quota_reserve = None;
        collection.session_affinity = false;
        let priority = if response_id.is_some() { "pool-b" } else { "pool-a" };
        collection.custom_routing_rules = vec![serde_json::from_value(json!({
            "accountId": priority, "priority": 0, "weight": 1, "isPreferred": true,
        }))
        .unwrap()];
        if remove_owner {
            collection.account_ids.retain(|id| id != "pool-a");
        }
        let mut bridge = NativeHostBridge::for_collection(collection);
        for id in ["pool-a", "pool-b"] {
            let mut account = native_test_account_with_quota(90, 90);
            account.id = id.to_owned();
            account.account_id = Some(format!("fixture-workspace-{id}"));
            account.plan_type = Some("plus".to_owned());
            let claims = json!({"exp": chrono::Utc::now().timestamp() + 3600, "sub": id});
            account.tokens.access_token =
                format!("e30.{}.fixture", URL_SAFE_NO_PAD.encode(claims.to_string()));
            account.tokens.refresh_token = None;
            account.egress_proxy_disabled = true;
            bridge.account_overrides.insert(account.id.clone(), account);
        }
        let mut gateway = native_api::start(
            "127.0.0.1:0".parse().unwrap(),
            Arc::new(LoopbackUpstream { bridge, origin: origin.clone() }),
            identity_path.clone(),
            native_api::Options::default(),
        )
        .await
        .unwrap();
        let mut body = json!({
            "model":"gpt-5.6-sol",
            "stream":false,
            "input":[{"type":"message","role":"user","content":[{"type":"input_text","text":
                if response_id.is_some() { "only the next message" } else { "original message" }
            }]}]
        });
        if let Some(previous) = response_id {
            body["previous_response_id"] = json!(previous);
        }
        let response = client
            .post(format!("http://{}/v1/responses", gateway.addr))
            .bearer_auth("fixture-primary-key")
            .header("thread-id", "fixture-owned-thread")
            .header("session-id", "fixture-owned-session")
            .json(&body)
            .send()
            .await
            .unwrap();
        let status = response.status();
        let body: Value = response.json().await.unwrap();
        if remove_owner {
            assert_eq!(status, 409, "{body}");
            assert_eq!(body["error"]["code"], "account_binding_unavailable");
        } else {
            assert_eq!(status, 200, "{body}");
            assert_eq!(body["status"], "completed");
        }
        gateway.shutdown(Duration::from_secs(3)).await.unwrap();
        if bound.is_some() {
            // A legacy history can retain its owner without having replayable input.
            let store = rusqlite::Connection::open(&identity_path).unwrap();
            assert!(store.execute("DELETE FROM native_rebuild_checkpoints_v1", []).unwrap() > 0);
        }
    }

    let received = received.lock().unwrap();
    let owners: Vec<_> = received.iter().map(|(account, _)| account.as_str()).collect();
    assert_eq!(owners, ["pool-a", "pool-a"]);
    assert!(received[1].1.to_string().contains("only the next message"));
    upstream.abort();
}

#[tokio::test]
async fn five_hour_reset_strategy_selects_earliest_available_oauth_account() {
    let now = chrono::Utc::now().timestamp();
    let mut collection = native_test_collection();
    collection.routing_strategy = CodexLocalAccessRoutingStrategy::FiveHourResetSoonFirst;
    collection.session_affinity = false;
    collection.account_ids = ["later", "soon", "weekly", "elapsed", "unknown", "exhausted"]
        .map(str::to_string)
        .to_vec();
    let mut host = NativeHostBridge::for_collection(collection);
    let caller = native_test_caller(NATIVE_PRIMARY_CALLER);
    for (id, remaining, duration, reset) in [
        ("later", 90, Some(300), now + 1800),
        ("soon", 40, Some(300), now + 600),
        ("weekly", 99, Some(10_080), now + 300),
        ("elapsed", 99, Some(300), now - 1),
        ("unknown", 99, None, now + 300),
        ("exhausted", 0, Some(300), now + 300),
    ] {
        let mut account = native_test_account_with_quota(remaining, 100);
        account.id = id.into();
        account.plan_type = Some("pro".into());
        account.tokens.access_token = format!("at-fixture-{id}");
        account.tokens.refresh_token = None;
        account.egress_proxy_disabled = true;
        let quota = account.quota.as_mut().unwrap();
        // Some accounts report the five-hour window in the second slot.
        if id == "soon" {
            quota.weekly_window_minutes = duration;
            quota.weekly_reset_time = Some(reset);
        } else {
            quota.hourly_window_minutes = duration;
            quota.hourly_reset_time = Some(reset);
        }
        host.account_overrides.insert(account.id.clone(), account);
    }

    let mut request = native_test_route_request("five-hour-reset");
    request.model = "gpt-5.6-sol".into();
    request.requires_permit = false;
    let selected = native_select_route(&host, &caller, request.clone())
        .await
        .unwrap();
    assert_eq!(selected.account_id, "soon");
    assert!(selected.chatgpt);

    host.collection_override.as_mut().unwrap().custom_routing_rules =
        vec![serde_json::from_value(json!({
            "accountId": "later", "priority": 0, "weight": 1, "isPreferred": true,
        }))
        .unwrap()];
    let selected = native_select_route(&host, &caller, request).await.unwrap();
    assert_eq!(selected.account_id, "later");
}

#[test]
fn native_equal_priority_candidates_rotate_without_overriding_explicit_key_priority() {
    let host = NativeHostBridge::default();
    let collection = native_test_collection();
    let mut first = native_test_account();
    first.id = "first".into();
    let mut second = first.clone();
    second.id = "second".into();
    let base = vec![first, second];
    let mut accounts = base.clone();
    native_sort_accounts(&host, &mut accounts, &collection, None);
    assert_eq!(accounts[0].id, "first");
    let mut accounts = base.clone();
    native_sort_accounts(&host, &mut accounts, &collection, None);
    assert_eq!(accounts[0].id, "second");
    let mut key = native_test_key();
    key.priority_account_ids = vec!["first".into()];
    for _ in 0..2 {
        let mut accounts = base.clone();
        native_sort_accounts(&host, &mut accounts, &collection, Some(&key));
        assert_eq!(accounts[0].id, "first");
    }
}

#[test]
fn native_known_remote_revocation_is_filtered_but_usable_credits_remain_eligible() {
    let mut account = native_test_account_with_quota(0, 0);
    let collection = native_test_collection();
    assert!(!native_quota_allows(&collection, &account));
    account.quota.as_mut().unwrap().raw_data = Some(json!({
        "credits": {"balance": 1.5}
    }));
    assert!(native_quota_allows(&collection, &account));
    account.quota_error = Some(crate::models::codex::CodexQuotaErrorInfo {
        code: Some("token_revoked".into()),
        message: "Access token revoked".into(),
        timestamp: 1,
    });
    assert!(!native_eligible(&account));
    account.quota_error = Some(crate::models::codex::CodexQuotaErrorInfo {
        code: Some("refresh_token_reused".into()),
        message: "refresh token reused".into(),
        timestamp: 1,
    });
    assert!(native_eligible(&account));
}

#[tokio::test]
async fn native_websocket_routes_bridge_chat_and_keep_responses_model_mapping() {
    let mut host = native_test_routing_host();
    host.account_overrides
        .get_mut("pool-a")
        .unwrap()
        .api_wire_api = Some("chat_completions".into());
    let websocket_account = host.account_overrides.get_mut("pool-b").unwrap();
    websocket_account.api_supports_websockets = true;
    websocket_account.api_model_catalog = vec!["gpt-fixture".into()];
    websocket_account.api_model_mappings = vec![crate::models::codex::CodexApiModelMapping {
        client_model: "gpt-fixture".into(),
        upstream_model: "actual-model".into(),
    }];
    let caller = native_test_caller(NATIVE_PRIMARY_CALLER);
    let mut request = native_test_route_request("websocket-root");
    request.auxiliary = Some("responses.websocket".into());
    request.preferred_account_id = Some("pool-a".into());
    let route = native_select_route(&host, &caller, request.clone())
        .await
        .unwrap();
    assert_eq!(route.account_id, "pool-a");
    assert_eq!(route.wire_api, native_contract::WireApi::Chat);
    assert!(
        !native_contract::Host::responses_websocket_passthrough(&host, &caller, &route)
            .await
            .unwrap()
    );
    drop(route);
    request.preferred_account_id = Some("pool-b".into());
    let route = native_select_route(&host, &caller, request.clone())
        .await
        .unwrap();
    assert_eq!(route.model, "actual-model");
    assert!(
        native_contract::Host::responses_websocket_passthrough(&host, &caller, &route)
            .await
            .unwrap()
    );
    drop(route);
    host.account_overrides
        .get_mut("pool-b")
        .unwrap()
        .api_supports_websockets = false;
    let route = native_select_route(&host, &caller, request).await.unwrap();
    assert_eq!(route.model, "actual-model");
    assert!(
        !native_contract::Host::responses_websocket_passthrough(&host, &caller, &route)
            .await
            .unwrap()
    );
    drop(route);

    let mut key = native_test_key();
    key.provider_gateway = Some(serde_json::from_value(json!({
        "baseUrl": "https://example.invalid/v1", "apiKey": "fixture-key", "upstreamModel": "gpt-fixture"
    })).unwrap());
    host.collection_override.as_mut().unwrap().api_keys = vec![key.clone()];
    let mut request = native_test_route_request("provider-root");
    request.auxiliary = Some("responses.websocket".into());
    let provider_caller = native_test_caller(&key.id);
    let route = native_select_route(&host, &provider_caller, request)
        .await
        .unwrap();
    assert!(!native_contract::Host::responses_websocket_passthrough(
        &host,
        &provider_caller,
        &route
    )
    .await
    .unwrap());
}

#[tokio::test]
async fn native_image_first_source_uses_free_account_but_continuation_stays_pinned() {
    let mut host = native_test_routing_host();
    let collection = host.collection_override.as_mut().unwrap();
    collection.image_generation_model = "gpt-image-2.5".into();
    collection.image_generation_account_ids = vec!["pool-a".into(), "pool-b".into()];
    collection.max_concurrent_image_requests = 0;
    for account in host.account_overrides.values_mut() {
        account.api_model_catalog = vec!["gpt-image-2.5".into()];
    }
    let collection = host.collection().await.unwrap();
    let account = host.account_overrides["pool-a"].clone();
    let (_, busy) = native_acquire_account_permit(&host, &collection, &[account], true)
        .await
        .unwrap();
    let caller = native_test_caller(NATIVE_PRIMARY_CALLER);
    let mut request = native_contract::ImageRouteRequest {
        model: Some("gpt-image-2.5".into()),
        responses_model: None,
        edit: false,
        target_account_id: None,
        force_refresh: false,
        preferred_account_id: None,
        excluded_account_ids: vec![],
    };
    let selected = native_image_route(&host, &caller, request.clone())
        .await
        .unwrap();
    assert_eq!(selected.route.account_id, "pool-b");
    drop(selected);
    request.preferred_account_id = Some("pool-a".into());
    let error = native_image_route(&host, &caller, request)
        .await
        .err()
        .unwrap();
    assert_eq!((error.status, error.code), (429, "account_busy"));
    drop(busy);
}

#[tokio::test]
async fn native_same_session_selection_is_serialized_without_blocking_other_callers() {
    let host = NativeHostBridge::default();
    let caller = native_test_caller("one");
    let request = native_test_route_request("session");
    let first = native_acquire_selection_guard(&host, &caller, &request, Duration::from_secs(1))
        .await
        .unwrap();
    let error = native_acquire_selection_guard(&host, &caller, &request, Duration::from_millis(20))
        .await
        .err()
        .unwrap();
    assert_eq!(error.code, "session_selection_busy");
    let other = native_acquire_selection_guard(
        &host,
        &native_test_caller("two"),
        &request,
        Duration::from_millis(20),
    )
    .await
    .unwrap();
    drop(other);
    drop(first);
    assert!(
        native_acquire_selection_guard(&host, &caller, &request, Duration::from_millis(20))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn native_context_rebuild_ignores_old_false_true_and_missing_configuration() {
    let baseline = native_test_collection();
    for old_value in [None, Some(false), Some(true)] {
        let mut raw = serde_json::to_value(&baseline).unwrap();
        if let Some(value) = old_value {
            raw["nativeAccountSwitchRebuild"] = json!(value);
        }
        let restored: CodexLocalAccessCollection = serde_json::from_value(raw).unwrap();
        assert_eq!(restored.account_ids, baseline.account_ids);
        assert_eq!(restored.api_key, baseline.api_key);
        assert_eq!(restored.gateway_mode, baseline.gateway_mode);
        assert!(serde_json::to_value(&restored).unwrap().get("nativeAccountSwitchRebuild").is_none());
        let host = NativeHostBridge::for_collection(restored);
        assert!(native_contract::Host::execution_policy(&host).await.unwrap().account_switch_rebuild);
    }
    assert!(native_contract::ExecutionPolicy::default().account_switch_rebuild);
}

#[tokio::test]
async fn native_context_rebuild_stale_false_does_not_survive_collection_save() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("collection.json");
    for mode in [CodexLocalAccessGatewayMode::Native, CodexLocalAccessGatewayMode::Sidecar] {
        let mut stale = native_test_collection();
        stale.gateway_mode = mode;
        let mut original = serde_json::to_value(&stale).unwrap();
        original["nativeAccountSwitchRebuild"] = json!(false);
        std::fs::write(&path, serde_json::to_vec(&original).unwrap()).unwrap();
        stale.port = 16666;
        save_collection_to_path(&path, &stale).unwrap();
        let persisted: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert!(persisted.get("nativeAccountSwitchRebuild").is_none());
        let restored: CodexLocalAccessCollection = serde_json::from_value(persisted).unwrap();
        assert_eq!(restored.gateway_mode, CodexLocalAccessGatewayMode::Native, "Retired engines must migrate to Rust");
        assert_eq!(restored.port, 16666);
        assert_eq!(restored.account_ids, stale.account_ids);
        assert_eq!(restored.api_key, stale.api_key);
        preserve_runtime_collection_fields(&mut stale, &restored);
        let host = NativeHostBridge::for_collection(stale);
        assert!(native_contract::Host::execution_policy(&host).await.unwrap().account_switch_rebuild);
    }
}

#[tokio::test]
async fn native_context_rebuild_preserves_existing_retry_limits() {
    // The removed setting no longer starts a save worker. Automatic rebuilding
    // must still obey the existing request retry and wait budgets.
    for credentials in [0, 1, 4] {
        let mut collection = native_test_collection();
        collection.max_retry_credentials = credentials;
        collection.max_retry_interval_ms = 720;
        let host = NativeHostBridge::for_collection(collection);
        let policy = native_contract::Host::execution_policy(&host).await.unwrap();
        assert!(policy.account_switch_rebuild);
        assert_eq!(policy.credential_retries, credentials);
        assert_eq!(policy.retry_max_delay, Duration::from_millis(720));
    }
}

#[tokio::test]
async fn go_limits_host_ignores_legacy_total_timeout_and_wait_queue_releases_on_drop() {
    let mut collection = native_test_collection();
    collection.timeouts.legacy_stream_total_timeout_ms = 300_000;
    collection.timeouts.sidecar_stream_open_timeout_ms = 60_000;
    collection.timeouts.sidecar_stream_idle_timeout_ms = 120_000;
    let host = NativeHostBridge::for_collection(collection);
    let policy = native_contract::Host::execution_policy(&host).await.unwrap();
    assert!(policy.total_timeout.is_zero());
    assert_eq!(policy.open_timeout, Duration::from_secs(60));
    assert_eq!(policy.idle_timeout, Duration::from_secs(120));
    let slots: Vec<_> = (0..100).map(|_| native_account_wait_slot(&host).unwrap()).collect();
    assert_eq!(native_account_wait_slot(&host).err().unwrap().code, "account_busy");
    drop(slots);
    assert_eq!(host.account_waiters.load(Ordering::Acquire), 0);
    let slot = native_account_wait_slot(&host).unwrap();
    drop(slot);
    assert_eq!(host.account_waiters.load(Ordering::Acquire), 0);
    let mut collection = native_test_collection();
    collection.max_account_concurrency = 1;
    collection.account_concurrency_wait_ms = 10_000;
    let accounts = [native_test_account()];
    let (_, busy) = native_acquire_account_concurrency_permit(&host, &collection, &accounts, true).await.unwrap();
    let mut waiting = Box::pin(native_acquire_account_concurrency_permit(&host, &collection, &accounts, true));
    tokio::select! {
        result = &mut waiting => panic!("occupied account unexpectedly resolved: {}", result.is_ok()),
        _ = tokio::time::sleep(Duration::from_millis(10)) => {}
    }
    assert_eq!(host.account_waiters.load(Ordering::Acquire), 1);
    drop(waiting);
    assert_eq!(host.account_waiters.load(Ordering::Acquire), 0);
    drop(busy);
}

#[tokio::test]
async fn native_execution_policy_aligns_network_recovery_timeout_with_open_timeout() {
    let mut collection = native_test_collection();
    collection.timeouts.sidecar_stream_open_timeout_ms = 60_000;
    let default_host = NativeHostBridge::for_collection(collection);
    let default_policy = native_contract::Host::execution_policy(&default_host).await.unwrap();
    assert_eq!(default_policy.open_timeout, Duration::from_secs(60));
    assert_eq!(default_policy.network_recovery_timeout, Duration::from_secs(120));
    assert_eq!(default_policy.network_recovery_max_failures, 12);

    let mut large_open = native_test_collection();
    large_open.timeouts.sidecar_stream_open_timeout_ms = 240_000;
    let large_host = NativeHostBridge::for_collection(large_open);
    let large_policy = native_contract::Host::execution_policy(&large_host).await.unwrap();
    assert_eq!(large_policy.open_timeout, Duration::from_secs(240));
    assert_eq!(large_policy.network_recovery_timeout, Duration::from_secs(240));
}
