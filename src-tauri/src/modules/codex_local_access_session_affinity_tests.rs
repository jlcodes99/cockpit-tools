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
async fn cold_session_balance_uses_equal_ranks_without_moving_parent_or_warm_routes() {
    let (_root, host, mut request) = equal_plus_pool(
        &[("a", 98, 98), ("b", 98, 98), ("lower", 80, 80)],
        CodexLocalAccessRoutingStrategy::QuotaHighFirst, 1,
    );
    let active = native_soft_binding_key(&caller().id, &request.model, "active");
    host.bindings.lock().await.publish(
        &host, vec![active], "a", CodexAffinitySource::Assigned, now_ms()
    );
    request.session_id = Some("new".into());
    request.thread_id = Some("new-thread".into());
    let selected = native_contract::Host::route(&host, &caller(), request.clone()).await.unwrap();
    assert_eq!(selected.account_id, "b");
    drop(selected);
    let warm = native_contract::Host::route(&host, &caller(), request.clone()).await.unwrap();
    assert_eq!(warm.account_id, "b");
    assert_eq!(warm.session_affinity.unwrap().source, CodexAffinitySource::Reused);
    drop(warm);
    request.session_id = Some("child".into());
    request.thread_id = Some("child".into());
    request.parent_thread_id = Some("active".into());
    let child = native_contract::Host::route(&host, &caller(), request.clone()).await.unwrap();
    assert_eq!(child.account_id, "a");
    assert_eq!(child.session_affinity.unwrap().source, CodexAffinitySource::Parent);
    drop(child);
    request.preferred_account_id = Some("lower".into());
    let pinned = native_contract::Host::route(&host, &caller(), request).await.unwrap();
    assert_eq!(pinned.account_id, "lower");
}

#[tokio::test]
async fn cold_session_balance_does_not_override_a_higher_quota_or_other_policy() {
    for (strategy, second) in [
        (CodexLocalAccessRoutingStrategy::QuotaHighFirst, 97),
        (CodexLocalAccessRoutingStrategy::PlanHighFirst, 98),
    ] {
        let (_root, host, request) = equal_plus_pool(
            &[("a", 98, 98), ("b", second, second)], strategy, 1,
        );
        host.bindings.lock().await.publish(
            &host, vec!["active".into()], "a", CodexAffinitySource::Assigned, now_ms()
        );
        let selected = native_contract::Host::route(&host, &caller(), request).await.unwrap();
        assert_eq!(selected.account_id, "a");
    }
}

#[tokio::test]
async fn session_load_counts_aliases_once_and_drops_switched_or_expired_groups() {
    let host = enabled_host();
    let mut bindings = host.bindings.lock().await;
    let trace = bindings.publish(
        &host, vec!["session".into(), "thread".into()], "a",
        CodexAffinitySource::Assigned, now_ms(),
    ).unwrap();
    assert_eq!(bindings.live_sessions["a"], 1);
    bindings.publish(&host, vec!["thread".into()], "b",
        CodexAffinitySource::Assigned, now_ms());
    assert!(!bindings.entries.contains_key("session"));
    assert!(!bindings.live_sessions.contains_key("a"));
    assert_eq!(bindings.live_sessions["b"], 1);
    assert!(bindings.commit_publish_if_current(
        &host, vec!["session".into()], &[Some(trace.binding)], None,
        "a", CodexAffinitySource::Assigned, now_ms(),
    ).is_none());
    bindings.prune(0, true, 0);
    assert!(bindings.live_sessions.is_empty() && bindings.by_group.is_empty());
}

#[tokio::test]
async fn continuations_do_not_rewind_routing_cursor_for_cold_sessions() {
    let (_root, host, mut request) = equal_plus_pool(
        &[("a", 99, 99), ("b", 99, 99), ("c", 99, 99), ("d", 99, 99)],
        CodexLocalAccessRoutingStrategy::QuotaHighFirst,
        1,
    );
    let ids = host.collection_override.as_ref().unwrap().account_ids.clone();
    let namespace = native_routing_namespace(&caller(), &request.model, &ids, None);

    request.session_id = Some("s1".into());
    request.thread_id = Some("s1".into());
    let s1 = native_contract::Host::route(&host, &caller(), request.clone())
        .await
        .unwrap();
    assert_eq!(s1.account_id, "a");
    assert_eq!(s1.session_affinity.unwrap().source, CodexAffinitySource::Assigned);
    assert_eq!(
        host.routing_cursors.lock().unwrap().get(&namespace).cloned(),
        Some(("a".into(), 1))
    );
    drop(s1);

    let mut short = request.clone();
    short.session_id = None;
    short.thread_id = None;
    short.parent_thread_id = None;
    short.preferred_account_id = None;
    let s2 = native_contract::Host::route(&host, &caller(), short.clone())
        .await
        .unwrap();
    assert_eq!(s2.account_id, "b");
    assert!(s2.session_affinity.is_none());
    assert_eq!(
        host.routing_cursors.lock().unwrap().get(&namespace).cloned(),
        Some(("b".into(), 2))
    );
    drop(s2);

    let reused = native_contract::Host::route(&host, &caller(), request.clone())
        .await
        .unwrap();
    assert_eq!(reused.account_id, "a");
    assert_eq!(reused.session_affinity.unwrap().source, CodexAffinitySource::Reused);
    assert_eq!(
        host.routing_cursors.lock().unwrap().get(&namespace).cloned(),
        Some(("b".into(), 2))
    );
    drop(reused);

    let mut pinned_request = request.clone();
    pinned_request.preferred_account_id = Some("a".into());
    let pinned = native_contract::Host::route(&host, &caller(), pinned_request)
        .await
        .unwrap();
    assert_eq!(pinned.account_id, "a");
    assert_eq!(pinned.session_affinity.unwrap().source, CodexAffinitySource::Pinned);
    assert_eq!(
        host.routing_cursors.lock().unwrap().get(&namespace).cloned(),
        Some(("b".into(), 2))
    );
    drop(pinned);

    let mut child_request = request;
    child_request.session_id = Some("c1".into());
    child_request.thread_id = Some("c1".into());
    child_request.parent_thread_id = Some("s1".into());
    let child = native_contract::Host::route(&host, &caller(), child_request)
        .await
        .unwrap();
    assert_eq!(child.account_id, "a");
    assert_eq!(child.session_affinity.unwrap().source, CodexAffinitySource::Parent);
    assert_eq!(
        host.routing_cursors.lock().unwrap().get(&namespace).cloned(),
        Some(("b".into(), 2))
    );
    drop(child);

    let s3 = native_contract::Host::route(&host, &caller(), short.clone())
        .await
        .unwrap();
    assert_eq!(s3.account_id, "c");
    assert_eq!(
        host.routing_cursors.lock().unwrap().get(&namespace).cloned(),
        Some(("c".into(), 3))
    );
    drop(s3);

    let s4 = native_contract::Host::route(&host, &caller(), short.clone())
        .await
        .unwrap();
    assert_eq!(s4.account_id, "d");
    assert_eq!(
        host.routing_cursors.lock().unwrap().get(&namespace).cloned(),
        Some(("d".into(), 4))
    );
    drop(s4);

    // An empty namespace (e.g. after pool membership changed or eviction) is
    // never populated by pinned requests, and reused requests seed it once
    // without advancing turns on subsequent continuations.
    host.routing_cursors.lock().unwrap().clear();
    let mut pinned_empty = short.clone();
    pinned_empty.session_id = Some("s1".into());
    pinned_empty.thread_id = Some("s1".into());
    pinned_empty.preferred_account_id = Some("a".into());
    let pinned = native_contract::Host::route(&host, &caller(), pinned_empty.clone())
        .await
        .unwrap();
    assert_eq!(pinned.session_affinity.unwrap().source, CodexAffinitySource::Pinned);
    assert!(host.routing_cursors.lock().unwrap().get(&namespace).is_none());
    drop(pinned);

    let mut reused_empty = pinned_empty;
    reused_empty.preferred_account_id = None;
    for _ in 0..2 {
        let reused = native_contract::Host::route(&host, &caller(), reused_empty.clone())
            .await
            .unwrap();
        assert_eq!(reused.account_id, "a");
        assert_eq!(reused.session_affinity.unwrap().source, CodexAffinitySource::Reused);
        assert_eq!(
            host.routing_cursors.lock().unwrap().get(&namespace).cloned(),
            Some(("a".into(), 1))
        );
    }
    let s5 = native_contract::Host::route(&host, &caller(), short)
        .await
        .unwrap();
    assert_eq!(s5.account_id, "b");
    assert_eq!(
        host.routing_cursors.lock().unwrap().get(&namespace).cloned(),
        Some(("b".into(), 2))
    );
}

#[tokio::test]
async fn auto_continuations_preserve_turn_counter_for_cold_sessions() {
    let (_root, mut host, mut request) = equal_plus_pool(
        &[("a", 70, 70), ("b", 70, 70), ("c", 70, 70)],
        CodexLocalAccessRoutingStrategy::Auto,
        1,
    );
    for (id, plan, days_left) in [("a", "plus", 7), ("b", "team", 3), ("c", "plus", 1)] {
        let account = host.account_overrides.get_mut(id).unwrap();
        account.plan_type = Some(plan.into());
        account.subscription_active_until =
            Some((chrono::Utc::now() + chrono::Duration::days(days_left)).to_rfc3339());
    }
    let ids = host.collection_override.as_ref().unwrap().account_ids.clone();
    let namespace = native_routing_namespace(&caller(), &request.model, &ids, None);

    request.session_id = Some("s1".into());
    request.thread_id = Some("s1".into());
    let s1 = native_contract::Host::route(&host, &caller(), request.clone())
        .await
        .unwrap();
    assert_eq!(s1.account_id, "c");
    assert_eq!(s1.session_affinity.unwrap().source, CodexAffinitySource::Assigned);
    assert_eq!(
        host.routing_cursors.lock().unwrap().get(&namespace).cloned(),
        Some(("c".into(), 1))
    );
    drop(s1);

    let reused = native_contract::Host::route(&host, &caller(), request.clone())
        .await
        .unwrap();
    assert_eq!(reused.account_id, "c");
    assert_eq!(reused.session_affinity.unwrap().source, CodexAffinitySource::Reused);
    assert_eq!(
        host.routing_cursors.lock().unwrap().get(&namespace).cloned(),
        Some(("c".into(), 1))
    );
    drop(reused);

    let mut pinned_request = request.clone();
    pinned_request.preferred_account_id = Some("c".into());
    let pinned = native_contract::Host::route(&host, &caller(), pinned_request)
        .await
        .unwrap();
    assert_eq!(pinned.account_id, "c");
    assert_eq!(pinned.session_affinity.unwrap().source, CodexAffinitySource::Pinned);
    assert_eq!(
        host.routing_cursors.lock().unwrap().get(&namespace).cloned(),
        Some(("c".into(), 1))
    );
    drop(pinned);

    let mut child_request = request.clone();
    child_request.session_id = Some("c1".into());
    child_request.thread_id = Some("c1".into());
    child_request.parent_thread_id = Some("s1".into());
    let child = native_contract::Host::route(&host, &caller(), child_request)
        .await
        .unwrap();
    assert_eq!(child.account_id, "c");
    assert_eq!(child.session_affinity.unwrap().source, CodexAffinitySource::Parent);
    assert_eq!(
        host.routing_cursors.lock().unwrap().get(&namespace).cloned(),
        Some(("c".into(), 1))
    );
    drop(child);

    request.session_id = Some("s2".into());
    request.thread_id = Some("s2".into());
    let s2 = native_contract::Host::route(&host, &caller(), request.clone())
        .await
        .unwrap();
    assert_eq!(s2.account_id, "b");
    assert_eq!(s2.session_affinity.unwrap().source, CodexAffinitySource::Assigned);
    assert_eq!(
        host.routing_cursors.lock().unwrap().get(&namespace).cloned(),
        Some(("b".into(), 2))
    );
    drop(s2);

    request.session_id = Some("s3".into());
    request.thread_id = Some("s3".into());
    let s3 = native_contract::Host::route(&host, &caller(), request)
        .await
        .unwrap();
    assert_eq!(s3.account_id, "c");
    assert_eq!(s3.session_affinity.unwrap().source, CodexAffinitySource::Assigned);
    assert_eq!(
        host.routing_cursors.lock().unwrap().get(&namespace).cloned(),
        Some(("c".into(), 3))
    );
}

#[tokio::test]
async fn ordinary_child_stays_on_idle_parent_and_overflows_when_parent_busy() {
    let (_root, host, mut request) = equal_plus_pool(
        &[("a", 90, 90), ("b", 90, 90)],
        CodexLocalAccessRoutingStrategy::QuotaHighFirst,
        1,
    );
    let s1_key = native_soft_binding_key(&caller().id, &request.model, "s1");
    host.bindings.lock().await.publish(
        &host,
        vec![s1_key.clone()],
        "a",
        CodexAffinitySource::Assigned,
        now_ms(),
    );

    request.session_id = Some("s1".into());
    request.thread_id = Some("s1".into());
    let parent_route = native_contract::Host::route(&host, &caller(), request.clone())
        .await
        .unwrap();
    assert_eq!(parent_route.account_id, "a");

    // Parent slot is occupied -> ordinary child overflows to idle peer b.
    let mut busy_child = request.clone();
    busy_child.session_id = Some("child-busy".into());
    busy_child.thread_id = Some("child-busy".into());
    busy_child.parent_thread_id = Some("s1".into());
    busy_child.explicit_subagent = false;
    let overflow = native_contract::Host::route(&host, &caller(), busy_child)
        .await
        .unwrap();
    assert_eq!(overflow.account_id, "b");
    assert_eq!(overflow.session_affinity.unwrap().source, CodexAffinitySource::Assigned);
    assert_eq!(host.bindings.lock().await.entries[s1_key.as_str()].account, "a");
    drop(overflow);
    drop(parent_route);

    // Parent slot is idle -> ordinary child stays on parent a (prompt cache hit).
    let mut idle_child = request;
    idle_child.session_id = Some("child-idle".into());
    idle_child.thread_id = Some("child-idle".into());
    idle_child.parent_thread_id = Some("s1".into());
    idle_child.explicit_subagent = false;
    let kept = native_contract::Host::route(&host, &caller(), idle_child)
        .await
        .unwrap();
    assert_eq!(kept.account_id, "a");
    assert_eq!(kept.session_affinity.unwrap().source, CodexAffinitySource::Parent);
}

#[tokio::test]
async fn explicit_parallel_subagent_spreads_from_idle_parent_and_falls_back_when_peers_busy() {
    let (_root, host, mut request) = equal_plus_pool(
        &[("a", 98, 98), ("b", 98, 98), ("c", 98, 98)],
        CodexLocalAccessRoutingStrategy::QuotaHighFirst,
        1,
    );
    let s1_key = native_soft_binding_key(&caller().id, &request.model, "s1");
    host.bindings.lock().await.publish(
        &host,
        vec![s1_key.clone()],
        "a",
        CodexAffinitySource::Assigned,
        now_ms(),
    );
    // Give b an existing live session so equal-rank tie-breaking picks idle c first.
    let other_key = native_soft_binding_key(&caller().id, &request.model, "other");
    host.bindings.lock().await.publish(
        &host,
        vec![other_key],
        "b",
        CodexAffinitySource::Assigned,
        now_ms(),
    );

    request.parent_thread_id = Some("s1".into());
    request.explicit_subagent = true;

    // 1. Parent a is idle, equal-rank peer c has fewer live sessions than b -> picks c.
    let mut sub1 = request.clone();
    sub1.session_id = Some("sub-1".into());
    sub1.thread_id = Some("sub-1".into());
    let r1 = native_contract::Host::route(&host, &caller(), sub1.clone())
        .await
        .unwrap();
    assert_eq!(r1.account_id, "c");
    assert_eq!(r1.session_affinity.unwrap().source, CodexAffinitySource::Assigned);
    assert_eq!(host.bindings.lock().await.entries[s1_key.as_str()].account, "a");

    // 2. Follow-up turn of warm sub-1 sticks to c (Reused), never re-spreads.
    drop(r1);
    let r1_warm = native_contract::Host::route(&host, &caller(), sub1)
        .await
        .unwrap();
    assert_eq!(r1_warm.account_id, "c");
    assert_eq!(r1_warm.session_affinity.unwrap().source, CodexAffinitySource::Reused);

    // 3. Second parallel subagent spreads to remaining idle peer b (still holding c).
    let mut sub2 = request.clone();
    sub2.session_id = Some("sub-2".into());
    sub2.thread_id = Some("sub-2".into());
    sub2.auxiliary = Some("responses.websocket".into());
    let r2 = native_contract::Host::route(&host, &caller(), sub2)
        .await
        .unwrap();
    assert_eq!(r2.account_id, "b");
    assert_eq!(r2.session_affinity.unwrap().source, CodexAffinitySource::Assigned);

    // 4. Both peers b and c are busy while parent a is idle -> falls back to parent a.
    let mut sub3 = request;
    sub3.session_id = Some("sub-3".into());
    sub3.thread_id = Some("sub-3".into());
    let r3 = native_contract::Host::route(&host, &caller(), sub3)
        .await
        .unwrap();
    assert_eq!(r3.account_id, "a");
    assert_eq!(r3.session_affinity.unwrap().source, CodexAffinitySource::Parent);
}

#[tokio::test]
async fn explicit_parallel_subagent_respects_concurrency_tier_and_strategy_boundaries() {
    // 1. concurrency > 1 keeps parent inheritance even for explicit parallel subagents.
    {
        let (_root, host, mut req) = equal_plus_pool(
            &[("a", 90, 90), ("b", 90, 90)],
            CodexLocalAccessRoutingStrategy::QuotaHighFirst,
            2,
        );
        let pkey = native_soft_binding_key(&caller().id, &req.model, "p1");
        host.bindings.lock().await.publish(&host, vec![pkey], "a", CodexAffinitySource::Assigned, now_ms());
        req.session_id = Some("sub".into());
        req.thread_id = Some("sub".into());
        req.parent_thread_id = Some("p1".into());
        req.explicit_subagent = true;
        let route = native_contract::Host::route(&host, &caller(), req).await.unwrap();
        assert_eq!(route.account_id, "a");
        assert_eq!(route.session_affinity.unwrap().source, CodexAffinitySource::Parent);
    }

    // 2. Auto strategy keeps pro parent (rank 500) when only lower-plan plus peers (rank 300)
    //    are idle, but spreads across same-tier plus peers.
    {
        let (_root, mut host, mut req) = equal_plus_pool(
            &[("pro-a", 80, 80), ("plus-b", 90, 90), ("plus-c", 85, 85)],
            CodexLocalAccessRoutingStrategy::Auto,
            1,
        );
        host.account_overrides.get_mut("pro-a").unwrap().plan_type = Some("pro".into());
        let pro_key = native_soft_binding_key(&caller().id, &req.model, "pro-p");
        let plus_key = native_soft_binding_key(&caller().id, &req.model, "plus-p");
        {
            let mut bindings = host.bindings.lock().await;
            bindings.publish(&host, vec![pro_key], "pro-a", CodexAffinitySource::Assigned, now_ms());
            bindings.publish(&host, vec![plus_key], "plus-b", CodexAffinitySource::Assigned, now_ms());
        }
        req.explicit_subagent = true;
        req.session_id = Some("sub-pro".into());
        req.thread_id = Some("sub-pro".into());
        req.parent_thread_id = Some("pro-p".into());
        let pro_sub = native_contract::Host::route(&host, &caller(), req.clone()).await.unwrap();
        assert_eq!(pro_sub.account_id, "pro-a");
        assert_eq!(pro_sub.session_affinity.unwrap().source, CodexAffinitySource::Parent);
        drop(pro_sub);

        req.session_id = Some("sub-plus".into());
        req.thread_id = Some("sub-plus".into());
        req.parent_thread_id = Some("plus-p".into());
        let plus_sub = native_contract::Host::route(&host, &caller(), req).await.unwrap();
        assert_eq!(plus_sub.account_id, "plus-c");
        assert_eq!(plus_sub.session_affinity.unwrap().source, CodexAffinitySource::Assigned);
    }

    // 3. Preferred tier never spills to Normal tier while Preferred parent is idle.
    {
        let (_root, mut host, mut req) = equal_plus_pool(
            &[("pref-a", 90, 90), ("norm-b", 95, 95)],
            CodexLocalAccessRoutingStrategy::QuotaHighFirst,
            1,
        );
        host.collection_override.as_mut().unwrap().custom_routing_rules = serde_json::from_value(json!([
            {"accountId": "pref-a", "priority": 0, "weight": 1, "isPreferred": true}
        ])).unwrap();
        let pkey = native_soft_binding_key(&caller().id, &req.model, "pref-p");
        host.bindings.lock().await.publish(&host, vec![pkey], "pref-a", CodexAffinitySource::Assigned, now_ms());
        req.session_id = Some("sub-pref".into());
        req.thread_id = Some("sub-pref".into());
        req.parent_thread_id = Some("pref-p".into());
        req.explicit_subagent = true;
        let route = native_contract::Host::route(&host, &caller(), req).await.unwrap();
        assert_eq!(route.account_id, "pref-a");
        assert_eq!(route.session_affinity.unwrap().source, CodexAffinitySource::Parent);
    }

    // 4. PlanHighFirst strategy and single-account pools stay on parent.
    {
        let (_root, host, mut req) = equal_plus_pool(
            &[("a", 90, 90), ("b", 90, 90)],
            CodexLocalAccessRoutingStrategy::PlanHighFirst,
            1,
        );
        let pkey = native_soft_binding_key(&caller().id, &req.model, "plan-p");
        host.bindings.lock().await.publish(&host, vec![pkey], "a", CodexAffinitySource::Assigned, now_ms());
        req.session_id = Some("sub-plan".into());
        req.thread_id = Some("sub-plan".into());
        req.parent_thread_id = Some("plan-p".into());
        req.explicit_subagent = true;
        let route = native_contract::Host::route(&host, &caller(), req).await.unwrap();
        assert_eq!(route.account_id, "a");
        assert_eq!(route.session_affinity.unwrap().source, CodexAffinitySource::Parent);
    }
    {
        let (_root, host, mut req) = equal_plus_pool(
            &[("solo", 90, 90)],
            CodexLocalAccessRoutingStrategy::QuotaHighFirst,
            1,
        );
        let pkey = native_soft_binding_key(&caller().id, &req.model, "solo-p");
        host.bindings.lock().await.publish(&host, vec![pkey], "solo", CodexAffinitySource::Assigned, now_ms());
        req.session_id = Some("sub-solo".into());
        req.thread_id = Some("sub-solo".into());
        req.parent_thread_id = Some("solo-p".into());
        req.explicit_subagent = true;
        let route = native_contract::Host::route(&host, &caller(), req).await.unwrap();
        assert_eq!(route.account_id, "solo");
        assert_eq!(route.session_affinity.unwrap().source, CodexAffinitySource::Parent);
    }
}

#[tokio::test]
async fn cold_session_balance_websocket_spreads_cross_model_equal_ranks() {
    let (_root, host, mut base) = equal_plus_pool(
        &[("a", 99, 100), ("b", 99, 100), ("lower", 80, 80)],
        CodexLocalAccessRoutingStrategy::QuotaHighFirst,
        1,
    );
    base.auxiliary = Some("responses.websocket".into());

    let mut main_req = base.clone();
    main_req.model = "gpt-6.3-astra".into();
    main_req.session_id = Some("main-sess".into());
    main_req.thread_id = Some("main-thread".into());
    let main_route = native_contract::Host::route(&host, &caller(), main_req)
        .await
        .unwrap();
    assert_eq!(main_route.account_id, "a");
    drop(main_route);
    assert_eq!(host.bindings.lock().await.live_sessions["a"], 1);

    let mut worker_req = base.clone();
    worker_req.model = "gpt-6.2-sol".into();
    worker_req.session_id = Some("worker-sess".into());
    worker_req.thread_id = Some("worker-thread".into());
    let worker_route = native_contract::Host::route(&host, &caller(), worker_req)
        .await
        .unwrap();
    assert_eq!(worker_route.account_id, "b");
    drop(worker_route);
    assert_eq!(host.bindings.lock().await.live_sessions["b"], 1);

    // Extra live session on a (a=2, b=1); with parent_thread_id set, cold_load
    // is disabled even across models where parent_key misses, so cursor order wins (a).
    let extra = native_soft_binding_key(&caller().id, "gpt-6.3-astra", "extra-sess");
    host.bindings.lock().await.publish(
        &host,
        vec![extra],
        "a",
        CodexAffinitySource::Assigned,
        now_ms(),
    );
    let mut child_req = base;
    child_req.model = "gpt-6.2-sol".into();
    child_req.session_id = Some("child-sess".into());
    child_req.thread_id = Some("child-thread".into());
    child_req.parent_thread_id = Some("main-thread".into());
    let child_route = native_contract::Host::route(&host, &caller(), child_req)
        .await
        .unwrap();
    assert_eq!(child_route.account_id, "a");
}

#[tokio::test]
async fn cold_session_balance_websocket_one_percent_gap_does_not_spread_unless_busy() {
    let (_root, host, mut base) = equal_plus_pool(
        &[("a", 99, 100), ("b", 98, 100)],
        CodexLocalAccessRoutingStrategy::QuotaHighFirst,
        1,
    );
    base.auxiliary = Some("responses.websocket".into());

    let mut main_req = base.clone();
    main_req.model = "gpt-6.3-astra".into();
    main_req.session_id = Some("main-sess".into());
    main_req.thread_id = Some("main-thread".into());
    let main_route = native_contract::Host::route(&host, &caller(), main_req.clone())
        .await
        .unwrap();
    assert_eq!(main_route.account_id, "a");
    // Permit released: a has 1 live session, 0 in-flight requests.
    drop(main_route);
    assert_eq!(host.bindings.lock().await.live_sessions["a"], 1);

    let mut worker_req = base.clone();
    worker_req.model = "gpt-6.2-sol".into();
    worker_req.session_id = Some("worker-sess".into());
    worker_req.thread_id = Some("worker-thread".into());
    let worker_idle = native_contract::Host::route(&host, &caller(), worker_req.clone())
        .await
        .unwrap();
    assert_eq!(worker_idle.account_id, "a");
    drop(worker_idle);

    // Hold a's permit (concurrency=1): a cold worker spills over to b purely via semaphore.
    let main_busy = native_contract::Host::route(&host, &caller(), main_req)
        .await
        .unwrap();
    assert_eq!(main_busy.account_id, "a");
    let mut worker_busy_req = base.clone();
    worker_busy_req.model = "gpt-6.2-sol".into();
    worker_busy_req.session_id = Some("worker-busy-sess".into());
    worker_busy_req.thread_id = Some("worker-busy-thread".into());
    let worker_busy = native_contract::Host::route(&host, &caller(), worker_busy_req)
        .await
        .unwrap();
    assert_eq!(worker_busy.account_id, "b");

    // Both permits held with wait_ms=0: third cold request gets 429 account_busy.
    let mut third_req = base;
    third_req.model = "gpt-6.2-sol".into();
    third_req.session_id = Some("third-sess".into());
    third_req.thread_id = Some("third-thread".into());
    let Err(err) = native_contract::Host::route(&host, &caller(), third_req).await else {
        panic!("expected 429 account_busy when both permits are held");
    };
    assert_eq!(err.status, 429);
    assert_eq!(err.code, "account_busy");
    drop((main_busy, worker_busy));
}

#[tokio::test]
async fn cold_session_balance_keeps_non_websocket_auxiliary_excluded() {
    for operation in ["search", "realtime", "audio.transcriptions"] {
        let (_root, host, mut request) = equal_plus_pool(
            &[("a", 99, 100), ("b", 99, 100)],
            CodexLocalAccessRoutingStrategy::QuotaHighFirst,
            1,
        );
        let active = native_soft_binding_key(&caller().id, &request.model, "active");
        host.bindings.lock().await.publish(
            &host,
            vec![active],
            "a",
            CodexAffinitySource::Assigned,
            now_ms(),
        );
        request.session_id = Some(format!("aux-{operation}"));
        request.thread_id = Some(format!("aux-{operation}-thread"));
        request.auxiliary = Some(operation.into());
        let selected = native_contract::Host::route(&host, &caller(), request)
            .await
            .unwrap();
        assert_eq!(selected.account_id, "a", "auxiliary={operation} must stay excluded");
    }
}

#[tokio::test]
async fn cold_session_balance_websocket_uncommitted_cross_model_cold_starts_collide_without_cap() {
    let (_root, host, mut base) = equal_plus_pool(
        &[("a", 99, 100), ("b", 99, 100)],
        CodexLocalAccessRoutingStrategy::QuotaHighFirst,
        2,
    );
    base.auxiliary = Some("responses.websocket".into());

    let mut main_req = base.clone();
    main_req.model = "gpt-6.3-astra".into();
    main_req.session_id = Some("race-main".into());
    main_req.thread_id = Some("race-main-thread".into());
    let (main_route, main_commit) = native_select_candidate(&host, &caller(), main_req, false)
        .await
        .unwrap();

    // Before main_commit runs, live_sessions is still empty and cross-model
    // cursors are independent, so both cold starts pick account a.
    let mut worker_req = base;
    worker_req.model = "gpt-6.2-sol".into();
    worker_req.session_id = Some("race-worker".into());
    worker_req.thread_id = Some("race-worker-thread".into());
    let (worker_route, worker_commit) = native_select_candidate(&host, &caller(), worker_req, false)
        .await
        .unwrap();

    assert_eq!(main_route.account_id, "a");
    assert_eq!(worker_route.account_id, "a");
    let _ = main_commit.await;
    let _ = worker_commit.await;
}
