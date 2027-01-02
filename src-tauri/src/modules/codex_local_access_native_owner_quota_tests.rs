// Real native route selection with synthetic accounts only. All installation
// identities and profile reads are confined to each fixture's temporary root.
use super::*;
use base64::Engine;

fn fixture(
    reset: Option<i64>,
) -> (
    tempfile::TempDir,
    NativeHostBridge,
    native_contract::RouteRequest,
) {
    let root = tempfile::tempdir().unwrap();
    let mut collection: CodexLocalAccessCollection = serde_json::from_value(json!({
        "enabled": true, "port": 1455, "apiKey": "fixture-primary-key",
        "accountIds": ["pool-a", "pool-b"], "createdAt": 1, "updatedAt": 2
    }))
    .unwrap();
    collection.max_account_concurrency = 1;
    collection.account_concurrency_wait_ms = 0;
    collection.max_retry_interval_ms = 0;
    collection.session_affinity = false;
    collection.bound_oauth_quota_reserve = None;
    let mut host = NativeHostBridge::for_collection(collection);
    host.profile_dir = Some(root.path().to_path_buf());
    let model = api_service_routable_codex_model_ids()
        .into_iter()
        .find(|model| !native_is_reserve_model(model))
        .unwrap();
    let mut owner = CodexAccount::new(
        "pool-a".into(),
        "fixture@example.invalid".into(),
        crate::models::codex::CodexTokens {
            access_token: format!(
                "e30.{}.fixture",
                base64::engine::general_purpose::URL_SAFE_NO_PAD
                    .encode(json!({"exp": chrono::Utc::now().timestamp() + 86400}).to_string())
            ),
            refresh_token: None,
            id_token: "fixture-id".into(),
        },
    );
    owner.plan_type = Some("plus".into());
    owner.egress_proxy_disabled = true;
    owner.usage_updated_at = Some(chrono::Utc::now().timestamp());
    owner.quota = Some(
        serde_json::from_value(json!({
            "hourly_percentage": 0, "weekly_percentage": 70,
            "hourly_window_present": true, "weekly_window_present": true,
            "hourly_reset_time": reset
        }))
        .unwrap(),
    );
    let mut backup = owner.clone();
    backup.id = "pool-b".into();
    backup.auth_mode = CodexAuthMode::Apikey;
    backup.openai_api_key = Some("fixture-unused-api-key".into());
    backup.api_base_url = Some("http://127.0.0.1:1/v1".into());
    backup.api_wire_api = Some("responses".into());
    backup.api_model_catalog = vec![model.clone()];
    host.account_overrides.insert(owner.id.clone(), owner);
    host.account_overrides.insert(backup.id.clone(), backup);
    let request = native_contract::RouteRequest {
        model,
        session_id: Some("owner-quota-fixture".into()),
        thread_id: Some("owner-quota-fixture".into()),
        parent_thread_id: None,
        preferred_account_id: Some("pool-a".into()),
        soft_preferred_account_id: None,
        target_account_id: None,
        force_refresh: false,
        image_generation_requested: false,
        image_input: false,
        excluded_account_ids: vec![],
        requires_permit: true,
        auxiliary: None,
        required_capabilities: vec![],
        capability_fallback_from: None,
    };
    (root, host, request)
}

fn caller() -> native_contract::Caller {
    native_contract::Caller {
        id: NATIVE_PRIMARY_CALLER.into(),
        label: "Fixture caller".into(),
    }
}

fn set_owner_usable(host: &mut NativeHostBridge) {
    host.account_overrides
        .get_mut("pool-a")
        .unwrap()
        .quota
        .as_mut()
        .unwrap()
        .hourly_percentage = 60;
}

#[tokio::test]
async fn compaction_model_respects_key_prefix_alias_and_model_permissions() {
    use native_contract::Host;
    let (_root, mut host, mut request) = fixture(None);
    set_owner_usable(&mut host);
    let upstream = request.model.clone();
    let pool = host.collection_override.as_mut().unwrap();
    normalize_collection_api_keys(pool);
    let key = &mut pool.api_keys[0];
    key.model_prefix = Some("team/".into());
    key.allowed_models = vec!["main".into(), "relay/summary".into()];
    let scoped = native_contract::Caller { id: key.id.clone(), label: "team".into() };
    pool.model_aliases.push(CodexLocalAccessModelAlias {
        source_model: upstream.clone(), alias: "relay/summary".into(), fork: true,
    });
    let target = host.scope_compaction_model(&scoped, "team/main", "relay/summary").await.unwrap();
    assert_eq!(target, "team/relay/summary");
    request.model = target;
    let route = host.route(&scoped, request.clone()).await.unwrap();
    assert_eq!(route.model, upstream);
    drop(route);

    for invalid in ["main", "other/main", "team/forbidden"] {
        let err = host.scope_compaction_model(&scoped, invalid, "relay/summary").await.unwrap_err();
        assert_eq!(err.code, "model_not_allowed");
    }
    request.model = host.scope_compaction_model(&scoped, "team/main", "forbidden").await.unwrap();
    let err = host.route(&scoped, request).await.err().unwrap();
    assert_eq!(err.code, "model_not_allowed");
}

#[tokio::test]
async fn remote_compaction_skips_deepseek_even_when_its_catalog_advertises_the_model() {
    let (_root, mut host, mut request) = fixture(None);
    set_owner_usable(&mut host);
    host.account_overrides.get_mut("pool-b").unwrap().api_base_url =
        Some("https://api.deepseek.com/v1".into());
    request.preferred_account_id = None;
    request.required_capabilities.push("compact".into());
    let route = native_contract::Host::route(&host, &caller(), request.clone()).await.unwrap();
    assert_eq!(route.account_id, "pool-a");
    drop(route);
    request.excluded_account_ids.push("pool-a".into());
    assert!(native_contract::Host::route(&host, &caller(), request).await.is_err());
}

#[test]
fn api_oauth_pool_distinguishes_refresh_outage_from_reauthorization() {
    for reason in [
        "Token 刷新失败: status=503, error_code=server_error",
        "connection timed out",
        "refresh_token_reused",
    ] {
        let error = native_oauth_refresh_error(reason);
        assert_eq!((error.status, error.code), (503, "credential_refresh_failed"));
        assert!(error.oauth_preparation_failed());
        assert!(!error.message.contains(reason));
        assert!(!error.upstream_not_sent);
    }
    for reason in ["Token 刷新失败: error_code=invalid_grant", "token_revoked"] {
        let error = native_oauth_refresh_error(reason);
        assert_eq!((error.status, error.code), (401, "reauthorization_required"));
        assert!(error.oauth_preparation_failed());
    }
    assert!(native_error(504, "credential_refresh_timeout", "").oauth_preparation_failed());
    assert!(!native_error(500, "credential_refresh_failed", "").oauth_preparation_failed());
    assert!(!native_error(503, "service_unavailable", "").oauth_preparation_failed());
}

#[test]
fn api_oauth_pool_grant_exception_excludes_expiry_revocation_and_api_denials() {
    let (_root, host, _) = fixture(None);
    let mut account = host.account_overrides["pool-a"].clone();
    account.requires_reauth = true;
    for reason in [
        "refresh_token_invalidated",
        "token_revoked",
        "refresh_token_reused",
        "refresh_token_expired: authentication token has been invalidated",
        "unknown",
    ] {
        account.reauth_reason = Some(reason.into());
        assert!(!native_eligible(&account), "{reason}");
    }
    for reason in ["invalid_grant", "refresh_token_expired", "invalid_refresh_token"] {
        account.reauth_reason = Some(reason.into());
        assert!(native_eligible(&account), "{reason}");
    }
    for (message, code) in [
        ("API 返回错误 401", None),
        ("API 返回错误 403: refresh_token_expired", None),
        ("Usage API returned 401 Unauthorized", None),
        ("quota request: 403 Forbidden", None),
        ("Token 刷新失败", Some("refresh_token_invalidated")),
    ] {
        account.quota_error = Some(crate::models::codex::CodexQuotaErrorInfo {
            code: code.map(str::to_owned),
            message: message.into(),
            timestamp: 1,
        });
        assert!(!native_eligible(&account), "{message}");
    }
    account.quota_error = None;
    account.tokens.access_token = "e30.eyJleHAiOjF9.fixture".into();
    assert!(!native_eligible(&account));
}

#[tokio::test]
async fn api_oauth_pool_valid_access_keeps_catalog_chat_and_image_routing() {
    let (_root, mut host, request) = fixture(None);
    set_owner_usable(&mut host);
    let account = host.account_overrides.get_mut("pool-a").unwrap();
    account.requires_reauth = true;
    account.reauth_reason = Some("Token 刷新失败: error_code=refresh_token_expired".into());
    account.tokens.refresh_token = Some("expired-fixture".into());
    let collection = host.collection_override.as_mut().unwrap();
    collection.account_ids = vec!["pool-a".into()];
    collection.image_generation_mode = CodexLocalAccessImageGenerationMode::Enabled;
    collection.image_generation_model = "gpt-image-2".into();
    collection.image_generation_account_ids = vec!["pool-a".into()];
    let catalog = native_models(&host, &caller()).await.unwrap();
    let models = catalog["data"].as_array().unwrap();
    assert!(models.iter().any(|item| item["id"] == request.model));
    assert!(models.iter().any(|item| item["cockpit_image"] == true));
    let selected = native_contract::Host::route(&host, &caller(), request)
        .await
        .unwrap();
    assert_eq!(selected.account_id, "pool-a");
    drop(selected);
    let request = native_contract::ImageRouteRequest {
        model: Some("gpt-image-2".into()),
        responses_model: None,
        edit: false,
        target_account_id: None,
        force_refresh: false,
        preferred_account_id: Some("pool-a".into()),
        excluded_account_ids: vec![],
    };
    let image = native_image_route(&host, &caller(), request.clone()).await.unwrap();
    assert_eq!(image.route.account_id, "pool-a");
    drop(image);
    assert!(host.account_overrides["pool-a"].requires_reauth);
    host.collection_override.as_mut().unwrap().paused_account_ids = vec!["pool-a".into()];
    assert!(native_image_route(&host, &caller(), request).await.is_err());
}

#[tokio::test]
async fn api_key_image_routing_stays_isolated_to_bound_account_pool() {
    let (_root, mut host, _request) = fixture(None);
    set_owner_usable(&mut host);
    host.account_overrides
        .get_mut("pool-a")
        .unwrap()
        .tokens
        .refresh_token = Some("fixture-refresh".into());
    let mut pool_b_account = host.account_overrides["pool-a"].clone();
    pool_b_account.id = "pool-b".into();
    pool_b_account.email = "pool-b@example.invalid".into();
    host.account_overrides.insert("pool-b".into(), pool_b_account);

    let collection = host.collection_override.as_mut().unwrap();
    collection.account_ids = vec!["pool-a".into(), "pool-b".into()];
    collection.image_generation_mode = CodexLocalAccessImageGenerationMode::Enabled;
    collection.image_generation_model = "gpt-image-2".into();
    collection.image_generation_account_ids = vec!["pool-a".into(), "pool-b".into()];
    collection.api_keys = serde_json::from_value(json!([
        {
            "id": "key-a",
            "key": "fixture-key-a",
            "label": "Key A",
            "enabled": true,
            "inheritAccountPool": false,
            "accountIds": ["pool-a"]
        },
        {
            "id": "key-b",
            "key": "fixture-key-b",
            "label": "Key B",
            "enabled": true,
            "inheritAccountPool": false,
            "accountIds": ["pool-b"]
        }
    ]))
    .unwrap();
    // Shared gateway mode (not a single-instance profile gateway)
    let profile_dir = host.profile_dir.take();

    let caller_a = native_contract::Caller {
        id: "key-a".into(),
        label: "Key A".into(),
    };
    let caller_b = native_contract::Caller {
        id: "key-b".into(),
        label: "Key B".into(),
    };
    let image_req = native_contract::ImageRouteRequest {
        model: Some("gpt-image-2".into()),
        responses_model: None,
        edit: true,
        target_account_id: None,
        force_refresh: false,
        preferred_account_id: None,
        excluded_account_ids: vec![],
    };

    for _ in 0..4 {
        let route_a = native_image_route(&host, &caller_a, image_req.clone())
            .await
            .unwrap();
        assert_eq!(route_a.route.account_id, "pool-a");
        drop(route_a);

        let route_b = native_image_route(&host, &caller_b, image_req.clone())
            .await
            .unwrap();
        assert_eq!(route_b.route.account_id, "pool-b");
        drop(route_b);
    }

    // Pausing pool-a must fail key-a rather than borrowing pool-b
    host.collection_override.as_mut().unwrap().paused_account_ids = vec!["pool-a".into()];
    let err = native_image_route(&host, &caller_a, image_req.clone())
        .await
        .err()
        .expect("key-a must not borrow pool-b");
    assert_eq!(err.code, "image_source_unavailable");
    // key-b still routes to pool-b
    let route_b = native_image_route(&host, &caller_b, image_req.clone())
        .await
        .unwrap();
    assert_eq!(route_b.route.account_id, "pool-b");
    drop(route_b);

    // Single-instance profile gateway with an external image source keeps working
    host.profile_dir = profile_dir;
    host.collection_override.as_mut().unwrap().paused_account_ids.clear();
    host.collection_override.as_mut().unwrap().image_generation_account_ids = vec!["pool-b".into()];
    let route_profile = native_image_route(&host, &caller_a, image_req)
        .await
        .unwrap();
    assert_eq!(route_profile.route.account_id, "pool-b");
}

#[tokio::test]
async fn api_key_image_routing_reports_freeze_only_when_sole_reason() {
    let (_root, mut host, _request) = fixture(None);
    set_owner_usable(&mut host);
    host.account_overrides
        .get_mut("pool-a")
        .unwrap()
        .tokens
        .refresh_token = Some("fixture-refresh".into());
    let mut pool_b_account = host.account_overrides["pool-a"].clone();
    pool_b_account.id = "pool-b".into();
    pool_b_account.email = "pool-b@example.invalid".into();
    host.account_overrides.insert("pool-b".into(), pool_b_account);

    let collection = host.collection_override.as_mut().unwrap();
    collection.account_ids = vec!["pool-a".into(), "pool-b".into()];
    collection.image_generation_mode = CodexLocalAccessImageGenerationMode::Enabled;
    collection.image_generation_model = "gpt-image-2".into();
    collection.image_generation_account_ids = vec!["pool-a".into(), "pool-b".into()];
    collection.api_keys = serde_json::from_value(json!([
        {
            "id": "key-a",
            "key": "fixture-key-a",
            "label": "Key A",
            "enabled": true,
            "inheritAccountPool": false,
            "accountIds": ["pool-a"]
        },
        {
            "id": "key-b",
            "key": "fixture-key-b",
            "label": "Key B",
            "enabled": true,
            "inheritAccountPool": false,
            "accountIds": ["pool-b"]
        }
    ]))
    .unwrap();
    // Shared gateway mode
    host.profile_dir.take();

    let caller_a = native_contract::Caller {
        id: "key-a".into(),
        label: "Key A".into(),
    };
    let caller_b = native_contract::Caller {
        id: "key-b".into(),
        label: "Key B".into(),
    };
    let image_req = native_contract::ImageRouteRequest {
        model: Some("gpt-image-2".into()),
        responses_model: None,
        edit: false,
        target_account_id: None,
        force_refresh: false,
        preferred_account_id: None,
        excluded_account_ids: vec![],
    };
    let lang = crate::modules::config::get_user_config().language;
    let frozen_msg =
        crate::modules::i18n::translate(&lang, "codex.freeze.noAvailableAccount", &[]);
    let frozen_zh =
        crate::modules::i18n::translate("zh-CN", "codex.freeze.noAvailableAccount", &[]);
    assert!(frozen_zh.contains("暂无可用账号"), "unexpected zh-CN text: {frozen_zh}");

    // 1) Sole compatible pool-a frozen (paused_account_ids empty) -> 503 no_available_account
    host.account_overrides.get_mut("pool-a").unwrap().frozen = true;
    let err = native_image_route(&host, &caller_a, image_req.clone())
        .await
        .err()
        .expect("frozen-only image source must return an error");
    assert_eq!((err.status, err.code), (503, "no_available_account"));
    assert_eq!(err.message, frozen_msg);
    assert!(err.retry_after.is_none());

    // select_initial_source forwards the same 503 freeze error when no earlier error occurred
    let mut initial_req = image_req.clone();
    let initial_err = initial_req
        .select_initial_source(&host, &caller_a, true)
        .await
        .err()
        .expect("select_initial_source must forward frozen 503");
    assert_eq!((initial_err.status, initial_err.code), (503, "no_available_account"));
    assert_eq!(initial_err.message, frozen_msg);

    // 2) key-b bound to unfrozen pool-b keeps routing normally
    let route_b = native_image_route(&host, &caller_b, image_req.clone())
        .await
        .unwrap();
    assert_eq!(route_b.route.account_id, "pool-b");
    drop(route_b);

    // 3) Unfreezing pool-a restores key-a image routing
    host.account_overrides.get_mut("pool-a").unwrap().frozen = false;
    let route_a = native_image_route(&host, &caller_a, image_req.clone())
        .await
        .unwrap();
    assert_eq!(route_a.route.account_id, "pool-a");
    drop(route_a);

    // 4) Preserve paused and incompatible-model 404 image_source_unavailable semantics
    host.collection_override.as_mut().unwrap().paused_account_ids = vec!["pool-a".into()];
    let paused_err = native_image_route(&host, &caller_a, image_req.clone())
        .await
        .err()
        .unwrap();
    assert_eq!((paused_err.status, paused_err.code), (404, "image_source_unavailable"));
    host.collection_override.as_mut().unwrap().paused_account_ids.clear();

    let mut unsupported_req = image_req.clone();
    unsupported_req.model = Some("gpt-image-unavailable".into());
    let unsupported_err = native_image_route(&host, &caller_a, unsupported_req.clone())
        .await
        .err()
        .unwrap();
    assert_eq!((unsupported_err.status, unsupported_err.code), (404, "image_source_unavailable"));

    host.account_overrides.get_mut("pool-a").unwrap().frozen = true;
    let frozen_unsupported = native_image_route(&host, &caller_a, unsupported_req)
        .await
        .err()
        .unwrap();
    assert_eq!((frozen_unsupported.status, frozen_unsupported.code), (404, "image_source_unavailable"));

    host.collection_override
        .as_mut()
        .unwrap()
        .account_model_rules = vec![CodexLocalAccessAccountModelRule {
        account_id: "pool-a".into(),
        excluded_models: vec!["gpt-image-2".into()],
    }];
    let frozen_excluded = native_image_route(&host, &caller_a, image_req.clone())
        .await
        .err()
        .unwrap();
    assert_eq!((frozen_excluded.status, frozen_excluded.code), (404, "image_source_unavailable"));

    // 5a) Same account both paused and frozen -> paused takes precedence (404)
    host.collection_override
        .as_mut()
        .unwrap()
        .account_model_rules
        .clear();
    host.collection_override.as_mut().unwrap().paused_account_ids = vec!["pool-a".into()];
    let paused_and_frozen = native_image_route(&host, &caller_a, image_req.clone())
        .await
        .err()
        .unwrap();
    assert_eq!((paused_and_frozen.status, paused_and_frozen.code), (404, "image_source_unavailable"));

    // 5b) Mixed key-a pool: pool-a frozen & compatible + pool-b unfrozen & disabled -> 503 frozen
    let collection = host.collection_override.as_mut().unwrap();
    collection.paused_account_ids.clear();
    collection.api_keys[0].account_ids = vec!["pool-a".into(), "pool-b".into()];
    collection.image_generation_account_policies.insert(
        "pool-b".into(),
        CodexLocalAccessImageGenerationPolicy::Disabled,
    );
    let mixed_frozen_sole = native_image_route(&host, &caller_a, image_req.clone())
        .await
        .err()
        .unwrap();
    assert_eq!((mixed_frozen_sole.status, mixed_frozen_sole.code), (503, "no_available_account"));
    assert_eq!(mixed_frozen_sole.message, frozen_msg);

    // 5c) Mixed key-a pool: pool-a frozen & excluded + pool-b unfrozen & disabled -> 404
    host.collection_override
        .as_mut()
        .unwrap()
        .account_model_rules = vec![CodexLocalAccessAccountModelRule {
        account_id: "pool-a".into(),
        excluded_models: vec!["gpt-image-2".into()],
    }];
    let mixed_incompatible = native_image_route(&host, &caller_a, image_req.clone())
        .await
        .err()
        .unwrap();
    assert_eq!((mixed_incompatible.status, mixed_incompatible.code), (404, "image_source_unavailable"));

    // 5d) Mixed key-a pool: pool-a frozen & compatible + pool-b paused & compatible -> 503 frozen
    // (paused members are outside the active scoped pool, matching text routing)
    let collection = host.collection_override.as_mut().unwrap();
    collection.account_model_rules.clear();
    collection.image_generation_account_policies.clear();
    collection.paused_account_ids = vec!["pool-b".into()];
    let mixed_with_paused = native_image_route(&host, &caller_a, image_req.clone())
        .await
        .err()
        .unwrap();
    assert_eq!((mixed_with_paused.status, mixed_with_paused.code), (503, "no_available_account"));
    assert_eq!(mixed_with_paused.message, frozen_msg);

    // 5e) Mixed key-a pool: pool-a frozen & compatible + pool-b unfrozen, compatible & cooling -> 404 with retry_after
    host.collection_override.as_mut().unwrap().paused_account_ids.clear();
    native_upsert_cooldown(
        &mut host.cooldowns.lock().unwrap(),
        "pool-b",
        "gpt-image-2",
        429,
        Some(Duration::from_secs(60)),
        false,
        Instant::now(),
    );
    let cooling_err = native_image_route(&host, &caller_a, image_req.clone())
        .await
        .err()
        .unwrap();
    assert_eq!((cooling_err.status, cooling_err.code), (404, "image_source_unavailable"));
    assert!(cooling_err.retry_after.is_some());
    host.cooldowns.lock().unwrap().clear();

    // 5f) Pinned preferred_account_id honors freeze when sole constraint, not when also paused
    let mut pinned_req = image_req.clone();
    pinned_req.preferred_account_id = Some("pool-a".into());
    let pinned_frozen = native_image_route(&host, &caller_a, pinned_req.clone())
        .await
        .err()
        .unwrap();
    assert_eq!((pinned_frozen.status, pinned_frozen.code), (503, "no_available_account"));
    assert_eq!(pinned_frozen.message, frozen_msg);

    host.collection_override.as_mut().unwrap().paused_account_ids = vec!["pool-a".into()];
    let pinned_paused_and_frozen = native_image_route(&host, &caller_a, pinned_req)
        .await
        .err()
        .unwrap();
    assert_eq!(
        (pinned_paused_and_frozen.status, pinned_paused_and_frozen.code),
        (404, "image_source_unavailable")
    );

    // 5g) select_initial_source keeps first credential failure when only remaining source is frozen
    let collection = host.collection_override.as_mut().unwrap();
    collection.paused_account_ids.clear();
    collection.custom_routing_rules = serde_json::from_value(json!([{
        "accountId": "pool-a", "priority": 0, "weight": 1, "isPreferred": true
    }]))
    .unwrap();
    host.account_overrides.get_mut("pool-a").unwrap().frozen = false;
    host.account_overrides.get_mut("pool-a").unwrap().account_id = Some("bad\nheader".into());
    host.account_overrides.get_mut("pool-b").unwrap().frozen = true;
    let mut reselect_req = image_req;
    let reselect_err = reselect_req
        .select_initial_source(&host, &caller_a, true)
        .await
        .err()
        .expect("reselect must preserve initial credential error");
    assert_eq!(reselect_err.code, "credentials_unavailable");
    assert_eq!(reselect_req.excluded_account_ids, vec!["pool-a".to_string()]);
}

fn assert_terminal_owner(error: &native_contract::ServiceError, known_reset: Option<i64>) {
    assert_eq!((error.status, error.code), (429, "usage_limit_reached"));
    let details = error
        .response_error
        .as_ref()
        .expect("terminal quota details");
    assert_eq!(details["type"], "usage_limit_reached");
    assert_eq!(details["code"], "usage_limit_reached");
    assert!(error.owner_quota.is_some());
    assert_eq!(details["message"], error.message);
    if let Some(reset) = known_reset {
        assert!(error.retry_after.is_some());
        let actual = details["resets_at"].as_i64().expect("known absolute reset");
        assert!(
            (reset - 1..=reset + 1).contains(&actual),
            "expected {reset}, got {actual}"
        );
    } else {
        assert!(error.retry_after.is_none());
        assert!(details.get("resets_at").is_none());
    }
}

#[tokio::test]
async fn owner_quota_known_and_unknown_reset_are_terminal_without_rebuild() {
    for (known, backup_ready) in [(true, true), (false, true), (true, false), (false, false)] {
        let reset = known.then(|| chrono::Utc::now().timestamp() + 3600);
        let (_root, mut host, request) = fixture(reset);
        if !backup_ready {
            let mut backup = host.account_overrides["pool-a"].clone();
            backup.id = "pool-b".into();
            host.account_overrides.insert(backup.id.clone(), backup);
        }
        let error = native_contract::Host::route(&host, &caller(), request)
            .await
            .err()
            .unwrap();
        assert_terminal_owner(&error, reset);
        assert_eq!(error.retry_after.is_some(), known);
        assert_eq!(
            error.owner_quota.as_ref().unwrap().backup_available,
            backup_ready
        );
        assert!(
            host.gates.lock().unwrap().is_empty(),
            "unavailable owner must not reach admission"
        );
    }
}

#[tokio::test]
async fn owner_quota_confirmed_exhaustion_overrides_stale_snapshot_and_disabled_cooling() {
    let (_root, mut host, request) = fixture(None);
    set_owner_usable(&mut host);
    host.collection_override.as_mut().unwrap().disable_cooling = true;
    native_mark_quota_exhausted_at_key(
        &mut host.cooldowns.lock().unwrap(),
        native_oauth_quota_key("pool-a", &request.model),
        Some(Duration::from_secs(3600)),
        Instant::now(),
    );
    let error = native_contract::Host::route(&host, &caller(), request)
        .await
        .err()
        .unwrap();
    assert_terminal_owner(&error, None);
    assert!(host.gates.lock().unwrap().is_empty());
}

#[tokio::test]
async fn owner_quota_confirmed_backoff_never_invents_an_absolute_reset() {
    for (snapshot_known, hint) in [
        (false, None),
        (true, None),
        (true, Some(Duration::from_secs(3600))),
    ] {
        let reset = snapshot_known.then(|| chrono::Utc::now().timestamp() + 60);
        let (_root, mut host, request) = fixture(reset);
        if !snapshot_known {
            set_owner_usable(&mut host);
        }
        native_mark_quota_exhausted_at_key(
            &mut host.cooldowns.lock().unwrap(),
            native_oauth_quota_key("pool-a", &request.model),
            hint,
            Instant::now(),
        );
        let error = native_contract::Host::route(&host, &caller(), request)
            .await
            .err()
            .unwrap();
        assert_terminal_owner(&error, None);
        assert!(
            error.retry_after.is_none(),
            "scheduler backoff must not imply a proven reset"
        );
        assert!(host.gates.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn owner_quota_rebuildable_history_keeps_official_backup_route() {
    for known in [true, false] {
        let reset = known.then(|| chrono::Utc::now().timestamp() + 3600);
        let (_root, mut host, mut request) = fixture(reset);
        host.collection_override
            .as_mut()
            .unwrap()
            .max_retry_interval_ms = 120_000;
        let error = tokio::time::timeout(
            Duration::from_secs(2),
            native_contract::Host::route_for_rebuild(&host, &caller(), request.clone()),
        )
        .await
        .unwrap()
        .err()
        .unwrap();
        assert_eq!(
            (error.status, error.code),
            if known {
                (503, "account_cooling")
            } else {
                (409, "account_binding_unavailable")
            }
        );
        assert!(
            error.retry_after.is_none(),
            "a ready backup must not wait on the owner"
        );
        if known {
            assert!(
                error.response_error.as_ref().unwrap()["resets_in_seconds"]
                    .as_u64()
                    .unwrap()
                    >= 3590
            );
        }
        // The mapping layer performs this exact owner exclusion only after it
        // has verified a rebuild. This checks the real replacement selection.
        request
            .excluded_account_ids
            .push(request.preferred_account_id.take().unwrap());
        let replacement = native_contract::Host::route(&host, &caller(), request)
            .await
            .unwrap();
        assert_eq!(replacement.account_id, "pool-b");
    }
}

#[tokio::test]
async fn owner_quota_short_reset_naturally_recovers_within_wait_budget() {
    let reset = chrono::Utc::now().timestamp() + 2;
    let (_root, mut host, request) = fixture(Some(reset));
    host.collection_override
        .as_mut()
        .unwrap()
        .max_retry_interval_ms = 3000;
    assert!(now_ms() < reset * 1000);
    // The in-memory backoff overlaps the authoritative reset. It must not
    // prevent an internal retry or become a public hint.
    native_mark_quota_exhausted_at_key(
        &mut host.cooldowns.lock().unwrap(),
        native_oauth_quota_key("pool-a", &request.model),
        None,
        Instant::now(),
    );
    let route = tokio::time::timeout(
        Duration::from_secs(5),
        native_contract::Host::route(&host, &caller(), request),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(route.account_id, "pool-a");
    assert!(
        now_ms() >= reset * 1000,
        "must never send before quota reset"
    );
    assert_eq!(
        host.account_overrides["pool-a"]
            .quota
            .as_ref()
            .unwrap()
            .hourly_percentage,
        0,
        "recovery must be time-based, not an artificially refreshed snapshot"
    );
}

#[tokio::test]
async fn owner_quota_unconfirmed_rate_limit_keeps_official_cooling_semantics() {
    for rebuild in [false, true] {
        let (_root, mut host, request) = fixture(None);
        set_owner_usable(&mut host);
        native_upsert_cooldown(
            &mut host.cooldowns.lock().unwrap(),
            "pool-a",
            &request.model,
            429,
            Some(Duration::from_secs(3600)),
            false,
            Instant::now(),
        );
        let error = native_select_route_with_owner_wait(&host, &caller(), request, rebuild)
            .await
            .err()
            .unwrap();
        assert_eq!((error.status, error.code), (503, "account_cooling"));
        assert!(
            error.retry_after.is_none(),
            "official maxwait must suppress long Retry-After"
        );
        let details = error.response_error.as_ref().unwrap();
        assert!(details["resets_in_seconds"].as_u64().unwrap() >= 3590);
        assert!(details.get("type").is_none());
        assert!(details.get("resets_at").is_none());
    }
}

#[tokio::test]
async fn owner_quota_soft_cooling_does_not_become_usage_exhaustion() {
    let (_root, mut host, request) = fixture(None);
    set_owner_usable(&mut host);
    native_upsert_cooldown(
        &mut host.cooldowns.lock().unwrap(),
        "pool-a",
        &request.model,
        503,
        Some(Duration::from_secs(60)),
        false,
        Instant::now(),
    );
    let route = native_contract::Host::route(&host, &caller(), request)
        .await
        .unwrap();
    assert_eq!(route.account_id, "pool-a");
}

#[tokio::test]
async fn owner_quota_reserved_allowance_and_static_denials_keep_their_own_errors() {
    for denial in [
        "pool-floor",
        "bound-reserve",
        "reauthorize",
        "removed",
        "model",
        "excluded",
        "paused",
    ] {
        let (_root, mut host, mut request) = fixture(Some(chrono::Utc::now().timestamp() + 3600));
        match denial {
            "pool-floor" => {
                set_owner_usable(&mut host);
                host.collection_override
                    .as_mut()
                    .unwrap()
                    .account_quota_floors
                    .insert(
                        "pool-a".into(),
                        CodexLocalAccessQuotaFloors {
                            hourly_percent: Some(80),
                            weekly_percent: None,
                        },
                    );
            }
            "bound-reserve" => {
                set_owner_usable(&mut host);
                let collection = host.collection_override.as_mut().unwrap();
                collection.bound_oauth_account_id = Some("pool-a".into());
                collection.bound_oauth_quota_reserve = Some(CodexLocalAccessQuotaReserve {
                    hourly_percent: 80,
                    weekly_percent: 10,
                    strict: false,
                    safety_margin_percent: 0,
                });
            }
            "reauthorize" => {
                host.account_overrides
                    .get_mut("pool-a")
                    .unwrap()
                    .requires_reauth = true
            }
            "removed" => {
                host.collection_override.as_mut().unwrap().account_ids = vec!["pool-b".into()]
            }
            "model" => {
                host.collection_override
                    .as_mut()
                    .unwrap()
                    .account_model_rules = serde_json::from_value(
                    json!([{"accountId":"pool-a", "excludedModels":[request.model.clone()]}]),
                )
                .unwrap()
            }
            "excluded" => request.excluded_account_ids.push("pool-a".into()),
            "paused" => {
                host.collection_override
                    .as_mut()
                    .unwrap()
                    .paused_account_ids = vec!["pool-a".into()]
            }
            _ => unreachable!(),
        }
        let error = native_contract::Host::route(&host, &caller(), request)
            .await
            .err()
            .unwrap();
        let expected = match denial {
            "pool-floor" | "bound-reserve" => (429, "quota_reserved"),
            "paused" => (503, "service_member_paused"),
            _ => (409, "account_binding_unavailable"),
        };
        assert_eq!((error.status, error.code), expected, "{denial}");
        assert!(host.gates.lock().unwrap().is_empty(), "{denial}");
    }
}

#[tokio::test]
async fn account_concurrency_timeout_records_the_effective_local_policy() {
    let (_root, host, _) = fixture(None);
    let accounts = [
        host.account_overrides["pool-a"].clone(),
        host.account_overrides["pool-b"].clone(),
    ];
    let mut settings = host.collection_override.clone().unwrap();
    settings.max_account_concurrency = 2;
    settings.account_concurrency_wait_ms = 5;
    settings.account_concurrency_limits.insert("pool-b".into(), 1);
    let mut permits = Vec::new();
    for account in [&accounts[0], &accounts[0], &accounts[1]] {
        let single = std::slice::from_ref(account);
        let (_, permit, _) = native_acquire_account_concurrency_permit(&host, &settings, single, true)
            .await
            .unwrap();
        permits.push(permit.unwrap());
    }
    for (pool, expected) in [
        (&accounts[..1], "limit=2, source=global"),
        (&accounts[1..], "limit=1, source=override"),
        (&accounts[..], "candidates=2"),
    ] {
        let error = native_acquire_account_concurrency_permit(&host, &settings, pool, true)
            .await
            .err()
            .expect("all slots held");
        assert_eq!((error.status, error.code), (429, "account_busy"));
        assert!(error.message.contains(&format!("wait_ms=5, {expected}")));
        assert!(!error.message.contains("pool-"));
        assert_eq!(host.account_waiters.load(Ordering::Acquire), 0);
    }
    settings.account_concurrency_limits.insert("pool-a".into(), 0);
    let (_, permit, queued) =
        native_acquire_account_concurrency_permit(&host, &settings, &accounts[..1], true)
            .await
            .unwrap();
    assert!(permit.is_none() && !queued);
}

#[tokio::test]
async fn owner_quota_queued_exhaustion_rechecks_evidence_and_releases_permits() {
    for (confirmed, rebuild) in [(true, false), (true, true), (false, false)] {
        let (_root, mut host, request) = fixture(None);
        set_owner_usable(&mut host);
        host.collection_override
            .as_mut()
            .unwrap()
            .account_concurrency_wait_ms = 1000;
        let caller = caller();
        let busy = native_contract::Host::route(&host, &caller, request.clone())
            .await
            .unwrap();
        let mut queued = Box::pin(native_select_route_with_owner_wait(
            &host,
            &caller,
            request.clone(),
            rebuild,
        ));
        tokio::select! {
            _ = &mut queued => panic!("route completed before entering concurrency queue"),
            result = tokio::time::timeout(Duration::from_secs(2), async {
                while host.account_waiters.load(Ordering::Acquire) == 0 { tokio::task::yield_now().await; }
            }) => result.expect("route did not enter concurrency queue"),
        }
        if confirmed {
            native_mark_quota_exhausted(
                &mut host.cooldowns.lock().unwrap(),
                "pool-a",
                Some(Duration::from_secs(3600)),
                Instant::now(),
            );
        } else {
            native_upsert_cooldown(
                &mut host.cooldowns.lock().unwrap(),
                "pool-a",
                &request.model,
                429,
                Some(Duration::from_secs(3600)),
                false,
                Instant::now(),
            );
        }
        drop(busy);
        let error = tokio::time::timeout(Duration::from_millis(500), queued)
            .await
            .unwrap()
            .err()
            .unwrap();
        if confirmed && !rebuild {
            assert_terminal_owner(&error, None);
        } else {
            assert_eq!((error.status, error.code), (503, "account_cooling"));
            assert!(error.retry_after.is_none());
            assert!(
                error.response_error.as_ref().unwrap()["resets_in_seconds"]
                    .as_u64()
                    .unwrap()
                    >= 3590
            );
        }
        assert_eq!(host.account_waiters.load(Ordering::Acquire), 0);
        assert!(host
            .gates
            .lock()
            .unwrap()
            .values()
            .all(|gate| gate.available_permits() == 1));
    }
}

// Run tests which use the application's database path in a separate process.
// Changing the environment of the parallel test harness would leak state.
pub(crate) fn isolated_owner_test_dir(test_path: &str) -> Option<PathBuf> {
    const CHILD_DATA_DIR: &str = "COCKPIT_OWNER_QUOTA_TEST_CHILD_DIR";
    let Some(data_dir) = std::env::var_os(CHILD_DATA_DIR) else {
        let data_dir = tempfile::tempdir().unwrap();
        let test = test_path.split_once("::").unwrap().1;
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            child.creation_flags(0x08000000);
        }
        let result = child
            .args(["--exact", test])
            .env(CHILD_DATA_DIR, data_dir.path())
            .env("CODEX_HOME", data_dir.path().join("default-profile"))
            .env("COCKPIT_TOOLS_TEST_DATA_DIR", data_dir.path())
            .env("COCKPIT_TOOLS_DATA_DIR", data_dir.path())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&result.stdout);
        assert!(
            result.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&result.stderr)
        );
        return None;
    };
    let data_dir = PathBuf::from(data_dir);
    assert_eq!(crate::modules::account::get_data_dir().unwrap(), data_dir);
    Some(data_dir)
}

#[tokio::test]
async fn gateway_snapshot_and_switch_only_read_in_scope_accounts() {
    let Some(root) = isolated_owner_test_dir(concat!(
        module_path!(), "::gateway_snapshot_and_switch_only_read_in_scope_accounts"
    )) else { return };
    let (_fixture, mut host, _) = fixture(None);
    let account = host.account_overrides.remove("pool-a").unwrap();
    codex_account::save_account(&account).unwrap();
    let dir = root.join("codex_accounts");
    fs::write(dir.join("unrelated.json"), [0xff]).unwrap();
    fs::write(dir.join("other.json"), serde_json::to_vec(&account).unwrap()).unwrap();
    let get = crate::commands::codex::get_codex_account;
    assert_eq!(get(account.id.clone()).await.unwrap().unwrap().id, account.id);
    assert!(get("other".into()).await.unwrap().is_none());
    assert!(get("absent".into()).await.unwrap().is_none());

    let mut collection = host.collection_override.take().unwrap();
    collection.account_ids = vec![account.id];
    let gateway = TokioMutex::new(GatewayRuntime {
        collection: Some(collection), ..Default::default()
    });
    let state = snapshot_loaded_gateway(&gateway, false, move || root.join("profile"))
        .await.unwrap();
    assert_eq!(state.member_count, 1);
    assert!(state.model_ids.iter().any(|id| id == CODEX_GPT_RESERVE_MODEL_ID));
    // A full account list would scan the directory and rebuild the missing index.
    assert!(codex_account::read_saved_account_index().unwrap().is_none());
}

#[tokio::test]
async fn global_settings_save_with_unreadable_attached_profile() {
    let Some(root) = isolated_owner_test_dir(concat!(
        module_path!(), "::global_settings_save_with_unreadable_attached_profile"
    )) else { return };
    let profile = root.join("attached");
    fs::create_dir_all(profile.join("config.toml")).unwrap();
    let store = serde_json::from_value(json!({"instances": [{
        "id": "attached", "name":"test", "userDataDir": profile, "extraArgs": "",
        "bindAccountId": crate::modules::codex_instance::CODEX_API_SERVICE_BIND_ACCOUNT_ID,
        "createdAt": 1
    }]})).unwrap();
    crate::modules::instance_store::save_instance_store(
        &root.join("codex_instances.json"), "codex_instances.json", &store,
    ).unwrap();
    let mut config = new_local_access_collection().unwrap();
    config.enabled = true;
    assert!(ensure_profile_takeover(&profile, &config).await.is_err());
    save_collection_to_disk(&config).unwrap();
    {
        let mut runtime = gateway_runtime().lock().await;
        runtime.loaded = true;
        runtime.collection = Some(config);
    }
    let preset = CodexLocalAccessTimeoutPreset {
        id: "custom".into(), name: "Custom".into(), timeouts: Default::default(),
        created_at: 1, updated_at: 1,
    };
    update_local_access_timeout_presets(vec![preset], Some("custom".into())).await.unwrap();
    let saved = load_collection_from_disk().unwrap().unwrap();
    assert_eq!(saved.active_timeout_preset_id, "custom");
    assert!(profile.join("config.toml").is_dir());
}

#[tokio::test]
async fn stats_recovery_unreadable_file_does_not_block_config_or_overwrite_history() {
    let Some(root) = isolated_owner_test_dir(concat!(
        module_path!(), "::stats_recovery_unreadable_file_does_not_block_config_or_overwrite_history"
    )) else { return };
    let path = root.join(CODEX_LOCAL_ACCESS_STATS_FILE);
    fs::write(&path, [0xff]).unwrap();
    let mut config = new_local_access_collection().unwrap();
    config.enabled = false;
    config.port = 34123;
    save_collection_to_disk(&config).unwrap();
    ensure_runtime_loaded_without_start_with_profile_restore(false).await.unwrap();
    let wait_for_worker = || async {
        tokio::time::timeout(Duration::from_secs(10), async {
            while GATEWAY_STATS_MAINTENANCE_RUNNING.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }).await.unwrap();
    };
    wait_for_worker().await;
    {
        let mut runtime = gateway_runtime().lock().await;
        assert_eq!(runtime.collection.as_ref().unwrap().port, 34123);
        assert!(runtime.loaded && runtime.stats_snapshot_pending);
        runtime.stats.totals.request_count = 2;
        let usage = runtime.stats.totals.clone();
        runtime.stats.api_keys.push(CodexLocalAccessApiKeyStats {
            api_key_id: "test".into(),
            usage,
            ..Default::default()
        });
        runtime.stats_dirty = true;
        assert!(take_pending_stats_flush(&mut runtime).is_none());
        assert!(runtime.stats_dirty);
    }
    assert_eq!(fs::read(&path).unwrap(), [0xff]);
    fs::write(&path, json!({
        "totals":{"requestCount": 37},
        "apiKeys":[{"apiKeyId":"test","usage":{"requestCount":37}}]
    }).to_string()).unwrap();
    ensure_runtime_loaded_without_start().await.unwrap();
    wait_for_worker().await;
    let mut runtime = gateway_runtime().lock().await;
    assert!(!runtime.stats_snapshot_pending);
    assert_eq!(runtime.stats.totals.request_count, 39);
    assert_eq!(runtime.stats.api_keys[0].usage.request_count, 39);
    let previous = runtime.stats.clone();
    restore_stats_snapshot(&mut runtime, previous.clone());
    assert_eq!(runtime.stats.totals.request_count, 39);
    runtime.stats = empty_stats_snapshot();
    restore_stats_snapshot(&mut runtime, previous);
    assert_eq!(runtime.stats.totals.request_count, 0);
}

#[tokio::test]
async fn partial_account_read_affinity_save_keeps_persisted_member_and_scoped_key() {
    let Some(data_dir) = isolated_owner_test_dir(concat!(
        module_path!(),
        "::partial_account_read_affinity_save_keeps_persisted_member_and_scoped_key"
    )) else {
        return;
    };
    let (_root, host, _) = fixture(None);
    let directory = data_dir.join("codex_accounts");
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("pool-a.json"), serde_json::to_vec(&host.account_overrides["pool-a"]).unwrap()).unwrap();
    fs::write(directory.join("pool-b.json"), b"{incomplete").unwrap();
    let mut collection: CodexLocalAccessCollection = serde_json::from_value(json!({
        "enabled": false, "port": 1455, "apiKey": "scoped-key", "gatewayMode": "native",
        "accountIds": ["pool-a", "pool-b"], "createdAt": 1, "updatedAt": 2,
        "apiKeys": [{"id":"scoped", "label":"Scoped", "key":"scoped-key",
                     "inheritAccountPool":false, "accountIds":["pool-b"]}]
    })).unwrap();
    collection.session_affinity = true;
    save_collection_to_disk(&collection).unwrap();
    let ids = collection.account_ids.clone();
    {
        let mut runtime = gateway_runtime().lock().await;
        runtime.loaded = true;
        runtime.collection = Some(collection);
    }
    // This child exercises only the member save, independently of background cleanup.
    GATEWAY_COLLECTION_ACCOUNT_SANITIZE_COMPLETED.store(true, Ordering::SeqCst);
    let save = |ids| save_local_access_accounts_with_official_bindings(
        ids, None, None, Some(false), None, None, None, Some(true), Some(true), None, None,
    );
    save(ids.clone()).await.unwrap();
    let stored = load_collection_from_disk().unwrap().unwrap();
    assert!(!stored.session_affinity);
    assert!(stored.chat_client_tool_search);
    assert!(stored.chat_skip_old_reasoning);
    assert_eq!(stored.account_ids, ids);
    assert_eq!(stored.api_keys[0].account_ids, ["pool-b"]);
    assert_eq!(
        save(vec!["pool-a".into(), "pool-b".into(), "never-added".into()]).await.unwrap_err(),
        "CHATGPT_PLAN_SOURCE_INVALID"
    );
    assert_eq!(load_collection_from_disk().unwrap().unwrap().account_ids, ids);
}

#[tokio::test]
async fn owner_quota_queued_refresh_reloads_persisted_snapshot() {
    let Some(data_dir) = isolated_owner_test_dir(concat!(
        module_path!(),
        "::owner_quota_queued_refresh_reloads_persisted_snapshot"
    )) else {
        return;
    };
    let accounts_dir = data_dir.join("codex_accounts");
    fs::create_dir(&accounts_dir).unwrap();
    let account_path = accounts_dir.join("pool-a.json");
    let (_root, mut host, request) = fixture(None);
    set_owner_usable(&mut host);
    host.collection_override
        .as_mut()
        .unwrap()
        .account_concurrency_wait_ms = 5_000;
    let caller = caller();
    let busy = native_contract::Host::route(&host, &caller, request.clone())
        .await
        .unwrap();
    let mut account = host.account_overrides.remove("pool-a").unwrap();
    fs::write(&account_path, serde_json::to_vec(&account).unwrap()).unwrap();
    let mut queued = native_contract::Host::route(&host, &caller, request);
    tokio::select! {
        _ = &mut queued => panic!("route completed before entering concurrency queue"),
        result = tokio::time::timeout(Duration::from_secs(2), async {
            while host.account_waiters.load(Ordering::Acquire) == 0 { tokio::task::yield_now().await; }
        }) => result.expect("route did not enter concurrency queue"),
    }
    let reset = chrono::Utc::now().timestamp() + 60;
    let quota = account.quota.as_mut().unwrap();
    quota.hourly_percentage = 0;
    quota.hourly_reset_time = Some(reset);
    // The first plaintext read may schedule a background migration. Share its
    // path lock so it cannot replace this refresh after checking the old bytes.
    crate::modules::atomic_write::write_bytes_atomic(
        &account_path,
        &serde_json::to_vec(&account).unwrap(),
    )
    .unwrap();
    assert!(host.cooldowns.lock().unwrap().is_empty());
    drop(busy);
    let error = queued
        .await
        .err()
        .expect("refreshed quota must block dispatch");
    assert_terminal_owner(&error, Some(reset));
    assert_eq!(host.account_waiters.load(Ordering::Acquire), 0);
    assert!(host
        .gates
        .lock()
        .unwrap()
        .values()
        .all(|gate| gate.available_permits() == 1));
}

#[tokio::test]
async fn owner_quota_all_pool_exhaustion_retains_official_terminal_format() {
    for known in [true, false] {
        let reset = known.then(|| chrono::Utc::now().timestamp() + 3600);
        let (_root, mut host, mut request) = fixture(reset);
        let mut backup = host.account_overrides["pool-a"].clone();
        backup.id = "pool-b".into();
        host.account_overrides.insert(backup.id.clone(), backup);
        request.preferred_account_id = None;
        let error = native_contract::Host::route(&host, &caller(), request)
            .await
            .err()
            .unwrap();
        assert_eq!((error.status, error.code), (429, "usage_limit_reached"));
        assert!(error.message.starts_with("All compatible accounts"));
        let details = error.response_error.as_ref().unwrap();
        assert_eq!(details["type"], "usage_limit_reached");
        assert_eq!(details["code"], "usage_limit_reached");
        assert_eq!(details.get("resets_at").is_some(), known);
        assert_eq!(error.retry_after.is_some(), known);
        assert!(host.gates.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn owner_quota_rebuildable_without_backup_keeps_bounded_cooling_information() {
    let (_root, mut host, request) = fixture(Some(chrono::Utc::now().timestamp() + 3600));
    host.collection_override.as_mut().unwrap().account_ids = vec!["pool-a".into()];
    let error = native_contract::Host::route_for_rebuild(&host, &caller(), request)
        .await
        .err()
        .unwrap();
    assert_eq!((error.status, error.code), (503, "account_cooling"));
    assert!(error.retry_after.is_none());
    assert!(
        error.response_error.as_ref().unwrap()["resets_in_seconds"]
            .as_u64()
            .unwrap()
            >= 3590
    );
}

struct OwnerQuotaHttpHost {
    bridge: TokioMutex<NativeHostBridge>,
    upstream: String,
    rebuild_enabled: AtomicBool,
    selections: Mutex<Vec<(bool, native_contract::RouteRequest)>>,
    reports: Mutex<Vec<native_contract::RequestReport>>,
}

impl OwnerQuotaHttpHost {
    async fn select(
        &self,
        caller: &native_contract::Caller,
        request: native_contract::RouteRequest,
        rebuild: bool,
    ) -> Result<native_contract::Route, native_contract::ServiceError> {
        self.selections
            .lock()
            .unwrap()
            .push((rebuild, request.clone()));
        let bridge = self.bridge.lock().await;
        let mut route = if rebuild {
            native_contract::Host::route_for_rebuild(&*bridge, caller, request).await?
        } else {
            native_contract::Host::route(&*bridge, caller, request).await?
        };
        // Preserve account, credential namespace, quota decisions and permit.
        // Only the selected transport is redirected into this test's listener.
        route.base_url = format!("{}/{}", self.upstream, route.account_id);
        route.client = reqwest::Client::builder().no_proxy().build().unwrap();
        Ok(route)
    }
}

impl native_contract::Host for OwnerQuotaHttpHost {
    fn thread_choice_removed<'a>(
        &'a self, caller: &'a native_contract::Caller, account: &'a str,
    ) -> futures_util::future::BoxFuture<'a, Result<bool, native_contract::ServiceError>> {
        Box::pin(async move {
            let bridge = self.bridge.lock().await;
            native_thread_choice_removed(bridge.collection_override.as_ref().unwrap(), caller, account)
        })
    }

    fn authorize<'a>(
        &'a self,
        bearer: &'a str,
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<native_contract::Caller, native_contract::ServiceError>,
    > {
        Box::pin(async move {
            native_contract::Host::authorize(&*self.bridge.lock().await, bearer).await
        })
    }

    fn route<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
        request: native_contract::RouteRequest,
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<native_contract::Route, native_contract::ServiceError>,
    > {
        Box::pin(self.select(caller, request, false))
    }

    fn route_for_rebuild<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
        request: native_contract::RouteRequest,
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<native_contract::Route, native_contract::ServiceError>,
    > {
        Box::pin(self.select(caller, request, true))
    }

    fn models<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
    ) -> futures_util::future::BoxFuture<'a, Result<Value, native_contract::ServiceError>> {
        Box::pin(
            async move { native_contract::Host::models(&*self.bridge.lock().await, caller).await },
        )
    }

    fn execution_policy(
        &self,
    ) -> futures_util::future::BoxFuture<
        '_,
        Result<native_contract::ExecutionPolicy, native_contract::ServiceError>,
    > {
        Box::pin(async move {
            Ok(native_contract::ExecutionPolicy {
                // Explicit capability injection supported by the production
                // contract. False models a host unable to safely rebuild; it
                // does not fake a selector error or alter the HTTP result.
                account_switch_rebuild: self.rebuild_enabled.load(Ordering::Acquire),
                total_timeout: Duration::from_secs(8),
                open_timeout: Duration::from_secs(3),
                idle_timeout: Duration::from_secs(3),
                retry_max_delay: Duration::ZERO,
                credential_retries: 2,
                send_retries: 0,
                status_retries: 0,
                bootstrap_retries: 0,
                ..Default::default()
            })
        })
    }

    fn record(
        &self,
        report: native_contract::RequestReport,
    ) -> futures_util::future::BoxFuture<'_, ()> {
        Box::pin(async move {
            self.bridge
                .lock()
                .await
                .record_soft_binding_result(&report)
                .await;
            self.reports.lock().unwrap().push(report);
        })
    }
}

struct OwnerQuotaHttpTask(tokio::task::JoinHandle<()>);

impl Drop for OwnerQuotaHttpTask {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn owner_quota_http_cipher() -> String {
    // A known Fernet transport shape, not valid encryption or a real credential.
    let mut bytes = vec![91; 73];
    bytes[0] = 0x80;
    bytes[1..9].fill(0);
    base64::engine::general_purpose::URL_SAFE.encode(bytes)
}

struct OwnerQuotaHttp {
    host: Arc<OwnerQuotaHttpHost>,
    service: native_api::Handle,
    upstream_task: OwnerQuotaHttpTask,
    client: reqwest::Client,
    first_output: Value,
    calls: Arc<Mutex<Vec<(String, Value, bool)>>>,
}

async fn start_owner_quota_http(root: &Path, bridge: NativeHostBridge) -> OwnerQuotaHttp {
    use axum::{body::Body, routing::post, Json, Router};

    // A successful turn needs a visible answer alongside the encrypted reasoning.
    let first_output = json!([{
        "type": "reasoning", "id": "rs_owner_quota_fixture", "summary": [],
        "encrypted_content": owner_quota_http_cipher()
    }, {
        "type": "message", "id": "msg_owner_quota_first", "role": "assistant",
        "content": [{"type": "output_text", "text": "synthetic first answer"}]
    }]);
    let calls = Arc::new(Mutex::new(Vec::<(String, Value, bool)>::new()));
    let upstream_response = post({
        let calls = calls.clone();
        let first_output = first_output.clone();
        move |axum::extract::Path(account): axum::extract::Path<String>,
              axum::extract::OriginalUri(uri): axum::extract::OriginalUri,
              Json(body): Json<Value>| {
            let calls = calls.clone();
            let first_output = first_output.clone();
            async move {
                let compaction = uri.path().ends_with("/compact");
                let unsupported = account == "pool-b" && body["reasoning"]["effort"] == "disabled";
                let count = {
                    let mut calls = calls.lock().unwrap();
                    calls.push((account, body, compaction));
                    calls.len()
                };
                if unsupported {
                    return axum::response::IntoResponse::into_response((
                        axum::http::StatusCode::BAD_REQUEST,
                        Json(json!({"error": {
                            "type": "invalid_request_error", "code": "unsupported_value",
                            "param": "reasoning.effort",
                            "message": "Unsupported value: 'disabled' is not supported with the 'gpt-6.3-astra' model."
                        }})),
                    ));
                }
                if compaction {
                    return axum::response::IntoResponse::into_response(Json(json!({
                        "id": "resp_owner_quota_compact", "object": "response.compaction",
                        "output": [{"type": "compaction", "encrypted_content": owner_quota_http_cipher()}]
                    })));
                }
                let output = if count == 1 {
                    first_output
                } else {
                    json!([{
                        "type": "message", "id": "msg_owner_quota_resumed", "role": "assistant",
                        "content": [{"type": "output_text", "text": "resumed on backup"}]
                    }])
                };
                let mut events = String::new();
                for (index, item) in output.as_array().unwrap().iter().enumerate() {
                    events.push_str(&format!(
                        "data: {}\n\n",
                        json!({
                            "type": "response.output_item.done", "output_index": index, "item": item
                        })
                    ));
                }
                events.push_str(&format!("data: {}\n\n", json!({
                    "type": "response.completed", "response": {
                        "id": format!("resp_owner_quota_{count}"), "status": "completed", "output": output
                    }
                })));
                axum::response::Response::builder()
                    .header("content-type", "text/event-stream")
                    .body(Body::from(events))
                    .unwrap()
            }
        }
    });
    let app = Router::new()
        .route("/{account}/responses", upstream_response.clone())
        .route("/{account}/responses/compact", upstream_response);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream = format!("http://{}", listener.local_addr().unwrap());
    let upstream_task = OwnerQuotaHttpTask(tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    }));
    let host = Arc::new(OwnerQuotaHttpHost {
        bridge: TokioMutex::new(bridge),
        upstream,
        // Establish a real accepted generation before changing the capability.
        // No test code injects an owner into RouteRequest or the identity store.
        rebuild_enabled: AtomicBool::new(true),
        selections: Mutex::new(Vec::new()),
        reports: Mutex::new(Vec::new()),
    });
    let service = native_api::start(
        "127.0.0.1:0".parse().unwrap(),
        host.clone(),
        root.join("http-identity.sqlite"),
        native_api::Options::default(),
    )
    .await
    .unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    OwnerQuotaHttp {
        host,
        service,
        upstream_task,
        client,
        first_output,
        calls,
    }
}

fn owner_quota_http_request(
    client: &reqwest::Client,
    service: &native_api::Handle,
    endpoint: &str,
) -> reqwest::RequestBuilder {
    client
        .post(format!("http://{}/v1/responses{endpoint}", service.addr))
        .bearer_auth("fixture-primary-key")
        .header("session-id", "owner-quota-http-session")
        .header("thread-id", "owner-quota-http-thread")
}

async fn owner_quota_http_roundtrip(known_reset: bool, rebuild_enabled: bool, compact: bool) {
    owner_quota_http_roundtrip_with_heartbeats(known_reset, rebuild_enabled, compact, &[]).await;
}

async fn owner_quota_http_roundtrip_with_heartbeats(
    known_reset: bool,
    rebuild_enabled: bool,
    compact: bool,
    heartbeats: &[&str],
) {
    // A past reset permits the initial response while the quota remains 0%.
    // Install the future/unknown window exactly once before the continuation.
    let (root, mut bridge, request) = fixture(Some(chrono::Utc::now().timestamp() - 1));
    let model = request.model.clone();
    bridge
        .collection_override
        .as_mut()
        .unwrap()
        .custom_routing_rules = serde_json::from_value(json!([{
        "accountId": "pool-a", "priority": 0, "weight": 1, "isPreferred": true
    }]))
    .unwrap();
    let OwnerQuotaHttp {
        host,
        mut service,
        mut upstream_task,
        client,
        first_output,
        calls,
    } = start_owner_quota_http(root.path(), bridge).await;
    let send = |endpoint: &str, body: Value| {
        owner_quota_http_request(&client, &service, endpoint)
            .json(&body)
            .send()
    };
    let user = json!({"type": "message", "role": "user", "content": [
        {"type": "input_text", "text": "synthetic first turn"}
    ]});
    let first = send(
        "",
        json!({"model": model, "stream": false, "input": [user.clone()]}),
    )
    .await
    .unwrap();
    let first_status = first.status();
    let first: Value = first.json().await.unwrap();
    assert_eq!(first_status, 200, "{first}");
    assert_eq!(first["output"], first_output);
    assert_eq!(calls.lock().unwrap()[0].0, "pool-a");
    // Existing accepted scope retains its owner when migrations are disabled.
    // This is a supported host capability transition, not a fabricated pin.
    host.rebuild_enabled
        .store(rebuild_enabled, Ordering::Release);
    let reset = known_reset.then(|| chrono::Utc::now().timestamp() + 3600);
    {
        let mut bridge = host.bridge.lock().await;
        let quota = bridge
            .account_overrides
            .get_mut("pool-a")
            .unwrap()
            .quota
            .as_mut()
            .unwrap();
        assert_eq!(quota.hourly_percentage, 0);
        quota.hourly_reset_time = reset;
    }
    let mut input = vec![user.clone()];
    input.extend(first["output"].as_array().unwrap().iter().cloned());
    let mut expected = input.clone();
    for output in heartbeats {
        input.push(json!({
            "type": "function_call_output", "namespace": "agent",
            "name": "automation_run", "output": output
        }));
        // Public HTTP accepts host receipts as labelled text. The original
        // envelopes are preserved in the history used to authorize replay.
        expected.push(json!({"type":"message","role":"user","content":[{
            "type":"input_text",
            "text":format!("[External tool result: agent.automation_run]\n{output}")
        }]}));
    }
    let continuation_message = json!({"type": "message", "role": "user", "content": [
        {"type": "input_text", "text": "synthetic continuation"}
    ]});
    input.push(continuation_message.clone());
    expected.push(continuation_message);
    let continuation_body = if compact {
        json!({"model": model, "input": input})
    } else {
        json!({"model": model, "stream": false, "input": input})
    };
    let continuation = send(if compact { "/compact" } else { "" }, continuation_body)
        .await
        .unwrap();
    let status = continuation.status();
    let retry_after = continuation
        .headers()
        .get("retry-after")
        .map(|value| value.to_str().unwrap().to_owned());
    let body: Value = continuation.json().await.unwrap();

    // Close both listeners before outcome assertions, including baseline-red
    // runs. Drop guards also abort test-owned tasks if earlier setup panics.
    service.shutdown(Duration::from_secs(3)).await.unwrap();
    upstream_task.0.abort();
    let stopped = (&mut upstream_task.0).await.unwrap_err();
    assert!(stopped.is_cancelled());

    let calls = calls.lock().unwrap();
    let selections = host.selections.lock().unwrap();
    if rebuild_enabled {
        assert_eq!(status, 200, "{body}");
        if compact {
            assert_eq!(body["object"], "response.compaction");
            assert_eq!(body["output"][0]["type"], "compaction");
        } else {
            assert_eq!(body["output"][0]["content"][0]["text"], "resumed on backup");
        }
        assert_eq!(
            calls
                .iter()
                .map(|(account, _, _)| account.as_str())
                .collect::<Vec<_>>(),
            ["pool-a", "pool-b"]
        );
        assert!(
            selections
                .iter()
                .any(|(rebuild, request)| *rebuild == !compact
                    && request.preferred_account_id.as_deref() == Some("pool-a")),
            "mapping must check the owner through the route appropriate to the endpoint"
        );
        assert_eq!(calls[1].2, compact);
        assert!(
            selections
                .iter()
                .any(|(_, request)| request.preferred_account_id.is_none()
                    && request.excluded_account_ids.iter().any(|id| id == "pool-a")),
            "mapping must explicitly exclude the exhausted owner for the replacement"
        );
        assert!(calls[1].1.get("previous_response_id").is_none());
        assert_eq!(
            calls[1].1["input"],
            Value::Array(expected),
            "the backup must receive every item in order in the public HTTP input schema"
        );
        assert_eq!(
            calls[1].1["input"][1]["encrypted_content"], first_output[0]["encrypted_content"],
            "the original encrypted payload must survive byte-for-byte"
        );
        assert!(
            calls[1].1["input"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item == &user),
            "the original user input must survive the actual rebuild"
        );
        assert!(calls[1].1["input"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["content"][0]["text"] == "synthetic continuation"));
    } else {
        assert_eq!(status, 429, "{body}");
        assert_eq!(body["error"]["code"], "usage_limit_reached");
        assert_eq!(body["error"]["type"], "usage_limit_reached");
        assert!(body["error"]["message"]
            .as_str()
            .is_some_and(|message| !message.is_empty()));
        assert_eq!(
            calls.len(),
            1,
            "the exhausted owner and ready backup must receive no continuation"
        );
        assert!(selections.iter().skip(1).any(|(rebuild, request)| !*rebuild
            && request.preferred_account_id.as_deref() == Some("pool-a")));
        assert!(!selections.iter().any(|(rebuild, _)| *rebuild));
        if let Some(reset) = reset {
            assert!(retry_after.as_deref().unwrap().parse::<u64>().unwrap() >= 3590);
            assert_eq!(body["error"]["resets_at"], reset);
        } else {
            assert!(retry_after.is_none());
            assert!(body["error"].get("resets_at").is_none());
        }
    }
    drop(selections);
    drop(calls);
    let bridge = host.bridge.lock().await;
    assert_eq!(bridge.account_waiters.load(Ordering::Acquire), 0);
    assert!(bridge
        .gates
        .lock()
        .unwrap()
        .values()
        .all(|gate| gate.available_permits() == 1));
}

#[tokio::test]
async fn api_oauth_pool_unsent_portable_request_reselects_only_an_eligible_backup() {
    let Some(_data) = isolated_owner_test_dir(concat!(
        module_path!(), "::api_oauth_pool_unsent_portable_request_reselects_only_an_eligible_backup"
    )) else { return };
    for (paused, compact, expired) in [
        (false, false, true), (true, false, true),
        (false, false, false), (true, false, false), (false, true, false),
    ] {
        let (root, mut bridge, request) = fixture(None);
        set_owner_usable(&mut bridge);
        let first = bridge.account_overrides.get_mut("pool-a").unwrap();
        if expired {
            // The selected snapshot is stale. Its renewal fails locally because
            // the isolated account store has no credentials for this account.
            first.tokens.access_token = "e30.eyJleHAiOjF9.fixture".into();
        } else {
            first.account_id = Some("invalid\nidentity".into());
        }
        let collection = bridge.collection_override.as_mut().unwrap();
        collection.custom_routing_rules = serde_json::from_value(json!([{
            "accountId": "pool-a", "priority": 0, "weight": 1, "isPreferred": true
        }]))
        .unwrap();
        if paused {
            collection.paused_account_ids = vec!["pool-b".into()];
        }
        let mut fixture = start_owner_quota_http(root.path(), bridge).await;
        let endpoint = if compact { "/compact" } else { "" };
        let response = owner_quota_http_request(&fixture.client, &fixture.service, endpoint)
            .json(&json!({
                "model": request.model,
                "input": [{"type": "message", "role": "user", "content": [
                    {"type":"input_text", "text":"synthetic turn"}
                ]}]
            }))
            .send()
            .await
            .unwrap();
        let status = response.status();
        let body: Value = response.json().await.unwrap();
        fixture.service.shutdown(Duration::from_secs(3)).await.unwrap();
        fixture.upstream_task.0.abort();
        let bridge = fixture.host.bridge.lock().await;
        let calls = fixture.calls.lock().unwrap();
        let selections = fixture.host.selections.lock().unwrap();
        assert!(selections[0].1.excluded_account_ids.is_empty());
        if compact || paused {
            assert_eq!(status, if expired { 503 } else { 401 }, "{body}");
            assert_eq!(body["error"]["code"], if expired {
                "credential_refresh_failed"
            } else {
                "credentials_unavailable"
            });
            assert!(calls.is_empty());
        } else {
            assert_eq!(status, 200, "{body}");
            assert_eq!(calls.len(), 1);
            assert_eq!(calls[0].0, "pool-b");
        }
        assert_eq!(selections.len(), if compact { 1 } else { 2 });
        if !compact {
            assert_eq!(selections[1].1.excluded_account_ids, ["pool-a"]);
        }
        assert!(bridge
            .gates
            .lock()
            .unwrap()
            .values()
            .all(|gate| gate.available_permits() == 1));
    }
}

#[tokio::test]
async fn owner_quota_http_terminal_response_preserves_known_and_unknown_reset() {
    for known in [true, false] {
        owner_quota_http_roundtrip(known, false, false).await;
    }
}

#[tokio::test]
async fn owner_quota_http_verified_mapping_rebuild_reaches_ready_backup() {
    for known in [true, false] {
        owner_quota_http_roundtrip(known, true, false).await;
    }
}

#[tokio::test]
async fn owner_quota_http_replays_scheduled_heartbeats_on_backup() {
    let heartbeats = [
        "<heartbeat><instructions>first check</instructions></heartbeat>",
        "<heartbeat><instructions>second check</instructions></heartbeat>",
    ];
    owner_quota_http_roundtrip_with_heartbeats(true, true, false, &heartbeats).await;
}

#[tokio::test]
async fn owner_quota_http_compact_retains_verified_binding_recovery() {
    owner_quota_http_roundtrip(false, true, true).await;
}

#[path = "codex_local_access_session_affinity_tests.rs"]
mod native_session_affinity_tests;

#[tokio::test]
async fn conversation_choice_overrides_affinity_only_for_its_thread_and_rebuilds_history() {
    use native_api::identity::thread_choice;
    let (root, mut bridge, request) = fixture(None);
    set_owner_usable(&mut bridge);
    let mut backup = bridge.account_overrides["pool-a"].clone();
    backup.id = "pool-b".into();
    backup.email = "other@example.invalid".into();
    bridge.account_overrides.insert(backup.id.clone(), backup);
    let config = bridge.collection_override.as_mut().unwrap();
    config.session_affinity = true;
    config.custom_routing_rules = serde_json::from_value(json!([{
        "accountId": "pool-a", "priority": 0, "weight": 1, "isPreferred": true
    }]))
    .unwrap();
    let mut gateway = start_owner_quota_http(root.path(), bridge).await;
    let mut db = rusqlite::Connection::open(root.path().join("http-identity.sqlite")).unwrap();
    let thread = uuid::Uuid::new_v4().to_string();
    let other = uuid::Uuid::new_v4().to_string();
    let send = |id: &str, input: Value| {
        gateway
            .client
            .post(format!("http://{}/v1/responses", gateway.service.addr))
            .bearer_auth("fixture-primary-key")
            .header("session-id", id)
            .header("thread-id", id)
            .json(&json!({"model":request.model,"stream":false,"input":input}))
            .send()
    };
    let message = |text: &str| json!({"type":"message","role":"user","content":[{"type":"input_text","text":text}]});
    let original = message("synthetic first turn");
    let first: Value = send(&thread, json!([original]))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(first["output"], gateway.first_output, "{first}");
    assert_eq!(gateway.calls.lock().unwrap()[0].0, "pool-a");

    let choose = |db: &mut rusqlite::Connection, revision, account| {
        thread_choice::set(db, NATIVE_PRIMARY_CALLER, &thread, revision, account)
            .unwrap()
            .unwrap()
    };
    choose(&mut db, 0, Some("pool-b"));
    let continuation = json!([
        original,
        first["output"][0],
        first["output"][1],
        message("synthetic continuation")
    ]);
    let second = send(&thread, continuation.clone()).await.unwrap();
    let status = second.status();
    let response: Value = second.json().await.unwrap();
    assert_eq!(status, 200, "{response}");
    {
        let calls = gateway.calls.lock().unwrap();
        assert_eq!(calls[1].0, "pool-b");
        assert!(calls[1].1.to_string().contains("synthetic first turn"));
        assert!(calls[1].1.to_string().contains("synthetic continuation"));
        assert!(calls[1].1["previous_response_id"].is_null());
    }
    assert!(send(&other, json!([message("independent")]))
        .await
        .unwrap()
        .status()
        .is_success());
    assert_eq!(gateway.calls.lock().unwrap()[2].0, "pool-a");

    // Pausing a member keeps the user's explicit choice. Removing it
    // from the pool releases only that choice on the very next request.
    {
        let mut bridge = gateway.host.bridge.lock().await;
        bridge.collection_override.as_mut().unwrap().paused_account_ids.push("pool-b".into());
    }
    let blocked = send(&thread, json!([message("no fallback")])).await.unwrap();
    assert_eq!(blocked.status(), 409);
    assert_eq!(gateway.calls.lock().unwrap().len(), 3);
    assert_eq!(thread_choice::read(&db, NATIVE_PRIMARY_CALLER, &thread).unwrap().revision, 1);
    {
        let mut bridge = gateway.host.bridge.lock().await;
        let collection = bridge.collection_override.as_mut().unwrap();
        remove_account_refs_from_collection(collection, &HashSet::from(["pool-b".to_owned()]));
    }
    let restored = send(&thread, json!([message("automatic")])).await.unwrap();
    assert!(restored.status().is_success(), "{}", restored.text().await.unwrap());
    let choice = thread_choice::read(&db, NATIVE_PRIMARY_CALLER, &thread).unwrap();
    assert_eq!((choice.account, choice.revision), (None, 2));
    {
        let calls = gateway.calls.lock().unwrap();
        assert_eq!(calls.len(), 4);
        assert_eq!(calls[3].0, "pool-a");
    }
    gateway
        .service
        .shutdown(Duration::from_secs(3))
        .await
        .unwrap();
}

#[test]
fn conversation_choice_dialog_rechecks_scope_revision_and_account_metadata() {
    use crate::modules::codex_app_injection::dialog_data::{fixture_dialog, fixture_footer_choice, parse_query};
    let Some(data) = isolated_owner_test_dir(concat!(
        module_path!(),
        "::conversation_choice_dialog_rechecks_scope_revision_and_account_metadata"
    )) else {
        return;
    };
    let profile = data.join("profile");
    std::fs::create_dir_all(&profile).unwrap();
    std::fs::write(
        profile.join("config.toml"),
        r#"
        model_provider = "codex_local_access"
        [model_providers.codex_local_access]
        base_url = "http://127.0.0.1:1455/v1"
        experimental_bearer_token = "fixture-local-choice-key"
        [model_providers.codex_local_access.http_headers]
        x-cockpit-instance-id = "instance-test"
    "#,
    )
    .unwrap();
    let mut ids = vec!["pool-a".to_string(), "pool-b".to_string()];
    ids.extend((0..11).map(|n| format!("unavailable-{n}")));
    let mut config = json!({
        "gatewayMode":"native","enabled":true,"port":1455,"createdAt":1,"updatedAt":2,
        "apiKey":"fixture-local-choice-key","accountIds":["other","pool-a","pool-b"],
        "pausedAccountIds":["pool-b"],
        "apiKeys":[{"id":"member","label":"test","key":"fixture-local-choice-key",
            "inheritAccountPool":false,"accountIds":ids}]
    });
    let write_config =
        |c: &Value| std::fs::write(data.join("codex_local_access.json"), c.to_string()).unwrap();
    write_config(&config);
    let logs =
        open_local_access_logs_db_once(&data.join("codex_local_access_logs.sqlite"), true).unwrap();
    create_request_diagnostics_table(&logs).unwrap();
    let _store =
        native_api::identity::IdentityStore::open(native_global_identity_path().unwrap()).unwrap();
    let (_, mut bridge, _) = fixture(None);
    set_owner_usable(&mut bridge);
    let directory = data.join("codex_accounts");
    std::fs::create_dir_all(&directory).unwrap();
    for account in bridge.account_overrides.values() {
        std::fs::write(
            directory.join(format!("{}.json", account.id)),
            serde_json::to_vec(account).unwrap(),
        )
        .unwrap();
    }
    let thread = uuid::Uuid::new_v4().to_string();
    let overview = json!({"requestToken":"test","threadId":thread,"scope":"chat","period":"week","view":"overview"});
    let view = fixture_dialog(&profile, overview.clone());
    assert_eq!(view["available"], true, "{view}");
    let footer = || fixture_footer_choice(&profile, &thread);
    assert_eq!(footer(), json!({"binding":view["binding"],"revision":0,"selected":null}));
    assert_eq!(
        view["accountChoice"],
        json!({"revision":0,"selected":null}),
        "{view}"
    );
    let mut request = overview.clone();
    request["view"] = json!("accounts");
    request["choice"] = json!({"driver":"codex","page":0});
    assert!(parse_query(&request).is_none());
    request["binding"] = view["binding"].clone();
    let mut invalid = request.clone();
    invalid["scope"] = json!("service");
    assert!(parse_query(&invalid).is_none());
    let page = fixture_dialog(&profile, request.clone());
    let items = page["members"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 12);
    assert_eq!(page["members"]["more"], true);
    assert_eq!(items[0]["plan"], "plus");
    assert_eq!(items[0]["fiveHour"], 60);
    assert_eq!(items[1]["paused"], true);
    assert_eq!(items[2]["unavailable"], true);
    for secret in [
        "pool-a",
        "pool-b",
        "fixture-id",
        "fixture-local-choice-key",
        "fixture-unused-api-key",
        "access_token",
    ] {
        assert!(!page.to_string().contains(secret));
    }
    let mut draft = request.clone();
    draft["threadId"] = Value::Null;
    let draft_page = fixture_dialog(&profile, draft.clone());
    let reference = draft_page["members"]["items"][0]["reference"].as_str().unwrap();
    assert_ne!(items[0]["reference"], reference);
    draft["choice"]["target"] = json!(format!("draft:{reference}"));
    draft["choice"]["revision"] = json!(0);
    assert!(parse_query(&draft).is_none());
    let created = uuid::Uuid::new_v4().to_string();
    draft["threadId"] = json!(created);
    let bound = fixture_dialog(&profile, draft.clone());
    assert_eq!(bound["accountChoice"]["revision"], 1, "{bound}");
    let mut created_view = overview.clone();
    created_view["threadId"] = json!(created);
    assert_eq!(fixture_dialog(&profile, created_view)["accountChoice"], bound["accountChoice"]);
    draft["choice"]["revision"] = json!(1);
    assert!(parse_query(&draft).is_none());

    let mut next = request.clone();
    next["choice"]["page"] = json!(1);
    let next_page = fixture_dialog(&profile, next);
    assert_eq!(next_page["members"]["items"].as_array().unwrap().len(), 1);
    assert_eq!(next_page["members"]["more"], false);

    request["choice"]["revision"] = json!(0);
    request["choice"]["target"] = items[1]["reference"].clone();
    assert_eq!(
        fixture_dialog(&profile, request.clone())["unavailableReason"],
        "choice_unavailable"
    );
    request["choice"]["target"] = items[0]["reference"].clone();
    let mut wrong_chat = request.clone();
    wrong_chat["threadId"] = json!(uuid::Uuid::new_v4().to_string());
    assert_eq!(
        fixture_dialog(&profile, wrong_chat)["unavailableReason"],
        "choice_unavailable"
    );
    let saved = fixture_dialog(&profile, request.clone());
    assert_eq!(saved["accountChoice"]["selected"], items[0], "{saved}");
    assert_eq!(saved["accountChoice"]["revision"], 1);
    let pinned = footer();
    assert_eq!(pinned["selected"]["fiveHour"], 60);
    assert_eq!(pinned["revision"], 1);
    assert!(pinned["selected"].get("reference").is_none());
    assert!(!pinned.to_string().contains("pool-a"));
    assert!(!pinned.to_string().contains("fixture"));
    assert_eq!(fixture_footer_choice(&profile, &uuid::Uuid::new_v4().to_string())["selected"], Value::Null);
    // An ordinary 429 and a different member's exhausted quota do not affect
    // this choice. A confirmed included-quota failure beats the old 60% sample.
    let host = Arc::new(bridge);
    {
        let mut runtime = gateway_runtime().try_lock().unwrap();
        runtime.running = true;
        runtime.collection = Some(serde_json::from_value(config.clone()).unwrap());
        runtime.native_health_source = Some(Arc::downgrade(&host));
    }
    let wait = Some(Duration::from_secs(60));
    {
        let mut states = host.cooldowns.lock().unwrap();
        native_upsert_cooldown(&mut states, "pool-a", "gpt-6.3-astra", 429, wait, false, Instant::now());
        native_mark_quota_exhausted(&mut states, "pool-b", wait, Instant::now());
    }
    assert_eq!(footer()["selected"]["exhausted"], false);
    let included = native_oauth_quota_key("pool-a", "gpt-6.3-astra");
    native_mark_quota_exhausted_at_key(&mut host.cooldowns.lock().unwrap(), included.clone(), wait, Instant::now());
    let limited = footer();
    assert_eq!(limited["selected"]["fiveHour"], 60);
    assert_eq!(limited["selected"]["exhausted"], true);
    assert_eq!(limited["selected"]["reserveExhausted"], false);
    host.cooldowns.lock().unwrap().get_mut(&included).unwrap().until = Instant::now();
    assert_eq!(footer()["selected"]["exhausted"], false);
    assert_eq!(
        fixture_dialog(&profile, overview.clone())["accountChoice"],
        saved["accountChoice"]
    );
    let mut reset = request.clone();
    reset["choice"]["target"] = json!("auto");
    assert_eq!(
        fixture_dialog(&profile, reset.clone())["unavailableReason"],
        "choice_changed"
    );
    config["apiKeys"][0]["accountIds"] = json!(["pool-b"]);
    write_config(&config);
    assert_eq!(
        fixture_dialog(&profile, request)["unavailableReason"],
        "binding_changed"
    );
    let after = fixture_dialog(&profile, overview);
    assert_eq!(footer()["selected"], Value::Null);
    assert_eq!(
        after["accountChoice"],
        json!({"revision":1, "selected":null})
    );
    reset["binding"] = after["binding"].clone();
    reset["choice"]["revision"] = json!(1);
    assert_eq!(
        fixture_dialog(&profile, reset)["accountChoice"],
        json!({"revision":2,"selected":null})
    );
    assert_eq!(footer()["revision"], 2);
}

#[test]
fn service_availability_busy_endpoint_is_not_published_and_same_value_can_retry() {
    use CodexLocalAccessScope::{Lan, Localhost};
    let original = (1455, Localhost);
    for requested in [(1456, Localhost), (1455, Lan)] {
        assert_eq!(
            endpoint_change_needed(original, Some(original), requested, true, true).unwrap_err(),
            "NATIVE_API_BUSY"
        );
        assert!(endpoint_change_needed(original, Some(original), requested, true, false).unwrap());
        // The old implementation could already have committed this address.
        assert!(endpoint_change_needed(requested, Some(original), requested, true, false).unwrap());
        assert!(endpoint_change_needed(requested, None, requested, true, false).unwrap());
        assert!(!endpoint_change_needed(requested, Some(requested), requested, true, true).unwrap());
        assert!(!endpoint_change_needed(requested, None, requested, false, false).unwrap());
    }
}

#[tokio::test]
async fn service_availability_renewal_shares_one_worker_and_does_not_take_read_slots() {
    let Some(_data) = isolated_owner_test_dir(concat!(
        module_path!(), "::service_availability_renewal_shares_one_worker_and_does_not_take_read_slots"
    )) else { return };
    let key = ("slow".to_owned(), 7, false);
    let (start, started) = oneshot::channel();
    let (resume, waiting) = std::sync::mpsc::channel();
    let first = native_join_renewal(key.clone(), move || {
        start.send(()).unwrap();
        waiting.recv_timeout(Duration::from_secs(5)).unwrap();
        Err("connection timed out".into())
    });
    started.await.unwrap();
    let mut second = native_join_renewal(key.clone(), || panic!("duplicate renewal"));
    drop(first);
    assert_eq!(NATIVE_RENEWAL_IO.available_permits(), 3);
    assert_eq!(NATIVE_ACCOUNT_IO.available_permits(), 4);
    let mut newer = native_join_renewal((key.0.clone(), 8, false), || Err("invalid_grant".into()));
    newer.changed().await.unwrap();
    assert_eq!(newer.borrow().as_ref().unwrap().as_ref().err().unwrap().status, 401);
    resume.send(()).unwrap();
    second.changed().await.unwrap();
    assert_eq!(second.borrow().as_ref().unwrap().as_ref().err().unwrap().status, 503);
    assert_eq!(NATIVE_RENEWAL_IO.available_permits(), 4);
}

#[tokio::test]
async fn service_availability_initial_images_only_reselect_authorized_portable_sources() {
    for (edit, bridge, pinned, opaque, paused) in [
        (false, false, false, false, false),
        (true, false, false, false, false),
        (false, true, false, false, false),
        (false, true, false, true, false),
        (false, false, true, false, false),
        (true, false, false, false, true),
    ] {
        let (_root, mut host, text) = fixture(None);
        set_owner_usable(&mut host);
        // Only full OAuth accounts are selectable image sources. Keep the
        // access tokens fresh so this local test never contacts an issuer.
        host.account_overrides.get_mut("pool-a").unwrap().tokens.refresh_token =
            Some("fixture-refresh".into());
        let mut backup = host.account_overrides["pool-a"].clone();
        backup.id = "pool-b".into();
        host.account_overrides.insert(backup.id.clone(), backup);
        host.account_overrides.get_mut("pool-a").unwrap().account_id = Some("bad\nheader".into());
        let collection = host.collection_override.as_mut().unwrap();
        collection.image_generation_mode = CodexLocalAccessImageGenerationMode::Enabled;
        collection.image_generation_model = "gpt-image-2".into();
        collection.image_generation_account_ids = collection.account_ids.clone();
        collection.custom_routing_rules = serde_json::from_value(json!([{
            "accountId": "pool-a", "priority": 0, "weight": 1, "isPreferred": true
        }])).unwrap();
        if paused {
            collection.paused_account_ids = vec!["pool-b".into()];
        }
        let mut request = native_contract::ImageRouteRequest {
            model: Some("gpt-image-2".into()),
            responses_model: bridge.then_some(text.model),
            edit,
            target_account_id: None,
            force_refresh: false,
            preferred_account_id: pinned.then(|| "pool-a".into()),
            excluded_account_ids: vec![],
        };
        let result = request.select_initial_source(&host, &caller(), !opaque).await;
        if pinned || opaque || paused {
            assert_eq!(result.err().unwrap().code, "credentials_unavailable");
        } else {
            assert_eq!(result.unwrap().route.account_id, "pool-b");
        }
        assert_eq!(request.excluded_account_ids.is_empty(), pinned || opaque);
        assert!(host.gates.lock().unwrap().values().all(|gate| gate.available_permits() == 1));
    }
}

#[tokio::test]
async fn service_availability_endpoint_rollback_keeps_concurrent_settings() {
    let Some(_data) = isolated_owner_test_dir(concat!(
        module_path!(), "::service_availability_endpoint_rollback_keeps_concurrent_settings"
    )) else { return };
    let (_, host, _) = fixture(None);
    let original = host.collection_override.unwrap();
    let port = original.port;
    save_collection_to_disk(&original).unwrap();
    gateway_runtime().lock().await.collection = Some(original.clone());
    publish_gateway_endpoint(2456, CodexLocalAccessScope::Lan).await.unwrap();
    let mut updated = load_collection_from_disk().unwrap().unwrap();
    assert_eq!(updated.port, 2456);
    assert_eq!(updated.access_scope, CodexLocalAccessScope::Lan);
    updated.account_ids = vec!["pool-b".to_owned()];
    save_collection_to_disk(&updated).unwrap();
    gateway_runtime().lock().await.collection = Some(updated);
    publish_gateway_endpoint(port, original.access_scope).await.unwrap();
    for state in [
        load_collection_from_disk().unwrap().unwrap(),
        gateway_runtime().lock().await.collection.clone().unwrap(),
    ] {
        assert_eq!((state.port, state.access_scope), (port, original.access_scope));
        assert_eq!(state.account_ids, ["pool-b"]);
    }
}

#[tokio::test]
async fn acp_member_save_commits_ready_members_and_never_clears_pool_on_failed_replacement() {
    let Some(_data) = isolated_owner_test_dir(concat!(
        module_path!(), "::acp_member_save_commits_ready_members_and_never_clears_pool_on_failed_replacement"
    )) else { return };
    let (_, mut host, _) = fixture(None);
    let mut collection = host.collection_override.take().unwrap();
    collection.enabled = false;
    collection.account_ids = vec!["pool-a".into()];
    for account in host.account_overrides.values() {
        codex_account::save_account(account).unwrap();
    }
    save_collection_to_disk(&collection).unwrap();
    {
        let mut runtime = gateway_runtime().lock().await;
        runtime.loaded = true;
        runtime.collection = Some(collection);
    }
    let missing = "workbuddy-oauth:missing".to_string();
    let save = |ids| save_local_access_accounts_with_official_bindings(
        ids, None, None, None, None, None, None, None, None, None, None,
    );
    let partial = save(vec!["pool-a".into(), missing.clone(), "pool-b".into()]).await.unwrap();
    let payload = serde_json::to_value(partial).unwrap();
    assert_eq!(payload["collection"]["accountIds"], json!(["pool-a", "pool-b"]));
    assert_eq!(payload["skippedAccounts"], json!([{
        "accountId": missing, "reason": "workbuddy_cli_login_required",
    }]));
    let saved = load_collection_from_disk().unwrap().unwrap();
    assert_eq!(saved.account_ids, ["pool-a", "pool-b"]);
    let failed = save(vec![missing]).await.unwrap();
    assert_eq!(failed.skipped_accounts.len(), 1);
    let unchanged = load_collection_from_disk().unwrap().unwrap();
    assert_eq!(unchanged.account_ids, saved.account_ids);
    assert_eq!(unchanged.chatgpt_plan_service_revision, saved.chatgpt_plan_service_revision);
}

#[tokio::test]
async fn acp_member_save_probes_both_platforms_in_parallel_without_repeating_known_members() {
    let (_, host, _) = fixture(None);
    let mut collection = host.collection_override.unwrap();
    let known = "antigravity-oauth:known".to_owned();
    collection.antigravity_account_models.insert(known.clone(), vec![]);
    let a = "antigravity-oauth:a".to_owned();
    let b = "workbuddy-oauth:b".to_owned();
    let missing = "workbuddy-oauth:missing".to_owned();
    let ids = vec![known, a.clone(), "pool-a".into(), missing.clone(), b.clone(), a.clone()];
    let active = std::cell::Cell::new(0);
    let peak = std::cell::Cell::new(0);
    let total = std::cell::Cell::new(0);
    let catalogs = prepare_acp_pool_members(Some(&collection), &ids, |id| {
        total.set(total.get() + 1);
        active.set(active.get() + 1);
        peak.set(peak.get().max(active.get()));
        let active = &active;
        let fails = id == missing;
        async move {
            tokio::task::yield_now().await;
            active.set(active.get() - 1);
            if fails { Err("timeout".into()) } else { Ok(Vec::new()) }
        }
    }).await.unwrap();
    assert_eq!(peak.get(), 2);
    assert_eq!(total.get(), 3);
    assert_eq!(catalogs.skipped[0].account_id, missing);
    assert!(catalogs.antigravity.contains_key(&a));
    assert!(catalogs.workbuddy.contains_key(&b));
}

#[tokio::test]
async fn manual_recovery_handles_key_only_accounts_without_replacing_members() {
    let Some(_data) = isolated_owner_test_dir(concat!(
        module_path!(), "::manual_recovery_handles_key_only_accounts_without_replacing_members"
    )) else { return };
    let (_root, host, _) = fixture(None);
    codex_account::save_account(&host.account_overrides["pool-b"]).unwrap();
    assert!(refresh_managed_account_for_recovery("pool-b").await.is_ok());
    assert!(refresh_managed_account_for_recovery("missing").await.is_err());
    let mut config = new_local_access_collection().unwrap();
    config.enabled = false;
    config.account_ids = vec!["pool-a".into(), "workbuddy-oauth:abc".into()];
    config.workbuddy_account_models.insert("workbuddy-oauth:abc".into(), Vec::new());
    upsert_named_account_pool(&mut config, None, "independent", vec!["pool-b".into()]).unwrap();
    let pool_id = config.account_pools[0].id.clone();
    add_key_with_named_account_pool(&mut config, Some("independent"), &pool_id).unwrap();
    save_collection_to_disk(&config).unwrap();
    let host = Arc::new(host);
    for id in ["pool-a", "pool-b", "workbuddy-oauth:abc"] {
        native_upsert_cooldown(&mut host.cooldowns.lock().unwrap(), id, "m", 429,
            Some(Duration::from_secs(60)), false, Instant::now());
    }
    {
        let mut runtime = gateway_runtime().lock().await;
        runtime.loaded = true;
        runtime.collection = Some(config);
        runtime.native_health_source = Some(Arc::downgrade(&host));
    }
    let state = recover_local_access_accounts(vec!["pool-b".into()]).await.unwrap();
    assert!(state.account_health.iter().any(|entry| entry.account_id == "pool-b"));
    assert!(recover_local_access_accounts(vec!["not-a-member".into()]).await.is_err());
    recover_local_access_accounts(vec!["workbuddy-oauth:abc".into()]).await.unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if gateway_runtime().lock().await.recovery_pending.is_empty() {
                break;
            }
            tokio::task::yield_now().await;
        }
    }).await.unwrap();
    assert_eq!(host.cooldowns.lock().unwrap().len(), 1);
    assert!(host.cooldowns.lock().unwrap().keys().all(|key| key.account == "pool-a"));
    let saved = load_collection_from_disk().unwrap().unwrap();
    assert_eq!(saved.account_ids, ["pool-a", "workbuddy-oauth:abc"]);
    assert_eq!(saved.account_pools[0].account_ids, ["pool-b"]);
    assert_eq!(saved.account_pool_revision, 0);
}

#[tokio::test]
async fn service_availability_timeout_changes_apply_only_to_new_requests() {
    use tokio::io::{AsyncWriteExt, AsyncReadExt};
    let Some(dir) = isolated_owner_test_dir(concat!(
        module_path!(), "::service_availability_timeout_changes_apply_only_to_new_requests"
    )) else { return };
    let (_root, mut host, _) = fixture(None);
    let mut config = host.collection_override.take().unwrap();
    normalize_collection_api_keys(&mut config);
    let service = native_api::start(
        "127.0.0.1:0".parse().unwrap(), Arc::new(host),
        dir.join("timeouts.sqlite"), native_api::Options::default(),
    ).await.unwrap();
    let addr = service.addr;
    config.port = addr.port();
    save_collection_to_disk(&config).unwrap();
    {
        let mut runtime = gateway_runtime().lock().await;
        runtime.collection = Some(config.clone());
        runtime.actual_port = Some(config.port);
        runtime.native_handle = Some(service);
        runtime.loaded = true;
        runtime.running = true;
    }
    let open_request = || async {
        let mut socket = tokio::net::TcpStream::connect(addr).await.unwrap();
        socket.write_all(format!(
            "POST /v1/responses HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n", config.api_key
        ).as_bytes()).await.unwrap();
        socket
    };
    let mut first = open_request().await;
    timeout(Duration::from_secs(3), async {
        while gateway_runtime().lock().await.native_handle.as_ref().unwrap().active_requests() == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }).await.unwrap();
    let mut limits = config.timeouts.clone();
    limits.legacy_request_read_timeout_ms = 1000;
    update_local_access_timeouts(limits, None).await.unwrap();
    let mut second = open_request().await;
    let mut response = String::new();
    timeout(Duration::from_secs(4), second.read_to_string(&mut response)).await.unwrap().unwrap();
    assert!(response.starts_with("HTTP/1.1 408"), "{response}");
    assert_eq!(load_collection_from_disk().unwrap().unwrap().timeouts.legacy_request_read_timeout_ms, 1000);
    first.write_all(b"{}").await.unwrap();
    let mut original = String::new();
    timeout(Duration::from_secs(3), first.read_to_string(&mut original)).await.unwrap().unwrap();
    assert!(original.starts_with("HTTP/1.1 4") && !original.starts_with("HTTP/1.1 408"), "{original}");
    let mut service = gateway_runtime().lock().await.native_handle.take().unwrap();
    service.shutdown(Duration::from_secs(2)).await.unwrap();
}

#[tokio::test]
async fn service_availability_enable_ignores_unrelated_broken_profile() {
    let Some(root) = isolated_owner_test_dir(concat!(
        module_path!(), "::service_availability_enable_ignores_unrelated_broken_profile"
    )) else { return };
    let profile = root.join("attached");
    fs::create_dir_all(profile.join("config.toml")).unwrap();
    let store = serde_json::from_value(json!({"instances": [{
        "id": "attached", "name":"test", "userDataDir": profile, "extraArgs": "",
        "bindAccountId": crate::modules::codex_instance::CODEX_API_SERVICE_BIND_ACCOUNT_ID,
        "createdAt": 1
    }]})).unwrap();
    crate::modules::instance_store::save_instance_store(
        &root.join("codex_instances.json"), "codex_instances.json", &store,
    ).unwrap();
    let mut config = new_local_access_collection().unwrap();
    config.enabled = false;
    save_collection_to_disk(&config).unwrap();
    {
        let mut runtime = gateway_runtime().lock().await;
        runtime.loaded = true;
        runtime.collection = Some(config);
    }
    let state = set_local_access_enabled(true).await.unwrap();
    assert!(state.running && state.collection.unwrap().enabled);
    assert!(profile.join("config.toml").is_dir());
    let mut service = gateway_runtime().lock().await.native_handle.take().unwrap();
    service.shutdown(Duration::from_secs(2)).await.unwrap();
}

#[tokio::test]
async fn service_availability_preview_and_routing_ignore_unrelated_account_files() {
    let Some(root) = isolated_owner_test_dir(concat!(
        module_path!(), "::service_availability_preview_and_routing_ignore_unrelated_account_files"
    )) else { return };
    let (_fixture, mut bridge, _) = fixture(None);
    let mut account = bridge.account_overrides.remove("pool-b").unwrap();
    let mut config = bridge.collection_override.take().unwrap();
    config.account_ids = vec![account.id.clone()];
    normalize_collection_api_keys(&mut config);
    save_collection_to_disk(&config).unwrap();
    codex_account::save_account(&account).unwrap();
    fs::write(root.join("codex_accounts/unrelated.json"), [0xff]).unwrap();
    let models = api_service_preview_model_definitions(&root).unwrap();
    assert!(!models.is_empty());
    assert!(codex_account::read_saved_account_index().unwrap().is_none());
    let read = || codex_account::load_accounts_for_routing(&config.account_ids).next();
    assert_eq!(read().unwrap().openai_api_key, account.openai_api_key);
    account.openai_api_key = Some("fixture-changed-api-key".into());
    codex_account::save_account(&account).unwrap();
    assert_eq!(read().unwrap().openai_api_key, account.openai_api_key);
    codex_account::delete_account_file(&account.id).unwrap();
    assert!(read().is_none());
}

#[tokio::test]
async fn account_model_blocks_refresh_astra_tools_without_removing_the_provider() {
    let Some(root) = isolated_owner_test_dir(concat!(
        module_path!(),
        "::account_model_blocks_refresh_astra_tools_without_removing_the_provider"
    )) else {
        return;
    };
    let (_fixture, mut host, mut request) = fixture(None);
    set_owner_usable(&mut host);
    let model = "gpt-6.3-astra";
    request.model = model.into();
    request.preferred_account_id = None;
    let relay = host.account_overrides.get_mut("pool-b").unwrap();
    relay.api_model_catalog = vec![model.into(), "relay-only".into()];
    for account in host.account_overrides.values() {
        codex_account::save_account(account).unwrap();
    }
    let profile = root.join("attached");
    fs::create_dir_all(&profile).unwrap();
    let pool = host.collection_override.as_mut().unwrap();
    pool.gateway_mode = CodexLocalAccessGatewayMode::Native;
    let config = format!(
        "model_provider = '{CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID}'\n\
         [model_providers.{CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID}]\n\
         base_url = '{}'\nexperimental_bearer_token = '{}'\nwire_api = 'responses'\n",
        build_collection_base_url(pool),
        pool.api_key
    );
    fs::write(profile_config_path(&profile), config).unwrap();
    write_local_access_profile_client_models(
        &profile,
        true,
        codex_protocol::build_codex_client_models_response_with_model_definitions(&[(
            model.into(),
            model.into(),
        )]),
    )
    .unwrap();
    let config = fs::read(profile_config_path(&profile)).unwrap();
    let path = profile.join(CODEX_MANAGED_MODEL_CATALOG_FILE);
    // Reuse the projected file so both transitions have to undo the previous state.
    for blocked in [false, true, false] {
        let pool = host.collection_override.as_mut().unwrap();
        pool.account_model_rules.clear();
        if blocked {
            pool.account_model_rules.push(CodexLocalAccessAccountModelRule {
                account_id: "pool-b".into(),
                excluded_models: vec![model.into()],
            });
        }
        let collection = pool.clone();
        let dir = profile.clone();
        tokio::task::spawn_blocking(move || refresh_account_rule_catalog(&dir, &collection))
            .await
            .unwrap()
            .unwrap();
        let disk: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let live = native_models(&host, &caller()).await.unwrap();
        for catalog in [&disk, &live] {
            let row = catalog["models"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["slug"] == model)
                .unwrap();
            assert_eq!(row["supports_search_tool"], blocked);
            assert_eq!(row["use_responses_lite"], blocked);
            assert_eq!(
                row["tool_mode"],
                if blocked { "code_mode_only" } else { "direct" }
            );
        }
        assert_eq!(fs::read(profile_config_path(&profile)).unwrap(), config);
        if blocked {
            let route = native_contract::Host::route(&host, &caller(), request.clone())
                .await
                .unwrap();
            assert_eq!(route.account_id, "pool-a");
            drop(route);
            let mut retry = request.clone();
            retry.excluded_account_ids = vec!["pool-a".into()];
            assert!(native_contract::Host::route(&host, &caller(), retry.clone())
                .await
                .is_err());
            retry.model = "relay-only".into();
            let route = native_contract::Host::route(&host, &caller(), retry)
                .await
                .unwrap();
            assert_eq!(route.account_id, "pool-b");
        }
    }
}

#[tokio::test]
async fn provider_search_responses_http_preserves_only_negotiated_discovery_and_history() {
    let (root, mut bridge, _) = fixture(None);
    let model = "gpt-6.3-astra";
    bridge.collection_override.as_mut().unwrap().account_ids = vec!["pool-b".into()];
    bridge
        .account_overrides
        .get_mut("pool-b")
        .unwrap()
        .api_model_catalog = vec![model.into()];
    let mut gateway = start_owner_quota_http(root.path(), bridge).await;
    let base = format!("{}/pool-b", gateway.host.upstream);
    {
        let mut bridge = gateway.host.bridge.lock().await;
        bridge
            .account_overrides
            .get_mut("pool-b")
            .unwrap()
            .api_base_url = Some(base.clone());
    }
    for (advertised, declaration, enabled) in [
        (true, None, true),
        (false, None, false),
        (false, Some("search"), true),
        (false, Some("code_mode_only"), true),
        (false, None, false),
    ] {
        gateway.host.bridge.lock().await.account_overrides.get_mut("pool-b")
            .unwrap().api_responses_tools = declaration.map(str::to_owned);
        crate::modules::codex_provider_tool_search::fixture(
            &base,
            "fixture-unused-api-key",
            "responses",
            json!({"data":[{"id":model,"supports_search_tool":advertised}]}),
        );
        let models: Value = gateway
            .client
            .get(format!("http://{}/v1/models", gateway.service.addr))
            .bearer_auth("fixture-primary-key")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let astra = models["models"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["slug"] == model)
            .unwrap();
        assert_eq!(astra["supports_search_tool"], enabled);
        assert_eq!(astra["tool_mode"] == "code_mode_only", declaration == Some("code_mode_only"));
        let thread = uuid::Uuid::new_v4().to_string();
        let response = gateway.client.post(format!("http://{}/v1/responses",gateway.service.addr))
            .bearer_auth("fixture-primary-key").header("session-id",&thread).header("thread-id",&thread)
            .json(&json!({"model":model, "stream":false,
                "tools":[{"type":"tool_search","execution":"client"}],
                "input":[{"type":"message","role":"user","content":"test search"},
                    {"type":"tool_search_call","execution":"client","call_id":"call_test","arguments":{"query":"weather"}},
                    {"type":"tool_search_output","execution":"client","call_id":"call_test","tools":[]}
                ]}))
            .send().await.unwrap();
        let status = response.status();
        let output = response.text().await.unwrap();
        assert!(status.is_success(), "{status} {output}");
        let calls = gateway.calls.lock().unwrap();
        let body = &calls.last().unwrap().1;
        assert_eq!(body["tools"][0]["type"] == "tool_search", enabled);
        for kind in ["tool_search_call", "tool_search_output"] {
            assert_eq!(
                body["input"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|item| item["type"] == kind),
                enabled
            );
        }
    }
    gateway
        .service
        .shutdown(GATEWAY_SHUTDOWN_TIMEOUT)
        .await
        .unwrap();
}

#[tokio::test]
async fn conversation_choice_tracks_key_membership_not_temporary_status() {
    use native_contract::Host;
    let mut collection: CodexLocalAccessCollection = serde_json::from_value(json!({
        "enabled":true, "apiKey":"legacy", "port":1024, "createdAt":1, "updatedAt":1,
        "accountIds":["antigravity-oauth:a","antigravity-oauth:b","workbuddy-oauth:c"],
        "pausedAccountIds":["antigravity-oauth:b"],
        "apiKeys":[
            {"id":"limited","key":"token1","label":"key","inheritAccountPool":false,"accountIds":["antigravity-oauth:b"]},
            {"id":"all","key":"token2","label":"all","inheritAccountPool":true},
            {"id":"blank","key":"token3","label":"blank","inheritAccountPool":false,"accountIds":[]}
        ]
    })).unwrap();
    let caller = |id:&str| native_contract::Caller { id:id.into(), label:"test".into() };
    let a = "antigravity-oauth:a";
    let b = "antigravity-oauth:b";
    let host = NativeHostBridge::for_collection(collection.clone());
    assert!(host.thread_choice_removed(&caller("limited"), a).await.unwrap());
    assert!(!host.thread_choice_removed(&caller("limited"), b).await.unwrap());
    assert!(!host.thread_choice_removed(&caller("all"), a).await.unwrap());
    assert!(host.thread_choice_removed(&caller("blank"), a).await.unwrap());
    assert!(host.thread_choice_removed(&caller("missing"), a).await.is_err());
    assert!(acp_pool_models(&collection, Some(&collection.api_keys[2])).is_empty());
    remove_account_refs_from_collection(&mut collection, &HashSet::from([a.to_string()]));
    let mut changed = NativeHostBridge::for_collection(collection);
    assert!(changed.thread_choice_removed(&caller("all"), a).await.unwrap());
    changed.profile_dir = Some(PathBuf::from("dedicated"));
    assert!(!changed.thread_choice_removed(&caller("all"), a).await.unwrap());
}

#[tokio::test]
async fn regression_image_input_skips_text_only_relay_but_text_keeps_it() {
    for (image_input, pinned, expected) in [
        (false, false, "pool-b"),
        (true, false, "pool-a"),
        (true, true, "pool-b"),
    ] {
        let (_root, mut host, mut request) = fixture(None);
        set_owner_usable(&mut host);
        request.model = "gpt-6.3-astra".into();
        request.image_input = image_input;
        request.preferred_account_id = pinned.then(|| "pool-b".into());
        host.collection_override.as_mut().unwrap().custom_routing_rules = vec![
            serde_json::from_value(json!({"accountId":"pool-b","isPreferred":true})).unwrap(),
        ];
        let relay = host.account_overrides.get_mut("pool-b").unwrap();
        relay.api_model_catalog = vec![request.model.clone()];
        relay.api_model_vision_support.insert(request.model.clone(), false);
        let selected = native_contract::Host::route(&host, &caller(), request)
            .await
            .unwrap();
        assert_eq!(selected.account_id, expected);
    }
}

#[tokio::test]
async fn astra_audio_rejected_candidate_keeps_cursor_and_session_until_accepted() {
    let (_root, mut host, mut request) = fixture(None);
    host.collection_override.as_mut().unwrap().session_affinity = true;
    host.session_affinity_enabled.store(true, Ordering::Release);
    request.preferred_account_id = None;
    request.excluded_account_ids.push("pool-a".into());
    request.capability_fallback_from = Some("pool-a".into());
    request.required_capabilities.push("audio_input".into());
    let caller = caller();
    let key = native_soft_binding_key(&caller.id, &request.model, request.session_id.as_ref().unwrap());
    host.bindings.lock().await.bind(key.clone(), "pool-a", now_ms());
    let (route, commit) = native_contract::Host::route_audio_candidate(&host, &caller, request.clone()).await.unwrap();
    assert_eq!(route.account_id, "pool-b");
    drop((route, commit));
    assert_eq!(host.bindings.lock().await.entries[key.as_str()].account, "pool-a");
    assert!(host.routing_cursors.lock().unwrap().is_empty());
    let (_route, commit) = native_contract::Host::route_audio_candidate(&host, &caller, request).await.unwrap();
    assert!(commit.unwrap().await.is_some());
    assert_eq!(host.bindings.lock().await.entries[key.as_str()].account, "pool-b");
    assert_eq!(host.routing_cursors.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn frozen_pool_member_is_skipped_and_only_frozen_member_returns_no_available_account() {
    let (_root, mut host, mut request) = fixture(None);
    set_owner_usable(&mut host);
    request.preferred_account_id = None;
    request.session_id = None;
    request.thread_id = None;

    // 1) Two members, one frozen: skips frozen member, keeps pool membership intact.
    host.account_overrides.get_mut("pool-a").unwrap().frozen = true;
    let routed = native_contract::Host::route(&host, &caller(), request.clone())
        .await
        .unwrap();
    assert_eq!(routed.account_id, "pool-b");
    assert_eq!(
        host.collection_override.as_ref().unwrap().account_ids,
        vec!["pool-a".to_string(), "pool-b".to_string()]
    );

    // 2) Only remaining pool member is frozen: returns explicit 503 no_available_account.
    host.collection_override.as_mut().unwrap().account_ids = vec!["pool-a".to_string()];
    let Err(error) = native_contract::Host::route(&host, &caller(), request.clone()).await else {
        panic!("expected frozen-only pool member to return an error");
    };
    assert_eq!(error.status, 503);
    assert_eq!(error.code, "no_available_account");
    let expected_zh =
        crate::modules::i18n::translate("zh-CN", "codex.freeze.noAvailableAccount", &[]);
    assert!(expected_zh.contains("暂无可用账号"), "unexpected zh-CN text: {expected_zh}");
    let lang = crate::modules::config::get_user_config().language;
    assert_eq!(
        error.message,
        crate::modules::i18n::translate(&lang, "codex.freeze.noAvailableAccount", &[])
    );

    // 3) Frozen-only pool member excluded for the requested model must NOT report the freeze error.
    let frozen_msg =
        crate::modules::i18n::translate(&lang, "codex.freeze.noAvailableAccount", &[]);
    host.collection_override
        .as_mut()
        .unwrap()
        .account_model_rules = vec![CodexLocalAccessAccountModelRule {
        account_id: "pool-a".into(),
        excluded_models: vec![request.model.clone()],
    }];
    let Err(incompatible_only) =
        native_contract::Host::route(&host, &caller(), request.clone()).await
    else {
        panic!("expected excluded frozen-only pool member to return an error");
    };
    assert_eq!(incompatible_only.status, 503);
    assert_eq!(incompatible_only.code, "no_available_account");
    assert_ne!(incompatible_only.message, frozen_msg);
    assert_eq!(
        incompatible_only.message,
        "No compatible account is available for this model"
    );

    // 4) Mixed pool (frozen OAuth excluded for model + unfrozen API key lacking model) must NOT report the freeze error.
    host.collection_override.as_mut().unwrap().account_ids =
        vec!["pool-a".to_string(), "pool-b".to_string()];
    host.account_overrides
        .get_mut("pool-b")
        .unwrap()
        .api_model_catalog = vec!["other-fixture-model".into()];
    let Err(incompatible_mixed) =
        native_contract::Host::route(&host, &caller(), request.clone()).await
    else {
        panic!("expected mixed incompatible pool to return an error");
    };
    assert_eq!(incompatible_mixed.status, 503);
    assert_eq!(incompatible_mixed.code, "no_available_account");
    assert_ne!(incompatible_mixed.message, frozen_msg);
    assert_eq!(
        incompatible_mixed.message,
        "No compatible account is available for this model"
    );

    // 5) Unfreezing restores dispatch with original pool membership.
    host.collection_override.as_mut().unwrap().account_ids = vec!["pool-a".to_string()];
    host.collection_override
        .as_mut()
        .unwrap()
        .account_model_rules
        .clear();
    host.account_overrides.get_mut("pool-a").unwrap().frozen = false;
    let restored = native_contract::Host::route(&host, &caller(), request)
        .await
        .unwrap();
    assert_eq!(restored.account_id, "pool-a");
}

#[path = "codex_pool_quota_floor_tests.rs"]
mod floor_tests;
