//! End-to-end localhost coverage for the decoded native Responses upload gate.
//!
//! These tests deliberately send real, large JSON bodies through `start` and a
//! loopback upstream.  The ignored stress case reuses immutable `Bytes` values
//! so thirty callers do not allocate thirty copies of the request body.
use super::contract::{
    Caller, ExecutionPolicy, Host, RequestReport, Route, RouteRequest, ServiceError, WireApi,
};
use super::{start, Options};
use axum::{
    body::{Body, Bytes},
    extract::{Request, State},
    response::Response,
    Router,
};
use futures_util::{future::BoxFuture, stream};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio::{net::TcpListener, sync::Notify, task::JoinHandle};

const MIB: usize = 1024 * 1024;
const LARGE_THRESHOLD: usize = 20 * MIB;
const DEFAULT_STRESS_MIB: f64 = 54.6;
const REQUEST_WATCHDOG: Duration = Duration::from_secs(360);
const CASE_WATCHDOG: Duration = Duration::from_secs(360);

#[path = "admission_loopback_tests.rs"]
mod admission_loopback_tests;

fn update_max(target: &AtomicUsize, value: usize) {
    let mut current = target.load(Ordering::Relaxed);
    while value > current {
        match target.compare_exchange_weak(current, value, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => break,
            Err(next) => current = next,
        }
    }
}

fn event_created() -> Value {
    json!({"type":"response.created","response":{"id":"large-upload-fixture","status":"in_progress"}})
}

fn event_completed(compact: bool) -> Value {
    let output = compact
        .then(|| json!([{"type":"compaction","encrypted_content":"fixture"}]))
        .unwrap_or_else(|| json!([]));
    json!({
        "type":"response.completed",
        "response":{"id":"large-upload-fixture","status":"completed","output":output}
    })
}

/// The fake provider keeps enough state to distinguish pre-header admission
/// from the downstream response stream.  A stream can stay open after the
/// upload lease is released without inflating `pre_header_active`.
struct UpstreamState {
    audit_bodies: Mutex<Option<Vec<Value>>>,
    synthetic_slow_headers: AtomicBool,
    reject_ultra: AtomicBool,
    disconnect_once: AtomicBool,
    reject_once: AtomicBool,
    large_seen: AtomicUsize,
    pre_header_active: AtomicUsize,
    pre_header_peak: AtomicUsize,
    stream_active: AtomicUsize,
    stream_peak: AtomicUsize,
    records: Mutex<Vec<(String, usize)>>,
    started: Notify,
    initial_headers_released: AtomicBool,
    release_initial_headers: Notify,
    initial_streams_released: AtomicBool,
    release_initial_streams: Notify,
    stream_hold: Duration,
    initial_blocked_large: usize,
}

impl UpstreamState {
    fn new(stream_hold: Duration, initial_blocked_large: usize) -> Arc<Self> {
        Arc::new(Self {
            audit_bodies: Mutex::new(None),
            synthetic_slow_headers: AtomicBool::new(false),
            reject_ultra: AtomicBool::new(false),
            disconnect_once: AtomicBool::new(false),
            reject_once: AtomicBool::new(false),
            large_seen: AtomicUsize::new(0),
            pre_header_active: AtomicUsize::new(0),
            pre_header_peak: AtomicUsize::new(0),
            stream_active: AtomicUsize::new(0),
            stream_peak: AtomicUsize::new(0),
            records: Mutex::new(Vec::new()),
            started: Notify::new(),
            initial_headers_released: AtomicBool::new(false),
            release_initial_headers: Notify::new(),
            initial_streams_released: AtomicBool::new(false),
            release_initial_streams: Notify::new(),
            stream_hold,
            initial_blocked_large,
        })
    }

    async fn wait_large(&self, target: usize) {
        loop {
            if self.large_seen.load(Ordering::Acquire) >= target {
                return;
            }
            let notified = self.started.notified();
            if self.large_seen.load(Ordering::Acquire) >= target {
                return;
            }
            notified.await;
        }
    }

    fn release_initial_headers(&self) {
        self.initial_headers_released.store(true, Ordering::Release);
        self.release_initial_headers.notify_waiters();
    }

    async fn wait_for_initial_headers(&self) {
        while !self.initial_headers_released.load(Ordering::Acquire) {
            let notified = self.release_initial_headers.notified();
            if self.initial_headers_released.load(Ordering::Acquire) {
                return;
            }
            notified.await;
        }
    }

    fn release_initial_streams(&self) {
        self.initial_streams_released.store(true, Ordering::Release);
        self.release_initial_streams.notify_waiters();
    }

    async fn wait_for_initial_streams(&self) {
        while !self.initial_streams_released.load(Ordering::Acquire) {
            let notified = self.release_initial_streams.notified();
            if self.initial_streams_released.load(Ordering::Acquire) {
                return;
            }
            notified.await;
        }
    }
}

async fn upstream(State(state): State<Arc<UpstreamState>>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    let path = parts.uri.path().to_owned();
    let bytes = body
        .collect()
        .await
        .expect("loopback upstream request body must be readable")
        .to_bytes();
    let size = bytes.len();
    if let Some(v) = state.audit_bodies.lock().unwrap().as_mut() {
        v.push(serde_json::from_slice(&bytes).expect("synthetic body"));
    }
    drop(bytes);
    state.records.lock().unwrap().push((path.clone(), size));

    let compact = path.ends_with("/compact");
    let is_large = size >= LARGE_THRESHOLD;
    let mut large_index = None;
    if is_large {
        let active = state.pre_header_active.fetch_add(1, Ordering::AcqRel) + 1;
        large_index = Some(state.large_seen.fetch_add(1, Ordering::AcqRel));
        update_max(&state.pre_header_peak, active);
        // Publish acquisition before parking.  The test waits until the first
        // two upstream requests are genuinely inside the header gate.
        state.started.notify_waiters();
        if large_index.is_some_and(|index| index < state.initial_blocked_large) {
            state.wait_for_initial_headers().await;
        } else if state.synthetic_slow_headers.load(Ordering::Acquire) {
            tokio::time::sleep(Duration::from_secs(35)).await;
        } else {
            tokio::time::sleep(Duration::from_millis(80)).await;
        }
        state.pre_header_active.fetch_sub(1, Ordering::AcqRel);
        if state.reject_ultra.swap(false, Ordering::AcqRel) {
            return Response::builder().status(400).header("content-type", "application/json")
                .body(Body::from(json!({"error": {
                    "code": "invalid_value", "type": "invalid_request_error", "param": "reasoning.effort",
                    "message": "Invalid value: 'ultra'. Supported values are: 'none', 'minimal', 'low', 'medium', 'high', 'xhigh', and 'max'."
                }}).to_string())).unwrap();
        }
        if state.disconnect_once.swap(false, Ordering::AcqRel) {
            let frames = stream::once(async move {
                Ok::<_, std::io::Error>(Bytes::from(format!("data: {}\n\n", event_created())))
            });
            let end = stream::once(async move {
                state.wait_for_initial_streams().await;
                Ok::<_, std::io::Error>(Bytes::new())
            });
            use futures_util::StreamExt;
            return Response::builder()
                .header("content-type", "text/event-stream")
                .body(Body::from_stream(frames.chain(end)))
                .unwrap();
        }
        if state.reject_once.swap(false, Ordering::AcqRel) {
            return Response::builder()
                .status(503)
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"error":{"message":"fixture capacity","code":"server_is_overloaded"}}"#,
                ))
                .unwrap();
        }
    }

    let active = state.stream_active.fetch_add(1, Ordering::AcqRel) + 1;
    update_max(&state.stream_peak, active);
    let hold = state.stream_hold;
    let hold_initial_stream = large_index.is_some_and(|index| index < state.initial_blocked_large);
    let stream_state = state.clone();
    let stream = stream::once(async move {
        if hold_initial_stream {
            stream_state.wait_for_initial_streams().await;
        }
        if !hold.is_zero() {
            tokio::time::sleep(hold).await;
        }
        stream_state.stream_active.fetch_sub(1, Ordering::AcqRel);
        let created = event_created();
        let completed = event_completed(compact);
        Ok::<Bytes, std::io::Error>(Bytes::from(format!(
            "data: {created}\n\ndata: {completed}\n\n"
        )))
    });
    Response::builder()
        .header("content-type", "text/event-stream")
        .header("cache-control", "no-cache")
        .body(Body::from_stream(stream))
        .expect("fixture response must be valid")
}

struct FixtureHost {
    base: String,
    policy: ExecutionPolicy,
    account_gate: Option<Arc<tokio::sync::Semaphore>>,
    reserve_quota: AtomicBool,
    route_calls: AtomicUsize,
    reports: Mutex<Vec<RequestReport>>,
}

impl Host for FixtureHost {
    fn authorize<'a>(&'a self, _bearer: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>> {
        Box::pin(async {
            Ok(Caller {
                id: "large-upload-http-test".into(),
                label: "large-upload-http-test".into(),
            })
        })
    }

    fn models<'a>(&'a self, _caller: &'a Caller) -> BoxFuture<'a, Result<Value, ServiceError>> {
        Box::pin(async { Ok(json!({"data":[]})) })
    }

    fn execution_policy(&self) -> BoxFuture<'_, Result<ExecutionPolicy, ServiceError>> {
        let policy = self.policy.clone();
        Box::pin(async move { Ok(policy) })
    }

    fn route<'a>(
        &'a self,
        _caller: &'a Caller,
        request: RouteRequest,
    ) -> BoxFuture<'a, Result<Route, ServiceError>> {
        let base = self.base.clone();
        Box::pin(async move {
            self.route_calls.fetch_add(1, Ordering::AcqRel);
            let permit: Option<Arc<dyn Send + Sync>> = match self.account_gate.clone() {
                Some(gate) => Some(Arc::new(gate.acquire_owned().await.unwrap())),
                None => None,
            };
            Ok(Route {
                session_affinity: None,
                account_id: if request
                    .excluded_account_ids
                    .iter()
                    .any(|id| id == "fixture")
                {
                    "backup".into()
                } else {
                    "fixture".into()
                },
                continuity_account_id: None,
                owner_id: "large-upload-owner".into(),
                installation_profile: None,
                transport_identity: None,
                official_authorization_revision: None,
                official_registration_id: None,
                client_tool_search: None,
                official_fallback_registration_id: None,
                official_fallback_authorization_revision: None,
                authorization_scope_fingerprint: None,
                official_fallback_failure: None,
                base_url: base,
                chatgpt: request.model == "gpt-6.3-astra",
                model: request.model,
                headers: Default::default(),
                client: reqwest::Client::builder().no_proxy().build().unwrap(),
                proxy_url: None,
                proxy_route: None,
                chatgpt_plan: false,
                wire_api: WireApi::Responses,
                compact_endpoint: None,
                websocket_endpoint: None,
                default_service_tier: None,
                permit,
            })
        })
    }

    fn check_quota_before_send(&self, account: &str, _caller: &Caller, _model: &str) -> Result<(), ServiceError> {
        if account == "fixture" && self.reserve_quota.load(Ordering::Acquire) {
            return Err(ServiceError::new(429, "quota_reserved", "fixture quota"));
        }
        Ok(())
    }

    // The gateway records local pre-dispatch failures separately from sends.
    fn record_rejection(&self, report: RequestReport) -> BoxFuture<'_, ()> {
        self.record(report)
    }

    fn record(&self, report: RequestReport) -> BoxFuture<'_, ()> {
        let reports = &self.reports;
        Box::pin(async move {
            reports.lock().unwrap().push(report);
        })
    }
}

struct Fixture {
    handle: super::Handle,
    host: Arc<FixtureHost>,
    upstream: Arc<UpstreamState>,
    upstream_task: JoinHandle<()>,
    temp: TempDir,
}

impl Fixture {
    async fn start(stream_hold: Duration, initial_blocked_large: usize) -> Self {
        Self::with_gate(stream_hold, initial_blocked_large, None).await
    }

    async fn with_gate(
        stream_hold: Duration,
        initial_blocked_large: usize,
        account_gate: Option<Arc<tokio::sync::Semaphore>>,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let upstream = UpstreamState::new(stream_hold, initial_blocked_large);
        let app = Router::new()
            .fallback(self::upstream)
            .with_state(upstream.clone());
        let upstream_task = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let host = Arc::new(FixtureHost {
            base,
            policy: ExecutionPolicy {
                status_retries: 1,
                status_retry_base_delay: if account_gate.is_some() {
                    Duration::from_secs(2)
                } else {
                    Duration::from_millis(100)
                },
                status_retry_max_delay: Duration::from_secs(2),
                open_timeout: Duration::from_secs(360),
                idle_timeout: Duration::from_secs(360),
                total_timeout: Duration::from_secs(360),
                ..Default::default()
            },
            account_gate,
            reserve_quota: AtomicBool::new(false),
            route_calls: AtomicUsize::new(0),
            reports: Mutex::new(Vec::new()),
        });
        let temp = tempfile::tempdir().unwrap();
        let handle = start(
            "127.0.0.1:0".parse().unwrap(),
            host.clone(),
            temp.path().join("identity.sqlite"),
            Options::default(),
        )
        .await
        .unwrap();
        handle.upload_queue().enable_for_test();
        Self {
            handle,
            host,
            upstream,
            upstream_task,
            temp,
        }
    }

    async fn wait_large(&self, target: usize) {
        tokio::time::timeout(CASE_WATCHDOG, self.upstream.wait_large(target))
            .await
            .expect("loopback upstream did not receive the expected large request count");
    }

    async fn wait_reports(&self, target: usize) {
        tokio::time::timeout(Duration::from_secs(15), async {
            while self.host.reports.lock().unwrap().len() < target {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("request reports did not settle");
    }

    async fn wait_queued(&self, count: usize) {
        tokio::time::timeout(Duration::from_secs(35), async {
            loop {
                let (active, waiting, _) = self.handle.upload_counters();
                if active == 2 && waiting == count {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("admission stalled {:?}", self.handle.upload_counters()));
    }

    async fn finish(mut self) {
        self.handle
            .shutdown(Duration::from_secs(10))
            .await
            .expect("native HTTP fixture should shut down");
        assert_eq!(self.handle.upload_pre_output_bytes(), 0);
        self.upstream_task.abort();
        let _ = self.upstream_task.await;
        let _ = self.temp;
    }
}

fn shared_payload(size_mib: f64) -> Bytes {
    let content = "x".repeat((size_mib * MIB as f64).round() as usize);
    Bytes::from(
        serde_json::to_vec(&json!({
            "model":"model",
            "input":[{"role":"user","content":content}],
            "stream":true
        }))
        .expect("large fixture JSON must serialize"),
    )
}

fn small_payload() -> Bytes {
    Bytes::from_static(br#"{"model":"model","input":[],"stream":true}"#)
}

#[tokio::test]
async fn duplicate_during_headers_has_one_wire_send() {
    let f = Fixture::start(Duration::ZERO, 1).await;
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(25)).build().unwrap();
    let url = format!("http://{}/v1/responses", f.handle.addr);
    let payload = shared_payload(20.1);
    let post = || client.post(&url).bearer_auth("large-upload-fixture")
        .header("x-cockpit-request-id", "untrusted-inbound")
        .header("content-type", "application/json")
        .header("idempotency-key", "blocked-at-headers")
        .body(payload.clone()).send();
    let (original, ()) = tokio::join!(post(), async {
        tokio::time::timeout(Duration::from_secs(20), f.wait_large(1)).await.unwrap();
        let duplicate = post().await.unwrap();
        assert_eq!(duplicate.status(), 409);
        assert!(uuid::Uuid::parse_str(duplicate.headers()["x-cockpit-request-id"].to_str().unwrap()).is_ok());
        assert_eq!(duplicate.headers()["x-should-retry"], "false");
        assert!(duplicate.text().await.unwrap().contains("request_in_progress"));
        f.upstream.release_initial_headers();
        f.upstream.release_initial_streams();
    });
    let original = original.unwrap();
    assert_eq!(original.status(), 200);
    let first_id = original.headers()["x-cockpit-request-id"].to_str().unwrap().to_string();
    assert!(original.text().await.unwrap().contains("response.completed"));
    f.wait_reports(2).await;
    assert_eq!(f.upstream.records.lock().unwrap().len(), 1);
    assert!(f.host.reports.lock().unwrap().iter().any(|r| r.success &&
        r.diagnostics.as_ref().is_some_and(|ctx| ctx.request_id==first_id)));
    f.finish().await;
}

#[tokio::test]
#[ignore = "real local 30s admission boundary, no upstream should be reached"]
async fn http_keyed_queue_deadline_returns_a_trace_and_no_second_wait() {
    let f = Fixture::start(Duration::ZERO, 0).await;
    let q = f.handle.upload_queue();
    q.minimum_wait_for_test();
    let a = q.reserve_test_retry(22 * MIB as u64).await;
    let b = q.reserve_test_retry(22 * MIB as u64).await;
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(45)).build().unwrap();
    let url = format!("http://{}/v1/responses", f.handle.addr);
    let payload = shared_payload(22.0);
    let mut ids = std::collections::HashSet::new();
    for i in 0..3 {
        let before = Instant::now();
        let r = client.post(&url).bearer_auth("large-upload-fixture")
            .header("content-type","application/json")
            .header("idempotency-key","queue-timeout")
            .body(payload.clone()).send().await.unwrap();
        let id = r.headers()["x-cockpit-request-id"].to_str().unwrap().to_string();
        assert!(uuid::Uuid::parse_str(&id).is_ok() && ids.insert(id));
        assert_eq!(r.headers()["x-should-retry"], "false");
        if i == 0 {
            assert!(before.elapsed() >= Duration::from_secs(30));
            assert_eq!(r.status(), 429);
            assert_eq!(r.headers()["retry-after"], "10");
            let body = r.text().await.unwrap();
            assert_eq!(body.len(), 167);
            assert!(body.contains("large_upload_queue_timeout"));
        } else {
            assert!(before.elapsed() < Duration::from_secs(5));
            assert_eq!(r.status(), 409);
            assert!(r.text().await.unwrap().contains("local_queue_budget_spent"));
        }
        assert_eq!(f.handle.upload_waiting_bytes(), 0);
    }
    f.wait_reports(3).await;
    {
        let reports = f.host.reports.lock().unwrap();
        assert_eq!(reports.len(),3);
        for r in reports.iter() {
            let ctx = r.diagnostics.as_ref().unwrap();
            assert!(!r.success && ctx.attempts.is_empty() && ctx.payloads.is_empty());
            assert!(ids.remove(&ctx.request_id));
            if r.status == 429 { assert_eq!(ctx.failure_phase.as_deref(), Some("preparation")); }
        }
        assert!(ids.is_empty());
    }
    assert!(f.upstream.records.lock().unwrap().is_empty());
    drop((a,b));
    assert_eq!(f.handle.upload_counters(), (0,0,2));
    f.finish().await;
}

async fn submit(
    client: reqwest::Client,
    addr: std::net::SocketAddr,
    endpoint: &'static str,
    payload: Bytes,
) -> Result<(u16, String), String> {
    let response = tokio::time::timeout(
        REQUEST_WATCHDOG,
        client
            .post(format!("http://{addr}{endpoint}"))
            .bearer_auth("large-upload-fixture")
            .header("content-type", "application/json")
            .body(payload)
            .send(),
    )
    .await
    .map_err(|_| "downstream request exceeded watchdog".to_owned())?
    .map_err(|error| error.to_string())?;
    let status = response.status().as_u16();
    let body = tokio::time::timeout(REQUEST_WATCHDOG, response.text())
        .await
        .map_err(|_| "downstream response exceeded watchdog".to_owned())?
        .map_err(|error| error.to_string())?;
    Ok((status, body))
}

async fn collect_task(
    task: JoinHandle<Result<(u16, String), String>>,
) -> Result<(u16, String), String> {
    task.await.map_err(|error| error.to_string())?
}

async fn assert_success(task: JoinHandle<Result<(u16, String), String>>) {
    let (status, body) = tokio::time::timeout(REQUEST_WATCHDOG, collect_task(task))
        .await
        .expect("downstream request task exceeded watchdog")
        .expect("downstream request failed");
    assert_eq!(status, 200, "fixture request failed: {body}");
}

async fn run_alias_case(endpoint: &'static str) {
    let fixture = Fixture::start(Duration::from_millis(250), 2).await;
    let client = reqwest::Client::builder()
        .no_proxy()
        .pool_max_idle_per_host(64)
        .build()
        .unwrap();
    let payload = shared_payload(22.0);
    let first = tokio::spawn(submit(
        client.clone(),
        fixture.handle.addr,
        endpoint,
        payload.clone(),
    ));
    let second = tokio::spawn(submit(
        client.clone(),
        fixture.handle.addr,
        endpoint,
        payload.clone(),
    ));
    fixture.wait_large(2).await;

    let third = tokio::spawn(submit(
        client.clone(),
        fixture.handle.addr,
        endpoint,
        payload,
    ));
    let small = tokio::spawn(submit(
        client,
        fixture.handle.addr,
        endpoint,
        small_payload(),
    ));
    fixture.wait_queued(1).await;
    assert_eq!(fixture.upstream.large_seen.load(Ordering::Acquire), 2);
    assert_eq!(
        fixture.upstream.pre_header_active.load(Ordering::Acquire),
        2
    );

    // The small request is below the gate and may complete while both large
    // bodies are still waiting for their upstream response headers.
    assert_success(small).await;
    fixture.upstream.release_initial_headers();
    // Keep both first response bodies blocked until a fresh large upload has
    // reached the upstream.  A permit held for streaming would deadlock here.
    fixture.wait_large(3).await;
    assert!(fixture.upstream.stream_active.load(Ordering::Acquire) >= 2);
    fixture.upstream.release_initial_streams();
    assert_success(first).await;
    assert_success(second).await;
    assert_success(third).await;

    let records = fixture.upstream.records.lock().unwrap().clone();
    assert_eq!(records.len(), 4, "each alias request reaches upstream once");
    assert!(fixture.upstream.pre_header_peak.load(Ordering::Acquire) <= 3);
    fixture.wait_reports(4).await;
    let reports = fixture.host.reports.lock().unwrap();
    assert_eq!(
        reports.len(),
        4,
        "every downstream request is recorded once"
    );
    assert!(reports.iter().all(|report| report.success));
    drop(reports);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "large localhost upload test; run explicitly"]
async fn large_upload_http_gate_covers_responses_aliases_and_compact() {
    for endpoint in [
        "/v1/responses",
        "/responses",
        "/v1/responses/compact",
        "/responses/compact",
        "/v1/chat/completions/v1/responses",
        "/v1/chat/completions/v1/responses/compact",
    ] {
        run_alias_case(endpoint).await;
    }
}

fn stress_batch() -> usize {
    std::env::var("COCKPIT_LARGE_UPLOAD_STRESS_BATCH")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|value: &usize| (3..=30).contains(value))
        .unwrap_or(30)
}

fn stress_mib() -> f64 {
    let Ok(value) = std::env::var("COCKPIT_LARGE_UPLOAD_STRESS_MIB") else {
        return DEFAULT_STRESS_MIB;
    };
    let size: f64 = value
        .parse()
        .expect("Expected MiB for the local stress fixture");
    assert!(
        (20.0..=256.0).contains(&size),
        "Local stress fixture expects 20..=256 MiB"
    );
    size
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "30 large localhost uploads; configure batch and size with COCKPIT_LARGE_UPLOAD_STRESS_*"]
async fn large_upload_http_stress_reuses_bodies_without_loss_or_replay() {
    let batch = stress_batch();
    let size_mib = stress_mib();
    let started_at = Instant::now();
    let fixture = Fixture::start(Duration::from_millis(180), 2).await;
    let client = reqwest::Client::builder()
        .no_proxy()
        .pool_max_idle_per_host(batch + 4)
        .build()
        .unwrap();
    // One immutable allocation is shared by every task.  Reqwest/Bytes clones
    // are reference-counted, while the upstream collects only its live body.
    let payload = shared_payload(size_mib);
    assert!(payload.len() >= LARGE_THRESHOLD);

    let mut tasks = Vec::with_capacity(batch + 1);
    tasks.push(tokio::spawn(submit(
        client.clone(),
        fixture.handle.addr,
        "/v1/responses",
        payload.clone(),
    )));
    tasks.push(tokio::spawn(submit(
        client.clone(),
        fixture.handle.addr,
        "/v1/responses",
        payload.clone(),
    )));
    fixture.wait_large(2).await;
    for _ in 2..batch {
        tasks.push(tokio::spawn(submit(
            client.clone(),
            fixture.handle.addr,
            "/v1/responses",
            payload.clone(),
        )));
    }
    let small = tokio::spawn(submit(
        client,
        fixture.handle.addr,
        "/v1/responses",
        small_payload(),
    ));

    fixture.wait_queued(batch - 2).await;
    let reserved = fixture.handle.upload_waiting_bytes();
    let waiters = (batch - 2) as u64;
    // The wire size can be much greater than the prefix and the combined
    // requests can exceed 4 GiB. Only retained prefixes count while parked.
    assert!(reserved >= waiters * LARGE_THRESHOLD as u64);
    assert!(reserved <= waiters * (LARGE_THRESHOLD + MIB) as u64);
    println!(
        "held_start={:?} decoded_body_bytes={} queued_prefix_bytes={reserved}",
        fixture.handle.upload_counters(),
        payload.len()
    );
    assert_eq!(fixture.upstream.large_seen.load(Ordering::Acquire), 2);
    assert_eq!(
        fixture.upstream.pre_header_active.load(Ordering::Acquire),
        2
    );
    assert_success(small).await;

    // Releasing the first two headers frees their upload leases.  The stream
    // bodies remain open for a moment, proving that continuous output does not
    // hold the large-upload gate forever.
    fixture.upstream.release_initial_headers();
    fixture.wait_large(3).await;
    assert!(fixture.upstream.stream_active.load(Ordering::Acquire) >= 2);
    fixture.upstream.release_initial_streams();
    fixture.wait_large(batch).await;
    for task in tasks {
        assert_success(task).await;
    }

    let elapsed = started_at.elapsed();
    let records = fixture.upstream.records.lock().unwrap().clone();
    let pre_header_peak = fixture.upstream.pre_header_peak.load(Ordering::Acquire);
    let stream_peak = fixture.upstream.stream_peak.load(Ordering::Acquire);
    assert_eq!(records.len(), batch + 1, "no request was lost or replayed");
    assert!(
        records
            .iter()
            .filter(|(_, size)| *size >= LARGE_THRESHOLD)
            .count()
            == batch
    );
    assert!(
        pre_header_peak <= 3,
        "large upload admission exceeded its limit: {pre_header_peak}"
    );
    assert!(
        stream_peak >= 3,
        "the gated initial streams never overlapped a later upload"
    );
    fixture.wait_reports(batch + 1).await;
    assert_eq!(fixture.handle.upload_counters(), (0, 0, batch as u64));
    assert_eq!(fixture.handle.upload_waiting_bytes(), 0);
    let reports = fixture.host.reports.lock().unwrap();
    assert_eq!(reports.len(), batch + 1, "all requests produced one report");
    assert!(reports.iter().all(|report| report.success));
    drop(reports);
    println!(
        "LARGE_UPLOAD_STRESS batch={batch} size_mib={size_mib} elapsed_ms={} pre_header_peak={pre_header_peak} stream_peak={stream_peak} upstream_requests={}",
        elapsed.as_millis(),
        records.len(),
    );
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "real 22 MiB request, localhost only"]
async fn large_upload_http_503_rejoins_queue_once() {
    let fixture = Fixture::start(Duration::ZERO, 0).await;
    fixture.upstream.reject_once.store(true, Ordering::Release);
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let task = tokio::spawn(submit(
        client,
        fixture.handle.addr,
        "/v1/responses",
        shared_payload(22.0),
    ));
    assert_success(task).await;
    fixture.wait_reports(1).await;
    assert_eq!(fixture.upstream.large_seen.load(Ordering::Acquire), 2);
    assert_eq!(fixture.handle.upload_counters(), (0, 0, 2));
    assert!(fixture.host.reports.lock().unwrap()[0].success);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "local slow body, cancellation and queue budget regression"]
async fn large_upload_http_admission_pauses_body_clock_and_releases_disconnects() {
    use tokio::io::AsyncWriteExt;
    let fixture = Fixture::start(Duration::ZERO, 2).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let payload = shared_payload(22.0);
    let launch = || {
        tokio::spawn(submit(
            client.clone(),
            fixture.handle.addr,
            "/v1/responses",
            payload.clone(),
        ))
    };
    let a = launch();
    let b = launch();
    fixture.wait_large(2).await;
    fixture.handle.set_timeouts(
        Duration::from_secs(2),
        Duration::from_secs(30),
        Duration::from_secs(180),
    );
    // Send exactly the queue threshold, leaving the HTTP request unfinished.
    // Neither waiting for a slot nor disconnecting may create a provider call.
    let mut socket = tokio::net::TcpStream::connect(fixture.handle.addr)
        .await
        .unwrap();
    socket.write_all(format!(
        "POST /v1/responses HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer fixture\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        payload.len()
    ).as_bytes()).await.unwrap();
    socket.write_all(&payload[..LARGE_THRESHOLD]).await.unwrap();
    fixture.wait_queued(1).await;
    let c = launch();
    fixture.wait_queued(2).await;
    tokio::time::sleep(Duration::from_millis(2400)).await;
    assert_eq!(fixture.handle.upload_counters(), (2, 2, 2));
    drop(socket);
    fixture.upstream.release_initial_headers();
    fixture.upstream.release_initial_streams();
    assert_success(a).await;
    assert_success(b).await;
    assert_success(c).await;
    fixture.wait_reports(4).await;
    assert_eq!(fixture.handle.upload_waiting_bytes(), 0);
    let (busy, waiting, _) = fixture.handle.upload_counters();
    assert_eq!((busy, waiting), (0, 0));
    assert_eq!(fixture.upstream.records.lock().unwrap().len(), 3);
    assert_eq!(fixture.host.route_calls.load(Ordering::Acquire), 3);
    assert_eq!(
        fixture
            .host
            .reports
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.success)
            .count(),
        3
    );
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "compressed JSON larger than 20 MiB when decoded, localhost only"]
async fn large_upload_http_counts_decoded_bytes_and_releases_invalid_json() {
    let fixture = Fixture::start(Duration::ZERO, 0).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let payload = shared_payload(22.0);
    for (bytes, expected) in [(&payload[..payload.len() - 1], 400), (&payload[..], 200)] {
        let compressed = zstd::stream::encode_all(bytes, 1).unwrap();
        assert!(compressed.len() < MIB);
        let response = client
            .post(format!("http://{}/v1/responses", fixture.handle.addr))
            .bearer_auth("large-upload-fixture")
            .header("content-type", "application/json")
            .header("content-encoding", "zstd")
            .body(compressed)
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), expected);
        let _ = response.bytes().await.unwrap();
    }
    fixture.wait_reports(2).await;
    let mut statuses: Vec<_> = fixture
        .host
        .reports
        .lock()
        .unwrap()
        .iter()
        .map(|r| r.status)
        .collect();
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 400]);
    assert_eq!(fixture.upstream.large_seen.load(Ordering::Acquire), 1);
    assert_eq!(fixture.handle.upload_counters(), (0, 0, 2));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "three 22 MiB requests, one shared account, localhost only"]
async fn large_upload_http_retry_does_not_deadlock_two_account_waiters() {
    let gate = Arc::new(tokio::sync::Semaphore::new(1));
    let fixture = Fixture::with_gate(Duration::ZERO, 1, Some(gate.clone())).await;
    fixture.upstream.reject_once.store(true, Ordering::Release);
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let payload = shared_payload(22.0);
    let launch = || {
        tokio::spawn(submit(
            client.clone(),
            fixture.handle.addr,
            "/v1/responses",
            payload.clone(),
        ))
    };
    let first = launch();
    fixture.wait_large(1).await;
    let second = launch();
    let third = launch();
    tokio::time::timeout(Duration::from_secs(20), async {
        while fixture.host.route_calls.load(Ordering::Acquire) < 2
            || fixture.handle.upload_counters().1 != 1
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("second request must wait for the account and third for preparation");
    // The first response is 503. Its one authorized retry retains the account.
    // Both preparation slots can now be occupied by waiters for that account.
    fixture.upstream.release_initial_headers();
    tokio::time::timeout(Duration::from_secs(30), async {
        while fixture.host.route_calls.load(Ordering::Acquire) < 3 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(fixture.upstream.large_seen.load(Ordering::Acquire), 1);
        assert_eq!(gate.available_permits(), 0);
        assert_success(first).await;
        assert_success(second).await;
        assert_success(third).await;
    })
    .await
    .expect("retry waited behind its own account waiters");
    fixture.wait_reports(3).await;
    assert_eq!(fixture.upstream.large_seen.load(Ordering::Acquire), 4);
    assert_eq!(fixture.handle.upload_counters(), (0, 0, 4));
    assert_eq!(gate.available_permits(), 1);
    assert!(fixture
        .host
        .reports
        .lock()
        .unwrap()
        .iter()
        .all(|report| report.success));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn large_upload_after_visible_metadata_never_resubmits_ambiguous_work() {
    let fixture = Fixture::start(Duration::ZERO, 0).await;
    fixture
        .upstream
        .disconnect_once
        .store(true, Ordering::Release);
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(45))
        .build()
        .unwrap();
    let mut response = client
        .post(format!("http://{}/v1/responses", fixture.handle.addr))
        .bearer_auth("large-upload-fixture")
        .header("content-type", "application/json")
        .header("originator", "codex_cli_rs")
        .body(shared_payload(21.0))
        .send()
        .await
        .unwrap();
    let mut prefix = String::new();
    while !prefix.contains("response.created") {
        let chunk = response.chunk().await.unwrap().expect("control metadata");
        prefix.push_str(&String::from_utf8_lossy(&chunk));
    }
    assert_eq!(fixture.handle.upload_counters(), (0, 0, 1));
    fixture.upstream.release_initial_streams();
    let output = response.text().await.unwrap();
    assert!(!output.contains("response.completed"), "{output}");
    assert!(output.contains("error") || output.contains("failed"), "{output}");
    fixture.wait_reports(1).await;
    assert_eq!(fixture.upstream.large_seen.load(Ordering::Acquire), 1);
    assert_eq!(fixture.handle.upload_counters(), (0, 0, 1));
    assert!(!fixture.host.reports.lock().unwrap()[0].success);
    fixture.finish().await;
}

fn astra_upload(fixture: &Fixture) -> JoinHandle<Result<(u16, String), String>> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(45))
        .build()
        .unwrap();
    let payload = json!({
        "model":"gpt-6.3-astra", "stream":true,
        "reasoning":{"effort":"ultra"},
        "input":[{"type":"message","role":"user","content":[{"type":"input_text","text":"x".repeat(21*MIB)}]}]
    });
    tokio::spawn(submit(
        client,
        fixture.handle.addr,
        "/v1/responses",
        Bytes::from(serde_json::to_vec(&payload).unwrap()),
    ))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn large_upload_ultra_retry_at_capacity_preserves_rejection() {
    let fixture = Fixture::start(Duration::ZERO, 1).await;
    fixture.upstream.reject_ultra.store(true, Ordering::Release);
    let task = astra_upload(&fixture);
    let queue = fixture.handle.upload_queue();
    tokio::time::timeout(Duration::from_secs(30), fixture.upstream.wait_large(1))
        .await
        .unwrap();
    let other = queue.reserve_test_retry(1).await;
    // One earlier sender accounts for the entire waiting budget without
    // allocating a 4 GiB payload. Keep its ticket pending until the response.
    let mut waiting = Box::pin(queue.reserve_test_retry(4096 * MIB as u64));
    assert!(futures_util::poll!(&mut waiting).is_pending());
    fixture.upstream.release_initial_headers();
    let (status, body) = collect_task(task).await.unwrap();
    assert_eq!(status, 400, "{body}");
    assert!(body.contains("ultra"), "{body}");
    assert_eq!(fixture.upstream.large_seen.load(Ordering::Acquire), 1);
    drop((other, waiting));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn large_upload_quota_change_while_queued_reselects_before_first_send() {
    let gate = Arc::new(tokio::sync::Semaphore::new(0));
    let fixture = Fixture::with_gate(Duration::ZERO, 0, Some(gate.clone())).await;
    let task = astra_upload(&fixture);
    let queue = fixture.handle.upload_queue();
    tokio::time::timeout(Duration::from_secs(30), async {
        while fixture.host.route_calls.load(Ordering::Acquire) == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let first = queue.reserve_test_retry(1).await;
    let second = queue.reserve_test_retry(1).await;
    gate.add_permits(1);
    tokio::time::timeout(Duration::from_secs(30), async {
        while queue.counters().1 == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    fixture.host.reserve_quota.store(true, Ordering::Release);
    drop((first, second));
    assert_success(task).await;
    fixture.wait_reports(1).await;
    assert_eq!(fixture.host.reports.lock().unwrap()[0].account_id, "backup");
    assert_eq!(fixture.upstream.large_seen.load(Ordering::Acquire), 1);
    fixture.finish().await;
}
