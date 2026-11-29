fn dispatch_route(account_id: &str) -> Route {
    Route {
        account_id: account_id.into(),
        continuity_account_id: None,
        owner_id: account_id.into(),
        installation_profile: None,
        transport_identity: Some(format!("transport-{account_id}")),
        official_authorization_revision: None,
        official_registration_id: None,
        official_fallback_registration_id: None,
        official_fallback_authorization_revision: None,
        authorization_scope_fingerprint: None,
        official_fallback_failure: None,
        base_url: "http://127.0.0.1:1/v1".into(),
        model: format!("model-{account_id}"),
        headers: axum::http::HeaderMap::new(),
        client: reqwest::Client::new(),
        proxy_url: None,
        proxy_route: None,
        chatgpt: true,
        chatgpt_plan: false,
        wire_api: super::super::contract::WireApi::Responses,
        compact_endpoint: None,
        websocket_endpoint: None,
        default_service_tier: None,
        permit: None,
    }
}

#[test]
fn native_lifecycle_tracker_stack_state_stays_bounded() {
    let tracker = std::mem::size_of::<RequestTracker>();
    let report = std::mem::size_of::<RequestReport>();
    eprintln!("RequestTracker={tracker} bytes; RequestReport={report} bytes");
    assert!(tracker <= 4096,
        "candidate/checkpoint state must stay off nested async frames ({tracker} bytes)");
}

fn unsent_fixture() -> (RequestTracker, Arc<Recorder>, Arc<Activity>, watch::Sender<bool>) {
    let activity = Arc::new(Activity::default());
    let host = Arc::new(Recorder::default());
    let (stop, stopped) = watch::channel(false);
    let mut tracker = RequestTracker::new(
        activity.clone(), host.clone(), StopSignal(stopped), None,
    );
    tracker.context("POST", "/v1/responses", &axum::http::HeaderMap::new(), true);
    tracker.authorized(&Caller { id: "caller".into(), label: "test".into() }, "requested");
    (tracker, host, activity, stop)
}

#[test]
fn payload_formatting_is_lazy_without_room_for_capture() {
    let (mut tracker, _host, _activity, _stop) = unsent_fixture();
    let headers = axum::http::HeaderMap::new();
    tracker.context("POST", "/v1/responses", &headers, false);
    let unexpected = || -> String { panic!("skipped diagnostics must not format the body") };
    tracker.payload_with("client_request", "http", &headers, unexpected);
    assert!(tracker.diagnostics.as_ref().unwrap().payloads.is_empty());

    tracker.context("POST", "/v1/responses", &headers, true);
    for _ in 0..16 {
        tracker.payload_with("client_request", "http", &headers, || json!({"text":"测试"}).to_string());
    }
    tracker.payload_with("client_request", "http", &headers, unexpected);
    let context = tracker.diagnostics.as_ref().unwrap();
    assert!(context.truncated);
    assert_eq!(context.payloads.len(), 16);
    let payload = &context.payloads[0];
    assert_eq!(payload.body, "{\"text\":\"测试\"}");
    assert_eq!(payload.original_bytes, payload.body.len() as u64);
}

fn select_candidate(tracker: &mut RequestTracker, account_id: &str) {
    let caller = Caller { id: "caller".into(), label: "test".into() };
    tracker.routed(&caller, &dispatch_route(account_id), "requested");
}

async fn assert_no_dispatch_records(host: &Recorder, activity: &Activity) {
    tokio::task::yield_now().await;
    assert!(host.reports.lock().unwrap().is_empty());
    assert!(host.contexts.lock().unwrap().is_empty());
    assert!(host.quotas.lock().unwrap().is_empty());
    assert!(host.invalidations.lock().unwrap().is_empty());
    assert_eq!(activity.count.load(Ordering::SeqCst), 0);
    assert_eq!(activity.tasks.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn native_lifecycle_unsent_preparation_failures_have_no_upstream_outcome() {
    for code in ["request_rebuild_failed", "authorization_changed", "upstream_timeout"] {
        let (mut tracker, host, activity, _stop) = unsent_fixture();
        select_candidate(&mut tracker, "not-sent");
        assert_eq!(tracker.dispatch_count, 0);
        assert!(tracker.diagnostics.as_ref().unwrap().attempts.is_empty());
        let mut error = ServiceError::new(503, code, "local preparation rejected")
            .with_retry_after(Some(Duration::from_secs(90)));
        error.credential_scope = true;
        error.transport_failure = Some(super::super::contract::TransportFailureKind::TlsDecrypt);
        tracker.fail(&error).await;
        drop(tracker);
        assert_no_dispatch_records(&host, &activity).await;
    }
}

#[tokio::test]
async fn native_lifecycle_dispatch_evidence_does_not_depend_on_diagnostic_capture() {
    let (mut tracker, host, _activity, _stop) = unsent_fixture();
    tracker.diagnostics = None;
    select_candidate(&mut tracker, "sent-without-diagnostics");
    tracker.begin_attempt("http");
    tracker.complete(200, true, None, None).await;
    let report = recorded(&host).await;
    assert_eq!(report.account_id, "sent-without-diagnostics");
    assert_eq!(report.status, 200);
    assert!(report.diagnostics.is_none());
}

#[tokio::test]
async fn native_lifecycle_cancelled_unsent_candidate_releases_permits_without_records() {
    for stopping in [false, true] {
        let (mut tracker, host, activity, stop) = unsent_fixture();
        let gate = Arc::new(Semaphore::new(1));
        let mut candidate = dispatch_route("not-sent");
        candidate.permit = Some(Arc::new(gate.clone().acquire_owned().await.unwrap()));
        tracker.routed(&Caller { id: "caller".into(), label: "test".into() }, &candidate, "requested");
        drop(candidate);
        if stopping { stop.send(true).unwrap(); }
        drop(tracker);
        assert_eq!(gate.available_permits(), 1);
        assert_no_dispatch_records(&host, &activity).await;
    }
}

#[tokio::test]
async fn native_lifecycle_first_dispatch_commits_only_the_selected_candidate() {
    let (mut tracker, host, _activity, _stop) = unsent_fixture();
    select_candidate(&mut tracker, "discarded");
    select_candidate(&mut tracker, "sent");
    tracker.request_metadata(&json!({"service_tier":"priority","reasoning":{"effort":"high"}}));
    tracker.begin_attempt("http");
    // Reinforcing the current dispatch cannot create a duplicate attempt.
    tracker.begin_attempt("http");
    assert_eq!(tracker.dispatch_count, 1);
    assert_eq!(tracker.quota_account.as_deref(), Some("sent"));
    tracker.complete(200, true, Some(usage()), None).await;
    let report = recorded(&host).await;
    assert_eq!(report.account_id, "sent");
    assert_eq!(report.requested_service_tier.as_deref(), Some("priority"));
    assert_eq!(report.reasoning_effort.as_deref(), Some("high"));
    let context = report.diagnostics.unwrap();
    assert_eq!(context.attempts.len(), 1);
    assert_eq!(context.attempts[0].account_id, "sent");
    assert_eq!(context.attempts[0].transport, "http");
    assert_eq!(context.attempts[0].status, Some(200));
}

#[tokio::test]
async fn native_lifecycle_real_429_survives_rejected_or_cancelled_next_candidate() {
    for cancelled in [false, true] {
        let (mut tracker, host, _activity, _stop) = unsent_fixture();
        select_candidate(&mut tracker, "sent");
        tracker.begin_attempt("http");
        let real_error = ServiceError::new(429, "upstream_rate_limited", "actual upstream rejection")
            .with_retry_after(Some(Duration::from_secs(30)));
        tracker.attempt_error(&real_error);
        tracker.set_retry_after(real_error.retry_after);
        select_candidate(&mut tracker, "never-sent");
        tracker.request_metadata(&json!({"service_tier":"not-sent"}));
        if cancelled {
            drop(tracker);
        } else {
            tracker.fail(&ServiceError::new(503, "authorization_changed", "candidate rejected")
                .with_retry_after(Some(Duration::from_secs(90)))).await;
            drop(tracker);
        }
        let report = recorded(&host).await;
        assert_eq!(report.account_id, "sent");
        assert_eq!(report.upstream_model, "model-sent");
        assert_eq!(report.status, 429);
        assert_eq!(report.error.as_deref(), Some("upstream_rate_limited"));
        assert_eq!(report.error_message.as_deref(), Some("actual upstream rejection"));
        assert_eq!(report.retry_after, Some(Duration::from_secs(30)));
        assert_eq!(report.requested_service_tier, None);
        let context = report.diagnostics.unwrap();
        assert_eq!(context.attempts.len(), 1);
        assert_eq!(context.attempts[0].account_id, "sent");
        assert_eq!(context.attempts[0].status, Some(429));
        assert!(!context.attempts[0].success);
    }
}

#[tokio::test]
async fn native_lifecycle_local_fallback_and_handshake_do_not_create_attempts() {
    let (mut tracker, host, activity, _stop) = unsent_fixture();
    let error = ServiceError::new(426, "websocket_unavailable", "negotiate HTTP locally");
    tracker.authorization_fallback_unavailable("not-sent", "model",
        &super::super::contract::OfficialFallbackFailure {
            trigger_stage: "preflight".into(), status: 403, code: "authorization_changed".into(),
            message: None, retry_after: None,
        }, &error);
    assert!(tracker.diagnostics.as_ref().unwrap().attempts.is_empty());
    tracker.transport_fallback(&error).await;
    assert_eq!(tracker.dispatch_count, 0);
    drop(tracker);
    assert_no_dispatch_records(&host, &activity).await;
}

#[tokio::test]
async fn native_lifecycle_new_turn_resets_upstream_dispatch_evidence() {
    let (mut tracker, host, activity, _stop) = unsent_fixture();
    select_candidate(&mut tracker, "sent");
    tracker.begin_attempt("http");
    tracker.complete(200, true, None, None).await;
    let report = recorded(&host).await;
    assert_eq!(report.status, 200);
    tokio::time::timeout(Duration::from_secs(1), async {
        while activity.tasks.load(Ordering::SeqCst) > 1 { tokio::task::yield_now().await; }
    }).await.expect("previous turn's persistence finished");
    host.contexts.lock().unwrap().clear();
    tracker.start_turn().unwrap();
    tracker.context("GET", "/v1/responses", &axum::http::HeaderMap::new(), false);
    select_candidate(&mut tracker, "new-unsent");
    assert_eq!(tracker.dispatch_count, 0);
    tracker.fail(&ServiceError::new(503, "request_rebuild_failed", "new turn failed locally")).await;
    drop(tracker);
    assert_no_dispatch_records(&host, &activity).await;
}

#[tokio::test]
async fn native_lifecycle_unsent_connect_rollback_preserves_previous_real_429() {
    let (mut tracker, host, _activity, _stop) = unsent_fixture();
    select_candidate(&mut tracker, "sent");
    tracker.begin_attempt("http");
    tracker.payload("upstream_request", "http", &axum::http::HeaderMap::new(), "{\"real\":true}");
    let throttled = ServiceError::new(429, "upstream_rate_limited", "real throttle")
        .with_retry_after(Some(Duration::from_secs(30)));
    tracker.attempt_error(&throttled);
    tracker.set_retry_after(throttled.retry_after);
    let quota_started = tracker.quota_started;
    assert!(!tracker.discard_unsent_attempt(), "a settled upstream rejection cannot be discarded");
    select_candidate(&mut tracker, "connect-failed");
    tracker.begin_attempt("http");
    tracker.payload("upstream_request", "http", &axum::http::HeaderMap::new(), "{\"unsent\":true}");
    assert_eq!(tracker.upstream_attempt_count(), 2);
    assert!(tracker.discard_unsent_attempt());
    assert!(!tracker.discard_unsent_attempt(), "rollback is idempotent");
    assert!(tracker.has_upstream_attempt());
    assert_eq!(tracker.upstream_attempt_count(), 1);
    assert_eq!(tracker.quota_account.as_deref(), Some("sent"));
    assert_eq!(tracker.quota_started, quota_started);
    assert_eq!(tracker.transport_identity.as_deref(), Some("transport-sent"));
    let error = ServiceError::new(502, "upstream_unavailable", "connection refused before request send");
    tracker.fail(&error).await;
    let report = recorded(&host).await;
    assert_eq!(report.account_id, "sent");
    assert_eq!(report.status, 429);
    assert_eq!(report.error.as_deref(), Some("upstream_rate_limited"));
    assert_eq!(report.error_message.as_deref(), Some("real throttle"));
    assert_eq!(report.retry_after, Some(Duration::from_secs(30)));
    let context = report.diagnostics.unwrap();
    assert_eq!(context.attempts.len(), 1);
    assert_eq!(context.attempts[0].account_id, "sent");
    assert_eq!(context.attempts[0].status, Some(429));
    assert_eq!(context.payloads.len(), 1);
    assert_eq!(context.payloads[0].body, "{\"real\":true}");
}

#[tokio::test]
async fn native_lifecycle_first_connect_failure_can_retry_without_a_phantom_attempt() {
    for replace_candidate in [false, true] {
        let (mut tracker, host, _activity, _stop) = unsent_fixture();
        tracker.payload("client_request", "http", &axum::http::HeaderMap::new(), "{\"client\":true}");
        select_candidate(&mut tracker, "first");
        tracker.begin_attempt("http");
        tracker.payload("upstream_request", "http", &axum::http::HeaderMap::new(), "{\"unsent\":true}");
        assert!(tracker.discard_unsent_attempt());
        assert!(!tracker.has_upstream_attempt());
        assert_eq!(tracker.upstream_attempt_count(), 0);
        assert!(tracker.diagnostics.as_ref().unwrap().attempts.is_empty());
        assert_eq!(tracker.diagnostics.as_ref().unwrap().payloads.len(), 1);
        assert!(host.reports.lock().unwrap().is_empty());
        assert!(host.contexts.lock().unwrap().is_empty());
        if replace_candidate { select_candidate(&mut tracker, "second"); }
        // Without replacing the route, rollback retains the selected candidate
        // as pending and restores all metadata at the next actual dispatch.
        tracker.begin_attempt("http");
        assert_eq!(tracker.upstream_attempt_count(), 1);
        tracker.complete(200, true, None, None).await;
        let report = recorded(&host).await;
        let expected = if replace_candidate { "second" } else { "first" };
        assert_eq!(report.account_id, expected);
        assert_eq!(report.status, 200);
        let context = report.diagnostics.unwrap();
        assert_eq!(context.attempts.len(), 1);
        assert_eq!(context.attempts[0].account_id, expected);
        assert_eq!(context.attempts[0].sequence, 1);
        assert_eq!(context.attempts[0].status, Some(200));
        assert_eq!(context.payloads.len(), 1);
        assert_eq!(context.payloads[0].stage, "client_request");
    }
}

#[tokio::test]
async fn native_lifecycle_first_connect_failure_then_termination_is_unrecorded() {
    let (mut tracker, host, activity, _stop) = unsent_fixture();
    select_candidate(&mut tracker, "never-sent");
    tracker.begin_attempt("http");
    assert!(tracker.discard_unsent_attempt());
    tracker.fail(&ServiceError::new(502, "upstream_unavailable", "all connections refused")).await;
    drop(tracker);
    assert_no_dispatch_records(&host, &activity).await;
}

#[tokio::test]
async fn quota_protection_fences_the_pending_candidate_without_committing_a_send() {
    let (mut tracker, host, _activity, _stop) = unsent_fixture();
    select_candidate(&mut tracker, "discarded");
    select_candidate(&mut tracker, "selected");
    host.quota_denied.lock().unwrap().push("selected".into());
    let error = tracker.check_quota_before_send().unwrap_err();
    assert_eq!(error.code, "quota_reserved");
    assert!(error.upstream_not_sent);
    assert_eq!(*host.quota_checks.lock().unwrap(), ["selected"]);
    assert_eq!(tracker.dispatch_count, 0);
    assert!(host.reports.lock().unwrap().is_empty());

    host.quota_denied.lock().unwrap().clear();
    tracker.check_quota_before_send().unwrap();
    tracker.begin_attempt("http");
    let mut official = dispatch_route("official-selected");
    official.chatgpt_plan = true;
    tracker.routed(&Caller { id: "caller".into(), label: "test".into() }, &official, "requested");
    tracker.check_quota_before_send().unwrap();
    assert_eq!(*host.quota_checks.lock().unwrap(), ["selected", "selected"],
        "an independent official route must not inherit the prior local quota fence");

    select_candidate(&mut tracker, "retry-selected");
    host.quota_denied.lock().unwrap().push("retry-selected".into());
    assert_eq!(tracker.check_quota_before_send().unwrap_err().code, "quota_reserved");
    assert_eq!(host.quota_checks.lock().unwrap().last().unwrap(), "retry-selected");
}

#[tokio::test]
async fn failure_feedback_marker_is_scoped_to_one_dispatch_and_never_serialized() {
    let (mut tracker, _host, _activity, _stop) = unsent_fixture();
    select_candidate(&mut tracker, "a");
    tracker.begin_attempt("responses");
    tracker.mark_failure_cooldown_recorded("a");
    let first = tracker.diagnostics.as_ref().unwrap().attempts.last().unwrap();
    assert!(first.failure_cooldown_recorded);
    assert!(serde_json::to_value(first).unwrap().get("failureCooldownRecorded").is_none());
    tracker.attempt_error(&ServiceError::new(503, "upstream_unavailable", "first dispatch failed"));
    select_candidate(&mut tracker, "b");
    tracker.begin_attempt("responses");
    tracker.mark_failure_cooldown_recorded("a");
    assert!(!tracker.diagnostics.as_ref().unwrap().attempts.last().unwrap().failure_cooldown_recorded);
    tracker.mark_failure_cooldown_recorded("b");
    assert!(tracker.diagnostics.as_ref().unwrap().attempts.last().unwrap().failure_cooldown_recorded);
}

fn synthetic_unsent_failure() -> super::super::diagnostics::ConnectFailureMetadata {
    super::super::diagnostics::ConnectFailureMetadata {
        is_connect: true,
        io_error_kind: Some(super::super::diagnostics::ConnectIoErrorKind::ConnectionRefused),
        raw_os_error: Some(10061),
        ..Default::default()
    }
}

fn correlate_unsent(tracker: &mut RequestTracker) {
    let mut headers = axum::http::HeaderMap::new();
    headers.insert("thread-id", "synthetic-thread".parse().unwrap());
    headers.insert("session-id", "synthetic-session".parse().unwrap());
    tracker.context("POST", "/v1/responses", &headers, true);
    tracker.set_peer(Some("127.0.0.1".parse().unwrap()));
    tracker.report.as_mut().unwrap().peer_ip = tracker.peer_ip;
    tracker.payload("client_request", "http", &headers, "{\"input\":\"synthetic-private-body\"}");
}

async fn settle_unsent(activity: &Activity) {
    tokio::time::timeout(Duration::from_secs(1), async {
        while activity.tasks.load(Ordering::SeqCst) != 0 {
            tokio::task::yield_now().await;
        }
    }).await.expect("audit persistence finished");
}

#[tokio::test]
async fn native_lifecycle_connection_diagnostics_preserve_zero_dispatch_audit_once() {
    use super::super::diagnostics::ConnectionRecoveryStopReason as StopReason;
    let (mut tracker, host, activity, _stop) = unsent_fixture();
    correlate_unsent(&mut tracker);
    for _ in 0..3 {
        select_candidate(&mut tracker, "synthetic-secret-account");
        tracker.begin_attempt("http");
        assert!(tracker.discard_unsent_attempt_with_diagnostic(synthetic_unsent_failure()));
        assert!(!tracker.discard_unsent_attempt_with_diagnostic(synthetic_unsent_failure()));
    }
    tracker.finish_connection_recovery(StopReason::FailureLimit);
    assert_eq!(tracker.dispatch_count, 0);
    assert!(tracker.upstream_account_ids().is_empty());
    tracker.fail(&ServiceError::new(504, "network_recovery_exhausted", "Synthetic recovery ended")).await;
    drop(tracker);
    settle_unsent(&activity).await;
    assert!(host.reports.lock().unwrap().is_empty());
    assert!(host.contexts.lock().unwrap().is_empty());
    assert!(host.quotas.lock().unwrap().is_empty());
    let rejections = host.rejections.lock().unwrap();
    assert_eq!(rejections.len(), 1);
    assert!(rejections[0].usage.is_none());
    assert!(rejections[0].account_id.is_empty());
    let context = rejections[0].diagnostics.as_ref().unwrap();
    assert_eq!(context.client_thread_id.as_deref(), Some("synthetic-thread"));
    assert_eq!(context.client_session_id.as_deref(), Some("synthetic-session"));
    assert!(context.attempts.is_empty());
    assert!(context.payloads.is_empty());
    let recovery = context.connection_recovery.as_ref().unwrap();
    assert_eq!((recovery.total_attempts, recovery.dropped_attempts), (3, 0));
    assert_eq!(recovery.stop_reason, Some(StopReason::FailureLimit));
    assert!(recovery.finished_at_ms.is_some());
    for (index, attempt) in recovery.attempts.iter().enumerate() {
        assert_eq!(attempt.sequence, index as u32 + 1);
        assert!(attempt.finished_at_ms >= attempt.started_at_ms);
        assert_eq!(attempt.failure, synthetic_unsent_failure());
    }
    let encoded = serde_json::to_string(context).unwrap();
    assert!(!encoded.contains("synthetic-private-body"));
    assert!(!encoded.contains("synthetic-secret-account"));
}

#[tokio::test]
async fn native_lifecycle_connection_diagnostics_cancel_and_stop_are_nonbillable() {
    use super::super::diagnostics::ConnectionRecoveryStopReason as StopReason;
    for stopping in [false, true] {
        let (mut tracker, host, activity, stop) = unsent_fixture();
        correlate_unsent(&mut tracker);
        select_candidate(&mut tracker, "unsent");
        tracker.begin_attempt("http");
        assert!(tracker.discard_unsent_attempt_with_diagnostic(synthetic_unsent_failure()));
        if stopping { stop.send_replace(true); }
        drop(tracker);
        settle_unsent(&activity).await;
        assert!(host.reports.lock().unwrap().is_empty());
        assert!(host.contexts.lock().unwrap().is_empty());
        let reports = host.rejections.lock().unwrap();
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].status, if stopping { 503 } else { 499 });
        assert_eq!(reports[0].diagnostics.as_ref().unwrap().connection_recovery.as_ref().unwrap().stop_reason,
            Some(if stopping { StopReason::ServiceStopping } else { StopReason::ClientCancelled }));
    }
}

#[tokio::test]
async fn native_lifecycle_connection_diagnostics_recovery_retains_one_real_attempt() {
    use super::super::diagnostics::ConnectionRecoveryStopReason as StopReason;
    let (mut tracker, host, activity, _stop) = unsent_fixture();
    correlate_unsent(&mut tracker);
    select_candidate(&mut tracker, "unsent");
    tracker.begin_attempt("http");
    assert!(tracker.discard_unsent_attempt_with_diagnostic(synthetic_unsent_failure()));
    select_candidate(&mut tracker, "sent");
    tracker.begin_attempt("http");
    tracker.complete(200, true, Some(usage()), None).await;
    let report = recorded(&host).await;
    assert_eq!(report.account_id, "sent");
    assert_eq!(report.usage, Some(usage()));
    let context = report.diagnostics.unwrap();
    assert_eq!(context.attempts.len(), 1);
    assert_eq!(context.attempts[0].sequence, 1);
    assert_eq!(context.connection_recovery.unwrap().stop_reason, Some(StopReason::Recovered));
    tracker.context("POST", "/v1/responses", &axum::http::HeaderMap::new(), false);
    assert!(tracker.diagnostics.as_ref().unwrap().connection_recovery.is_none());
    drop(tracker);
    settle_unsent(&activity).await;
    assert!(host.rejections.lock().unwrap().is_empty());
}

#[tokio::test]
async fn native_lifecycle_connection_diagnostics_do_not_replace_real_429() {
    let (mut tracker, host, _activity, _stop) = unsent_fixture();
    select_candidate(&mut tracker, "sent");
    tracker.begin_attempt("http");
    tracker.attempt_error(&ServiceError::new(429, "upstream_rate_limited", "Synthetic actual throttle"));
    select_candidate(&mut tracker, "unsent");
    tracker.begin_attempt("http");
    assert!(tracker.discard_unsent_attempt_with_diagnostic(synthetic_unsent_failure()));
    tracker.fail(&ServiceError::new(502, "upstream_unavailable", "Synthetic connection failure")).await;
    let report = recorded(&host).await;
    assert_eq!(report.status, 429);
    assert_eq!(report.account_id, "sent");
    let context = report.diagnostics.unwrap();
    assert_eq!(context.attempts.len(), 1);
    assert_eq!(context.attempts[0].status, Some(429));
    assert_eq!(context.connection_recovery.unwrap().total_attempts, 1);
    assert!(host.rejections.lock().unwrap().is_empty());
}

#[test]
fn native_lifecycle_connection_diagnostics_are_bounded_and_require_unsent_proof() {
    let (mut tracker, _host, _activity, _stop) = unsent_fixture();
    select_candidate(&mut tracker, "synthetic");
    tracker.begin_attempt("http");
    assert!(!tracker.discard_unsent_attempt_with_diagnostic(Default::default()));
    assert_eq!(tracker.dispatch_count, 1);
    assert!(tracker.discard_unsent_attempt_with_diagnostic(synthetic_unsent_failure()));
    for _ in 0..39 {
        tracker.begin_attempt("http");
        assert!(tracker.discard_unsent_attempt_with_diagnostic(synthetic_unsent_failure()));
    }
    let recovery = tracker.diagnostics.as_ref().unwrap().connection_recovery.as_ref().unwrap();
    assert_eq!((recovery.total_attempts, recovery.attempts.len(), recovery.dropped_attempts), (40, 32, 8));
    assert_eq!(tracker.dispatch_count, 0);
}

#[test]
fn native_lifecycle_connection_recovery_latch_rearms_only_before_first_real_send() {
    let (mut tracker, _host, _activity, _stop) = unsent_fixture();
    select_candidate(&mut tracker, "initial-unsent");
    tracker.begin_attempt("http");
    tracker.stream_recovery_captured = true;
    assert!(tracker.discard_unsent_attempt_with_diagnostic(synthetic_unsent_failure()));
    assert_eq!(tracker.dispatch_count, 0);
    assert!(!tracker.stream_recovery_captured);

    // Builder failures are not the typed network path granted this exception.
    tracker.begin_attempt("http");
    tracker.stream_recovery_captured = true;
    let mut builder = synthetic_unsent_failure();
    builder.is_builder = true;
    assert!(tracker.discard_unsent_attempt_with_diagnostic(builder));
    assert!(tracker.stream_recovery_captured);

    // Earlier history must retain the latch even if diagnostic rows were bounded.
    tracker.earlier_attempt_accounts.insert("previously-sent".into());
    tracker.begin_attempt("http");
    assert!(tracker.discard_unsent_attempt_with_diagnostic(synthetic_unsent_failure()));
    assert_eq!(tracker.dispatch_count, 0);
    assert!(tracker.stream_recovery_captured);
}

#[test]
fn native_lifecycle_connection_recovery_latch_never_rearms_after_real_send() {
    let (mut tracker, _host, _activity, _stop) = unsent_fixture();
    select_candidate(&mut tracker, "sent");
    tracker.begin_attempt("http");
    tracker.stream_recovery_captured = true;
    tracker.attempt_error(&ServiceError::new(429, "upstream_rate_limited", "Synthetic actual throttle"));
    select_candidate(&mut tracker, "unsent");
    tracker.begin_attempt("http");
    assert!(tracker.discard_unsent_attempt_with_diagnostic(synthetic_unsent_failure()));
    assert_eq!(tracker.dispatch_count, 1);
    assert!(tracker.stream_recovery_captured);
    assert!(!tracker.discard_unsent_attempt_with_diagnostic(synthetic_unsent_failure()));
    assert!(tracker.stream_recovery_captured);
}
