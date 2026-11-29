// Included in native_host_tests; exercises policy without writing request logs.

fn native_cooldown_report(status: u16, error: &str) -> native_contract::RequestReport {
    native_contract::RequestReport {
        peer_ip: None,
        transient_rate_limit: false,
        official_access_fingerprint: None,
        official_authorization_revision: None,
        official_registration_id: None,
        official_fallback_registration_id: None,
        official_fallback_authorization_revision: None,
        official_authorization_error: None,
        operation: "text",
        diagnostics: None,
        caller: native_test_caller("fixture-key-id"),
        account_id: "pool-a".into(),
        requested_model: "fixture-model".into(),
        upstream_model: "fixture-model".into(),
        status,
        success: false,
        elapsed: Duration::ZERO,
        usage: None,
        input_text_characters: None,
        error: Some(error.into()),
        error_message: None,
        credential_scope: false,
        retry_after: None,
        requested_service_tier: None,
        response_service_tier: None,
        reasoning_effort: None,
    }
}

#[test]
fn native_connection_failures_do_not_cool_accounts_or_shorten_existing_cooldown() {
    let host = NativeHostBridge::default();
    let codes = [
        (503, "account_cooling"),
        (502, "upstream_unavailable"),
        (502, "upstream_stream_error"),
        (502, "upstream_websocket_lost"),
        (502, "incomplete_upstream_stream"),
        (504, "upstream_connect_timeout"),
        (504, "upstream_idle_timeout"),
        (504, "upstream_total_timeout"),
        (504, "upstream_timeout"),
        (502, "websocket_connect_failed"),
        (504, "websocket_connect_timeout"),
        (504, "websocket_initial_timeout"),
        (502, "websocket_send_failed"),
        (504, "websocket_send_timeout"),
        (502, "realtime_upstream_disconnected"),
        (503, "service_stopping"),
        (503, "blocking_capacity_timeout"),
        (500, "identity_store_unavailable"),
        (504, "request_policy_timeout"),
        (504, "image_routing_timeout"),
    ];
    for (status, code) in codes {
        host.record_failure_cooldown(&native_cooldown_report(status, code));
    }
    let mut request_fault = native_cooldown_report(502, "upstream_error");
    request_fault.error_message = Some("Request contains an invalid argument.".into());
    request_fault.diagnostics = Some(native_api::diagnostics::DiagnosticContext {
        upstream_request_scoped: true,
        ..Default::default()
    });
    host.record_failure_cooldown(&request_fault);
    assert!(host.cooldowns.lock().unwrap().is_empty());

    let until = Instant::now() + Duration::from_secs(3600);
    host.cooldowns.lock().unwrap().insert(
        native_cooldown_key("pool-a", "fixture-model", false),
        NativeCooldown {
            non_quota_failures: 0,
            recorded_at: Instant::now(),
            until,
            quota: true,
            backoff_level: 1,
            reason: "quota",
        },
    );
    for (status, code) in codes {
        host.record_failure_cooldown(&native_cooldown_report(status, code));
    }
    assert_eq!(
        host.cooldowns.lock().unwrap()[&native_cooldown_key("pool-a", "fixture-model", false)]
            .until,
        until
    );
}

#[test]
fn native_actual_upstream_failures_keep_auth_quota_and_server_cooldowns() {
    for (status, code, mandatory) in [
        (401, "upstream_http_401", false),
        (401, "upstream_stream_error", false),
        (403, "upstream_http_403", false),
        (429, "upstream_http_429", true),
        (500, "upstream_http_500", false),
        (502, "upstream_http_502", false),
        (503, "upstream_http_503", false),
        (504, "websocket_upstream_rejected", false),
        (503, "image_upstream_error", false),
        (503, "realtime_upstream_error", false),
        (503, "server_error", false),
        (503, "server_is_overloaded", false),
    ] {
        let host = NativeHostBridge::default();
        let before = Instant::now();
        host.record_failure_cooldown(&native_cooldown_report(status, code));
        let cooldowns = host.cooldowns.lock().unwrap();
        let state = &cooldowns[&native_cooldown_key("pool-a", "fixture-model", false)];
        let (until, actual_mandatory) = (state.until, state.quota);
        assert_eq!(actual_mandatory, mandatory, "{code}");
        assert!(
            until
                >= before
                    + Duration::from_secs(match status {
                        401 | 403 => 60,
                        429 => 1,
                        _ => 3,
                    })
        );
    }
    let host = NativeHostBridge::default();
    let mut report = native_cooldown_report(503, "upstream_http_503");
    report.retry_after = Some(Duration::from_secs(123));
    let before = Instant::now();
    host.record_failure_cooldown(&report);
    let cooldowns = host.cooldowns.lock().unwrap();
    assert!(
        cooldowns[&native_cooldown_key("pool-a", "fixture-model", false)].until
            >= before + Duration::from_secs(3)
    );
    assert!(!cooldowns[&native_cooldown_key("pool-a", "fixture-model", false)].quota);
}

#[tokio::test]
async fn native_cloudflare_challenge_cools_briefly_without_marking_credentials_invalid() {
    let host = NativeHostBridge::default();
    let before = Instant::now();
    native_contract::Host::route_failed_with_context(
        &host,
        "pool-a",
        "fixture-model",
        403,
        None,
        false,
        Some("cloudflare challenge"),
    )
    .await;
    let key = native_cooldown_key("pool-a", "fixture-model", false);
    let until = host.cooldowns.lock().unwrap()[&key].until;
    assert!(until >= before + Duration::from_secs(5));
    assert!(until < before + Duration::from_secs(6));
    let mut report = native_cooldown_report(403, "upstream_http_error");
    report.error_message = Some("cloudflare challenge".into());
    host.record_failure_cooldown(&report);
    let states = host.cooldowns.lock().unwrap();
    assert_eq!(states[&key].until, until);
    assert!(native_cooldown_wait(&states, "pool-a", "fixture-model", true, before).is_none());
    assert!(native_cooldown_wait(&states, "pool-a", "another-model", false, before).is_none());
}

#[test]
fn native_unrouted_and_successful_reports_do_not_cool_accounts() {
    let host = NativeHostBridge::default();
    let mut report = native_cooldown_report(503, "no_available_account");
    report.account_id.clear();
    host.record_failure_cooldown(&report);
    let mut report = native_cooldown_report(200, "unused");
    report.success = true;
    host.record_failure_cooldown(&report);
    host.record_failure_cooldown(&native_cooldown_report(409, "continuation_owner_mismatch"));
    assert!(host.cooldowns.lock().unwrap().is_empty());
}

#[test]
fn native_cooldown_models_are_independent_but_confirmed_credentials_cover_all_models() {
    let host = NativeHostBridge::default();
    host.record_failure_cooldown(&native_cooldown_report(503, "upstream_http_503"));
    let now = Instant::now();
    assert!(native_cooldown_wait(
        &host.cooldowns.lock().unwrap(),
        "pool-a",
        "fixture-model",
        false,
        now
    )
    .is_some());
    assert!(native_cooldown_wait(
        &host.cooldowns.lock().unwrap(),
        "pool-a",
        "other-model",
        false,
        now
    )
    .is_none());
    let mut report = native_cooldown_report(429, "usage_limit_reached");
    report.credential_scope = true;
    report.retry_after = Some(Duration::from_secs(15));
    host.record_failure_cooldown(&report);
    assert!(native_cooldown_wait(
        &host.cooldowns.lock().unwrap(),
        "pool-a",
        "other-model",
        true,
        now
    )
    .is_none());
    assert!(native_cooldown_wait(
        &host.cooldowns.lock().unwrap(),
        "pool-b",
        "other-model",
        false,
        now
    )
    .is_none());
}

#[test]
fn native_quota_backoff_escalates_once_per_window_and_hints_never_shorten_it() {
    let mut states = HashMap::new();
    let now = Instant::now();
    let key = native_cooldown_key("a", "model", false);
    native_upsert_cooldown(&mut states, "a", "model", 429, None, false, now);
    assert_eq!(states[&key].until, now + Duration::from_secs(1));
    assert_eq!(states[&key].backoff_level, 1);
    native_upsert_cooldown(
        &mut states,
        "a",
        "model",
        429,
        None,
        false,
        now + Duration::from_millis(100),
    );
    assert_eq!(states[&key].until, now + Duration::from_secs(1));
    assert_eq!(states[&key].backoff_level, 1);
    native_upsert_cooldown(
        &mut states,
        "a",
        "model",
        429,
        None,
        false,
        now + Duration::from_secs(2),
    );
    assert_eq!(states[&key].until, now + Duration::from_secs(4));
    assert_eq!(states[&key].backoff_level, 2);
    native_upsert_cooldown(
        &mut states,
        "a",
        "model",
        429,
        Some(Duration::ZERO),
        false,
        now + Duration::from_secs(3),
    );
    assert_eq!(states[&key].until, now + Duration::from_secs(13));
    native_upsert_cooldown(
        &mut states,
        "a",
        "model",
        503,
        None,
        false,
        now + Duration::from_secs(4),
    );
    assert!(states[&key].quota);
    assert!(states[&key].until >= now + Duration::from_secs(13));
}

#[tokio::test]
async fn native_quota_cooldown_wait_is_scoped_and_initial_selection_waits_only_within_limit() {
    let mut host = native_test_routing_host();
    let collection = host.collection_override.as_mut().unwrap();
    collection.max_retry_interval_ms = 200;
    collection.max_account_concurrency = 0;
    let until = Instant::now() + Duration::from_millis(60);
    for account in ["pool-a", "pool-b"] {
        host.cooldowns.lock().unwrap().insert(
            native_cooldown_key(account, "gpt-fixture", false),
            NativeCooldown {
                non_quota_failures: 0,
                recorded_at: Instant::now(),
                until,
                quota: true,
                backoff_level: 0,
                reason: NATIVE_CONFIRMED_QUOTA,
            },
        );
    }
    let caller = native_test_caller(NATIVE_PRIMARY_CALLER);
    let mut request = native_test_route_request("cooldown-root");
    request.preferred_account_id = Some("pool-a".into());
    assert!(
        native_retry_cooldown_wait(&host, &caller, request.clone(), Duration::from_millis(1))
            .await
            .unwrap()
            .is_none()
    );
    let start = Instant::now();
    let selected = native_select_route(&host, &caller, request).await.unwrap();
    assert_eq!(selected.account_id, "pool-a");
    assert!(start.elapsed() >= Duration::from_millis(30));
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[tokio::test]
async fn native_quota_cooldown_wait_can_be_cancelled_without_holding_selection_or_state_locks() {
    let mut host = native_test_routing_host();
    host.collection_override
        .as_mut()
        .unwrap()
        .max_retry_interval_ms = 1000;
    host.cooldowns.lock().unwrap().insert(
        native_cooldown_key("pool-a", "gpt-fixture", false),
        NativeCooldown {
            non_quota_failures: 0,
            recorded_at: Instant::now(),
            until: Instant::now() + Duration::from_millis(500),
            quota: true,
            backoff_level: 0,
            reason: NATIVE_CONFIRMED_QUOTA,
        },
    );
    let caller = native_test_caller(NATIVE_PRIMARY_CALLER);
    let mut request = native_test_route_request("cancel-wait");
    request.preferred_account_id = Some("pool-a".into());
    assert!(tokio::time::timeout(
        Duration::from_millis(20),
        native_select_route(&host, &caller, request)
    )
    .await
    .is_err());
    assert!(host.cooldowns.try_lock().is_ok());
    let selected = native_select_route(&host, &caller, native_test_route_request("other-session"))
        .await
        .unwrap();
    assert_eq!(selected.account_id, "pool-b");
}

#[test]
fn disabling_cooling_clears_errors_without_clearing_account_quota_data() {
    let host = native_test_routing_host();
    let quota_before = host.account_overrides.clone();
    for status in [401, 403, 404, 429, 503] {
        host.record_failure_cooldown(&native_cooldown_report(status, "upstream_http_error"));
    }
    assert!(!host.cooldowns.lock().unwrap().is_empty());
    native_contract::Host::set_cooling_disabled(&host, true);
    assert!(host.cooldowns.lock().unwrap().is_empty());
    host.record_failure_cooldown(&native_cooldown_report(429, "usage_limit_reached"));
    assert!(host.cooldowns.lock().unwrap().is_empty());
    native_contract::Host::set_cooling_disabled(&host, false);
    assert!(host.cooldowns.lock().unwrap().is_empty());
    assert_eq!(
        serde_json::to_value(&host.account_overrides).unwrap(),
        serde_json::to_value(&quota_before).unwrap()
    );
    host.record_failure_cooldown(&native_cooldown_report(429, "usage_limit_reached"));
    assert!(!host.cooldowns.lock().unwrap().is_empty());
}

#[test]
fn a_generic_404_does_not_cool_the_only_model_route() {
    let host = NativeHostBridge::default();
    let mut report = native_cooldown_report(404, "upstream_http_404");
    report.error_message = Some("Not Found".into());
    host.record_failure_cooldown(&report);
    assert!(native_cooldown_wait(
        &host.cooldowns.lock().unwrap(),
        "pool-a",
        "fixture-model",
        false,
        Instant::now(),
    )
    .is_none());

    report.error = Some("model_not_found".into());
    host.record_failure_cooldown(&report);
    let states = host.cooldowns.lock().unwrap();
    assert_eq!(
        states[&native_cooldown_key("pool-a", "fixture-model", false)].reason,
        "model_not_available"
    );
    assert!(native_cooldown_wait(&states, "pool-a", "another-model", false, Instant::now()).is_none());
}

#[test]
fn model_errors_cool_only_the_model_and_parameters_do_not_cool() {
    let host = NativeHostBridge::default();
    let mut report = native_cooldown_report(400, "upstream_model_unavailable");
    report.error_message = Some("Requested model is not supported".into());
    let before = Instant::now();
    host.record_failure_cooldown(&report);
    let states = host.cooldowns.lock().unwrap();
    assert!(
        states[&native_cooldown_key("pool-a", "fixture-model", false)].until
            >= before + Duration::from_secs(120)
    );
    assert!(native_cooldown_wait(&states, "pool-a", "another-model", false, before).is_none());
    drop(states);
    let host = NativeHostBridge::default();
    report.error = Some("upstream_http_error".into());
    report.error_message = Some("invalid parameter".into());
    host.record_failure_cooldown(&report);
    assert!(host.cooldowns.lock().unwrap().is_empty());
    report.error_message = Some("unsupported model".into());
    host.record_failure_cooldown(&report);
    assert!(
        host.cooldowns.lock().unwrap().is_empty(),
        "ambiguous text must not override the original error classification"
    );
}

#[test]
fn transient_admission_cools_only_the_model_without_quota_or_backoff() {
    let now=Instant::now(); let mut states=HashMap::new();
    native_upsert_transient_rate_limit(&mut states,"a","m",Some(Duration::from_millis(200)),now);
    let state=&states[&native_cooldown_key("a","m",false)];
    assert_eq!(state.until,now+Duration::from_millis(200)); assert!(!state.quota); assert_eq!(state.backoff_level,0);
    assert!(native_cooldown_wait(&states,"a","other",false,now).is_none());
    native_upsert_transient_rate_limit(&mut states,"a","m",None,now);
    assert_eq!(states[&native_cooldown_key("a","m",false)].until,now+Duration::from_secs(1));
    let quota_until=now+Duration::from_secs(3600);
    states.insert(native_cooldown_key("a","m",false),NativeCooldown{non_quota_failures:0,recorded_at:now,until:quota_until,quota:true,backoff_level:3,reason:"quota"});
    native_upsert_transient_rate_limit(&mut states,"a","m",Some(Duration::from_secs(2)),now);
    assert_eq!(states[&native_cooldown_key("a","m",false)].until,quota_until);
    assert!(states[&native_cooldown_key("a","m",false)].quota);
    let host=NativeHostBridge::default(); let mut report=native_cooldown_report(429,"turn_rate_limit_exceeded");
    report.transient_rate_limit=true; report.retry_after=Some(Duration::from_millis(200));
    host.record_failure_cooldown(&report);
    assert!(!host.cooldowns.lock().unwrap()[&native_cooldown_key("pool-a","fixture-model",false)].quota);
}

async fn native_test_wait_for_account_queue<F: std::future::Future + Unpin>(
    host: &NativeHostBridge,
    queued: &mut F,
) {
    tokio::select! {
        _ = queued => panic!("route completed before entering the concurrency queue"),
        result = tokio::time::timeout(Duration::from_secs(2), async {
            while host.account_waiters.load(Ordering::Acquire) == 0 {
                tokio::task::yield_now().await;
            }
        }) => result.expect("route did not enter the concurrency queue"),
    }
}

#[tokio::test]
async fn native_queued_affinity_rechecks_cooling_without_blocking_legal_routes() {
    let _env = crate::modules::test_support::env_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    for (case, model, disabled, confirmed_quota, expired, expected) in [
        (
            "model cooling",
            "gpt-fixture",
            false,
            false,
            false,
            "pool-b",
        ),
        (
            "quota with cooling disabled",
            "",
            true,
            true,
            false,
            "pool-b",
        ),
        (
            "other model",
            "different-model",
            false,
            false,
            false,
            "pool-a",
        ),
        ("expired", "gpt-fixture", false, false, true, "pool-a"),
        (
            "cooling disabled",
            "gpt-fixture",
            true,
            false,
            false,
            "pool-a",
        ),
    ] {
        let mut host = native_test_routing_host();
        let collection = host.collection_override.as_mut().unwrap();
        collection.account_concurrency_wait_ms = 1_000;
        collection.max_retry_interval_ms = 0;
        collection.disable_cooling = disabled;
        // Admission must check the mapped upstream model, not the public alias.
        collection.model_aliases = vec![serde_json::from_value(json!({
            "alias": "public-model", "sourceModel": "gpt-fixture"
        }))
        .unwrap()];
        native_contract::Host::set_cooling_disabled(&host, disabled);
        let caller = native_test_caller(NATIVE_PRIMARY_CALLER);
        let mut request = native_test_route_request("queued-affinity");
        request.model = "public-model".into();
        let busy = native_select_route(&host, &caller, request.clone())
            .await
            .unwrap();
        assert_eq!(busy.account_id, "pool-a", "{case}");
        let collection = host.collection().await.unwrap();
        let (_, mut busy_b) = native_acquire_account_permit(
            &host, &collection, &[host.account_overrides["pool-b"].clone()], true,
        ).await.unwrap();
        let mut queued = Box::pin(native_select_route(&host, &caller, request));
        native_test_wait_for_account_queue(&host, &mut queued).await;
        assert_eq!(host.account_waiters.load(Ordering::Acquire), 1, "{case}");
        {
            let now = Instant::now();
            let mut states = host.cooldowns.lock().unwrap();
            if confirmed_quota {
                native_mark_quota_exhausted(
                    &mut states,
                    "pool-a",
                    Some(Duration::from_secs(60)),
                    now,
                );
            } else {
                native_upsert_cooldown(&mut states, "pool-a", model, 503, None, false, now);
                if expired {
                    states
                        .get_mut(&native_cooldown_key("pool-a", model, false))
                        .unwrap()
                        .until = now;
                }
            }
        }
        drop(busy);
        if expected == "pool-b" {
            assert!(futures_util::poll!(&mut queued).is_pending());
            assert!(host.gates.lock().unwrap().get("pool-a:1")
                .is_none_or(|gate| gate.available_permits() == 1));
            drop(busy_b.take());
        }
        let selected = tokio::time::timeout(Duration::from_millis(500), queued)
            .await
            .expect(case)
            .expect(case);
        assert_eq!(selected.account_id, expected, "{case}");
        assert_eq!(host.account_waiters.load(Ordering::Acquire), 0, "{case}");
        drop((selected, busy_b));
        assert!(
            host.gates
                .lock()
                .unwrap()
                .values()
                .all(|gate| gate.available_permits() == 1),
            "{case}"
        );
    }
}

#[tokio::test]
async fn native_queued_pool_skips_newly_cooled_candidate_and_waits_for_backup() {
    let _env = crate::modules::test_support::env_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut host = native_test_routing_host();
    let collection = host.collection_override.as_mut().unwrap();
    collection.session_affinity = false;
    collection.account_concurrency_wait_ms = 1_000;
    collection.max_retry_interval_ms = 0;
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
    let caller = native_test_caller(NATIVE_PRIMARY_CALLER);
    let mut queued = Box::pin(native_select_route(
        &host,
        &caller,
        native_test_route_request("queued-pool"),
    ));
    native_test_wait_for_account_queue(&host, &mut queued).await;
    native_upsert_cooldown(
        &mut host.cooldowns.lock().unwrap(),
        "pool-a",
        "gpt-fixture",
        503,
        None,
        false,
        Instant::now(),
    );
    drop(busy_a);
    // Only A has a free slot, but it has become ineligible while queued.
    tokio::select! {
        _ = &mut queued => panic!("newly cooled A must not be selected"),
        result = tokio::time::timeout(Duration::from_secs(2), async {
            while host.gates.lock().unwrap().get("pool-a:1")
                .is_some_and(|gate| gate.available_permits() != 1)
                || host.account_waiters.load(Ordering::Acquire) != 1
            {
                tokio::task::yield_now().await;
            }
        }) => result.expect("cooled slot was not released before waiting for B"),
    }
    drop(busy_b);
    let selected = tokio::time::timeout(Duration::from_millis(500), queued)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(selected.account_id, "pool-b");
    drop(selected);
    assert_eq!(host.account_waiters.load(Ordering::Acquire), 0);
    assert!(host
        .gates
        .lock()
        .unwrap()
        .values()
        .all(|gate| gate.available_permits() == 1));
}

#[tokio::test]
async fn native_queued_cooling_admits_soft_candidates_and_rejects_confirmed_quota() {
    let _env = crate::modules::test_support::env_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    for (pinned, rebuild_available, all_cooling) in [
        (false, false, false),
        (false, false, true),
        (true, false, false),
        (true, true, false),
    ] {
        let mut host = native_test_routing_host();
        let collection = host.collection_override.as_mut().unwrap();
        collection.account_concurrency_wait_ms = 1_000;
        collection.max_retry_interval_ms = if rebuild_available { 120_000 } else { 0 };
        if !pinned && !all_cooling {
            collection.account_ids = vec!["pool-a".into()];
        }
        let caller = native_test_caller(NATIVE_PRIMARY_CALLER);
        let mut request = native_test_route_request("queued-owner");
        if pinned {
            request.preferred_account_id = Some("pool-a".into());
        }
        let busy = native_select_route(&host, &caller, request.clone())
            .await
            .unwrap();
        let busy_b = if all_cooling {
            let collection = host.collection().await.unwrap();
            native_acquire_account_permit(
                &host, &collection, &[host.account_overrides["pool-b"].clone()], true,
            )
            .await
            .unwrap()
            .1
        } else {
            None
        };
        let mut queued = Box::pin(native_select_route_with_owner_wait(
            &host,
            &caller,
            request,
            rebuild_available,
        ));
        native_test_wait_for_account_queue(&host, &mut queued).await;
        if rebuild_available {
            native_mark_quota_exhausted(
                &mut host.cooldowns.lock().unwrap(),
                "pool-a",
                Some(Duration::from_secs(60)),
                Instant::now(),
            );
        } else {
            native_upsert_cooldown(
                &mut host.cooldowns.lock().unwrap(),
                "pool-a",
                "gpt-fixture",
                503,
                None,
                false,
                Instant::now(),
            );
        }
        if all_cooling {
            native_upsert_cooldown(
                &mut host.cooldowns.lock().unwrap(),
                "pool-b",
                "gpt-fixture",
                503,
                None,
                false,
                Instant::now(),
            );
        }
        drop(busy);
        let result = tokio::time::timeout(Duration::from_millis(500), queued)
            .await
            .unwrap();
        if rebuild_available {
            let error = result.err().expect("confirmed quota must block the owner");
            assert_eq!((error.status, error.code), (503, "account_cooling"));
            assert!(error.retry_after.is_none());
        } else {
            let route = result.unwrap();
            assert_eq!(route.account_id, "pool-a");
            drop(route);
        }
        drop(busy_b);
        assert_eq!(host.account_waiters.load(Ordering::Acquire), 0);
        assert!(host
            .gates
            .lock()
            .unwrap()
            .values()
            .all(|gate| gate.available_permits() == 1));
    }
}

#[tokio::test]
async fn native_queued_route_reuses_deferred_candidates_after_health_changes() {
    for hard_quota in [false, true] {
        let mut host = native_test_routing_host();
        host.collection_override.as_mut().unwrap().account_concurrency_wait_ms = 1_000;
        let caller = native_test_caller(NATIVE_PRIMARY_CALLER);
        let request = native_test_route_request("deferred-backup");
        let backup_key = native_cooldown_key("pool-b", &request.model, false);
        native_upsert_cooldown(
            &mut host.cooldowns.lock().unwrap(),
            "pool-b",
            &request.model,
            404,
            None,
            false,
            Instant::now(),
        );
        let busy = native_select_route(&host, &caller, request.clone()).await.unwrap();
        assert_eq!(busy.account_id, "pool-a");
        let mut queued = Box::pin(native_select_route(&host, &caller, request.clone()));
        native_test_wait_for_account_queue(&host, &mut queued).await;
        {
            let now = Instant::now();
            let mut states = host.cooldowns.lock().unwrap();
            if hard_quota {
                native_mark_quota_exhausted(&mut states, "pool-a", None, now);
            } else {
                states.get_mut(&backup_key).unwrap().until = now;
                native_upsert_cooldown(&mut states, "pool-a", &request.model, 503, None, false, now);
            }
        }
        drop(busy);
        let route = tokio::time::timeout(Duration::from_millis(500), queued)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(route.account_id, "pool-b", "hard quota: {hard_quota}");
    }
}

#[tokio::test]
async fn native_queued_cooling_keeps_the_remaining_concurrency_wait_budget() {
    let _env = crate::modules::test_support::env_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut host = native_test_routing_host();
    let collection = host.collection_override.as_mut().unwrap();
    collection.account_concurrency_wait_ms = 1_000;
    collection.max_retry_interval_ms = 0;
    let caller = native_test_caller(NATIVE_PRIMARY_CALLER);
    let request = native_test_route_request("queued-budget");
    let busy_a = native_select_route(&host, &caller, request.clone())
        .await
        .unwrap();
    let collection = host.collection().await.unwrap();
    let backup = host.account_overrides["pool-b"].clone();
    let (_, busy_b) = native_acquire_account_permit(&host, &collection, &[backup], true)
        .await
        .unwrap();
    let mut queued = Box::pin(native_select_route(&host, &caller, request));
    native_test_wait_for_account_queue(&host, &mut queued).await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    native_upsert_cooldown(
        &mut host.cooldowns.lock().unwrap(),
        "pool-a",
        "gpt-fixture",
        503,
        None,
        false,
        Instant::now(),
    );
    drop(busy_a);
    // B stays busy. Reusing a fresh one-second wait would exceed this bound.
    let error = tokio::time::timeout(Duration::from_millis(600), queued)
        .await
        .expect("switching candidates restarted the wait budget")
        .err()
        .expect("busy backup must not be selected");
    assert_eq!(error.code, "account_busy");
    assert_eq!(host.account_waiters.load(Ordering::Acquire), 0);
    assert!(host
        .gates
        .lock()
        .unwrap()
        .get("pool-a:1")
        .is_none_or(|gate| gate.available_permits() == 1));
    drop(busy_b);
    assert!(host
        .gates
        .lock()
        .unwrap()
        .values()
        .all(|gate| gate.available_permits() == 1));
}

#[test]
fn native_quota_refresh_clears_only_earlier_quota_cooldowns_for_this_account() {
    let old = Instant::now();
    let query = old + Duration::from_secs(1);
    let newer = query + Duration::from_secs(1);
    let mut states = HashMap::new();
    native_mark_quota_exhausted(&mut states, "a", Some(Duration::from_secs(7200)), old);
    native_upsert_cooldown(&mut states, "a", "old-quota", 429, None, false, old);
    native_upsert_cooldown(&mut states, "a", "overload", 503, None, false, old);
    native_upsert_cooldown(&mut states, "a", "new-quota", 429, None, false, newer);
    native_mark_quota_exhausted(&mut states, "b", Some(Duration::from_secs(7200)), old);
    assert!(native_clear_quota_cooldowns(&mut states, "a", query, true, false));
    assert!(!states.contains_key(&native_cooldown_key("a", "", true)));
    assert!(!states.contains_key(&native_cooldown_key("a", "old-quota", false)));
    assert!(states.contains_key(&native_cooldown_key("a", "new-quota", false)));
    assert!(states.contains_key(&native_cooldown_key("a", "overload", false)));
    assert!(states.contains_key(&native_cooldown_key("b", "", true)));
    // An account-wide rejection received during the GET also wins.
    native_mark_quota_exhausted(&mut states, "b", None, newer);
    assert!(!native_clear_quota_cooldowns(&mut states, "b", query, true, false));
}

#[test]
fn native_reserve_refresh_and_credential_errors_keep_their_own_scopes() {
    let now = Instant::now();
    let query_started = now + Duration::from_secs(1);
    let reserve = native_oauth_quota_key("a", "gpt-reserve");
    let included = native_oauth_quota_key("a", "gpt-5.6-luna");
    let mut states = HashMap::new();
    native_mark_quota_exhausted_at_key(&mut states, reserve.clone(), Some(Duration::from_secs(90)), now);
    native_mark_quota_exhausted_at_key(&mut states, included.clone(), Some(Duration::from_secs(300)), now);
    assert!(native_clear_quota_cooldowns(&mut states, "a", query_started, false, true));
    assert!(!states.contains_key(&reserve));
    assert!(states.contains_key(&included));
    native_mark_quota_exhausted_at_key(&mut states, reserve.clone(), Some(Duration::from_secs(90)), query_started);
    assert!(native_clear_quota_cooldowns(&mut states, "a", query_started, true, false));
    assert!(states.contains_key(&reserve));
    assert!(!native_clear_quota_cooldowns(&mut states, "a", query_started, false, true));
    assert!(!states.contains_key(&included));

    native_upsert_cooldown(&mut states, "a", "gpt-5.6-luna", 401, None, true, query_started);
    let credential_wait = Some(Duration::from_secs(60));
    assert_eq!(
        native_cooldown_waits(&states, "a", "gpt-reserve", false, query_started),
        (Some(Duration::from_secs(90)), credential_wait)
    );
    assert_eq!(
        native_cooldown_waits(&states, "a", "gpt-5.6-luna", false, query_started),
        (None, credential_wait)
    );
}

#[test]
fn native_reserve_confirmed_quota_report_does_not_add_a_credential_cooldown() {
    let host = NativeHostBridge::default();
    let now = Instant::now();
    native_mark_quota_exhausted_at_key(&mut host.cooldowns.lock().unwrap(),
        native_oauth_quota_key("pool-a", "gpt-reserve"), Some(Duration::from_secs(60)), now);
    let mut report = native_cooldown_report(429, "usage_limit_reached");
    report.upstream_model = "gpt-reserve".into();
    report.diagnostics = Some(native_api::diagnostics::DiagnosticContext {
        attempts: vec![native_api::diagnostics::DiagnosticAttempt {
            account_id: "pool-a".into(), confirmed_quota_cooldown_recorded: true, ..Default::default()
        }],
        ..Default::default()
    });
    host.record_failure_cooldown(&report);
    let states = host.cooldowns.lock().unwrap();
    assert!(native_cooldown_wait(&states, "pool-a", "gpt-5.6-luna", false, now).is_none());
    assert_eq!(native_cooldown_wait(&states, "pool-a", "gpt-reserve", false, now), Some(Duration::from_secs(60)));
}

#[test]
fn native_quota_refresh_requires_positive_authoritative_allowance() {
    let now = 100;
    let started = Instant::now();
    let mut quota = CodexQuota {
        hourly_percentage: 80,
        hourly_window_present: Some(true),
        hourly_reset_time: Some(200),
        weekly_window_present: Some(false),
        raw_data: Some(serde_json::json!({"rate_limit":{"primary_window":{"used_percent":20},"secondary_window":null}})),
        hourly_window_minutes: Some(300),
        weekly_percentage: 0,
        weekly_window_minutes: None,
        weekly_reset_time: None,
        reset_credits_available: None,
        reset_credits: vec![],
        reset_credits_next_expires_at: None,
    };
    assert!(quota_refresh_confirms_usable_allowance(&quota, started, now));
    quota.raw_data.as_mut().unwrap()["rate_limit"].as_object_mut().unwrap().remove("secondary_window");
    assert!(!quota_refresh_confirms_usable_allowance(&quota, started, now));
    quota.raw_data.as_mut().unwrap()["rate_limit"]["secondary_window"] = serde_json::Value::Null;
    quota.hourly_reset_time = Some(now);
    assert!(!quota_refresh_confirms_usable_allowance(&quota, started, now));
    quota.hourly_reset_time = Some(200);
    quota.raw_data.as_mut().unwrap()["rate_limit"]["primary_window"]["used_percent"] = serde_json::json!(100);
    assert!(!quota_refresh_confirms_usable_allowance(&quota, started, now));
}

#[test]
fn native_server_failure_streak_spans_models_and_preserves_quota() {
    let mut states = HashMap::new();
    let start = Instant::now();
    for (attempt, (model, status)) in [("m1", 503), ("m2", 502), ("m1", 504)].into_iter().enumerate() {
        let now = start + Duration::from_secs(attempt as u64 * 61);
        native_upsert_cooldown(&mut states, "a", model, status, None, false, now);
        assert_eq!(states[&native_upstream_failure_key("a")].non_quota_failures, (attempt + 1) as u8);
        assert_eq!(
            native_cooldown_wait(&states, "a", "healthy-model", false, now),
            (attempt == 2).then_some(Duration::from_secs(15)),
        );
        assert!(native_cooldown_wait(&states, "b", model, false, now).is_none());
    }
    let now = start + Duration::from_secs(124);
    native_mark_quota_exhausted(&mut states, "a", Some(Duration::from_secs(3600)), now);
    assert_eq!(states[&native_upstream_failure_key("a")].non_quota_failures, 0);
    assert_eq!(native_cooldown_wait(&states, "a", "m1", false, now), Some(Duration::from_secs(3600)));
    assert!(native_clear_quota_cooldowns(&mut states, "a", now + Duration::from_secs(1), true, false));
    assert_eq!(native_cooldown_wait(&states, "a", "healthy-model", false, now), Some(Duration::from_secs(13)));
    assert!(native_cooldown_wait(&states, "a", "healthy-model", false, now + Duration::from_secs(13)).is_none());
}

#[test]
fn native_soft_cooldown_backoff_has_short_caps() {
    let mut states = HashMap::new();
    let now = Instant::now();
    let key = native_cooldown_key("a", "model", false);
    for (attempt, (status, seconds)) in [(408, 3), (500, 8), (503, 15), (504, 30), (502, 30)]
        .into_iter()
        .enumerate()
    {
        native_upsert_cooldown(&mut states, "a", "model", status, None, false, now);
        assert_eq!(states[&key].until, now + Duration::from_secs(seconds));
        assert_eq!(usize::from(states[&key].backoff_level), attempt + 1);
    }
    let mut now = now + Duration::from_secs(30);
    for seconds in [5, 10, 20, 40, 80, 120, 120] {
        native_upsert_challenge_cooldown(&mut states, "a", "model", now);
        now += Duration::from_secs(seconds);
        assert_eq!(states[&key].until, now);
    }
}

#[tokio::test]
async fn native_failure_report_counts_each_dispatch_once_and_success_resets_it() {
    let host = NativeHostBridge::default();
    let key = native_upstream_failure_key("pool-a");
    for number in 1..=3 {
        native_contract::Host::route_failed_for_model(&host, "pool-a", "fixture-model", 503, None, false).await;
        let mut report = native_cooldown_report(503, "upstream_http_503");
        report.diagnostics = Some(native_api::diagnostics::DiagnosticContext {
            attempts: vec![native_api::diagnostics::DiagnosticAttempt {
                account_id: "pool-a".into(),
                failure_cooldown_recorded: true,
                ..Default::default()
            }],
            ..Default::default()
        });
        host.record_failure_cooldown(&report);
        let states = host.cooldowns.lock().unwrap();
        assert_eq!(states[&key].non_quota_failures, number);
        assert_eq!(
            states[&native_cooldown_key("pool-a", "fixture-model", false)].backoff_level,
            number
        );
    }
    assert!(host.cooldowns.lock().unwrap()[&key].until >= Instant::now() + Duration::from_secs(14));
    let quota_key = native_cooldown_key("pool-a", "", true);
    {
        let mut states = host.cooldowns.lock().unwrap();
        let now = Instant::now();
        native_mark_quota_exhausted(&mut states, "pool-a", Some(Duration::from_secs(60)), now);
        native_upsert_cooldown(&mut states, "pool-a", "other-model", 503, None, false, now);
        native_upsert_cooldown(&mut states, "pool-b", "other-model", 503, None, false, now);
    }
    let mut success = native_cooldown_report(200, "");
    success.success = true;
    success.upstream_model = "another-model".into();
    host.record_failure_cooldown(&success);
    {
        let states = host.cooldowns.lock().unwrap();
        assert!(states[&quota_key].quota);
        assert!(states.iter().all(|(key, state)| key.account != "pool-a" || state.quota));
        assert!(states.contains_key(&native_cooldown_key("pool-b", "other-model", false)));
    }
    host.record_failure_cooldown(&native_cooldown_report(503, "upstream_http_503"));
    assert_eq!(host.cooldowns.lock().unwrap()[&key].non_quota_failures, 1);
}

#[tokio::test]
async fn native_suspended_pool_member_fails_over_with_legacy_settings_and_keeps_alias_scope() {
    let mut host = native_test_routing_host();
    let mut legacy = serde_json::to_value(host.collection_override.take().unwrap()).unwrap();
    legacy.as_object_mut().unwrap().remove("maxRetryCredentials");
    legacy["modelAliases"] = json!([{"alias": "exclusive-alias", "sourceModel": "exclusive-upstream"}]);
    legacy["customRoutingRules"] = json!([{"accountId": "pool-a", "isPreferred": true}]);
    host.collection_override = Some(serde_json::from_value(legacy).unwrap());
    host.account_overrides.get_mut("pool-a").unwrap().api_model_catalog
        .push("exclusive-upstream".into());
    let caller = native_test_caller(NATIVE_PRIMARY_CALLER);
    let request = native_test_route_request("account-pause");
    let route = native_select_route(&host, &caller, request.clone()).await.unwrap();
    assert_eq!(route.account_id, "pool-a");
    drop(route);
    assert_eq!(native_contract::Host::execution_policy(&host).await.unwrap().credential_retries, 0);

    for model in ["gpt-fixture", "exclusive-upstream", "gpt-fixture"] {
        native_contract::Host::route_failed_for_model(&host, "pool-a", model, 503, None, false).await;
    }

    let route = native_select_route(&host, &caller, request.clone()).await.unwrap();
    assert_eq!(route.account_id, "pool-b");
    drop(route);
    let mut alias = request;
    alias.model = "exclusive-alias".into();
    let route = native_select_route(&host, &caller, alias).await.unwrap();
    assert_eq!(
        (route.account_id.as_str(), route.model.as_str()),
        ("pool-a", "exclusive-upstream")
    );
}

#[tokio::test]
async fn native_pool_fails_open_only_for_compatible_soft_cooled_accounts() {
    let mut host = native_test_routing_host();
    host.collection_override.as_mut().unwrap().max_retry_interval_ms = 0;
    let caller = native_test_caller(NATIVE_PRIMARY_CALLER);
    let request = native_test_route_request("cooling-vs-mismatch");

    let now = Instant::now();
    {
        let mut states = host.cooldowns.lock().unwrap();
        native_upsert_cooldown(&mut states, "pool-a", &request.model, 503, None, false, now);
    }
    let healthy = native_select_route(&host, &caller, request.clone()).await.unwrap();
    assert_eq!(healthy.account_id, "pool-b");
    drop(healthy);

    // With both accounts cooled, use the one that will recover first.
    {
        let mut states = host.cooldowns.lock().unwrap();
        native_upsert_cooldown(&mut states, "pool-b", &request.model, 404, None, false, now);
    }
    let fallback = native_select_route(&host, &caller, request.clone()).await.unwrap();
    assert_eq!(fallback.account_id, "pool-a");
    drop(fallback);

    // A quota-exhausted account cannot replace a soft fallback.
    {
        let mut states = host.cooldowns.lock().unwrap();
        native_mark_quota_exhausted(&mut states, "pool-a", Some(Duration::from_secs(120)), now);
    }
    let mixed = native_select_route(&host, &caller, request.clone()).await.unwrap();
    assert_eq!(mixed.account_id, "pool-b");
    drop(mixed);

    // Truly incompatible models still fail before admission.
    host.cooldowns.lock().unwrap().clear();
    let mut incompatible_request = request.clone();
    incompatible_request.model = "nonexistent-model-for-pool".into();
    let incompatible = native_select_route(&host, &caller, incompatible_request).await.err().unwrap();
    assert_eq!((incompatible.status, incompatible.code), (503, "no_available_account"));
    assert_eq!(incompatible.message, "No compatible account is available for this model");

    // The configured quota reserve still blocks admission.
    let mut reserved_host = native_test_routing_host();
    let mut collection = reserved_host.collection_override.take().unwrap();
    collection.account_ids = vec!["pool-a".into()];
    collection.bound_oauth_account_id = Some("pool-a".into());
    collection.bound_oauth_quota_reserve = Some(CodexLocalAccessQuotaReserve {
        hourly_percent: 20,
        weekly_percent: 20,
        strict: false,
        safety_margin_percent: 3,
    });
    reserved_host.collection_override = Some(collection);
    reserved_host.account_overrides.get_mut("pool-a").unwrap().quota = Some(CodexQuota {
        hourly_percentage: 10,
        hourly_window_minutes: Some(300),
        hourly_window_present: Some(true),
        hourly_reset_time: Some(chrono::Utc::now().timestamp() + 3600),
        weekly_percentage: 10,
        weekly_window_minutes: Some(10080),
        weekly_window_present: Some(true),
        weekly_reset_time: Some(chrono::Utc::now().timestamp() + 86400),
        raw_data: None,
        reset_credits_available: None,
        reset_credits: vec![],
        reset_credits_next_expires_at: None,
    });
    native_upsert_cooldown(
        &mut reserved_host.cooldowns.lock().unwrap(),
        "pool-a",
        &request.model,
        503,
        None,
        false,
        Instant::now(),
    );
    let reserved = native_select_route(&reserved_host, &caller, request).await.err().unwrap();
    assert_eq!((reserved.status, reserved.code), (429, "quota_reserved"));
}
