use super::*;
use crate::modules::codex_native_api::{contract::*, identity::IdentityStore, Options};
use axum::{
    extract::ws::WebSocketUpgrade,
    http::{HeaderValue, StatusCode},
    response::IntoResponse,
    routing::get,
    Router,
};
use futures_util::future::BoxFuture;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Mutex,
    },
    time::Duration,
};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, Message as ClientMessage};
#[path = "request_fault_websocket_tests.rs"]
mod request_fault_websocket_tests;
#[path = "cpa_error_envelopes_tests.rs"]
mod cpa_error_envelopes_tests;
#[path = "websocket_continuation_tests.rs"]
mod continuation_tests;

#[derive(Clone)]
enum Behavior {
    Continuation { error: Value, delayed: bool, business: Option<Value>, always: bool },
    RoutingHintToolContinuation { allow_initial_previous: bool },
    QuotaGate { metadata: bool, business: Option<Value>, reused: bool, wait_interrupt: bool },
    WaitForInterrupt,
    HeartbeatsAfterInterrupt,
    Success,
    DropHandshakeAfterRequest,
    Handshake(u16),
    HandshakeBody(u16, Value),
    First401UntilRefresh,
    CreatedThen401,
    CreatedThenOverload,
    FirstCapacityThenComplete { delayed: bool },
    OutputThenOverload,
    SuccessThenOverload,
    SuccessThenAlwaysOverload,
    FirstError(Value),
    FunctionSearch,
    MetadataThenError(Value, Value),
    MetadataThenSuccess(Value),
    Close1009,
    CreatedThenClose1009,
}

struct Upstream {
    behavior: Behavior,
    response_id: &'static str,
    attempts: AtomicUsize,
    handshakes: Mutex<Vec<HeaderMap>>,
    requests: Mutex<Vec<(HeaderMap, Value)>>,
}

async fn endpoint(state: Arc<Upstream>, headers: HeaderMap, ws: WebSocketUpgrade) -> Response {
    state.attempts.fetch_add(1, Ordering::SeqCst);
    state.handshakes.lock().unwrap().push(headers.clone());
    if let Behavior::Handshake(status) = state.behavior {
        return (
            StatusCode::from_u16(status).unwrap(),
            [("retry-after", "17")],
            "upstream rejection",
        )
            .into_response();
    }
    if let Behavior::HandshakeBody(status, ref body) = state.behavior {
        return (
            StatusCode::from_u16(status).unwrap(),
            axum::Json(body.clone()),
        )
            .into_response();
    }
    ws.on_upgrade(move |mut socket| async move {
        let Some(Ok(Message::Text(request))) = socket.recv().await else { return; };
        let body: Value = serde_json::from_str(request.as_str()).unwrap();
        state.requests.lock().unwrap().push((headers.clone(), body.clone()));
        if matches!(state.behavior, Behavior::Continuation { .. }) {
            continuation_tests::serve(&state, &headers, &mut socket, body).await;
            return;
        }
        if let Behavior::RoutingHintToolContinuation { allow_initial_previous } = state.behavior {
            continuation_tests::serve_routing_hint_tool(&state, &headers, &mut socket, body, allow_initial_previous).await;
            return;
        }
        if matches!(state.behavior,Behavior::Close1009 | Behavior::CreatedThenClose1009) {
            if matches!(state.behavior,Behavior::CreatedThenClose1009) {
                socket.send(Message::Text(json!({"type":"response.created","response":{"id":"oversized"}}).to_string().into())).await.unwrap();
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
            let _=socket.send(Message::Close(Some(axum::extract::ws::CloseFrame{code:1009,reason:"message too big".into()}))).await;
            return;
        }
        if let Behavior::QuotaGate { metadata, business, reused: false, wait_interrupt } = &state.behavior {
            quota_gate_events(&mut socket, *metadata, business.as_ref(), *wait_interrupt, if state.response_id == "completed" {"quota-active"} else {"quota-backup-active"}).await;
            return;
        }
        if matches!(state.behavior, Behavior::WaitForInterrupt | Behavior::HeartbeatsAfterInterrupt) {
            socket.send(Message::Text(json!({"type":"response.created","response":{"id":"backup-active","output":[]}}).to_string().into())).await.unwrap();
            loop {
                match socket.recv().await {
                    Some(Ok(Message::Text(text))) => {
                        let control: Value = serde_json::from_str(text.as_str()).unwrap();
                        state.requests.lock().unwrap().push((headers.clone(), control.clone()));
                        assert_eq!(control["response_id"], "backup-active");
                        break;
                    }
                    Some(Ok(Message::Ping(value))) => { socket.send(Message::Pong(value)).await.unwrap(); }
                    _ => return,
                }
            }
            if matches!(state.behavior, Behavior::HeartbeatsAfterInterrupt) {
                for _ in 0..40 {
                    if socket.send(Message::Ping(Vec::new().into())).await.is_err() { return; }
                    tokio::time::sleep(Duration::from_millis(40)).await;
                }
                return;
            }
            socket.send(Message::Text(json!({"type":"response.completed","response":{"id":"backup-active","status":"completed","output":[]}}).to_string().into())).await.unwrap();
            while socket.recv().await.is_some() {}
            return;
        }
        let error = json!({"type":"error","status":401,"error":{"code":"invalid_api_key","message":"expired"}});
        let event = match &state.behavior {
            Behavior::First401UntilRefresh
                if headers.get("authorization").and_then(|v| v.to_str().ok()) != Some("Bearer fresh") => error,
            Behavior::CreatedThen401 => {
                socket.send(Message::Text(json!({"type":"response.created","response":{"id":"active"}}).to_string().into())).await.unwrap();
                error
            }
            Behavior::FirstCapacityThenComplete { delayed } if state.attempts.load(Ordering::SeqCst) == 1 => {
                socket.send(Message::Text(json!({"type":"response.created","response":{"id":"capacity-active","output":[]}}).to_string().into())).await.unwrap();
                if *delayed { tokio::time::sleep(Duration::from_millis(400)).await; }
                json!({"type":"error","error":{"code":"queue_full","message":"Synthetic capacity rejection"}})
            }
            Behavior::CreatedThenOverload | Behavior::OutputThenOverload => {
                let created = crate::modules::codex_native_api::bootstrap::created_with_zero_tool_usage();
                socket.send(Message::Text(created.to_string().into())).await.unwrap();
                if matches!(state.behavior, Behavior::OutputThenOverload) {
                    socket.send(Message::Text(json!({"type":"response.output_text.delta","delta":"hello"}).to_string().into())).await.unwrap();
                }
                json!({"type":"error","error":{"code":"server_is_overloaded","type":"service_unavailable_error","message":"overloaded"}})
            }
            Behavior::FunctionSearch => {
                let name = body["tools"][0]["name"].as_str().unwrap_or("unconverted");
                let item = json!({"type":"function_call","name":name,"id":"fc_test",
                    "call_id":"call_test","arguments":r#"{"query":"fruit"}"#});
                let done = json!({"type":"response.output_item.done","output_index":0,"item":item});
                socket.send(Message::Text(done.to_string().into())).await.unwrap();
                json!({"type":"response.completed","response":{
                    "id":state.response_id,"status":"completed","output":[item]}})
            }
            Behavior::FirstError(error) => error.clone(),
            Behavior::MetadataThenError(metadata, error) => {
                socket.send(Message::Text(metadata.to_string().into())).await.unwrap();
                error.clone()
            }
            Behavior::MetadataThenSuccess(metadata) => {
                socket.send(Message::Text(metadata.to_string().into())).await.unwrap();
                json!({"type":"response.completed","response":{"id":state.response_id,"status":"completed","output":[]}})
            }
            Behavior::SuccessThenAlwaysOverload if state.attempts.load(Ordering::SeqCst) > 1 => {
                json!({"type":"error","error":{"code":"server_is_overloaded","type":"service_unavailable_error"}})
            }
            _ => json!({"type":"response.completed","response":{"id":state.response_id,"status":"completed","output":[]}}),
        };
        let _ = socket.send(Message::Text(event.to_string().into())).await;
        while let Some(Ok(message)) = socket.recv().await {
            if matches!(message, Message::Close(_)) { break; }
            if let Behavior::QuotaGate { metadata, business, reused: true, wait_interrupt } = &state.behavior {
                if let Message::Text(text) = &message {
                    state.requests.lock().unwrap().push((headers.clone(), serde_json::from_str(text.as_str()).unwrap()));
                    quota_gate_events(&mut socket, *metadata, business.as_ref(), *wait_interrupt, if state.response_id == "completed" {"quota-active"} else {"quota-backup-active"}).await;
                    return;
                }
            }
            if matches!(state.behavior, Behavior::SuccessThenOverload | Behavior::SuccessThenAlwaysOverload) && matches!(message, Message::Text(_)) {
                socket.send(Message::Text(json!({"type":"response.created","response":{"id":"second"}}).to_string().into())).await.unwrap();
                socket.send(Message::Text(json!({"type":"error","error":{"code":"server_is_overloaded","type":"service_unavailable_error"}}).to_string().into())).await.unwrap();
            }
        }
    })
}

#[tokio::test]
async fn parity22_runtime_websocket_lite_wire_matches_go_executor() {
    let reference: Value =
        serde_json::from_str(include_str!("fixtures/parity22_runtime_go.json")).unwrap();
    let fixture = Fixture::start(Behavior::Success, policy(), false).await;
    let result = fixture
        .request(reference["websocket_wire"]["input"].clone(), 1)
        .await;
    assert_eq!(result[0]["type"], "response.completed");
    {
        let captures = fixture.first.requests.lock().unwrap();
        let (headers, body) = &captures[0];
        let actual = json!({"stream_options":body.get("stream_options"),"lite_header":headers.get(super::super::codex_wire::LITE_HEADER).and_then(|value|value.to_str().ok()).unwrap_or(""),"parallel_tool_calls":body.get("parallel_tool_calls"),"tools":body.get("tools")});
        assert_eq!(actual, reference["websocket_wire"]["expected"]);
    }
    fixture.finish().await;
}

#[tokio::test]
async fn parity22_runtime_websocket_1009_and_structured_413_match_go_close_frames() {
    let reference: Value =
        serde_json::from_str(include_str!("fixtures/parity22_runtime_close_go.json")).unwrap();
    for (behavior, index) in [
        (Behavior::Close1009, 0),
        (Behavior::CreatedThenClose1009, 0),
        (
            Behavior::HandshakeBody(
                413,
                json!({"error":{"code":"message_too_big","message":"fixture frame too large"}}),
            ),
            1,
        ),
        (
            Behavior::FirstError(
                json!({"type":"error","status":413,"body":{"error":{"code":"message_too_big","message":"fixture frame too large"}}}),
            ),
            1,
        ),
    ] {
        let mut policy = policy();
        policy.credential_retries = 1;
        policy.send_retries = 0;
        policy.status_retries = 0;
        policy.bootstrap_retries = 0;
        let fixture = Fixture::start(behavior, policy, false).await;
        let mut outbound = format!("ws://{}/v1/responses", fixture.handle.addr)
            .into_client_request()
            .unwrap();
        outbound.headers_mut().insert(
            "authorization",
            HeaderValue::from_static("Bearer fixture-only"),
        );
        let (mut socket, _) = tokio_tungstenite::connect_async(outbound).await.unwrap();
        socket
            .send(ClientMessage::Text(request().to_string().into()))
            .await
            .unwrap();
        let frame = loop {
            let message = tokio::time::timeout(Duration::from_secs(2), socket.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            if let ClientMessage::Close(Some(frame)) = message {
                break frame;
            }
        };
        assert_eq!(
            u16::from(frame.code),
            reference[index]["code"].as_u64().unwrap() as u16
        );
        assert_eq!(
            frame.reason.as_str(),
            reference[index]["reason"].as_str().unwrap()
        );
        assert_eq!(fixture.first.attempts.load(Ordering::SeqCst), 1);
        assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
        drop(socket);
        fixture.finish().await;
    }
}

#[tokio::test]
async fn parity22_runtime_websocket_generic_413_stays_an_error_without_1009() {
    let fixture = Fixture::start(
        Behavior::HandshakeBody(
            413,
            json!({"error":{"code":"request_too_large","message":"fixture request too large"}}),
        ),
        policy(),
        false,
    )
    .await;
    let result = fixture.request(request(), 1).await;
    assert_eq!(result[0]["status"], 413);
    assert_eq!(result[0]["error"]["code"], "request_too_large");
    assert_eq!(fixture.first.attempts.load(Ordering::SeqCst), 1);
    fixture.finish().await;
}

#[tokio::test]
async fn parity22_runtime_wrapped_quota_preserves_go_reset_and_scope_before_failover() {
    let reference: Value =
        serde_json::from_str(include_str!("fixtures/parity22_runtime_go.json")).unwrap();
    for case in reference["wrapped_errors"].as_array().unwrap() {
        let event = &case["input"];
        let error =
            first_event_rejection(&UpstreamMessage::Text(event.to_string().into()), false).unwrap();
        assert_eq!(
            error.0.status,
            u16::try_from(case["status"].as_u64().unwrap()).unwrap()
        );
        assert_eq!(
            error.0.credential_scope,
            case["credential_scope"].as_bool().unwrap()
        );
        let delay = Duration::from_millis(case["retry_after_ms"].as_u64().unwrap());
        assert_eq!(error.1, Some(delay));
        let fixture = Fixture::start(Behavior::FirstError(event.clone()), policy(), false).await;
        let result = fixture.request(request(), 1).await;
        assert_eq!(result[0]["type"], "response.completed");
        assert_eq!(
            *fixture.host.failures.lock().unwrap(),
            vec![("a".into(), 429, Some(delay))]
        );
        assert_eq!(fixture.first.attempts.load(Ordering::SeqCst), 1);
        assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 1);
        fixture.finish().await;
    }
}

struct RetryHost {
    bases: [String; 2],
    policy: ExecutionPolicy,
    selections: Mutex<Vec<RouteRequest>>,
    failures: Mutex<Vec<(String, u16, Option<Duration>)>>,
    failure_scopes: Mutex<Vec<bool>>,
    reports: Mutex<Vec<RequestReport>>,
    capacity: Arc<tokio::sync::Semaphore>,
    refreshable: AtomicBool,
    refresh_fails: AtomicBool,
    owner_quota_exhausted: AtomicBool,
    owner_quota_backup_available: AtomicBool,
    owner_quota_rejections: AtomicUsize,
    passthrough: AtomicBool,
    reasoning_budgets: Mutex<Vec<Option<super::super::execution::Execution>>>,
}

impl Host for RetryHost {
    fn authorize<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>> {
        Box::pin(async {
            Ok(Caller {
                id: "caller".into(),
                label: "test".into(),
            })
        })
    }
    fn route<'a>(
        &'a self,
        _: &'a Caller,
        request: RouteRequest,
    ) -> BoxFuture<'a, Result<Route, ServiceError>> {
        Box::pin(async move {
            self.selections.lock().unwrap().push(request.clone());
            if request.force_refresh && self.refresh_fails.load(Ordering::Acquire) {
                return Err(ServiceError::new(
                    401,
                    "reauthorization_required",
                    "Fixture refresh rejected",
                ));
            }
            let owner_quota_exhausted = self.owner_quota_exhausted.load(Ordering::Acquire);
            if owner_quota_exhausted && request.preferred_account_id.as_deref() == Some("a") {
                self.owner_quota_rejections.fetch_add(1, Ordering::Relaxed);
                let mut error = ServiceError::new(429, "usage_limit_reached", "Fixture owner quota exhausted");
                error.owner_quota = Some(OwnerQuotaRejection {
                    wait: None,
                    binding_unavailable: false,
                    backup_available: self.owner_quota_backup_available.load(Ordering::Acquire),
                });
                return Err(error);
            }
            let account = request.preferred_account_id.as_deref().unwrap_or_else(|| {
                if owner_quota_exhausted || request.excluded_account_ids.iter().any(|id| id == "a") {
                    "b"
                } else {
                    "a"
                }
            });
            if request.excluded_account_ids.iter().any(|id| id == account) {
                return Err(ServiceError::new(
                    503,
                    "no_available_account",
                    "No alternate account",
                ));
            }
            let permit: Option<Arc<dyn Send + Sync>> = if request.requires_permit {
                Some(Arc::new(
                    self.capacity.clone().try_acquire_owned().map_err(|_| {
                        ServiceError::new(429, "account_busy", "Permit was retained during retry")
                    })?,
                ))
            } else {
                None
            };
            let mut headers = HeaderMap::new();
            headers.insert(
                "authorization",
                HeaderValue::from_static(if request.force_refresh {
                    "Bearer fresh"
                } else {
                    "Bearer stale"
                }),
            );
            Ok(Route {
                session_affinity: None,
                continuity_account_id: None,
                installation_profile: None,
                official_authorization_revision: None,
                official_registration_id: None,
                client_tool_search: match request.model.as_str() {
                    "k3.2-flash" => Some(ResponsesSearch::FunctionFallback),
                    "search-disabled" => Some(ResponsesSearch::Disabled),
                    "search-native" => Some(ResponsesSearch::Native),
                    _ => None,
                },
                official_fallback_registration_id: None,
                official_fallback_authorization_revision: None,
                authorization_scope_fingerprint: None,
                official_fallback_failure: None,
                transport_identity: None,
                account_id: account.into(),
                owner_id: format!("owner-{account}"),
                base_url: self.bases[usize::from(account == "b")].clone(),
                model: request.model,
                headers,
                client: reqwest::Client::builder().no_proxy().build().unwrap(),
                proxy_url: None,
                proxy_route: None,
                chatgpt: self.refreshable.load(Ordering::Acquire),
                chatgpt_plan: false,
                wire_api: WireApi::Responses,
                compact_endpoint: None,
                websocket_endpoint: None,
                default_service_tier: None,
                permit,
            })
        })
    }

    fn route_for_rebuild<'a>(
        &'a self,
        caller: &'a Caller,
        request: RouteRequest,
    ) -> BoxFuture<'a, Result<Route, ServiceError>> {
        if self.owner_quota_exhausted.load(Ordering::Acquire)
            && request.preferred_account_id.as_deref() == Some("a")
        {
            self.selections.lock().unwrap().push(request);
            return Box::pin(async {
                Err(ServiceError::new(503, "account_cooling", "Fixture verified rebuild can switch"))
            });
        }
        self.route(caller, request)
    }
    fn models<'a>(&'a self, _: &'a Caller) -> BoxFuture<'a, Result<Value, ServiceError>> {
        Box::pin(async { Ok(json!({})) })
    }
    fn responses_websocket_passthrough<'a>(&'a self, _: &'a Caller, _: &'a Route) -> BoxFuture<'a, Result<bool, ServiceError>> {
        Box::pin(async { Ok(self.passthrough.load(Ordering::Acquire)) })
    }
    fn execution_policy(&self) -> BoxFuture<'_, Result<ExecutionPolicy, ServiceError>> {
        Box::pin(async { Ok(self.policy.clone()) })
    }
    fn reasoning_ceiling<'a>(
        &'a self,
        _: &'a Caller,
    ) -> BoxFuture<'a, Result<Option<crate::models::codex_local_access::CodexReasoningLevel>, ServiceError>> {
        Box::pin(async move {
            self.reasoning_budgets.lock().unwrap().push(super::super::execution::current());
            Ok(None)
        })
    }
    fn route_failed<'a>(
        &'a self,
        account: &'a str,
        status: u16,
        delay: Option<Duration>,
    ) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.failures
                .lock()
                .unwrap()
                .push((account.into(), status, delay));
        })
    }
    fn route_failed_for_model<'a>(
        &'a self, account: &'a str, _: &'a str, status: u16,
        delay: Option<Duration>, credential_scope: bool,
    ) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.failure_scopes.lock().unwrap().push(credential_scope);
            self.route_failed(account, status, delay).await;
        })
    }
    fn record(&self, report: RequestReport) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.reports.lock().unwrap().push(report);
        })
    }
}

struct Fixture {
    handle: crate::modules::codex_native_api::Handle,
    host: Arc<RetryHost>,
    first: Arc<Upstream>,
    second: Arc<Upstream>,
    task: tokio::task::JoinHandle<()>,
    raw_task: Option<tokio::task::JoinHandle<()>>,
    path: PathBuf,
}

impl Fixture {
    async fn start(first: Behavior, policy: ExecutionPolicy, broken_first: bool) -> Self {
        Self::start_with_second(first, Behavior::Success, policy, broken_first).await
    }
    async fn start_with_second(first: Behavior, second: Behavior, policy: ExecutionPolicy, broken_first: bool) -> Self {
        let first = Arc::new(Upstream {
            behavior: first,
            response_id: "completed",
            attempts: AtomicUsize::new(0),
            handshakes: Mutex::new(Vec::new()),
            requests: Mutex::new(Vec::new()),
        });
        let second = Arc::new(Upstream {
            behavior: second,
            response_id: "completed-b",
            attempts: AtomicUsize::new(0),
            handshakes: Mutex::new(Vec::new()),
            requests: Mutex::new(Vec::new()),
        });
        let app = Router::new()
            .route(
                "/a/responses",
                get({
                    let state = first.clone();
                    move |headers, ws| endpoint(state.clone(), headers, ws)
                }).post({
                    let state = first.clone();
                    move |headers, body| quota_gate_tests::http_endpoint(state.clone(), headers, body)
                }),
            )
            .route(
                "/b/responses",
                get({
                    let state = second.clone();
                    move |headers, ws| endpoint(state.clone(), headers, ws)
                }).post({
                    let state = second.clone();
                    move |headers, body| quota_gate_tests::http_endpoint(state.clone(), headers, body)
                }),
            )
            .layer(axum::extract::DefaultBodyLimit::max(16 * 1024 * 1024));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let mut raw_task = None;
        let first_base = if matches!(first.behavior, Behavior::DropHandshakeAfterRequest) {
            let raw = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}/a", raw.local_addr().unwrap());
            let source = first.clone();
            raw_task = Some(tokio::spawn(async move {
                use tokio::io::AsyncReadExt;
                loop {
                    let (mut stream, _) = raw.accept().await.unwrap();
                    let mut bytes = [0; 4096];
                    assert!(stream.read(&mut bytes).await.unwrap() > 0);
                    source.attempts.fetch_add(1, Ordering::SeqCst);
                    // The request reached upstream; losing its response is
                    // ambiguous and must still consume the send retry budget.
                    drop(stream);
                }
            }));
            base
        } else if broken_first {
            let unused = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}/a", unused.local_addr().unwrap());
            drop(unused);
            base
        } else {
            format!("http://{address}/a")
        };
        let host = Arc::new(RetryHost {
            bases: [first_base, format!("http://{address}/b")],
            policy,
            selections: Mutex::new(Vec::new()),
            failures: Mutex::new(Vec::new()),
            failure_scopes: Mutex::new(Vec::new()),
            reports: Mutex::new(Vec::new()),
            capacity: Arc::new(tokio::sync::Semaphore::new(1)),
            refreshable: AtomicBool::new(true),
            refresh_fails: AtomicBool::new(false),
            owner_quota_exhausted: AtomicBool::new(false),
            owner_quota_backup_available: AtomicBool::new(true),
            owner_quota_rejections: AtomicUsize::new(0),
            passthrough: AtomicBool::new(true),
            reasoning_budgets: Mutex::new(Vec::new()),
        });
        let path = std::env::temp_dir().join(format!("native-ws-retry-{}", uuid::Uuid::now_v7()));
        let handle = crate::modules::codex_native_api::start(
            "127.0.0.1:0".parse().unwrap(),
            host.clone(),
            path.join("identity.sqlite"),
            Options::default(),
        )
        .await
        .unwrap();
        Self {
            handle,
            host,
            first,
            second,
            task,
            raw_task,
            path,
        }
    }
    async fn request(&self, body: Value, count: usize) -> Vec<Value> {
        let mut request = format!("ws://{}/v1/responses", self.handle.addr)
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("authorization", HeaderValue::from_static("Bearer local"));
        let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
        socket
            .send(ClientMessage::Text(body.to_string().into()))
            .await
            .unwrap();
        let mut result = Vec::new();
        while result.len() < count {
            let message = tokio::time::timeout(Duration::from_secs(3), socket.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            if let ClientMessage::Text(text) = message {
                result.push(serde_json::from_str(text.as_str()).unwrap());
            }
        }
        let _ = socket.close(None).await;
        result
    }
    async fn finish(mut self) {
        self.handle.shutdown(Duration::from_secs(2)).await.unwrap();
        assert_eq!(self.host.capacity.available_permits(), 1);
        self.task.abort();
        if let Some(task) = self.raw_task { task.abort(); }
        let _ = std::fs::remove_dir_all(self.path);
    }
}

fn policy() -> ExecutionPolicy {
    ExecutionPolicy {
        credential_retries: 2,
        send_retries: 2,
        status_retries: 1,
        retry_base_delay: Duration::from_millis(1),
        status_retry_base_delay: Duration::from_millis(1),
        status_retry_max_delay: Duration::from_millis(1),
        total_timeout: Duration::from_secs(2),
        ..Default::default()
    }
}
fn request() -> Value {
    json!({"type":"response.create","model":"model","input":[],"client_metadata":{"session_id":"root","thread_id":"root"}})
}

#[tokio::test]
async fn native_websocket_search_converts_on_wire_and_restores_stream_and_terminal() {
    let fixture = Fixture::start(Behavior::FunctionSearch, policy(), false).await;
    fixture.host.refreshable.store(false, Ordering::Release);
    let mut input = request();
    input["model"] = json!("k3.2-flash");
    input["tools"] = json!([{"type":"tool_search","execution":"client"}]);
    let events = fixture.request(input, 2).await;
    let wire = fixture.first.requests.lock().unwrap()[0].1.clone();
    fixture.finish().await;
    assert_eq!(wire["tools"][0]["type"], "function");
    for item in [&events[0]["item"], &events[1]["response"]["output"][0]] {
        assert_eq!(item["type"], "tool_search_call");
        assert_eq!(item["execution"], "client");
        assert_eq!(item["arguments"]["query"], "fruit");
        assert_eq!(item["call_id"], "call_test");
    }
}

#[tokio::test]
async fn native_websocket_search_preserves_native_and_respects_explicit_opt_out() {
    for model in ["search-native", "search-disabled", "model"] {
        let fixture = Fixture::start(Behavior::Success, policy(), false).await;
        fixture.host.refreshable.store(false, Ordering::Release);
        let mut input = request();
        input["model"] = json!(model);
        input["tools"] = json!([{"type":"tool_search","execution":"client"}]);
        fixture.request(input, 1).await;
        let wire = fixture.first.requests.lock().unwrap()[0].1.clone();
        fixture.finish().await;
        if model == "search-disabled" {
            assert_eq!(wire["tools"], json!([]));
        } else {
            assert_eq!(wire["tools"][0]["type"], "tool_search");
        }
    }
}

#[tokio::test]
async fn reused_websocket_turn_is_probed_before_output_and_retains_opaque_owner() {
    for permanent in [false, true] {
        let fixture = Fixture::start(
            if permanent {
                Behavior::SuccessThenAlwaysOverload
            } else {
                Behavior::SuccessThenOverload
            },
            ExecutionPolicy {
                credential_retries: 0,
                status_retries: 1,
                ..policy()
            },
            false,
        )
        .await;
        let mut url = format!("ws://{}/v1/responses", fixture.handle.addr)
            .into_client_request()
            .unwrap();
        url.headers_mut()
            .insert("authorization", HeaderValue::from_static("Bearer local"));
        let (mut socket, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        for turn in 0..2 {
            let mut body = request();
            // This account-owned resource cannot move with the otherwise
            // complete socket history, so retries must retain the original A.
            body["tools"] = json!([{"type":"file_search","vector_store_ids":["fixture-store-a"]}]);
            if turn > 0 {
                body["previous_response_id"] = json!("completed");
            }
            socket
                .send(ClientMessage::Text(body.to_string().into()))
                .await
                .unwrap();
            let event = tokio::time::timeout(Duration::from_secs(3), socket.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let ClientMessage::Text(text) = event else {
                panic!("expected response event")
            };
            let event: Value = serde_json::from_str(text.as_str()).unwrap();
            assert_eq!(
                event["type"],
                if permanent && turn == 1 {
                    "error"
                } else {
                    "response.completed"
                },
                "turn {turn}: {event}"
            );
        }
        // Only the first overload backoff fits within the fixture's two-second deadline.
        assert_eq!(
            fixture.first.attempts.load(Ordering::SeqCst),
            if permanent { 3 } else { 2 }
        );
        assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
        socket.close(None).await.unwrap();
        fixture.finish().await;
    }
}

#[tokio::test]
async fn websocket_buffered_overload_retries_but_never_after_output() {
    for after_output in [false, true] {
        let fixture = Fixture::start(
            if after_output {
                Behavior::OutputThenOverload
            } else {
                Behavior::CreatedThenOverload
            },
            ExecutionPolicy {
                credential_retries: 0,
                status_retries: 0,
                ..policy()
            },
            false,
        )
        .await;
        let events = fixture
            .request(request(), if after_output { 3 } else { 1 })
            .await;
        if after_output {
            assert_eq!(events[0]["type"], "response.created");
            assert_eq!(events[1]["delta"], "hello");
            assert_eq!(events[2]["error"]["code"], "server_is_overloaded");
            assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
        } else {
            assert_eq!(events[0]["type"], "response.completed");
            assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 1);
            assert_eq!(fixture.host.failures.lock().unwrap()[0].1, 503);
        }
        assert_eq!(fixture.first.attempts.load(Ordering::SeqCst), 1);
        fixture.finish().await;
    }
}

#[tokio::test]
async fn websocket_retry_429_switches_once_without_spending_send_budget() {
    let fixture = Fixture::start(Behavior::Handshake(429), policy(), false).await;
    assert_eq!(
        fixture.request(request(), 1).await[0]["type"],
        "response.completed"
    );
    assert_eq!(fixture.first.attempts.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 1);
    let first_headers = fixture.first.handshakes.lock().unwrap()[0].clone();
    let second_headers = fixture.second.handshakes.lock().unwrap()[0].clone();
    assert_ne!(first_headers["session-id"], second_headers["session-id"]);
    assert_ne!(first_headers["thread-id"], second_headers["thread-id"]);
    assert_eq!(
        second_headers["thread-id"],
        second_headers["x-client-request-id"]
    );
    assert_eq!(
        fixture.host.failures.lock().unwrap().as_slice(),
        &[("a".into(), 429, Some(Duration::from_secs(17)))]
    );
    let selections = fixture.host.selections.lock().unwrap();
    assert!(selections
        .last()
        .unwrap()
        .excluded_account_ids
        .contains(&"a".into()));
    drop(selections);
    fixture.finish().await;
}

#[tokio::test]
async fn websocket_retry_server_status_has_its_own_budget_before_account_switch() {
    let fixture = Fixture::start(Behavior::Handshake(503), policy(), false).await;
    assert_eq!(
        fixture.request(request(), 1).await[0]["type"],
        "response.completed"
    );
    assert_eq!(fixture.first.attempts.load(Ordering::SeqCst), 2);
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 1);
    assert_eq!(
        fixture.host.failures.lock().unwrap().as_slice(),
        &[("a".into(), 503, Some(Duration::from_secs(17)))]
    );
    fixture.finish().await;
}

#[tokio::test]
async fn websocket_retry_network_send_budget_is_independent_of_status_budget() {
    let fixture = Fixture::start(
        Behavior::DropHandshakeAfterRequest,
        ExecutionPolicy {
            send_retries: 1,
            ..policy()
        },
        false,
    )
    .await;
    assert_eq!(
        fixture.request(request(), 1).await[0]["type"],
        "response.completed"
    );
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.first.attempts.load(Ordering::SeqCst), 2);
    assert!(fixture.host.failures.lock().unwrap().is_empty());
    // Two network attempts plus the alternate account's successful attempt.
    let host = fixture.host.clone();
    fixture.finish().await;
    assert_eq!(
        host.reports.lock().unwrap()[0]
            .diagnostics
            .as_ref()
            .unwrap()
            .attempts
            .len(),
        3
    );
}

#[tokio::test]
async fn websocket_retry_first_error_refreshes_same_owner_without_remapping_identity() {
    let fixture = Fixture::start(Behavior::First401UntilRefresh, policy(), false).await;
    assert_eq!(
        fixture.request(request(), 1).await[0]["type"],
        "response.completed"
    );
    assert_eq!(fixture.first.attempts.load(Ordering::SeqCst), 2);
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
    let requests = fixture.first.requests.lock().unwrap();
    assert_eq!(requests[0].0["session-id"], requests[1].0["session-id"]);
    assert_eq!(requests[0].0["thread-id"], requests[1].0["thread-id"]);
    assert_eq!(requests[1].0["authorization"], "Bearer fresh");
    drop(requests);
    assert_eq!(
        fixture
            .host
            .selections
            .lock()
            .unwrap()
            .iter()
            .filter(|request| request.force_refresh)
            .count(),
        1
    );
    fixture.finish().await;
}

#[tokio::test]
async fn websocket_retry_never_replays_after_response_created() {
    let fixture = Fixture::start(Behavior::CreatedThen401, policy(), false).await;
    let output = fixture.request(request(), 2).await;
    assert_eq!(output[0]["type"], "response.created");
    assert_eq!(output[1]["error"]["code"], "invalid_api_key");
    assert_eq!(fixture.first.attempts.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
    assert!(!fixture
        .host
        .selections
        .lock()
        .unwrap()
        .iter()
        .any(|request| request.force_refresh));
    fixture.finish().await;
}

#[tokio::test]
async fn websocket_retry_opaque_continuation_does_not_switch_accounts() {
    let fixture = Fixture::start(Behavior::Handshake(429), policy(), false).await;
    let store = IdentityStore::open(fixture.path.join("identity.sqlite")).unwrap();
    let mut body = request();
    let mut headers = HeaderMap::new();
    let context = store.inspect("caller", &headers, &body).unwrap();
    let binding = store
        .rewrite(&context, "a", "owner-a", &mut headers, &mut body)
        .unwrap();
    store.observe_event(&binding,&json!({"type":"response.completed","response":{"id":"previous","status":"completed","output":[]}})).unwrap();
    drop(store);
    let mut body = request();
    body["previous_response_id"] = json!("previous");
    let output = fixture.request(body, 1).await;
    assert_eq!(output[0]["status"], 429);
    assert_eq!(fixture.first.attempts.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
    fixture.finish().await;
}

#[tokio::test]
async fn websocket_retry_returns_original_unknown_error_without_retrying() {
    let original = json!({"type":"error","status":422,"error":{"code":"unknown_request","message":"original message"},"extension":{"unchanged":true}});
    let fixture = Fixture::start(Behavior::FirstError(original.clone()), policy(), false).await;
    assert_eq!(fixture.request(request(), 1).await[0], original);
    assert_eq!(fixture.first.attempts.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
    fixture.finish().await;
}

#[tokio::test]
async fn automatic_history_websocket_error_is_terminal_while_connection_stays_open() {
    let fixture = Fixture::start(Behavior::CreatedThen401, policy(), false).await;
    let path = fixture.path.join("identity.sqlite");

    let mut upgrade = format!("ws://{}/v1/responses", fixture.handle.addr)
        .into_client_request()
        .unwrap();
    upgrade
        .headers_mut()
        .insert("authorization", HeaderValue::from_static("Bearer local"));
    let (mut socket, _) = tokio_tungstenite::connect_async(upgrade).await.unwrap();
    let mut body = request();
    body["input"] = json!([{"type":"reasoning","encrypted_content":super::super::codex_cpa_wire::synthetic_gpt_signature(11)}]);
    socket
        .send(ClientMessage::Text(body.to_string().into()))
        .await
        .unwrap();
    for kind in ["response.created", "error"] {
        loop {
            let message = tokio::time::timeout(Duration::from_secs(3), socket.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            if let ClientMessage::Text(text) = message {
                let event: Value = serde_json::from_str(text.as_str()).unwrap();
                assert_eq!(event["type"], kind);
                break;
            }
        }
    }
    // Output already reached the client: an upstream error must not replay another account.
    assert!(!path.with_extension("recovery").exists());
    assert_eq!(fixture.first.attempts.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
    assert!(!fixture
        .host
        .selections
        .lock()
        .unwrap()
        .iter()
        .any(|selection| selection.force_refresh));
    let requests = fixture.first.requests.lock().unwrap();
    assert_ne!(requests[0].0["thread-id"], "root");
    assert_eq!(requests[0].1["input"], body["input"]);
    drop(requests);
    let connection = rusqlite::Connection::open(&path).unwrap();
    for table in ["native_rebuild_active_v1", "native_rebuild_checkpoints_v1"] {
        let count: i64 = connection
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 0, "{table}");
    }
    let _ = socket.close(None).await;
    fixture.finish().await;
}

#[test]
fn first_event_retry_detection_requires_an_error_without_any_output() {
    for event in [
        json!({"type":"response.created","status":401,"response":{"id":"active"}}),
        json!({"type":"response.output_text.delta","status":401,"delta":"visible"}),
        json!({"type":"response.failed","status":401,"response":{"output":[{"type":"message","content":[]}]}}),
        json!({"type":"error","error":{"code":"unknown"}}),
    ] {
        assert!(
            first_event_rejection(&UpstreamMessage::Text(event.to_string().into()), false)
                .is_none()
        );
    }
}

#[tokio::test]
async fn websocket_refresh_failure_and_payment_can_use_safe_alternate_but_api_keys_do_not_refresh()
{
    for (behavior, refreshable, refresh_fails, refresh_count) in [
        (Behavior::First401UntilRefresh, true, true, 1),
        (Behavior::First401UntilRefresh, false, false, 0),
        (Behavior::Handshake(402), false, false, 0),
    ] {
        let fixture = Fixture::start(behavior, policy(), false).await;
        fixture
            .host
            .refreshable
            .store(refreshable, Ordering::Release);
        fixture
            .host
            .refresh_fails
            .store(refresh_fails, Ordering::Release);
        assert_eq!(
            fixture.request(request(), 1).await[0]["type"],
            "response.completed"
        );
        assert_eq!(fixture.first.attempts.load(Ordering::SeqCst), 1);
        assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 1);
        assert_eq!(
            fixture
                .host
                .selections
                .lock()
                .unwrap()
                .iter()
                .filter(|request| request.force_refresh)
                .count(),
            refresh_count
        );
        fixture.finish().await;
    }
}

#[tokio::test]
async fn websocket_refresh_failure_cannot_transfer_known_opaque_owner() {
    let fixture = Fixture::start(Behavior::First401UntilRefresh, policy(), false).await;
    fixture.host.refresh_fails.store(true, Ordering::Release);
    let store = IdentityStore::open(fixture.path.join("identity.sqlite")).unwrap();
    let mut headers = HeaderMap::new();
    let mut body = request();
    let context = store.inspect("caller", &headers, &body).unwrap();
    let binding = store
        .rewrite(&context, "a", "owner-a", &mut headers, &mut body)
        .unwrap();
    store.observe_event(&binding, &json!({"type":"response.completed","response":{"id":"known","status":"completed","output":[]}})).unwrap();
    let mut body = request();
    body["previous_response_id"] = json!("known");
    let events = fixture.request(body, 1).await;
    assert_eq!(events[0]["error"]["code"], "invalid_api_key");
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
    assert!(fixture
        .host
        .selections
        .lock()
        .unwrap()
        .iter()
        .all(|request| request.excluded_account_ids.is_empty()));
    fixture.finish().await;
}

#[path = "websocket_quota_gate_tests.rs"]
mod quota_gate_tests;
use quota_gate_tests::quota_gate_events;

#[tokio::test]
async fn websocket_rejected_upgrade_gives_http_fallback_a_new_opening_budget() {
    let fixture = Fixture::start(
        Behavior::Handshake(426),
        ExecutionPolicy {
            open_timeout: Duration::from_secs(1),
            status_retries: 0,
            ..policy()
        },
        false,
    )
    .await;
    let events = fixture.request(request(), 2).await;
    assert_eq!(events[1]["type"], "response.completed", "{events:?}");
    assert_eq!(fixture.first.handshakes.lock().unwrap().len(), 1);
    assert_eq!(fixture.first.requests.lock().unwrap().len(), 1);
    {
        let budgets = fixture.host.reasoning_budgets.lock().unwrap();
        assert_eq!(budgets.len(), 2);
        let socket = budgets[0].as_ref().expect("WebSocket opening budget");
        let http = budgets[1].as_ref().expect("HTTP fallback opening budget");
        assert!(http.open_deadline > socket.open_deadline);
        assert_eq!(http.total_deadline, socket.total_deadline);
    }
    fixture.finish().await;
}

#[tokio::test]
async fn websocket_single_account_capacity_reselects_owner_and_releases_permit() {
    for delayed in [false, true] {
        let fixture = Fixture::start(
            Behavior::FirstCapacityThenComplete { delayed },
            ExecutionPolicy { credential_retries: 1, status_retries: 0, bootstrap_retries: 0, open_timeout: Duration::from_secs(1), ..policy() },
            false,
        ).await;
        let events = fixture.request(request(), if delayed { 2 } else { 1 }).await;
        assert!(events.iter().any(|event| event["type"] == "response.completed"), "{events:?}");
        assert_eq!(fixture.first.attempts.load(Ordering::SeqCst), 2);
        assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
        let selections = fixture.host.selections.lock().unwrap().clone();
        assert!(selections.iter().any(|request| request.preferred_account_id.as_deref() == Some("a") && !request.force_refresh));
        let sent = fixture.first.requests.lock().unwrap().clone();
        assert_eq!(sent[0].1, sent[1].1);
        assert_eq!(sent[0].0["session-id"], sent[1].0["session-id"]);
        {
            let budgets = fixture.host.reasoning_budgets.lock().unwrap();
            assert_eq!(budgets.len(), 2);
            let first = budgets[0].as_ref().expect("first opening budget");
            let retry = budgets[1].as_ref().expect("retry opening budget");
            assert!(retry.open_deadline > first.open_deadline);
            assert_eq!(retry.total_deadline, first.total_deadline);
        }
        fixture.finish().await;
    }
}

#[tokio::test]
async fn websocket_capacity_error_with_tool_evidence_never_replays() {
    for event in [
        json!({"type":"response.failed","response":{"error":{"code":"queue_full"},"output":[{"type":"function_call","name":"write_file","call_id":"already-executed","arguments":"{}"}]}}),
        json!({"type":"error","error":{"code":"server_overloaded"},"metadata":{"arguments":"partial execution"}}),
        json!({"type":"response.failed","response":{"error":{"code":"flex_unavailable"},"usage":{"output_tokens":1},"output":[]}}),
    ] {
        let fixture = Fixture::start(Behavior::FirstError(event), policy(), false).await;
        let _ = fixture.request(request(), 1).await;
        assert_eq!(fixture.first.attempts.load(Ordering::SeqCst), 1);
        assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
        assert_eq!(fixture.host.selections.lock().unwrap().len(), 1);
        fixture.finish().await;
    }
}

#[tokio::test]
async fn websocket_new_capacity_code_keeps_failover_and_stops_after_backup_tool_output() {
    let fixture = Fixture::start_with_second(
        Behavior::FirstError(json!({"type":"error","error":{"code":"queue_full"}})),
        Behavior::OutputThenOverload,
        ExecutionPolicy { status_retries: 0, ..policy() }, false,
    ).await;
    let events = fixture.request(request(), 3).await;
    assert_eq!(events[1]["delta"], "hello");
    assert_eq!(events[2]["error"]["code"], "server_is_overloaded");
    assert_eq!(fixture.first.attempts.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.host.selections.lock().unwrap().len(), 2);
    fixture.finish().await;
}

#[tokio::test]
async fn websocket_connect_failures_stop_at_network_recovery_cap() {
    let fixture = Fixture::start(
        Behavior::DropHandshakeAfterRequest,
        ExecutionPolicy {
            send_retries: 5,
            credential_retries: 5,
            network_recovery_max_failures: 2,
            network_recovery_timeout: Duration::from_secs(3),
            ..policy()
        },
        false,
    )
    .await;
    let events = fixture.request(request(), 1).await;
    assert_eq!(events[0]["status"], 504, "{events:?}");
    assert_eq!(events[0]["error"]["code"], "network_recovery_exhausted");
    assert!(events[0]["error"].get("retryable").is_none());
    assert_eq!(fixture.first.attempts.load(Ordering::SeqCst), 2);
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
    fixture.finish().await;
}

#[tokio::test]
async fn switch_notice_websocket_uses_distinct_item_before_terminal() {
    let fixture = Fixture::start(Behavior::Handshake(429), policy(), false).await;
    let mut req = format!("ws://{}/v1/responses", fixture.handle.addr)
        .into_client_request()
        .unwrap();
    req.headers_mut()
        .insert("authorization", HeaderValue::from_static("Bearer local"));
    req.headers_mut()
        .insert("user-agent", HeaderValue::from_static("codex_cli_rs"));
    let (mut socket, _) = tokio_tungstenite::connect_async(req).await.unwrap();
    socket
        .send(ClientMessage::Text(request().to_string().into()))
        .await
        .unwrap();
    let mut notices = vec![];
    loop {
        let msg = tokio::time::timeout(Duration::from_secs(5), socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        if let ClientMessage::Text(text) = msg {
            let event: Value = serde_json::from_str(&text).unwrap();
            if event["type"] == "response.output_item.done"
                && event["item"]["phase"] == "commentary"
            {
                notices.push(event["item"].clone());
            }
            if event["type"] == "response.completed" {
                assert_eq!(notices.len(), 1, "{event}");
                assert_eq!(event["response"]["output"][0], notices[0]);
                break;
            }
        }
    }
    let _ = socket.close(None).await;
    fixture.finish().await;
}

#[tokio::test]
async fn reasoning_only_websocket_preserves_usage_and_never_replays() {
    let event = json!({"type":"response.completed","response":{
        "id":"resp_empty","status":"completed","output":[{"type":"reasoning","summary":[]}],
        "usage":{"input_tokens":3,"output_tokens":14,"total_tokens":17}
    }});
    let fixture = Fixture::start(Behavior::FirstError(event),policy(),false).await;
    let result = fixture.request(request(),1).await;
    assert_eq!(result[0]["type"],"response.failed");
    assert_eq!(result[0]["response"]["error"]["code"],"empty_response_output");
    assert_eq!(result[0]["response"]["usage"]["output_tokens"],14);
    assert_eq!(fixture.first.attempts.load(Ordering::SeqCst),1);
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst),0);
    let host = fixture.host.clone();
    fixture.finish().await;
    let reports = host.reports.lock().unwrap();
    assert!(!reports[0].success);
    assert_eq!(reports[0].usage.as_ref().unwrap()["output_tokens"],14);
}

#[derive(Clone)]
struct DialCandidate {
    account_id: &'static str,
    base_url: String,
    proxy_url: Option<&'static str>,
    proxy_route: Option<Value>,
}

struct DialEgressHost {
    candidates: Vec<DialCandidate>,
    policy: ExecutionPolicy,
    selections: Mutex<Vec<RouteRequest>>,
    failures: Mutex<Vec<(String, u16)>>,
    capacity: Arc<tokio::sync::Semaphore>,
}

impl Host for DialEgressHost {
    fn authorize<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>> {
        Box::pin(async {
            Ok(Caller {
                id: "caller".into(),
                label: "dial-test".into(),
            })
        })
    }
    fn route<'a>(
        &'a self,
        _: &'a Caller,
        request: RouteRequest,
    ) -> BoxFuture<'a, Result<Route, ServiceError>> {
        Box::pin(async move {
            self.selections.lock().unwrap().push(request.clone());
            let Some(candidate) = self
                .candidates
                .iter()
                .find(|candidate| {
                    request
                        .preferred_account_id
                        .as_deref()
                        .is_none_or(|preferred| preferred == candidate.account_id)
                        && !request
                            .excluded_account_ids
                            .iter()
                            .any(|excluded| excluded == candidate.account_id)
                })
                .cloned()
            else {
                return Err(ServiceError::new(
                    503,
                    "no_available_account",
                    "No alternate account",
                ));
            };
            let permit: Option<Arc<dyn Send + Sync>> = if request.requires_permit {
                Some(Arc::new(
                    self.capacity.clone().try_acquire_owned().map_err(|_| {
                        ServiceError::new(429, "account_busy", "Permit retained during retry")
                    })?,
                ))
            } else {
                None
            };
            let mut headers = HeaderMap::new();
            headers.insert("authorization", HeaderValue::from_static("Bearer fixture"));
            Ok(Route {
                session_affinity: None,
                continuity_account_id: None,
                installation_profile: None,
                official_authorization_revision: None,
                official_registration_id: None,
                client_tool_search: None,
                official_fallback_registration_id: None,
                official_fallback_authorization_revision: None,
                authorization_scope_fingerprint: None,
                official_fallback_failure: None,
                transport_identity: None,
                account_id: candidate.account_id.into(),
                owner_id: format!("owner-{}", candidate.account_id),
                base_url: candidate.base_url,
                model: request.model,
                headers,
                client: reqwest::Client::builder().no_proxy().build().unwrap(),
                proxy_url: candidate.proxy_url.map(str::to_owned),
                proxy_route: candidate.proxy_route,
                chatgpt: false,
                chatgpt_plan: false,
                wire_api: WireApi::Responses,
                compact_endpoint: None,
                websocket_endpoint: None,
                default_service_tier: None,
                permit,
            })
        })
    }
    fn models<'a>(&'a self, _: &'a Caller) -> BoxFuture<'a, Result<Value, ServiceError>> {
        Box::pin(async { Ok(json!({})) })
    }
    fn execution_policy(&self) -> BoxFuture<'_, Result<ExecutionPolicy, ServiceError>> {
        Box::pin(async { Ok(self.policy.clone()) })
    }
    fn route_failed<'a>(
        &'a self,
        account: &'a str,
        status: u16,
        _: Option<Duration>,
    ) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.failures.lock().unwrap().push((account.into(), status));
        })
    }
    fn record(&self, _: RequestReport) -> BoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

async fn start_hanging_ws_server() -> (String, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/hang", listener.local_addr().unwrap());
    let attempts = Arc::new(AtomicUsize::new(0));
    let count = attempts.clone();
    let task = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            count.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async move {
                let _hold = stream;
                tokio::time::sleep(Duration::from_secs(5)).await;
            });
        }
    });
    (base, attempts, task)
}

async fn start_ok_ws_server(
    response_id: &'static str,
) -> (String, Arc<Upstream>, tokio::task::JoinHandle<()>) {
    let upstream = Arc::new(Upstream {
        behavior: Behavior::Success,
        response_id,
        attempts: AtomicUsize::new(0),
        handshakes: Mutex::new(Vec::new()),
        requests: Mutex::new(Vec::new()),
    });
    let app = Router::new().route(
        "/ok/responses",
        get({
            let state = upstream.clone();
            move |headers, ws| endpoint(state.clone(), headers, ws)
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/ok", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (base, upstream, task)
}

async fn start_429_ws_server() -> (String, Arc<Upstream>, tokio::task::JoinHandle<()>) {
    let upstream = Arc::new(Upstream {
        behavior: Behavior::Handshake(429),
        response_id: "rejected",
        attempts: AtomicUsize::new(0),
        handshakes: Mutex::new(Vec::new()),
        requests: Mutex::new(Vec::new()),
    });
    let app = Router::new().route(
        "/rl/responses",
        get({
            let state = upstream.clone();
            move |headers, ws| endpoint(state.clone(), headers, ws)
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/rl", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (base, upstream, task)
}

async fn run_dial_request(addr: std::net::SocketAddr) -> Value {
    let mut outbound = format!("ws://{addr}/v1/responses")
        .into_client_request()
        .unwrap();
    outbound
        .headers_mut()
        .insert("authorization", HeaderValue::from_static("Bearer local"));
    let (mut socket, _) = tokio_tungstenite::connect_async(outbound).await.unwrap();
    socket
        .send(ClientMessage::Text(request().to_string().into()))
        .await
        .unwrap();
    let message = tokio::time::timeout(Duration::from_secs(5), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let _ = socket.close(None).await;
    match message {
        ClientMessage::Text(text) => serde_json::from_str(text.as_str()).unwrap(),
        other => panic!("expected text event, got {other:?}"),
    }
}

fn dial_policy() -> ExecutionPolicy {
    ExecutionPolicy {
        credential_retries: 4,
        send_retries: 1,
        status_retries: 0,
        retry_base_delay: Duration::from_millis(5),
        send_retry_max_delay: Duration::from_millis(10),
        websocket_connect_timeout: Duration::from_millis(80),
        total_timeout: Duration::from_secs(3),
        ..Default::default()
    }
}

#[tokio::test]
async fn websocket_single_account_dial_timeout_returns_error_without_switching() {
    let (hang_base, hang_attempts, hang_task) = start_hanging_ws_server().await;
    let host = Arc::new(DialEgressHost {
        candidates: vec![DialCandidate {
            account_id: "a",
            base_url: hang_base,
            proxy_url: Some("http://127.0.0.1:7890"),
            proxy_route: Some(json!({"kind": "proxy", "name": "http://127.0.0.1:7890"})),
        }],
        policy: dial_policy(),
        selections: Mutex::new(Vec::new()),
        failures: Mutex::new(Vec::new()),
        capacity: Arc::new(tokio::sync::Semaphore::new(1)),
    });
    let path = std::env::temp_dir().join(format!("ws-dial-single-{}", uuid::Uuid::now_v7()));
    let mut handle = crate::modules::codex_native_api::start(
        "127.0.0.1:0".parse().unwrap(),
        host.clone(),
        path.join("identity.sqlite"),
        Options::default(),
    )
    .await
    .unwrap();
    let event = run_dial_request(handle.addr).await;
    assert_eq!(event["status"], 504, "{event}");
    assert_eq!(event["error"]["code"], "websocket_connect_timeout", "{event}");
    assert_eq!(hang_attempts.load(Ordering::SeqCst), 2);
    assert!(host.failures.lock().unwrap().is_empty());
    handle.shutdown(Duration::from_secs(2)).await.unwrap();
    assert_eq!(host.capacity.available_permits(), 1);
    hang_task.abort();
    let _ = std::fs::remove_dir_all(path);
}

#[tokio::test]
async fn websocket_shared_proxy_dial_timeout_does_not_rotate_accounts() {
    let (hang_base, hang_attempts, hang_task) = start_hanging_ws_server().await;
    let (ok_base, ok_upstream, ok_task) = start_ok_ws_server("should-not-hit").await;
    let host = Arc::new(DialEgressHost {
        candidates: vec![
            DialCandidate {
                account_id: "a",
                base_url: hang_base,
                proxy_url: Some("http://127.0.0.1:7890"),
                proxy_route: Some(json!({"kind": "proxy", "name": "shared-proxy"})),
            },
            DialCandidate {
                account_id: "b",
                base_url: ok_base,
                proxy_url: Some("http://127.0.0.1:7890"),
                proxy_route: Some(json!({"kind": "proxy", "name": "shared-proxy", "transportHttp1Fallback": true})),
            },
        ],
        policy: dial_policy(),
        selections: Mutex::new(Vec::new()),
        failures: Mutex::new(Vec::new()),
        capacity: Arc::new(tokio::sync::Semaphore::new(1)),
    });
    let path = std::env::temp_dir().join(format!("ws-dial-shared-{}", uuid::Uuid::now_v7()));
    let mut handle = crate::modules::codex_native_api::start(
        "127.0.0.1:0".parse().unwrap(),
        host.clone(),
        path.join("identity.sqlite"),
        Options::default(),
    )
    .await
    .unwrap();
    let event = run_dial_request(handle.addr).await;
    assert_eq!(event["status"], 504, "{event}");
    assert_eq!(event["error"]["code"], "websocket_connect_timeout", "{event}");
    assert_eq!(hang_attempts.load(Ordering::SeqCst), 2);
    assert_eq!(ok_upstream.attempts.load(Ordering::SeqCst), 0);
    assert!(host.failures.lock().unwrap().is_empty());
    handle.shutdown(Duration::from_secs(2)).await.unwrap();
    assert_eq!(host.capacity.available_permits(), 1);
    hang_task.abort();
    ok_task.abort();
    let _ = std::fs::remove_dir_all(path);
}

#[tokio::test]
async fn websocket_shared_proxy_connect_failed_does_not_rotate_accounts() {
    let unused = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dead_base = format!("http://{}/dead", unused.local_addr().unwrap());
    drop(unused);
    let (ok_base, ok_upstream, ok_task) = start_ok_ws_server("should-not-hit").await;
    let host = Arc::new(DialEgressHost {
        candidates: vec![
            DialCandidate {
                account_id: "a",
                base_url: dead_base,
                proxy_url: Some("http://127.0.0.1:7890"),
                proxy_route: Some(json!({"kind": "proxy", "name": "shared-proxy"})),
            },
            DialCandidate {
                account_id: "b",
                base_url: ok_base,
                proxy_url: Some("http://127.0.0.1:7890"),
                proxy_route: Some(json!({"kind": "proxy", "name": "shared-proxy"})),
            },
        ],
        policy: dial_policy(),
        selections: Mutex::new(Vec::new()),
        failures: Mutex::new(Vec::new()),
        capacity: Arc::new(tokio::sync::Semaphore::new(1)),
    });
    let path = std::env::temp_dir().join(format!("ws-dial-refused-{}", uuid::Uuid::now_v7()));
    let mut handle = crate::modules::codex_native_api::start(
        "127.0.0.1:0".parse().unwrap(),
        host.clone(),
        path.join("identity.sqlite"),
        Options::default(),
    )
    .await
    .unwrap();
    let event = run_dial_request(handle.addr).await;
    assert_eq!(event["status"], 502, "{event}");
    assert_eq!(event["error"]["code"], "websocket_connect_failed", "{event}");
    assert_eq!(ok_upstream.attempts.load(Ordering::SeqCst), 0);
    handle.shutdown(Duration::from_secs(2)).await.unwrap();
    assert_eq!(host.capacity.available_permits(), 1);
    ok_task.abort();
    let _ = std::fs::remove_dir_all(path);
}

#[tokio::test]
async fn websocket_shared_proxy_dial_timeout_fails_over_to_alternate_egress() {
    let (hang_base, hang_attempts, hang_task) = start_hanging_ws_server().await;
    let (same_base, same_upstream, same_task) = start_ok_ws_server("same-egress-skipped").await;
    let (alt_base, alt_upstream, alt_task) = start_ok_ws_server("alt-egress-ok").await;
    let host = Arc::new(DialEgressHost {
        candidates: vec![
            DialCandidate {
                account_id: "a",
                base_url: hang_base,
                proxy_url: Some("http://127.0.0.1:7890"),
                proxy_route: Some(json!({"kind": "proxy", "name": "proxy-1"})),
            },
            DialCandidate {
                account_id: "b",
                base_url: same_base,
                proxy_url: Some("http://127.0.0.1:7890"),
                proxy_route: Some(json!({"kind": "proxy", "name": "proxy-1"})),
            },
            DialCandidate {
                account_id: "c",
                base_url: alt_base,
                proxy_url: Some("http://127.0.0.1:7891"),
                proxy_route: Some(json!({"kind": "proxy", "name": "proxy-2"})),
            },
        ],
        policy: dial_policy(),
        selections: Mutex::new(Vec::new()),
        failures: Mutex::new(Vec::new()),
        capacity: Arc::new(tokio::sync::Semaphore::new(1)),
    });
    let path = std::env::temp_dir().join(format!("ws-dial-alt-{}", uuid::Uuid::now_v7()));
    let mut handle = crate::modules::codex_native_api::start(
        "127.0.0.1:0".parse().unwrap(),
        host.clone(),
        path.join("identity.sqlite"),
        Options::default(),
    )
    .await
    .unwrap();
    let event = run_dial_request(handle.addr).await;
    assert_eq!(event["type"], "response.completed", "{event}");
    assert_eq!(event["response"]["id"], "alt-egress-ok", "{event}");
    assert_eq!(hang_attempts.load(Ordering::SeqCst), 2);
    assert_eq!(same_upstream.attempts.load(Ordering::SeqCst), 0);
    assert_eq!(alt_upstream.attempts.load(Ordering::SeqCst), 1);
    handle.shutdown(Duration::from_secs(2)).await.unwrap();
    assert_eq!(host.capacity.available_permits(), 1);
    hang_task.abort();
    same_task.abort();
    alt_task.abort();
    let _ = std::fs::remove_dir_all(path);
}

#[tokio::test]
async fn websocket_shared_proxy_429_still_switches_accounts() {
    let (rl_base, rl_upstream, rl_task) = start_429_ws_server().await;
    let (ok_base, ok_upstream, ok_task) = start_ok_ws_server("shared-429-backup").await;
    let host = Arc::new(DialEgressHost {
        candidates: vec![
            DialCandidate {
                account_id: "a",
                base_url: rl_base,
                proxy_url: Some("http://127.0.0.1:7890"),
                proxy_route: Some(json!({"kind": "proxy", "name": "shared-proxy"})),
            },
            DialCandidate {
                account_id: "b",
                base_url: ok_base,
                proxy_url: Some("http://127.0.0.1:7890"),
                proxy_route: Some(json!({"kind": "proxy", "name": "shared-proxy"})),
            },
        ],
        policy: dial_policy(),
        selections: Mutex::new(Vec::new()),
        failures: Mutex::new(Vec::new()),
        capacity: Arc::new(tokio::sync::Semaphore::new(1)),
    });
    let path = std::env::temp_dir().join(format!("ws-shared-429-{}", uuid::Uuid::now_v7()));
    let mut handle = crate::modules::codex_native_api::start(
        "127.0.0.1:0".parse().unwrap(),
        host.clone(),
        path.join("identity.sqlite"),
        Options::default(),
    )
    .await
    .unwrap();
    let event = run_dial_request(handle.addr).await;
    assert_eq!(event["type"], "response.completed", "{event}");
    assert_eq!(event["response"]["id"], "shared-429-backup", "{event}");
    assert_eq!(rl_upstream.attempts.load(Ordering::SeqCst), 1);
    assert_eq!(ok_upstream.attempts.load(Ordering::SeqCst), 1);
    assert_eq!(host.failures.lock().unwrap().as_slice(), &[("a".into(), 429)]);
    handle.shutdown(Duration::from_secs(2)).await.unwrap();
    assert_eq!(host.capacity.available_permits(), 1);
    rl_task.abort();
    ok_task.abort();
    let _ = std::fs::remove_dir_all(path);
}

#[test]
fn proxy_egress_identity_distinguishes_proxies_and_direct_origins() {
    let make_route = |base_url: &str, proxy_url: Option<&str>, proxy_route: Option<Value>| Route {
        session_affinity: None,
        continuity_account_id: None,
        installation_profile: None,
        official_authorization_revision: None,
        official_registration_id: None,
        client_tool_search: None,
        official_fallback_registration_id: None,
        official_fallback_authorization_revision: None,
        authorization_scope_fingerprint: None,
        official_fallback_failure: None,
        transport_identity: None,
        account_id: "acct".into(),
        owner_id: "owner".into(),
        base_url: base_url.into(),
        model: "model".into(),
        headers: HeaderMap::new(),
        client: reqwest::Client::builder().no_proxy().build().unwrap(),
        proxy_url: proxy_url.map(str::to_owned),
        proxy_route,
        chatgpt: false,
        chatgpt_plan: false,
        wire_api: WireApi::Responses,
        compact_endpoint: None,
        websocket_endpoint: None,
        default_service_tier: None,
        permit: None,
    };

    let shared_a = make_route(
        "https://chatgpt.com/backend-api/codex",
        Some("http://127.0.0.1:7890"),
        Some(json!({"kind": "proxy", "name": "node-1"})),
    );
    let shared_b = make_route(
        "https://chatgpt.com/backend-api/codex",
        Some("HTTP://127.0.0.1:7890/"),
        Some(json!({"kind": "proxy", "name": "node-1", "transportHttp1Fallback": true})),
    );
    let shared_no_name = make_route(
        "https://chatgpt.com/backend-api/codex",
        Some("http://127.0.0.1:7890"),
        None,
    );
    let other_proxy = make_route(
        "https://chatgpt.com/backend-api/codex",
        Some("http://127.0.0.1:7891"),
        Some(json!({"kind": "proxy", "name": "node-2"})),
    );
    let direct_a = make_route("https://chatgpt.com/backend-api/codex", None, None);
    let direct_a_same_origin = make_route("https://CHATGPT.COM:443/v1", None, None);
    let direct_other_origin = make_route("http://127.0.0.1:50002/b", None, None);

    let egress_shared = mapping::ProxyEgress::from_route(&shared_a);
    assert!(egress_shared.matches(&shared_b));
    assert!(egress_shared.matches(&shared_no_name));
    assert!(!egress_shared.matches(&other_proxy));
    assert!(!egress_shared.matches(&direct_a));

    let egress_direct = mapping::ProxyEgress::from_route(&direct_a);
    assert!(egress_direct.matches(&direct_a_same_origin));
    assert!(!egress_direct.matches(&direct_other_origin));
    assert!(!egress_direct.matches(&shared_a));
}
