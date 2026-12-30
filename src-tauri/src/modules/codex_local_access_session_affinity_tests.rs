use super::*;
use native_api::diagnostics::RecordedEffort;

async fn submit(
    fixture: &OwnerQuotaHttp,
    body: &Value,
    status: u16,
) -> (Value, native_contract::RequestReport) {
    let before = fixture.calls.lock().unwrap().len();
    let response = owner_quota_http_request(&fixture.client, &fixture.service, "")
        .json(body)
        .send()
        .await
        .unwrap();
    let result = response.status();
    let response: Value = response.json().await.unwrap();
    assert_eq!(result, status, "{response}");
    assert_eq!(
        fixture.calls.lock().unwrap().len(),
        before + 1,
        "an HTTP 400 must not replay the turn"
    );
    let report = timeout(Duration::from_secs(2), async {
        loop {
            if let Some(report) = fixture.host.reports.lock().unwrap().get(before).cloned() {
                break report;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the final attempt should be recorded");
    assert_eq!(report.status, status);
    (response, report)
}

fn persisted_attempt(report: &native_contract::RequestReport) -> CodexLocalAccessRequestAttempt {
    let context = report.diagnostics.clone().unwrap();
    let detail = native_diagnostic_detail(context, false);
    let id = detail.request_id.clone();
    assert!(detail.payloads.is_empty());
    let db = Connection::open_in_memory().unwrap();
    insert_request_diagnostic(&db, detail).unwrap();
    let mut stored = read_request_diagnostic(&db, &id).unwrap().unwrap();
    assert!(stored.payloads.is_empty());
    assert!(!serde_json::to_string(&stored)
        .unwrap()
        .contains("synthetic first turn"));
    last_affinity_attempt(&mut stored).unwrap().clone()
}

#[tokio::test]
async fn rejected_disabled_after_quota_switch_keeps_mode_until_manual_release_and_resubmit() {
    let (root, mut bridge, _) = fixture(Some(chrono::Utc::now().timestamp() - 1));
    let mut backup = bridge.account_overrides["pool-a"].clone();
    backup.id = "pool-b".into();
    backup.quota.as_mut().unwrap().hourly_percentage = 100;
    bridge.account_overrides.insert(backup.id.clone(), backup);
    let collection = bridge.collection_override.as_mut().unwrap();
    collection.session_affinity = true;
    collection.custom_routing_rules = serde_json::from_value(json!([
        {"accountId": "pool-a", "priority": 0, "weight": 1, "isPreferred": true}
    ]))
    .unwrap();
    let ttl = collection.session_affinity_ttl_ms;
    let mut fixture = start_owner_quota_http(root.path(), bridge).await;
    let model = "gpt-6.3-astra";
    let user = json!({"type": "message", "role": "user", "content": [
        {"type": "input_text", "text": "synthetic first turn"}
    ]});
    let initial = json!({
        "model": model, "stream": false, "input": [user],
        "reasoning": {"experimental": {"persistent": {"deadline": "24h"}}},
        "tools": [{"type": "clock"}]
    });
    let (first, report) = submit(&fixture, &initial, 200).await;
    assert_eq!(report.account_id, "pool-a");
    assert_eq!(report.reasoning_effort.as_deref(), Some("persistent"));
    let attempt = persisted_attempt(&report);
    assert_eq!(
        attempt.client_reasoning.unwrap().mode,
        RecordedEffort::Persistent
    );
    assert_eq!(attempt.client_reasoning, attempt.upstream_reasoning);
    assert_eq!(
        attempt.session_affinity.unwrap().source,
        CodexAffinitySource::Assigned
    );
    {
        let calls = fixture.calls.lock().unwrap();
        assert_eq!(calls[0].1["reasoning"], initial["reasoning"]);
        assert_eq!(calls[0].1["tools"], initial["tools"]);
    }
    {
        let mut bridge = fixture.host.bridge.lock().await;
        bridge
            .account_overrides
            .get_mut("pool-a")
            .unwrap()
            .quota
            .as_mut()
            .unwrap()
            .hourly_reset_time = Some(chrono::Utc::now().timestamp() + 3600);
    }
    let body = json!({
        "model": model, "stream": false, "reasoning": {"effort": "disabled", "context": "all_turns"},
        "input": [user, first["output"][0], first["output"][1], {"type": "message", "role": "user", "content": [
            {"type": "input_text", "text": "synthetic continuation"}
        ]}]
    });
    let mut previous = None;
    for turn in 0..3 {
        let (failure, report) = submit(&fixture, &body, 400).await;
        assert_eq!(failure["error"]["code"], "unsupported_value");
        assert_eq!(report.account_id, "pool-b");
        assert_eq!(report.reasoning_effort.as_deref(), Some("disabled"));
        assert!(report.diagnostics.as_ref().unwrap().upstream_request_scoped);
        assert!(!native_soft_failure_unbinds(&report));
        let attempt = persisted_attempt(&report);
        assert_eq!(
            attempt.client_reasoning.unwrap().mode,
            RecordedEffort::Disabled
        );
        assert_eq!(attempt.client_reasoning, attempt.upstream_reasoning);
        assert!(attempt.responses_history_rejection.unwrap().rebuilt_history);
        let trace = attempt.session_affinity.unwrap();
        assert!(trace.alias.is_some());
        let mut bridge = fixture.host.bridge.lock().await;
        assert!(bridge.request_affinity(&trace, "pool-b", ttl, false).await);
        if turn == 0 {
            assert_eq!(trace.source, CodexAffinitySource::Assigned);
            previous = Some(trace.binding);
            let mut third = bridge.account_overrides["pool-b"].clone();
            third.id = "pool-c".into();
            bridge
                .collection_override
                .as_mut()
                .unwrap()
                .account_ids
                .push(third.id.clone());
            bridge.account_overrides.insert(third.id.clone(), third);
        } else {
            assert_eq!(trace.source, CodexAffinitySource::Reused);
            assert_eq!(Some(trace.binding), previous);
        }
        if turn == 2 {
            assert!(bridge.request_affinity(&trace, "pool-b", ttl, true).await);
            assert!(!bridge.request_affinity(&trace, "pool-b", ttl, false).await);
            assert!(bridge.bindings.lock().await.entries.is_empty());
        }
    }
    assert_eq!(
        fixture.calls.lock().unwrap().len(),
        4,
        "release alone must not send a request"
    );
    let (_, report) = submit(&fixture, &body, 200).await;
    assert_eq!(report.account_id, "pool-c");
    let attempt = persisted_attempt(&report);
    assert_eq!(
        attempt.session_affinity.unwrap().source,
        CodexAffinitySource::Assigned
    );
    assert_eq!(
        attempt.upstream_reasoning.unwrap().mode,
        RecordedEffort::Disabled
    );
    fixture
        .service
        .shutdown(Duration::from_secs(3))
        .await
        .unwrap();
    let calls = fixture.calls.lock().unwrap();
    assert_eq!(
        calls.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(),
        ["pool-a", "pool-b", "pool-b", "pool-b", "pool-c"]
    );
    for (_, sent, _) in calls.iter().skip(1) {
        assert_eq!(sent["reasoning"]["effort"], "disabled");
        assert!(sent["input"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item == &user));
    }
}

fn enabled_host() -> NativeHostBridge {
    NativeHostBridge {
        session_affinity_enabled: AtomicBool::new(true),
        ..Default::default()
    }
}

#[tokio::test]
async fn clearing_is_scoped_to_the_live_gateway_caller_model_and_local_aliases() {
    let host = enabled_host();
    let ttl = 60_000;
    let mut bindings = host.bindings.lock().await;
    let key = native_soft_binding_key;
    let session = key("caller", "model", "session");
    let thread = key("caller", "model", "thread");
    let keys = vec![session, thread];
    let trace = bindings
        .publish(
            &host,
            keys.clone(),
            "A",
            CodexAffinitySource::Assigned,
            now_ms(),
        )
        .unwrap();
    let other = [
        key("other-caller", "model", "session"),
        key("caller", "other-model", "session"),
        key("caller", "model", "other-session"),
    ];
    for item in &other {
        bindings.bind(item.clone(), "A", now_ms());
    }
    drop(bindings);
    assert!(!host.request_affinity(&trace, "B", ttl, true).await);
    let changed_gateway = CodexSessionAffinity {
        gateway: uuid::Uuid::new_v4(),
        ..trace
    };
    assert!(
        !host
            .request_affinity(&changed_gateway, "A", ttl, true)
            .await
    );
    let (one, two) = tokio::join!(
        host.request_affinity(&trace, "A", ttl, true),
        host.request_affinity(&trace, "A", ttl, true)
    );
    assert_ne!(one, two, "a concurrent release can succeed only once");
    let mut bindings = host.bindings.lock().await;
    assert!(other
        .iter()
        .all(|k| bindings.entries.contains_key(k.as_str())));
    assert_eq!(bindings.entries.len(), other.len());
    assert_eq!(bindings.order.len(), other.len());
    assert_eq!(bindings.by_id.len(), other.len());
    let fresh = bindings
        .publish(
            &host,
            keys.clone(),
            "A",
            CodexAffinitySource::Assigned,
            now_ms(),
        )
        .unwrap();
    assert_ne!(fresh.binding, trace.binding);
    assert_ne!(fresh.alias, trace.alias);
    bindings.publish(
        &host,
        keys.clone(),
        "B",
        CodexAffinitySource::Assigned,
        now_ms(),
    );
    let same_account = bindings
        .publish(&host, keys, "A", CodexAffinitySource::Assigned, now_ms())
        .unwrap();
    drop(bindings);
    assert!(!host.request_affinity(&fresh, "A", ttl, true).await);
    assert!(host.request_affinity(&same_account, "A", ttl, false).await);
    native_contract::Host::set_session_affinity_enabled(&host, false);
    native_contract::Host::set_session_affinity_enabled(&host, true);
    assert!(!host.request_affinity(&same_account, "A", ttl, true).await);
    let mut bindings = host.bindings.lock().await;
    bindings.prune(host.binding_epoch.load(Ordering::Acquire), true, ttl);
    assert!(bindings.entries.is_empty() && bindings.order.is_empty() && bindings.by_id.is_empty());
}

#[tokio::test]
async fn inherited_preference_releases_child_only_and_does_not_override_a_pin() {
    let (_root, mut host, mut request) = fixture(None);
    set_owner_usable(&mut host);
    let collection = host.collection_override.as_mut().unwrap();
    collection.session_affinity = true;
    let ttl = collection.session_affinity_ttl_ms;
    request.session_id = Some("root".into());
    request.thread_id = Some("parent".into());
    request.requires_permit = false;
    let route = native_contract::Host::route(&host, &caller(), request.clone())
        .await
        .unwrap();
    let parent = route.session_affinity.unwrap();
    assert_eq!(parent.source, CodexAffinitySource::Pinned);
    assert!(parent.alias.is_some());
    let mut child_request = request.clone();
    child_request.parent_thread_id = Some("parent".into());
    child_request.thread_id = Some("child".into());
    child_request.preferred_account_id = None;
    let route = native_contract::Host::route(&host, &caller(), child_request)
        .await
        .unwrap();
    assert_eq!(route.account_id, "pool-a");
    let child = route.session_affinity.unwrap();
    assert_eq!(child.source, CodexAffinitySource::Parent);
    assert!(child.alias.is_none());
    assert!(host.request_affinity(&child, "pool-a", ttl, true).await);
    assert!(host.request_affinity(&parent, "pool-a", ttl, false).await);
    assert_eq!(host.bindings.lock().await.entries.len(), 2);
    assert!(host.request_affinity(&parent, "pool-a", ttl, true).await);
    let route = native_contract::Host::route(&host, &caller(), request)
        .await
        .unwrap();
    assert_eq!(route.account_id, "pool-a");
    assert_eq!(
        route.session_affinity.unwrap().source,
        CodexAffinitySource::Pinned
    );
}

#[tokio::test]
async fn expiry_and_account_reset_invalidate_only_their_own_references() {
    let host = enabled_host();
    let mut bindings = host.bindings.lock().await;
    let ttl = 60_000;
    let expired = bindings
        .publish(
            &host,
            vec!["expired".into()],
            "A",
            CodexAffinitySource::Assigned,
            now_ms() - ttl,
        )
        .unwrap();
    bindings.bind("current".into(), "A", now_ms());
    bindings.bind("independent".into(), "B", now_ms());
    drop(bindings);
    assert!(!host.request_affinity(&expired, "A", ttl, true).await);
    let mut bindings = host.bindings.lock().await;
    bindings.prune(0, true, ttl);
    assert_eq!(bindings.entries.len(), 2);
    assert!(!bindings.by_id.contains_key(&expired.binding));
    bindings.remove_accounts(&HashSet::from(["A".to_string()]));
    assert_eq!(bindings.order.len(), 1);
    assert_eq!(bindings.by_id.len(), 1);
    assert_eq!(bindings.entries.len(), 1);
    assert_eq!(bindings.entries["independent"].account, "B");
}

#[tokio::test]
async fn desktop_commands_check_saved_attempt_and_release_only_the_selected_gateway() {
    use crate::commands::codex::{
        codex_local_access_clear_request_affinity as clear,
        codex_local_access_get_request_detail as get,
    };
    let Some(data_dir) = isolated_owner_test_dir(concat!(
        module_path!(),
        "::desktop_commands_check_saved_attempt_and_release_only_the_selected_gateway"
    )) else {
        return;
    };
    let (root, bridge, _) = fixture(None);
    let mut collection = bridge.collection_override.unwrap();
    collection.session_affinity = true;
    collection.port = 0;
    let ttl = collection.session_affinity_ttl_ms;
    let db_path = local_access_logs_db_path().unwrap();
    assert!(db_path.starts_with(&data_dir));
    let db = Connection::open(db_path).unwrap();
    let mut targets = Vec::new();
    for id in ["global", "profile"] {
        let (handle, source) = native_start_profile_listener(root.path(), id, &collection)
            .await
            .unwrap();
        let host = source.upgrade().unwrap();
        let trace = host
            .bindings
            .lock()
            .await
            .publish(
                &host,
                vec!["same-session".into()],
                "A",
                CodexAffinitySource::Reused,
                now_ms(),
            )
            .unwrap();
        let attempt = CodexLocalAccessRequestAttempt {
            sequence: 2,
            transport: "http".into(),
            account_id: "A".into(),
            session_affinity: Some(trace),
            ..Default::default()
        };
        let detail = CodexLocalAccessRequestDetail {
            request_id: id.into(),
            captured_at_ms: now_ms(),
            attempts: vec![
                CodexLocalAccessRequestAttempt {
                    sequence: 1,
                    ..attempt.clone()
                },
                attempt,
                CodexLocalAccessRequestAttempt {
                    sequence: 3,
                    transport: "preflight".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        insert_request_diagnostic(&db, detail).unwrap();
        assert!(clear(id.into(), 2).await.is_err(), "unregistered scheduler");
        if id == "global" {
            let mut runtime = gateway_runtime().lock().await;
            runtime.native_handle = Some(handle);
            runtime.native_health_source = Some(source);
            runtime.collection = Some(collection.clone());
        } else {
            provider_gateway_runtime_store().lock().await.insert(
                id.into(),
                ProviderGatewayRuntime {
                    native_handle: Some(handle),
                    native_binding_source: Some(source),
                    collection: Some(collection.clone()),
                    ..Default::default()
                },
            );
        }
        targets.push((host, trace));
    }
    let active = |id: &'static str| async move {
        let detail = get(id.into()).await.unwrap().unwrap();
        assert_eq!(detail.attempts.len(), 3);
        assert!(detail.attempts[0]
            .session_affinity
            .unwrap()
            .active
            .is_none());
        detail.attempts[1].session_affinity.unwrap().active
    };
    {
        let _guard = targets[1].0.bindings.lock().await;
        assert_eq!(
            active("profile").await,
            None,
            "busy scheduler must not hide details"
        );
    }
    assert_eq!(active("profile").await, Some(true));
    for seq in [1, 3] {
        assert_eq!(
            clear("profile".into(), seq).await.unwrap_err(),
            "codex.localAccess.requestDetail.affinityChanged"
        );
    }
    clear("profile".into(), 2).await.unwrap();
    assert_eq!(active("profile").await, Some(false));
    assert_eq!(
        clear("profile".into(), 2).await.unwrap_err(),
        "codex.localAccess.requestDetail.affinityChanged"
    );
    assert_eq!(active("global").await, Some(true));
    assert!(
        targets[0]
            .0
            .request_affinity(&targets[0].1, "A", ttl, false)
            .await
    );
    clear("global".into(), 2).await.unwrap();
    assert_eq!(active("global").await, Some(false));
    let mut profile = provider_gateway_runtime_store()
        .lock()
        .await
        .remove("profile")
        .unwrap();
    let mut global = gateway_runtime().lock().await.native_handle.take().unwrap();
    profile
        .native_handle
        .as_mut()
        .unwrap()
        .shutdown(Duration::from_secs(3))
        .await
        .unwrap();
    global.shutdown(Duration::from_secs(3)).await.unwrap();
}

#[test]
fn sqlite_summary_round_trip_distinguishes_absent_legacy_from_observed_omission() {
    let root = tempfile::tempdir().unwrap();
    let db = open_local_access_logs_db_once(&root.path().join("events.sqlite"), true).unwrap();
    for (index, value) in [
        None,
        Some("unspecified"),
        Some("unknown"),
        Some("persistent"),
        Some("disabled"),
        Some("max"),
        Some("none"),
    ]
    .into_iter()
    .enumerate()
    {
        let event = CodexLocalAccessUsageEvent {
            timestamp: now_ms(),
            request_id: format!("reasoning-{index}"),
            account_id: "A".into(),
            model_id: "gpt-6.3-astra".into(),
            reasoning_effort: value.map(str::to_string),
            ..Default::default()
        };
        insert_local_access_usage_event_with_identity(&db, &event, None).unwrap();
        let read = db
            .query_row(
                "SELECT * FROM request_logs WHERE request_id = ?1",
                params![event.request_id],
                usage_event_from_row,
            )
            .unwrap();
        assert_eq!(read.reasoning_effort.as_deref(), value);
    }
    assert_eq!(
        normalize_recorded_reasoning_effort("stray private value"),
        None
    );
    assert_eq!(normalize_proxy_reasoning_effort("disabled"), None);
    assert_eq!(normalize_proxy_reasoning_effort("persistent"), None);
    let legacy: CodexLocalAccessRequestAttempt = serde_json::from_value(json!({
        "sequence":1,"accountId":"A","modelId":"model","transport":"http",
        "startedAtMs":1,"latencyMs":1,"success":false
    }))
    .unwrap();
    assert!(
        legacy.client_reasoning.is_none()
            && legacy.upstream_reasoning.is_none()
            && legacy.session_affinity.is_none()
    );
}

#[tokio::test]
async fn late_failure_cannot_release_a_new_binding_to_the_same_account() {
    let (root, mut bridge, _) = fixture(None);
    set_owner_usable(&mut bridge);
    let collection = bridge.collection_override.as_mut().unwrap();
    collection.session_affinity = true;
    collection.account_ids = vec!["pool-a".into()];
    let ttl = collection.session_affinity_ttl_ms;
    let mut fixture = start_owner_quota_http(root.path(), bridge).await;
    let body = json!({"model":"gpt-6.3-astra", "input":"test", "stream":false});
    let (_, mut late) = submit(&fixture, &body, 200).await;
    let old = persisted_attempt(&late).session_affinity.unwrap();
    assert!(
        fixture
            .host
            .bridge
            .lock()
            .await
            .request_affinity(&old, "pool-a", ttl, true)
            .await
    );
    let (_, mut current) = submit(&fixture, &body, 200).await;
    let new = persisted_attempt(&current).session_affinity.unwrap();
    assert_ne!(old.binding, new.binding);
    {
        let host = fixture.host.bridge.lock().await;
        for (report, expected_active) in [(&mut late, true), (&mut current, false)] {
            report.success = false;
            report.status = 401;
            report.error = Some("invalid_grant".into());
            report.credential_scope = true;
            assert!(native_soft_failure_unbinds(report));
            host.record_soft_binding_result(report).await;
            assert_eq!(
                host.request_affinity(&new, "pool-a", ttl, false).await,
                expected_active
            );
        }
    }
    fixture
        .service
        .shutdown(Duration::from_secs(3))
        .await
        .unwrap();
}

fn equal_plus_pool(
    quotas: &[(&str, i32, i32)],
    strategy: CodexLocalAccessRoutingStrategy,
    max_concurrency: u16,
) -> (
    tempfile::TempDir,
    NativeHostBridge,
    native_contract::RouteRequest,
) {
    let (root, mut host, mut request) = fixture(None);
    let template = host.account_overrides["pool-a"].clone();
    host.account_overrides.clear();
    let mut ids = Vec::with_capacity(quotas.len());
    for &(id, hourly, weekly) in quotas {
        let mut account = template.clone();
        account.id = id.into();
        account.email = format!("{id}@example.invalid");
        account.plan_type = Some("plus".into());
        let quota = account.quota.as_mut().unwrap();
        quota.hourly_percentage = hourly;
        quota.weekly_percentage = weekly;
        quota.hourly_reset_time = Some(chrono::Utc::now().timestamp() + 3600);
        quota.weekly_reset_time = Some(chrono::Utc::now().timestamp() + 86400);
        ids.push(id.to_string());
        host.account_overrides.insert(id.into(), account);
    }
    let collection = host.collection_override.as_mut().unwrap();
    collection.account_ids = ids;
    collection.routing_strategy = strategy;
    collection.session_affinity = true;
    collection.session_affinity_ttl_ms = 4 * 60 * 60 * 1000;
    collection.max_account_concurrency = max_concurrency;
    collection.account_concurrency_wait_ms = 0;
    host.session_affinity_enabled.store(true, Ordering::Release);
    request.preferred_account_id = None;
    request.requires_permit = true;
    (root, host, request)
}

#[tokio::test]
async fn quota_high_first_spreads_cold_sessions_across_idle_peers_and_keeps_warm_affinity() {
    let (_root, mut host, base) = equal_plus_pool(
        &[
            ("plus-1", 99, 99),
            ("plus-2", 98, 98),
            ("plus-3", 98, 97),
            ("plus-4", 97, 97),
        ],
        CodexLocalAccessRoutingStrategy::QuotaHighFirst,
        1,
    );
    for id in ["plus-1", "plus-2", "plus-3", "plus-4"] {
        host.collection_override
            .as_mut()
            .unwrap()
            .account_quota_floors
            .insert(
                id.into(),
                CodexLocalAccessQuotaFloors {
                    hourly_percent: Some(10),
                    weekly_percent: Some(3),
                },
            );
    }

    let mut assigned = Vec::new();
    for idx in 1..=4 {
        let mut req = base.clone();
        req.session_id = Some(format!("sess-{idx}"));
        req.thread_id = Some(format!("thread-{idx}"));
        let route = native_contract::Host::route(&host, &caller(), req)
            .await
            .unwrap();
        assert_eq!(
            route.session_affinity.unwrap().source,
            CodexAffinitySource::Assigned
        );
        assigned.push(route.account_id.clone());
        drop(route);
    }
    assert_eq!(assigned, vec!["plus-1", "plus-2", "plus-3", "plus-4"]);
    let counts = host.bindings.lock().await.active_session_counts(
        now_ms(),
        NATIVE_ACTIVE_SESSION_BALANCE_WINDOW_MS,
        None,
    );
    for id in ["plus-1", "plus-2", "plus-3", "plus-4"] {
        assert_eq!(
            counts.get(id).copied(),
            Some(1),
            "session+thread aliases must count as 1 session"
        );
    }

    // Returning warm sessions stick to their original accounts.
    for (idx, expected) in assigned.iter().enumerate() {
        let mut req = base.clone();
        req.session_id = Some(format!("sess-{}", idx + 1));
        req.thread_id = Some(format!("thread-{}", idx + 1));
        let route = native_contract::Host::route(&host, &caller(), req)
            .await
            .unwrap();
        assert_eq!(route.account_id, *expected);
        assert_eq!(
            route.session_affinity.unwrap().source,
            CodexAffinitySource::Reused
        );
    }
}

#[tokio::test]
async fn quota_high_first_cold_balance_boundaries_four_hour_ttl_and_uncommitted_busy() {
    let (_root, mut host, base) = equal_plus_pool(
        &[("plus-1", 92, 95), ("plus-2", 88, 95), ("plus-3", 22, 95)],
        CodexLocalAccessRoutingStrategy::QuotaHighFirst,
        1,
    );
    for id in ["plus-1", "plus-2", "plus-3"] {
        host.collection_override
            .as_mut()
            .unwrap()
            .account_quota_floors
            .insert(
                id.into(),
                CodexLocalAccessQuotaFloors {
                    hourly_percent: Some(10),
                    weekly_percent: Some(3),
                },
            );
    }

    let mut r1 = base.clone();
    r1.session_id = Some("s1".into());
    r1.thread_id = Some("t1".into());
    let busy_route = native_contract::Host::route(&host, &caller(), r1)
        .await
        .unwrap();
    assert_eq!(busy_route.account_id, "plus-1");

    let mut r2 = base.clone();
    r2.session_id = Some("s2".into());
    r2.thread_id = Some("t2".into());
    let route2 = native_contract::Host::route(&host, &caller(), r2.clone())
        .await
        .unwrap();
    assert_eq!(route2.account_id, "plus-2");

    // When all accounts are busy with wait_ms=0, account_busy publishes no binding.
    let mut r_hold3 = base.clone();
    r_hold3.session_id = Some("s3-hold".into());
    r_hold3.thread_id = Some("t3-hold".into());
    let busy3 = native_contract::Host::route(&host, &caller(), r_hold3)
        .await
        .unwrap();
    assert_eq!(busy3.account_id, "plus-3");
    let mut r_rejected = base.clone();
    r_rejected.session_id = Some("s-busy".into());
    r_rejected.thread_id = Some("t-busy".into());
    let err = native_contract::Host::route(&host, &caller(), r_rejected)
        .await
        .err()
        .expect("all accounts busy");
    assert_eq!(err.code, "account_busy");
    assert!(
        !host
            .bindings
            .lock()
            .await
            .entries
            .contains_key(native_soft_binding_key(&caller().id, &base.model, "s-busy").as_str())
    );
    drop(busy3);
    drop(route2);
    drop(busy_route);
    // Clear plus-3's temporary hold binding so plus-3 has 0 active sessions and 12% usable headroom.
    host.bindings
        .lock()
        .await
        .remove_accounts(&HashSet::from(["plus-3".to_string()]));

    // Cold s3 avoids low-headroom plus-3 (22% - 10% = 12% < 20%) despite 0 active sessions.
    let mut r3 = base.clone();
    r3.session_id = Some("s3".into());
    r3.thread_id = Some("t3".into());
    let route3 = native_contract::Host::route(&host, &caller(), r3)
        .await
        .unwrap();
    assert_ne!(route3.account_id, "plus-3");
    drop(route3);

    // Explicit 4-hour TTL test with distinct aliases (s2 / t2):
    // 1) 14 minutes old -> still active in 15m balance window.
    let s2_key = native_soft_binding_key(&caller().id, &base.model, "s2");
    let t2_key = native_soft_binding_key(&caller().id, &base.model, "t2");
    {
        let mut bindings = host.bindings.lock().await;
        let fourteen_min_ago = now_ms() - 14 * 60 * 1000;
        bindings.touch(&s2_key, fourteen_min_ago);
        bindings.touch(&t2_key, fourteen_min_ago);
        let counts = bindings.active_session_counts(
            now_ms(),
            NATIVE_ACTIVE_SESSION_BALANCE_WINDOW_MS,
            None,
        );
        assert_eq!(counts.get("plus-2").copied(), Some(1));
    }
    // 2) 16 minutes old -> leaves 15m active-balance window, so new cold s4 picks plus-2.
    {
        let mut bindings = host.bindings.lock().await;
        let sixteen_min_ago = now_ms() - 16 * 60 * 1000;
        bindings.touch(&s2_key, sixteen_min_ago);
        bindings.touch(&t2_key, sixteen_min_ago);
    }
    let mut r4 = base.clone();
    r4.session_id = Some("s4".into());
    r4.thread_id = Some("t4".into());
    let route4 = native_contract::Host::route(&host, &caller(), r4)
        .await
        .unwrap();
    assert_eq!(route4.account_id, "plus-2");
    drop(route4);

    // 3) 3h59m old -> still inside 4h affinity TTL, returning warm s2 sticks to plus-2.
    {
        let mut bindings = host.bindings.lock().await;
        let almost_four_hours = now_ms() - (4 * 60 - 1) * 60 * 1000;
        bindings.touch(&s2_key, almost_four_hours);
        bindings.touch(&t2_key, almost_four_hours);
    }
    let route2_warm = native_contract::Host::route(&host, &caller(), r2.clone())
        .await
        .unwrap();
    assert_eq!(route2_warm.account_id, "plus-2");
    assert_eq!(
        route2_warm.session_affinity.unwrap().source,
        CodexAffinitySource::Reused
    );
    drop(route2_warm);

    // 4) 4h01m old -> pruned past 4h affinity TTL, becomes cold Assigned.
    {
        let mut bindings = host.bindings.lock().await;
        let past_four_hours = now_ms() - (4 * 60 + 1) * 60 * 1000;
        bindings.touch(&s2_key, past_four_hours);
        bindings.touch(&t2_key, past_four_hours);
    }
    let route2_expired = native_contract::Host::route(&host, &caller(), r2)
        .await
        .unwrap();
    assert_eq!(
        route2_expired.session_affinity.unwrap().source,
        CodexAffinitySource::Assigned
    );
}

#[tokio::test]
async fn combined_fresh_quota_snapshot_drives_cold_balance_without_stale_disk_override() {
    let now = chrono::Utc::now().timestamp();
    // Case A: expired hourly reset on plus-a (disk 12% <= now, floor 10%) vs plus-b (60%, floor 10%).
    let (_root, mut host, base) = equal_plus_pool(
        &[("combo-a", 12, 100), ("combo-b", 60, 100)],
        CodexLocalAccessRoutingStrategy::QuotaHighFirst,
        1,
    );
    host.account_overrides
        .get_mut("combo-a")
        .unwrap()
        .quota
        .as_mut()
        .unwrap()
        .hourly_reset_time = Some(now - 60);
    for id in ["combo-a", "combo-b"] {
        host.collection_override
            .as_mut()
            .unwrap()
            .account_quota_floors
            .insert(
                id.into(),
                CodexLocalAccessQuotaFloors {
                    hourly_percent: Some(10),
                    weekly_percent: Some(3),
                },
            );
    }
    let mut req = base.clone();
    req.session_id = Some("combo-expired".into());
    req.thread_id = Some("combo-expired".into());
    let route = native_contract::Host::route(&host, &caller(), req)
        .await
        .unwrap();
    assert_eq!(
        route.account_id, "combo-a",
        "expired hourly reset (100% - 10% = 90%) must beat 60% - 10% = 50%"
    );

    // Case B: live gateway header drops combo-live-a from disk 95% to 25% (usable 15% < 20%) vs combo-live-b (60%, usable 50%).
    let (_root2, mut host2, base2) = equal_plus_pool(
        &[("combo-live-a", 95, 100), ("combo-live-b", 60, 100)],
        CodexLocalAccessRoutingStrategy::QuotaHighFirst,
        1,
    );
    for id in ["combo-live-a", "combo-live-b"] {
        host2.account_overrides.get_mut(id).unwrap().usage_updated_at = Some(now);
        host2
            .collection_override
            .as_mut()
            .unwrap()
            .account_quota_floors
            .insert(
                id.into(),
                CodexLocalAccessQuotaFloors {
                    hourly_percent: Some(10),
                    weekly_percent: Some(3),
                },
            );
    }
    struct Cleanup(String);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            if let Ok(mut rt) = quota_reserve_coordinator().lock() {
                rt.routing_observations.remove(&self.0);
            }
        }
    }
    let _cleanup = Cleanup("combo-live-a".into());
    observe_routing_quota(
        "combo-live-a",
        QuotaSnapshot {
            primary: Some(QuotaWindow {
                remaining_percent: 25.0,
                resets_at: Some(now + 7200),
                window_minutes: Some(300),
            }),
            secondary: None,
        },
        Instant::now(),
    );
    let mut req2 = base2.clone();
    req2.session_id = Some("combo-live".into());
    req2.thread_id = Some("combo-live".into());
    let route2 = native_contract::Host::route(&host2, &caller(), req2)
        .await
        .unwrap();
    assert_eq!(
        route2.account_id, "combo-live-b",
        "live header 25% (usable 15%) must not be overridden by stale disk 95%"
    );
}

#[tokio::test]
async fn single_concurrency_child_spread_rules_pro_exclusion_headroom_and_peer_isolation() {
    // 1. Multi-Plus concurrency=1 under QuotaHighFirst and Auto spreads children across peers.
    for strategy in [
        CodexLocalAccessRoutingStrategy::QuotaHighFirst,
        CodexLocalAccessRoutingStrategy::Auto,
    ] {
        let (_root, host, base) = equal_plus_pool(
            &[("plus-1", 99, 99), ("plus-2", 98, 98), ("plus-3", 97, 97)],
            strategy,
            1,
        );
        let mut parent_req = base.clone();
        parent_req.session_id = Some("root".into());
        parent_req.thread_id = Some("parent".into());
        let parent_route = native_contract::Host::route(&host, &caller(), parent_req)
            .await
            .unwrap();
        assert_eq!(parent_route.account_id, "plus-1");
        drop(parent_route);

        let mut child1_req = base.clone();
        child1_req.session_id = Some("root".into());
        child1_req.parent_thread_id = Some("parent".into());
        child1_req.thread_id = Some("child-1".into());
        let child1_route = native_contract::Host::route(&host, &caller(), child1_req.clone())
            .await
            .unwrap();
        assert_eq!(child1_route.account_id, "plus-2");
        assert_eq!(
            child1_route.session_affinity.unwrap().source,
            CodexAffinitySource::Assigned
        );
        drop(child1_route);

        let mut child2_req = base.clone();
        child2_req.session_id = Some("root".into());
        child2_req.parent_thread_id = Some("parent".into());
        child2_req.thread_id = Some("child-2".into());
        let child2_route = native_contract::Host::route(&host, &caller(), child2_req)
            .await
            .unwrap();
        assert_eq!(child2_route.account_id, "plus-3");
        assert_eq!(
            child2_route.session_affinity.unwrap().source,
            CodexAffinitySource::Assigned
        );
        drop(child2_route);

        let child1_turn2 = native_contract::Host::route(&host, &caller(), child1_req)
            .await
            .unwrap();
        assert_eq!(child1_turn2.account_id, "plus-2");
        assert_eq!(
            child1_turn2.session_affinity.unwrap().source,
            CodexAffinitySource::Reused
        );
    }

    // 2. Pro accounts MUST keep Parent affinity even with global concurrency=1 or per-account override=1.
    for (global_limit, override_limit) in [(1, None), (2, Some(1)), (2, None)] {
        let (_root, mut host, base) = equal_plus_pool(
            &[("pro-1", 99, 99), ("pro-2", 98, 98)],
            CodexLocalAccessRoutingStrategy::QuotaHighFirst,
            global_limit,
        );
        for id in ["pro-1", "pro-2"] {
            host.account_overrides.get_mut(id).unwrap().plan_type = Some("pro".into());
        }
        if let Some(ov) = override_limit {
            host.collection_override
                .as_mut()
                .unwrap()
                .account_concurrency_limits
                .insert("pro-1".into(), ov);
        }
        let mut parent_req = base.clone();
        parent_req.session_id = Some("pro-root".into());
        parent_req.thread_id = Some("pro-parent".into());
        let parent_route = native_contract::Host::route(&host, &caller(), parent_req)
            .await
            .unwrap();
        assert_eq!(parent_route.account_id, "pro-1");
        drop(parent_route);

        let mut child_req = base.clone();
        child_req.session_id = Some("pro-root".into());
        child_req.parent_thread_id = Some("pro-parent".into());
        child_req.thread_id = Some("pro-child".into());
        let child_route = native_contract::Host::route(&host, &caller(), child_req)
            .await
            .unwrap();
        assert_eq!(child_route.account_id, "pro-1");
        assert_eq!(
            child_route.session_affinity.unwrap().source,
            CodexAffinitySource::Parent
        );
    }

    // 3. Mixed pool [Pro C (95%), Plus A (parent 80%), Plus B (60%)]: Plus parent's child
    // must spread ONLY to eligible same-tier Plus B, never stealing Pro C.
    {
        let (_root, mut host, base) = equal_plus_pool(
            &[("pro-c", 95, 95), ("plus-a", 80, 80), ("plus-b", 60, 60)],
            CodexLocalAccessRoutingStrategy::QuotaHighFirst,
            1,
        );
        host.account_overrides.get_mut("pro-c").unwrap().plan_type = Some("pro".into());
        let parent_key = native_soft_binding_key(&caller().id, &base.model, "plus-parent");
        host.bindings.lock().await.publish(
            &host,
            vec![parent_key],
            "plus-a",
            CodexAffinitySource::Assigned,
            now_ms(),
        );
        let mut child_req = base.clone();
        child_req.session_id = Some("mix-root".into());
        child_req.parent_thread_id = Some("plus-parent".into());
        child_req.thread_id = Some("mix-child".into());
        let child_route = native_contract::Host::route(&host, &caller(), child_req)
            .await
            .unwrap();
        assert_eq!(child_route.account_id, "plus-b");
        assert_eq!(
            child_route.session_affinity.unwrap().source,
            CodexAffinitySource::Assigned
        );
    }

    // 4. Headroom boundary: peer at 19% keeps Parent; peer at 20% spreads;
    // both low (5%/6%) or missing quota keeps Parent.
    for (a_q, b_q, expected_acct, expected_source) in [
        (Some(90), Some(19), "plus-a", CodexAffinitySource::Parent),
        (Some(90), Some(20), "plus-b", CodexAffinitySource::Assigned),
        (Some(5), Some(6), "plus-a", CodexAffinitySource::Parent),
        (Some(90), None, "plus-a", CodexAffinitySource::Parent),
        (None, None, "plus-a", CodexAffinitySource::Parent),
    ] {
        let (_root, mut host, base) = equal_plus_pool(
            &[("plus-a", 90, 90), ("plus-b", 90, 90)],
            CodexLocalAccessRoutingStrategy::QuotaHighFirst,
            1,
        );
        for (id, pct) in [("plus-a", a_q), ("plus-b", b_q)] {
            if let Some(p) = pct {
                let q = host.account_overrides.get_mut(id).unwrap().quota.as_mut().unwrap();
                q.hourly_percentage = p;
                q.weekly_percentage = p;
            } else {
                host.account_overrides.get_mut(id).unwrap().quota = None;
            }
        }
        let parent_key = native_soft_binding_key(&caller().id, &base.model, "h-parent");
        host.bindings.lock().await.publish(
            &host,
            vec![parent_key],
            "plus-a",
            CodexAffinitySource::Assigned,
            now_ms(),
        );
        let mut child_req = base.clone();
        child_req.session_id = Some("h-root".into());
        child_req.parent_thread_id = Some("h-parent".into());
        child_req.thread_id = Some("h-child".into());
        let child_route = native_contract::Host::route(&host, &caller(), child_req)
            .await
            .unwrap();
        assert_eq!(child_route.account_id, expected_acct);
        assert_eq!(child_route.session_affinity.unwrap().source, expected_source);
    }

    // 4b. Unrounded float headroom (29.01% - 10% floor = 19.01% < 20.0%) keeps Parent.
    {
        let (_root, mut host, base) = equal_plus_pool(
            &[("plus-a", 90, 90), ("plus-b", 30, 90)],
            CodexLocalAccessRoutingStrategy::QuotaHighFirst,
            1,
        );
        host.account_overrides
            .get_mut("plus-b")
            .unwrap()
            .quota
            .as_mut()
            .unwrap()
            .raw_data = Some(json!({
            "rate_limit": {
                "primary_window": { "used_percent": 70.99 },
                "secondary_window": { "used_percent": 10.0 }
            }
        }));
        host.collection_override
            .as_mut()
            .unwrap()
            .account_quota_floors
            .insert(
                "plus-b".into(),
                CodexLocalAccessQuotaFloors {
                    hourly_percent: Some(10),
                    weekly_percent: Some(3),
                },
            );
        let parent_key = native_soft_binding_key(&caller().id, &base.model, "f-parent");
        host.bindings.lock().await.publish(
            &host,
            vec![parent_key],
            "plus-a",
            CodexAffinitySource::Assigned,
            now_ms(),
        );
        let mut child_req = base.clone();
        child_req.session_id = Some("f-root".into());
        child_req.parent_thread_id = Some("f-parent".into());
        child_req.thread_id = Some("f-child".into());
        let child_route = native_contract::Host::route(&host, &caller(), child_req)
            .await
            .unwrap();
        assert_eq!(child_route.account_id, "plus-a");
        assert_eq!(
            child_route.session_affinity.unwrap().source,
            CodexAffinitySource::Parent
        );
    }

    // 4c. Expired parent binding (>4h TTL) is pruned and child routes as a cold Assigned session.
    {
        let (_root, host, base) = equal_plus_pool(
            &[("plus-a", 90, 90), ("plus-b", 95, 95)],
            CodexLocalAccessRoutingStrategy::QuotaHighFirst,
            1,
        );
        let parent_key = native_soft_binding_key(&caller().id, &base.model, "exp-parent");
        host.bindings.lock().await.publish(
            &host,
            vec![parent_key],
            "plus-a",
            CodexAffinitySource::Assigned,
            now_ms() - (4 * 60 + 1) * 60 * 1000,
        );
        let mut child_req = base.clone();
        child_req.session_id = Some("exp-root".into());
        child_req.parent_thread_id = Some("exp-parent".into());
        child_req.thread_id = Some("exp-child".into());
        let child_route = native_contract::Host::route(&host, &caller(), child_req)
            .await
            .unwrap();
        assert_eq!(child_route.account_id, "plus-b");
        assert_eq!(
            child_route.session_affinity.unwrap().source,
            CodexAffinitySource::Assigned
        );
    }

    // 5. Custom strategy with different rule priorities keeps Parent (never promotes lower rule priority).
    {
        let (_root, mut host, base) = equal_plus_pool(
            &[("plus-hi", 90, 90), ("plus-lo", 90, 90)],
            CodexLocalAccessRoutingStrategy::Custom,
            1,
        );
        host.collection_override
            .as_mut()
            .unwrap()
            .custom_routing_rules = serde_json::from_value(json!([
            {"accountId": "plus-hi", "priority": 80, "weight": 1, "isPreferred": false},
            {"accountId": "plus-lo", "priority": 1, "weight": 1, "isPreferred": false}
        ]))
        .unwrap();
        let parent_key = native_soft_binding_key(&caller().id, &base.model, "c-parent");
        host.bindings.lock().await.publish(
            &host,
            vec![parent_key],
            "plus-hi",
            CodexAffinitySource::Assigned,
            now_ms(),
        );
        let mut child_req = base.clone();
        child_req.session_id = Some("c-root".into());
        child_req.parent_thread_id = Some("c-parent".into());
        child_req.thread_id = Some("c-child".into());
        let child_route = native_contract::Host::route(&host, &caller(), child_req)
            .await
            .unwrap();
        assert_eq!(child_route.account_id, "plus-hi");
        assert_eq!(
            child_route.session_affinity.unwrap().source,
            CodexAffinitySource::Parent
        );
    }
}

#[tokio::test]
async fn confirmed_quota_failover_balances_remaining_pool_and_single_alias_switch_cleans_siblings() {
    // 1. Confirmed quota failover on excluded plus-1 still cold-balances between plus-2 (2 active) and plus-3 (0 active).
    let (_root, host, base) = equal_plus_pool(
        &[("plus-1", 90, 90), ("plus-2", 95, 95), ("plus-3", 80, 80)],
        CodexLocalAccessRoutingStrategy::QuotaHighFirst,
        1,
    );
    native_mark_quota_exhausted_at_key(
        &mut host.cooldowns.lock().unwrap(),
        native_oauth_quota_key("plus-1", &base.model),
        Some(Duration::from_secs(600)),
        Instant::now(),
    );
    {
        let mut bindings = host.bindings.lock().await;
        for idx in 1..=2 {
            let k = native_soft_binding_key(&caller().id, &base.model, &format!("existing-{idx}"));
            bindings.publish(
                &host,
                vec![k],
                "plus-2",
                CodexAffinitySource::Assigned,
                now_ms(),
            );
        }
    }
    let mut failover_req = base.clone();
    failover_req.session_id = Some("failover-s".into());
    failover_req.thread_id = Some("failover-t".into());
    failover_req.excluded_account_ids.push("plus-1".into());
    let route = native_contract::Host::route(&host, &caller(), failover_req)
        .await
        .unwrap();
    assert_eq!(route.account_id, "plus-3");

    // 2. Single-alias switch invalidates stale sibling alias so one logical session
    // cannot be double-counted across accounts.
    let mut bindings = host.bindings.lock().await;
    bindings.entries.clear();
    bindings.by_id.clear();
    bindings.by_group.clear();
    bindings.order.clear();
    let s_key = native_soft_binding_key(&caller().id, &base.model, "alias-s");
    let t_key = native_soft_binding_key(&caller().id, &base.model, "alias-t");
    let first = bindings
        .publish(
            &host,
            vec![s_key.clone(), t_key.clone()],
            "plus-1",
            CodexAffinitySource::Assigned,
            now_ms(),
        )
        .unwrap();
    assert_eq!(bindings.entries.len(), 2);
    let switched = bindings
        .publish(
            &host,
            vec![s_key.clone()],
            "plus-2",
            CodexAffinitySource::Assigned,
            now_ms(),
        )
        .unwrap();
    assert_ne!(switched.binding, first.binding);
    assert!(
        !bindings.entries.contains_key(t_key.as_str()),
        "stale sibling alias must be invalidated on account switch"
    );
    assert_eq!(bindings.entries.len(), 1);
    assert_eq!(bindings.by_id.len(), 1);
    assert_eq!(bindings.by_group.len(), 1);
    assert_eq!(bindings.order.len(), 1);
    let counts = bindings.active_session_counts(
        now_ms(),
        NATIVE_ACTIVE_SESSION_BALANCE_WINDOW_MS,
        None,
    );
    assert_eq!(counts.get("plus-1").copied(), None);
    assert_eq!(counts.get("plus-2").copied(), Some(1));
    drop(bindings);

    // 3. Search auxiliary keeps native OAuth ahead of a pinned API-key relay, matching upstream.
    let (_root_s, mut host_s, mut req_s) = fixture(None);
    set_owner_usable(&mut host_s);
    let col = host_s.collection_override.as_mut().unwrap();
    col.routing_strategy = CodexLocalAccessRoutingStrategy::QuotaHighFirst;
    col.session_affinity = true;
    col.api_keys = serde_json::from_value(json!([{
        "id": "search-pin-key",
        "label": "Search pin",
        "key": "search-pin-secret",
        "priorityAccountIds": ["pool-b"]
    }]))
    .unwrap();
    host_s.session_affinity_enabled.store(true, Ordering::Release);
    req_s.preferred_account_id = None;
    req_s.auxiliary = Some("search".into());
    req_s.session_id = Some("search-cold".into());
    req_s.thread_id = Some("search-cold".into());
    let search_caller = native_contract::Caller {
        id: "search-pin-key".into(),
        label: "Search pin".into(),
    };
    let search_route = native_contract::Host::route(&host_s, &search_caller, req_s)
        .await
        .unwrap();
    assert_eq!(
        search_route.account_id, "pool-a",
        "native OAuth must still lead API-key relay for search requests"
    );
}

#[tokio::test]
async fn child_spread_strict_plan_fallback_leading_tier_and_commit_guards() {
    // 1. Missing/blank/unknown plan_type must NEVER coerce to Free and trigger child spread.
    for (p_plan, b_plan) in [
        (None, Some("free")),
        (None, None),
        (Some("   "), Some("free")),
        (Some("custom_mystery"), Some("custom_mystery")),
    ] {
        let (_root, mut host, base) = equal_plus_pool(
            &[("acct-a", 90, 90), ("acct-b", 60, 60)],
            CodexLocalAccessRoutingStrategy::QuotaHighFirst,
            1,
        );
        host.account_overrides.get_mut("acct-a").unwrap().plan_type = p_plan.map(str::to_string);
        host.account_overrides.get_mut("acct-b").unwrap().plan_type = b_plan.map(str::to_string);
        let parent_key = native_soft_binding_key(&caller().id, &base.model, "u-parent");
        host.bindings.lock().await.publish(
            &host,
            vec![parent_key],
            "acct-a",
            CodexAffinitySource::Assigned,
            now_ms(),
        );
        let mut child_req = base.clone();
        child_req.session_id = Some("u-root".into());
        child_req.parent_thread_id = Some("u-parent".into());
        child_req.thread_id = Some("u-child".into());
        let route = native_contract::Host::route(&host, &caller(), child_req)
            .await
            .unwrap();
        assert_eq!(route.account_id, "acct-a");
        assert_eq!(
            route.session_affinity.unwrap().source,
            CodexAffinitySource::Parent
        );
    }

    // 2. Dead child binding (plus-b below floor) falls back to valid parent (plus-a) rather than jumping to pro-c.
    {
        let (_root, mut host, base) = equal_plus_pool(
            &[("pro-c", 95, 95), ("plus-a", 80, 80), ("plus-b", 5, 80)],
            CodexLocalAccessRoutingStrategy::QuotaHighFirst,
            1,
        );
        host.account_overrides.get_mut("pro-c").unwrap().plan_type = Some("pro".into());
        host.collection_override
            .as_mut()
            .unwrap()
            .account_quota_floors
            .insert(
                "plus-b".into(),
                CodexLocalAccessQuotaFloors {
                    hourly_percent: Some(10),
                    weekly_percent: Some(3),
                },
            );
        {
            let mut bindings = host.bindings.lock().await;
            let p_key = native_soft_binding_key(&caller().id, &base.model, "fb-parent");
            let c_key = native_soft_binding_key(&caller().id, &base.model, "fb-child");
            bindings.publish(&host, vec![p_key], "plus-a", CodexAffinitySource::Assigned, now_ms());
            bindings.publish(&host, vec![c_key], "plus-b", CodexAffinitySource::Assigned, now_ms());
        }
        let mut child_req = base.clone();
        child_req.session_id = Some("fb-root".into());
        child_req.parent_thread_id = Some("fb-parent".into());
        child_req.thread_id = Some("fb-child".into());
        let route = native_contract::Host::route(&host, &caller(), child_req)
            .await
            .unwrap();
        assert_eq!(route.account_id, "plus-a");
        assert_eq!(
            route.session_affinity.unwrap().source,
            CodexAffinitySource::Parent
        );
    }

    // 3. Active child spread must NOT promote an unpinned peer ahead of a pinned leading candidate.
    {
        let (_root, mut host, base) = equal_plus_pool(
            &[("plus-c", 80, 80), ("plus-a", 90, 90), ("plus-b", 90, 90)],
            CodexLocalAccessRoutingStrategy::Auto,
            1,
        );
        host.collection_override.as_mut().unwrap().api_keys = serde_json::from_value(json!([{
            "id": "pin-caller",
            "label": "Pin caller",
            "key": "pin-secret",
            "priorityAccountIds": ["plus-c"]
        }]))
        .unwrap();
        let pin_caller = native_contract::Caller {
            id: "pin-caller".into(),
            label: "Pin caller".into(),
        };
        let p_key = native_soft_binding_key(&pin_caller.id, &base.model, "pin-parent");
        host.bindings.lock().await.publish(
            &host,
            vec![p_key],
            "plus-a",
            CodexAffinitySource::Assigned,
            now_ms(),
        );
        let mut child_req = base.clone();
        child_req.session_id = Some("pin-root".into());
        child_req.parent_thread_id = Some("pin-parent".into());
        child_req.thread_id = Some("pin-child".into());
        let route = native_contract::Host::route(&host, &pin_caller, child_req)
            .await
            .unwrap();
        // Leading candidate plus-c is pinned; child keeps parent plus-a (never promotes unpinned plus-b).
        assert_ne!(route.account_id, "plus-b");
    }

    // 4. Child lacking distinct thread_id reusing parent's root session must NOT delete parent's group.
    {
        let (_root, host, base) = equal_plus_pool(
            &[("plus-a", 90, 90), ("plus-b", 80, 80)],
            CodexLocalAccessRoutingStrategy::QuotaHighFirst,
            1,
        );
        let s_key = native_soft_binding_key(&caller().id, &base.model, "shared-root");
        let t_key = native_soft_binding_key(&caller().id, &base.model, "parent-thread");
        let mut bindings = host.bindings.lock().await;
        bindings.publish(
            &host,
            vec![s_key.clone(), t_key.clone()],
            "plus-a",
            CodexAffinitySource::Assigned,
            now_ms(),
        );
        let res = bindings.publish_scoped(
            &host,
            vec![s_key.clone()],
            Some(t_key.as_str()),
            "plus-b",
            CodexAffinitySource::Assigned,
            now_ms(),
        );
        assert!(res.is_none(), "child sharing parent group alias must not hijack parent group");
        assert_eq!(bindings.entries[s_key.as_str()].account, "plus-a");
        assert_eq!(bindings.entries[t_key.as_str()].account, "plus-a");
    }

    // 5. Late commit after concurrent single-alias switch must NOT resurrect stale alias.
    {
        let (_root, host, base) = equal_plus_pool(
            &[("plus-a", 90, 90), ("plus-b", 80, 80)],
            CodexLocalAccessRoutingStrategy::QuotaHighFirst,
            1,
        );
        let s_key = native_soft_binding_key(&caller().id, &base.model, "race-s");
        let t_key = native_soft_binding_key(&caller().id, &base.model, "race-t");
        let mut bindings = host.bindings.lock().await;
        bindings.publish(
            &host,
            vec![s_key.clone(), t_key.clone()],
            "plus-a",
            CodexAffinitySource::Assigned,
            now_ms(),
        );
        // Request 1 (T only) snapshots T's id while bound to plus-a.
        let t_snapshot = vec![Some(bindings.entries[t_key.as_str()].id)];
        // Request 2 (S only) switches to plus-b, clearing group (including T).
        let s_snapshot = vec![Some(bindings.entries[s_key.as_str()].id)];
        assert!(bindings
            .commit_publish_if_current(
                &host,
                vec![s_key.clone()],
                &s_snapshot,
                None,
                "plus-b",
                CodexAffinitySource::Assigned,
                now_ms(),
            )
            .is_some());
        // Request 1's late commit on T -> plus-a MUST be rejected!
        assert!(bindings
            .commit_publish_if_current(
                &host,
                vec![t_key.clone()],
                &t_snapshot,
                None,
                "plus-a",
                CodexAffinitySource::Reused,
                now_ms(),
            )
            .is_none());
        assert!(!bindings.entries.contains_key(t_key.as_str()));
        assert_eq!(bindings.entries[s_key.as_str()].account, "plus-b");
    }

    // 6. Low-priority warm binding (Normal L) does NOT suppress cold balancing when Preferred H1/H2 recover.
    {
        let (_root, mut host, base) = equal_plus_pool(
            &[("pref-h1", 95, 95), ("pref-h2", 80, 80), ("norm-l", 90, 90)],
            CodexLocalAccessRoutingStrategy::QuotaHighFirst,
            1,
        );
        host.collection_override
            .as_mut()
            .unwrap()
            .custom_routing_rules = serde_json::from_value(json!([
            {"accountId": "pref-h1", "priority": 0, "weight": 1, "isPreferred": true},
            {"accountId": "pref-h2", "priority": 0, "weight": 1, "isPreferred": true}
        ]))
        .unwrap();
        {
            let mut bindings = host.bindings.lock().await;
            let l_key = native_soft_binding_key(&caller().id, &base.model, "low-sess");
            bindings.publish(&host, vec![l_key], "norm-l", CodexAffinitySource::Assigned, now_ms());
            for idx in 1..=2 {
                let hk = native_soft_binding_key(&caller().id, &base.model, &format!("h1-{idx}"));
                bindings.publish(&host, vec![hk], "pref-h1", CodexAffinitySource::Assigned, now_ms());
            }
        }
        let mut req = base.clone();
        req.session_id = Some("low-sess".into());
        req.thread_id = Some("low-sess".into());
        let route = native_contract::Host::route(&host, &caller(), req)
            .await
            .unwrap();
        assert_eq!(
            route.account_id, "pref-h2",
            "recovering Preferred tier must cold-balance to idle 0-active pref-h2 instead of pref-h1"
        );
    }
}
