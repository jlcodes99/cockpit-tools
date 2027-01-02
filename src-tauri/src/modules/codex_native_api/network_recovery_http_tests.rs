//! Real native HTTP gateway and loopback TCP failures, with synthetic accounts only.
//! Every case owns its identity database, listener, policy, and admission slots.
use super::*;
use crate::modules::codex_native_api::{
    deepseek_responses::compaction::LIMIT as DEEPSEEK_LIMIT, request_metrics::json_bytes, Handle,
};
use std::sync::atomic::AtomicBool;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    task::{JoinHandle, JoinSet},
};

const CANDIDATES: usize = 45;
const WATCHDOG: Duration = Duration::from_secs(5);
const LARGE_BODY_BYTES: usize = 33 * 1024 * 1024 + 1024 * 1024 / 10;

struct RoutePermit(Arc<AtomicUsize>);
impl Drop for RoutePermit {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

struct NetworkHost {
    inner: FixtureHost,
    denied_prediction_account: Mutex<Option<String>>,
    oauth: bool,
    wire_api: WireApi,
    deepseek: bool,
    selections: Mutex<Vec<(usize, bool)>>,
    permits: Arc<AtomicUsize>,
    stall_replacement: AtomicBool,
}

impl Host for NetworkHost {
    fn composer_prediction_allowed<'a>(
        &'a self, source: Option<&'a str>, target: &'a Route,
    ) -> BoxFuture<'a, Result<bool, ServiceError>> {
        Box::pin(async move {
            Ok(self.denied_prediction_account.lock().unwrap().as_deref()
                .is_none_or(|id| source != Some(id) && target.account_id != id))
        })
    }

    fn authorize<'a>(&'a self, token: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>> {
        self.inner.authorize(token)
    }
    fn models<'a>(&'a self, caller: &'a Caller) -> BoxFuture<'a, Result<Value, ServiceError>> {
        self.inner.models(caller)
    }
    fn execution_policy(&self) -> BoxFuture<'_, Result<ExecutionPolicy, ServiceError>> {
        self.inner.execution_policy()
    }
    fn route<'a>(
        &'a self,
        caller: &'a Caller,
        request: RouteRequest,
    ) -> BoxFuture<'a, Result<Route, ServiceError>> {
        Box::pin(async move {
            if !request.excluded_account_ids.is_empty()
                && self.stall_replacement.load(Ordering::SeqCst)
            {
                std::future::pending::<()>().await;
            }
            let index = (0..CANDIDATES)
                .find(|index| {
                    let id = index.to_string();
                    request
                        .preferred_account_id
                        .as_ref()
                        .is_none_or(|p| p == &id)
                        && !request.excluded_account_ids.contains(&id)
                })
                .ok_or_else(|| {
                    ServiceError::new(503, "no_available_account", "Fixture pool exhausted")
                })?;
            self.selections
                .lock()
                .unwrap()
                .push((index, request.force_refresh));
            // Reuse the established fixture's Route contract, extending only
            // its candidate identities and attaching an observable permit.
            let mut local = request;
            local.preferred_account_id = Some("0".into());
            local.excluded_account_ids.clear();
            let mut route = self.inner.route(caller, local).await?;
            route.account_id = index.to_string();
            route.owner_id = format!("owner-{index}");
            route.base_url = format!("{}/{index}", self.inner.base);
            if self.deepseek {
                route.client = reqwest::Client::builder()
                    .proxy(reqwest::Proxy::http(&self.inner.base).unwrap())
                    .build()
                    .unwrap();
                route.base_url = format!("http://api.deepseek.com/{index}");
            }
            route.chatgpt = self.oauth;
            route.wire_api = self.wire_api;
            self.permits.fetch_add(1, Ordering::SeqCst);
            route.permit = Some(Arc::new(RoutePermit(self.permits.clone())));
            Ok(route)
        })
    }
    fn route_failed<'a>(
        &'a self,
        account: &'a str,
        status: u16,
        wait: Option<Duration>,
    ) -> BoxFuture<'a, ()> {
        self.inner.route_failed(account, status, wait)
    }
    fn record(&self, report: RequestReport) -> BoxFuture<'_, ()> {
        self.inner.record(report)
    }
}

#[derive(Clone)]
enum Reply {
    Disconnect,
    NoHeaders,
    TruncatedAfterText,
    RateLimitedAfterEvent(bool),
    RateLimitedWithHint,
    PayloadTooLargeWithoutBody,
    Json {
        status: u16,
        body: Value,
        delay: Duration,
    },
    Stream {
        header_delay: Duration,
        gap: Duration,
        chunks: usize,
    },
}

#[path = "delivery_http_tests.rs"]
mod delivery_http_tests;

fn success() -> Reply {
    Reply::Stream {
        header_delay: Duration::ZERO,
        gap: Duration::ZERO,
        chunks: 1,
    }
}

fn rejection(status: u16, code: &str) -> Reply {
    Reply::Json {
        status,
        body: json!({"error":{"code":code,"message":"Synthetic upstream rejection"}}),
        delay: Duration::ZERO,
    }
}

// Read the complete request before simulating a network loss. This exercises
// the gateway's dispatched-request transport errors, not a fake status code.
async fn read_request(
    socket: &mut TcpStream,
    capture_body: bool,
) -> std::io::Result<(usize, usize, Option<Value>)> {
    let mut bytes = Vec::new();
    let header_end = loop {
        if let Some(at) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
            break at + 4;
        }
        let mut block = [0u8; 4096];
        let count = socket.read(&mut block).await?;
        if count == 0 || bytes.len() > 128 * 1024 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        bytes.extend_from_slice(&block[..count]);
    };
    let headers = String::from_utf8_lossy(&bytes[..header_end]);
    let target = headers
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap();
    let path = target
        .split_once("://")
        .map_or(target, |(_, target)| &target[target.find('/').unwrap()..]);
    let index = path.split('/').nth(1).unwrap().parse::<usize>().unwrap();
    let length = headers
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .map(|(_, value)| value.trim().parse::<usize>().unwrap())
        .unwrap_or(0);
    let mut received = bytes.len() - header_end;
    let capture_body = capture_body && length <= DEEPSEEK_LIMIT;
    while received < length {
        let mut block = [0u8; 32 * 1024];
        let count = socket.read(&mut block).await?;
        if count == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        received += count;
        if capture_body {
            bytes.extend_from_slice(&block[..count]);
        }
    }
    let body =
        capture_body.then(|| serde_json::from_slice(&bytes[header_end..header_end + length]).unwrap());
    Ok((index, length, body))
}

async fn serve_reply(mut socket: TcpStream, reply: Reply) -> std::io::Result<()> {
    match reply {
        Reply::Disconnect => {}
        Reply::RateLimitedAfterEvent(tool) => {
            let output = if tool {
                json!({"type":"response.output_item.added","output_index":0,
                    "item":{"type":"function_call","id":"fc_test","call_id":"call_test","name":"test","arguments":"{}"}})
            } else {
                json!({"type":"response.output_text.delta","output_index":0,"content_index":0,"delta":"partial"})
            };
            let failure = json!({"type":"response.failed","response":{
                "status":"failed","output":[],"error":{"code":"usage_limit_reached","message":"fixture quota"}
            }});
            let body = format!("data: {}\n\ndata: {output}\n\ndata: {failure}\n\n", created());
            socket.write_all(format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            ).as_bytes()).await?;
        }
        Reply::TruncatedAfterText => {
            let frame = format!("data: {}\n\ndata: {}\n\n", created(),
                json!({"type":"response.output_text.delta","output_index":0,"content_index":0,"delta":"unique-partial"}));
            socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{frame}",frame.len()+200).as_bytes()).await?;
            tokio::time::sleep(Duration::from_millis(350)).await;
        }
        Reply::RateLimitedWithHint => {
            let body=json!({"error":{"code":"rate_limit_exceeded","message":"fixture capacity"}}).to_string();
            socket.write_all(format!("HTTP/1.1 429 Too Many Requests\r\nContent-Type: application/json\r\nContent-Length: {}\r\nRetry-After: 90\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await?;
        }
        Reply::NoHeaders => {
            // End when the gateway drops its cancelled/timed-out connection.
            let mut byte = [0];
            let _ = socket.read(&mut byte).await?;
        }
        Reply::PayloadTooLargeWithoutBody => {
            socket.write_all(b"HTTP/1.1 413 Payload Too Large\r\nContent-Length: 100\r\nRetry-After: 30\r\n\r\n").await?;
            let mut byte = [0];
            let _ = socket.read(&mut byte).await?;
        }
        Reply::Json {
            status,
            body,
            delay,
        } => {
            tokio::time::sleep(delay).await;
            let body = body.to_string();
            let headers = format!("HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            socket.write_all(headers.as_bytes()).await?;
            socket.write_all(body.as_bytes()).await?;
        }
        Reply::Stream {
            header_delay,
            gap,
            chunks,
        } => {
            tokio::time::sleep(header_delay).await;
            let mut frames = vec![format!("data: {}\n\n", created())];
            for index in 0..chunks {
                frames.push(format!(
                    "data: {}\n\n",
                    json!({
                        "type":"response.output_text.delta", "output_index":0,
                        "content_index":0, "delta":format!("piece-{index};")
                    })
                ));
            }
            frames.push(format!("data: {}\n\n", completed()));
            let length: usize = frames.iter().map(String::len).sum();
            socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n").as_bytes()).await?;
            for (index, frame) in frames.into_iter().enumerate() {
                if index > 1 {
                    tokio::time::sleep(gap).await;
                }
                socket.write_all(frame.as_bytes()).await?;
                socket.flush().await?;
            }
        }
    }
    Ok(())
}

struct Fixture {
    handle: Handle,
    host: Arc<NetworkHost>,
    seen: Arc<Mutex<Vec<usize>>>,
    captured: Arc<Mutex<Vec<Option<Value>>>>,
    deepseek_requests: Arc<Mutex<Vec<(usize, Option<Value>)>>>,
    upstream: JoinHandle<()>,
    _temp: tempfile::TempDir,
}

impl Fixture {
    async fn start(
        policy: ExecutionPolicy,
        oauth: bool,
        reply: impl Fn(usize, usize) -> Reply + Send + Sync + 'static,
    ) -> Self {
        Self::start_with_wire_api(policy, oauth, WireApi::Responses, reply).await
    }

    async fn start_with_wire_api(
        policy: ExecutionPolicy,
        oauth: bool,
        wire_api: WireApi,
        reply: impl Fn(usize, usize) -> Reply + Send + Sync + 'static,
    ) -> Self {
        Self::start_with_route(policy, oauth, wire_api, false, reply).await
    }

    async fn start_with_route(
        policy: ExecutionPolicy,
        oauth: bool,
        wire_api: WireApi,
        deepseek: bool,
        reply: impl Fn(usize, usize) -> Reply + Send + Sync + 'static,
    ) -> Self {
        Self::start_with_route_capture(policy, oauth, wire_api, deepseek, false, reply).await
    }

    async fn start_capturing(
        policy: ExecutionPolicy,
        oauth: bool,
        reply: impl Fn(usize, usize) -> Reply + Send + Sync + 'static,
    ) -> Self {
        Self::start_with_route_capture(policy, oauth, WireApi::Responses, false, true, reply).await
    }

    async fn start_with_route_capture(
        policy: ExecutionPolicy,
        oauth: bool,
        wire_api: WireApi,
        deepseek: bool,
        capture_body: bool,
        reply: impl Fn(usize, usize) -> Reply + Send + Sync + 'static,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let received = seen.clone();
        let captured = Arc::new(Mutex::new(Vec::new()));
        let captured_received = captured.clone();
        let deepseek_requests = Arc::new(Mutex::new(Vec::new()));
        let deepseek_received = deepseek_requests.clone();
        let reply = Arc::new(reply);
        let upstream = tokio::spawn(async move {
            let mut connections = JoinSet::new();
            loop {
                tokio::select! {
                    accepted = listener.accept() => {
                        let (mut socket, peer) = accepted.unwrap();
                        assert!(peer.ip().is_loopback());
                        let received = received.clone();
                        let captured_received = captured_received.clone();
                        let deepseek_received = deepseek_received.clone();
                        let reply = reply.clone();
                        connections.spawn(async move {
                            let Ok((account, bytes, body)) = read_request(&mut socket, capture_body || deepseek).await else { return; };
                            let sequence = {
                                let mut requests = received.lock().unwrap();
                                let sequence = requests.len();
                                requests.push(account);
                                sequence
                            };
                            if capture_body {
                                captured_received.lock().unwrap().push(body.clone());
                            }
                            let response = if deepseek {
                                let oversized = body.is_none();
                                deepseek_received.lock().unwrap().push((bytes, body));
                                if oversized { Reply::PayloadTooLargeWithoutBody } else { reply(sequence, account) }
                            } else {
                                reply(sequence, account)
                            };
                            let _ = serve_reply(socket, response).await;
                        });
                    },
                    result = connections.join_next(), if !connections.is_empty() => {
                        result.unwrap().unwrap();
                    },
                }
            }
        });
        // The >50 MiB compaction fixture parses and measures the request before
        // the opening deadline starts. Give that work the same bounded budget.
        let request_timeout = if deepseek {
            policy.open_timeout
        } else {
            Duration::from_secs(3)
        };
        let host = Arc::new(NetworkHost {
            denied_prediction_account: Mutex::new(None),
            inner: FixtureHost {
                base,
                policy,
                failing: 0,
                before_error: vec![],
                recover_on_same: false,
                delayed_opening: 0,
                release_error: tokio::sync::Notify::new(),
                calls: Default::default(),
                requests: Mutex::new(vec![]),
                failures: Mutex::new(vec![]),
                reports: Mutex::new(vec![]),
            },
            oauth,
            wire_api,
            deepseek,
            selections: Mutex::new(vec![]),
            permits: Arc::new(AtomicUsize::new(0)),
            stall_replacement: AtomicBool::new(false),
        });
        let temp = tempfile::tempdir().unwrap();
        let options = Options {
            max_in_flight: 1,
            request_timeout,
            idle_timeout: Duration::from_secs(3),
            ..Default::default()
        };
        let handle = start(
            "127.0.0.1:0".parse().unwrap(),
            host.clone(),
            temp.path().join("identity.sqlite"),
            options,
        )
        .await
        .unwrap();
        Self {
            handle,
            host,
            seen,
            captured,
            deepseek_requests,
            upstream,
            _temp: temp,
        }
    }

    async fn request(&self, streaming: bool) -> (u16, String) {
        self.request_with_body(
            json!({"model":"model","input":[],"stream":streaming}),
            WATCHDOG,
        )
        .await
    }

    async fn request_with_body(&self, body: Value, watchdog: Duration) -> (u16, String) {
        tokio::time::timeout(watchdog, async {
            let response = reqwest::Client::builder()
                .no_proxy()
                .build()
                .unwrap()
                .post(format!("http://{}/v1/responses", self.handle.addr))
                .bearer_auth("synthetic-fixture")
                .json(&body)
                .send()
                .await
                .unwrap();
            let status = response.status().as_u16();
            assert!(!response.headers().contains_key("x-should-retry"));
            (status, response.text().await.unwrap())
        })
        .await
        .expect("loopback request exceeded its independent watchdog")
    }

    async fn wait_idle(&self) {
        tokio::time::timeout(Duration::from_secs(2), async {
            while self.handle.active_requests() != 0
                || self.host.permits.load(Ordering::SeqCst) != 0
            {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("request and account slots must be released");
    }

    async fn finish(mut self) {
        self.wait_idle().await;
        self.handle.shutdown(Duration::from_secs(2)).await.unwrap();
        self.upstream.abort();
        let _ = self.upstream.await;
    }

    async fn wait_reports(&self, count: usize) {
        tokio::time::timeout(Duration::from_secs(2), async {
            while self.host.inner.reports.lock().unwrap().len() < count {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("final report persistence must settle");
    }
}

fn policy() -> ExecutionPolicy {
    ExecutionPolicy {
        total_timeout: Duration::ZERO,
        open_timeout: Duration::from_secs(2),
        idle_timeout: Duration::from_secs(2),
        credential_retries: 0,
        send_retries: 0,
        status_retries: 0,
        retry_base_delay: Duration::from_millis(1),
        network_recovery_timeout: Duration::from_secs(3),
        network_recovery_max_failures: 4,
        ..Default::default()
    }
}

fn exhausted(status: u16, body: &str, failures: u64) {
    assert_eq!(status, 504, "{body}");
    let value: Value = serde_json::from_str(body).unwrap();
    assert_eq!(
        value["error"]["code"], "network_recovery_exhausted",
        "{body}"
    );
    assert_eq!(value["error"]["transport_failures"], failures, "{body}");
    assert!(value["error"].get("retryable").is_none(), "{body}");
}

#[tokio::test]
async fn network_recovery_stops_45_candidates_at_shared_failure_cap() {
    // Each account has its own send retry. Rotating to another account must
    // not replenish the enclosing request's transport failure allowance.
    let fixture = Fixture::start(
        ExecutionPolicy {
            send_retries: 1,
            ..policy()
        },
        false,
        |_, _| Reply::Disconnect,
    )
    .await;
    let started = tokio::time::Instant::now();
    let (status, body) = fixture.request(false).await;
    exhausted(status, &body, 4);
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(*fixture.seen.lock().unwrap(), vec![0, 0, 1, 1]);
    assert!(
        fixture.host.inner.failures.lock().unwrap().is_empty(),
        "transport loss must not cool credentials"
    );
    fixture.wait_idle().await;
    fixture.wait_reports(1).await;
    let reports = fixture.host.inner.reports.lock().unwrap();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].status, 504);
    assert_eq!(reports[0].error.as_deref(), Some("network_recovery_exhausted"));
    assert!(!reports[0].credential_scope);
    assert!(!reports[0].success);
    assert_eq!(reports[0].diagnostics.as_ref().unwrap().attempts.len(), 4);
    for attempt in &reports[0].diagnostics.as_ref().unwrap().attempts {
        assert_eq!(attempt.status, Some(502));
        assert_eq!(attempt.transport_error.as_deref(), Some("network"));
        assert_ne!(attempt.error_category.as_deref(), Some("network_recovery_exhausted"));
    }
    assert!(reports[0].diagnostics.as_ref().unwrap().payloads.is_empty());
    drop(reports);
    fixture.finish().await;
}

#[tokio::test]
async fn network_recovery_retries_33_mb_before_headers_at_most_once() {
    let fixture = Fixture::start(
        ExecutionPolicy {
            send_retries: 12,
            stream_open_max_attempts: 12,
            network_recovery_timeout: Duration::from_secs(120),
            network_recovery_max_failures: 12,
            ..policy()
        },
        false,
        |_, _| Reply::NoHeaders,
    )
    .await;
    let (status, body) = fixture
        .request_with_body(
            json!({"model":"model","input":[{"role":"user","content":"x".repeat(LARGE_BODY_BYTES)}],"stream":true}),
            Duration::from_secs(10),
        )
        .await;
    exhausted(status, &body, 2);
    assert!(body.contains("33.1 MB"), "{body}");
    assert_eq!(*fixture.seen.lock().unwrap(), vec![0, 0]);
    assert!(fixture.host.inner.failures.lock().unwrap().is_empty());
    fixture.finish().await;
}

#[tokio::test]
async fn network_recovery_payload_too_large_is_terminal_on_responses_and_chat() {
    for (wire_api, reply, bytes, size, streaming) in [
        (
            WireApi::Responses,
            Reply::PayloadTooLargeWithoutBody,
            LARGE_BODY_BYTES,
            "33.1 MB",
            true,
        ),
        (
            WireApi::Chat,
            rejection(400, "request_body_too_large"),
            8 * 1024 * 1024,
            "8.0 MB",
            false,
        ),
    ] {
        let fixture = Fixture::start_with_wire_api(
            ExecutionPolicy {
                status_retries: 3,
                credential_retries: 3,
                idle_timeout: Duration::from_secs(30),
                immediate_sse: true,
                ..policy()
            },
            false,
            wire_api,
            move |_, _| reply.clone(),
        )
        .await;
        let (status, body) = fixture
            .request_with_body(
                json!({"model":"model","input":[{"role":"user","content":"x".repeat(bytes)}],"stream":streaming}),
                WATCHDOG,
            )
            .await;
        assert_eq!(status, 413, "{body}");
        let value: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["error"]["code"], "request_too_large", "{body}");
        assert!(body.contains(size), "{body}");
        assert_eq!(*fixture.seen.lock().unwrap(), vec![0]);
        assert!(fixture.host.inner.failures.lock().unwrap().is_empty());
        fixture.wait_reports(1).await;
        let reports = fixture.host.inner.reports.lock().unwrap();
        assert!(!reports[0].credential_scope);
        let diagnostics = reports[0].diagnostics.as_ref().unwrap();
        assert!(diagnostics.upstream_request_scoped);
        assert_eq!(diagnostics.attempts.len(), 1);
        drop(reports);
        fixture.finish().await;
    }
}

#[tokio::test]
async fn deepseek_compaction_fits_oversized_history_and_continues_the_same_conversation() {
    let fixture = Fixture::start_with_route(
        ExecutionPolicy {
            open_timeout: Duration::from_secs(12),
            idle_timeout: Duration::from_secs(8),
            ..policy()
        },
        false,
        WireApi::Responses,
        true,
        |sequence, _| Reply::Json {
            status: 200,
            body: json!({
                "id":format!("response_{sequence}"), "object":"response", "status":"completed",
                "output":[{"type":"message","id":format!("msg_{sequence}"),"role":"assistant",
                    "content":[{"type":"output_text","text":if sequence < 2 { "Session summary" } else { "Continued response" }}]}]
            }),
            delay: Duration::ZERO,
        },
    )
    .await;
    let watchdog = Duration::from_secs(20);
    let tail = "current user message";
    for source in ["manual", "auto"] {
        let metadata = json!({"request_kind":"compaction","compaction_trigger":source}).to_string();
        let old_output = format!("old head{}old tail", "界".repeat((50 * 1024 * 1024 + 512 * 1024) / 3));
        let request = json!({
            "model":"model", "instructions":"Preserve these instructions.",
            "client_metadata":{"thread_id":"same-thread","x-codex-turn-metadata":metadata},
            "input":[
                {"role":"user","content":"old question"},
                {"type":"function_call","name":"read","arguments":"{}","call_id":"old-call"},
                {"type":"function_call_output","call_id":"old-call","output":old_output},
                {"role":"user","content":tail},
                {"role":"user","content":"Summarize the conversation."}
            ]
        });
        assert!(json_bytes(&request) > DEEPSEEK_LIMIT);
        let (status, body) = fixture.request_with_body(request, watchdog).await;
        assert_eq!(status, 200, "{body}");
        assert!(body.contains("Session summary"), "{body}");
    }

    let (status, body) = fixture.request_with_body(json!({
        "model":"model",
        "client_metadata":{"thread_id":"same-thread"},
        "input":[
            {"role":"user","content":"Session summary"},
            {"role":"user","content":"Continue the task."}
        ]
    }), watchdog).await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("Continued response"), "{body}");

    let (status, body) = fixture
        .request_with_body(
            json!({
                "model":"model",
                "instructions":"x".repeat(DEEPSEEK_LIMIT),
                "client_metadata":{"x-codex-turn-metadata":r#"{"request_kind":"compaction"}"#},
                "input":[{"role":"user","content":"Summarize the conversation."}]
            }),
            watchdog,
        )
        .await;
    assert_eq!(status, 413, "{body}");
    let error = serde_json::from_str::<Value>(&body).unwrap();
    assert_eq!(error["error"]["code"], "request_too_large");
    assert_eq!(error["error"]["limit_bytes"], DEEPSEEK_LIMIT);

    {
        let sent = fixture.deepseek_requests.lock().unwrap();
        assert_eq!(sent.len(), 3);
        for (bytes, request) in &sent[..2] {
            assert!(*bytes <= DEEPSEEK_LIMIT);
            let request = request.as_ref().unwrap();
            assert_eq!(request["instructions"], "Preserve these instructions.");
            let input = request["input"].as_array().unwrap();
            let call = input.iter().find(|item| item["type"] == "function_call").unwrap();
            let output = input.iter().find(|item| item["type"] == "function_call_output").unwrap();
            assert_eq!(call["call_id"], output["call_id"]);
            let excerpt = output["output"].as_str().unwrap();
            assert!(excerpt.starts_with("old head") && excerpt.ends_with("old tail"));
            assert!(excerpt.len() < 9 * 1024);
            assert_eq!(input[input.len() - 2]["content"], tail);
            assert_eq!(input[input.len() - 1]["content"], "Summarize the conversation.");
        }
        let followup = sent[2].1.as_ref().unwrap();
        assert_eq!(followup["input"][0]["content"], "Session summary");
        assert_eq!(followup["input"][1]["content"], "Continue the task.");
    }
    fixture.finish().await;
}

#[tokio::test]
async fn network_recovery_deadline_interrupts_retry_waiting_for_headers() {
    let fixture = Fixture::start(
        ExecutionPolicy {
            network_recovery_timeout: Duration::from_millis(150),
            network_recovery_max_failures: 45,
            ..policy()
        },
        false,
        |sequence, _| {
            if sequence == 0 {
                Reply::Disconnect
            } else {
                Reply::NoHeaders
            }
        },
    )
    .await;
    let started = tokio::time::Instant::now();
    let (status, body) = fixture.request(false).await;
    exhausted(status, &body, 1);
    assert!(started.elapsed() >= Duration::from_millis(100));
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "per-attempt 2s opening limit must be capped by the armed recovery window"
    );
    assert_eq!(*fixture.seen.lock().unwrap(), vec![0, 1]);
    fixture.finish().await;
}

#[tokio::test]
async fn network_recovery_deadline_also_bounds_stalled_replacement_routing() {
    let fixture = Fixture::start(
        ExecutionPolicy {
            network_recovery_timeout: Duration::from_millis(150),
            ..policy()
        },
        false,
        |_, _| Reply::Disconnect,
    )
    .await;
    fixture.host.stall_replacement.store(true, Ordering::SeqCst);
    let started = tokio::time::Instant::now();
    let (status, body) = fixture.request(false).await;
    exhausted(status, &body, 1);
    assert!(started.elapsed() < Duration::from_secs(1));
    assert_eq!(*fixture.seen.lock().unwrap(), vec![0]);
    fixture.finish().await;
}

#[tokio::test]
async fn network_recovery_can_succeed_before_exhaustion() {
    let fixture = Fixture::start(
        ExecutionPolicy {
            network_recovery_timeout: Duration::from_millis(300),
            ..policy()
        },
        false,
        |sequence, _| {
            if sequence < 2 {
                Reply::Disconnect
            } else {
                success()
            }
        },
    )
    .await;
    let (status, body) = fixture.request(true).await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("response.completed"), "{body}");
    assert!(!body.contains("network_recovery_exhausted"), "{body}");
    assert_eq!(*fixture.seen.lock().unwrap(), vec![0, 1, 2]);
    fixture.finish().await;
}

#[tokio::test]
async fn network_recovery_prefers_an_alternate_after_one_same_account_retry() {
    let fixture = Fixture::start(
        ExecutionPolicy {
            send_retries: 4,
            ..policy()
        },
        false,
        |_, account| if account == 0 { Reply::Disconnect } else { success() },
    )
    .await;
    let (status, body) = fixture.request(true).await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("response.completed"), "{body}");
    assert_eq!(*fixture.seen.lock().unwrap(), [0, 0, 1]);
    fixture.finish().await;
}

#[tokio::test]
async fn network_recovery_window_is_not_a_healthy_first_attempt_deadline() {
    let fixture = Fixture::start(
        ExecutionPolicy {
            network_recovery_timeout: Duration::from_millis(80),
            ..policy()
        },
        false,
        |_, _| Reply::Stream {
            header_delay: Duration::from_millis(300),
            gap: Duration::ZERO,
            chunks: 1,
        },
    )
    .await;
    let started = tokio::time::Instant::now();
    let (status, body) = fixture.request(true).await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("response.completed"), "{body}");
    assert!(started.elapsed() >= Duration::from_millis(300));
    assert_eq!(*fixture.seen.lock().unwrap(), vec![0]);
    fixture.finish().await;
}

#[tokio::test]
async fn network_recovery_does_not_truncate_successful_long_stream() {
    let fixture = Fixture::start(
        ExecutionPolicy {
            network_recovery_timeout: Duration::from_millis(120),
            ..policy()
        },
        false,
        |sequence, _| {
            if sequence == 0 {
                Reply::Disconnect
            } else {
                Reply::Stream {
                    header_delay: Duration::ZERO,
                    gap: Duration::from_millis(80),
                    chunks: 6,
                }
            }
        },
    )
    .await;
    let started = tokio::time::Instant::now();
    let (status, body) = fixture.request(true).await;
    assert_eq!(status, 200, "{body}");
    assert!(started.elapsed() >= Duration::from_millis(480));
    for index in 0..6 {
        assert!(body.contains(&format!("piece-{index};")), "{body}");
    }
    assert!(body.contains("response.completed"), "{body}");
    assert!(!body.contains("network_recovery_exhausted"), "{body}");
    assert_eq!(*fixture.seen.lock().unwrap(), vec![0, 1]);
    fixture.finish().await;
}

#[tokio::test]
async fn network_recovery_cancel_releases_global_and_account_slots() {
    let cancelled = Arc::new(AtomicBool::new(false));
    let recovered = cancelled.clone();
    let fixture = Fixture::start(
        ExecutionPolicy {
            immediate_sse: true,
            keepalive: Duration::from_millis(10),
            network_recovery_timeout: Duration::from_secs(3),
            ..policy()
        },
        false,
        move |sequence, _| {
            if recovered.load(Ordering::SeqCst) {
                success()
            } else if sequence == 0 {
                Reply::Disconnect
            } else {
                Reply::NoHeaders
            }
        },
    )
    .await;
    let mut socket = TcpStream::connect(fixture.handle.addr).await.unwrap();
    let body = json!({"model":"model","input":[],"stream":true}).to_string();
    socket.write_all(format!("POST /v1/responses HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer synthetic-fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
    tokio::time::timeout(Duration::from_secs(1), async {
        while fixture.seen.lock().unwrap().len() < 2 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("retry must be in flight before downstream cancellation");
    assert_eq!(fixture.handle.active_requests(), 1);
    assert!(fixture.host.permits.load(Ordering::SeqCst) > 0);
    drop(socket);
    tokio::time::timeout(Duration::from_secs(1), fixture.wait_idle())
        .await
        .expect("downstream cancellation must release slots before the 3s recovery deadline");
    cancelled.store(true, Ordering::SeqCst);
    let (status, body) = fixture.request(false).await;
    assert_eq!(
        status, 200,
        "released capacity must admit another request: {body}"
    );
    assert!(body.contains("completed"), "{body}");
    fixture.wait_idle().await;
    fixture.wait_reports(2).await;
    let reports = fixture.host.inner.reports.lock().unwrap();
    assert_eq!(reports.len(), 2);
    assert_eq!(reports[0].status, 499);
    assert!(reports[1].success);
    drop(reports);
    fixture.finish().await;
}

#[tokio::test]
async fn network_recovery_new_request_gets_a_fresh_budget() {
    let fixture = Fixture::start(policy(), false, |sequence, _| {
        if sequence < 7 {
            Reply::Disconnect
        } else {
            success()
        }
    })
    .await;
    let (status, body) = fixture.request(false).await;
    exhausted(status, &body, 4);
    fixture.wait_idle().await;
    let (status, body) = fixture.request(true).await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("response.completed"), "{body}");
    assert_eq!(*fixture.seen.lock().unwrap(), vec![0, 1, 2, 3, 0, 1, 2, 3]);
    fixture.finish().await;
}

#[tokio::test]
async fn network_recovery_auth_and_quota_do_not_arm_transport_budget() {
    for (status, code) in [(401, "invalid_token"), (429, "usage_limit_reached")] {
        let fixture = Fixture::start(
            ExecutionPolicy {
                network_recovery_max_failures: 1,
                network_recovery_timeout: Duration::from_millis(50),
                ..policy()
            },
            true,
            move |sequence, _| {
                if sequence == 0 {
                    rejection(status, code)
                } else {
                    Reply::Stream {
                        header_delay: Duration::from_millis(180),
                        gap: Duration::ZERO,
                        chunks: 1,
                    }
                }
            },
        )
        .await;
        let (actual, body) = fixture.request(true).await;
        assert_eq!(actual, 200, "after {status}: {body}");
        assert!(
            body.contains("response.completed"),
            "after {status}: {body}"
        );
        assert!(!body.contains("network_recovery_exhausted"), "{body}");
        let expected = if status == 401 {
            vec![0, 0]
        } else {
            vec![0, 1]
        };
        assert_eq!(*fixture.seen.lock().unwrap(), expected);
        assert_eq!(
            fixture
                .host
                .selections
                .lock()
                .unwrap()
                .iter()
                .any(|(_, refresh)| *refresh),
            status == 401
        );
        fixture.finish().await;
    }
}

#[tokio::test]
async fn network_recovery_valid_auth_response_ends_previous_network_episode() {
    let fixture = Fixture::start(
        ExecutionPolicy {
            network_recovery_max_failures: 2,
            ..policy()
        },
        true,
        |sequence, _| match sequence {
            0 | 2 | 3 => Reply::Disconnect,
            1 => rejection(401, "invalid_token"),
            _ => success(),
        },
    )
    .await;
    let (status, body) = fixture.request(false).await;
    exhausted(status, &body, 2);
    assert_eq!(*fixture.seen.lock().unwrap(), vec![0, 1, 1, 2]);
    assert!(fixture
        .host
        .selections
        .lock()
        .unwrap()
        .iter()
        .any(|(_, refresh)| *refresh));
    fixture.finish().await;
}

#[tokio::test]
async fn network_recovery_quota_response_clears_timer_before_slow_healthy_route() {
    let fixture = Fixture::start(
        ExecutionPolicy {
            network_recovery_timeout: Duration::from_millis(120),
            network_recovery_max_failures: 2,
            ..policy()
        },
        true,
        |sequence, _| match sequence {
            0 => Reply::Disconnect,
            1 => rejection(429, "usage_limit_reached"),
            _ => Reply::Stream {
                header_delay: Duration::from_millis(400),
                gap: Duration::ZERO,
                chunks: 1,
            },
        },
    )
    .await;
    let started = tokio::time::Instant::now();
    let (status, body) = fixture.request(true).await;
    assert_eq!(status, 200, "{body}");
    assert!(started.elapsed() >= Duration::from_millis(400));
    assert!(body.contains("response.completed"), "{body}");
    assert!(!body.contains("network_recovery_exhausted"), "{body}");
    assert_eq!(*fixture.seen.lock().unwrap(), vec![0, 1, 2]);
    fixture.wait_reports(1).await;
    let reports = fixture.host.inner.reports.lock().unwrap();
    assert_eq!(reports[0].status, 200);
    assert!(reports[0].success);
    drop(reports);
    fixture.finish().await;
}

#[tokio::test]
async fn switch_notice_http_only_decorates_compatible_clients_after_actual_switch() {
    for (agent, status, structured, stream, show) in [
        ("codex_cli_rs", 429, false, true, true),
        ("other", 429, false, true, false),
        ("codex_cli_rs", 401, false, true, false),
        ("codex_cli_rs", 429, true, true, false),
        ("codex_cli_rs", 429, false, false, true),
        ("other", 429, false, false, false),
    ] {
        let fixture = Fixture::start(policy(), true, move |seq, _| {
            if seq == 0 {
                rejection(
                    status,
                    if status == 429 {
                        "usage_limit_reached"
                    } else {
                        "invalid_token"
                    },
                )
            } else {
                success()
            }
        })
        .await;
        let mut body = json!({"model":"model","input":[],"stream":stream});
        if structured {
            body["text"] = json!({"format":{"type":"json_object"}});
        }
        let response = reqwest::Client::builder()
            .no_proxy()
            .timeout(WATCHDOG)
            .build()
            .unwrap()
            .post(format!("http://{}/v1/responses", fixture.handle.addr))
            .bearer_auth("synthetic-fixture")
            .header("user-agent", agent)
            .json(&body)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .text()
            .await
            .unwrap();
        if !stream {
            let doc: Value = serde_json::from_str(&response).unwrap();
            assert_eq!(doc["metadata"]["cockpit_switch"].is_string(), show, "{doc}");
            assert!(!doc["output"].to_string().contains("commentary"));
            fixture.finish().await;
            continue;
        }
        let events: Vec<Value> = response
            .lines()
            .filter_map(|line| line.strip_prefix("data: "))
            .filter_map(|s| serde_json::from_str(s).ok())
            .collect();
        let notices: Vec<_> = events
            .iter()
            .filter(|e| {
                e["type"] == "response.output_item.done" && e["item"]["phase"] == "commentary"
            })
            .collect();
        assert_eq!(
            notices.len(),
            usize::from(show),
            "{agent} {status} {response}"
        );
        let delta = events.iter().find(|e| e["delta"] == "piece-0;").unwrap();
        assert_eq!(delta["output_index"], usize::from(show));
        if show {
            assert_eq!(
                events.last().unwrap()["response"]["output"][0],
                notices[0]["item"]
            );
        }
        fixture.finish().await;
    }
}

fn compaction_metadata(kind: &str) -> String {
    json!({"request_kind":kind,"thread_id":"compaction-thread"}).to_string()
}

#[tokio::test]
async fn composer_predictions_skip_denied_origin_and_target_without_upstream_or_retry() {
    let fixture = Fixture::start(policy(), false, |_, _| success()).await;
    let source = uuid::Uuid::new_v4().to_string();
    let request = |trigger: &str| json!({
        "model":"model","input":[{"role":"user","content":"sample"}],"stream":false,
        "client_metadata":{"x-codex-turn-metadata":json!({
            "session_id":source, "thread_id":uuid::Uuid::new_v4().to_string(),
            "turn_trigger":trigger, "prediction_source_thread_id":source
        }).to_string()}
    });
    let db = rusqlite::Connection::open(fixture._temp.path().join("identity.sqlite")).unwrap();
    db.execute("INSERT INTO native_affinity_v1(caller,kind,original,account,owner) VALUES('caller','thread',?1,'1','owner-1')", [&source]).unwrap();
    for denied in ["1", "0"] {
        *fixture.host.denied_prediction_account.lock().unwrap() = Some(denied.into());
        let (status, text) = fixture.request_with_body(request("composer_predictions"), WATCHDOG).await;
        assert_eq!(status, 400, "{text}");
        assert!(text.contains("composer_prediction_disabled"), "{text}");
        fixture.wait_idle().await;
        assert!(fixture.seen.lock().unwrap().is_empty());
    }
    *fixture.host.denied_prediction_account.lock().unwrap() = Some("1".into());
    let mut without_child = request("composer_predictions");
    without_child["client_metadata"]["x-codex-turn-metadata"] = json!(json!({
        "turnTrigger":"composer_predictions", "prediction_source_thread_id":source
    }).to_string());
    assert_eq!(fixture.request_with_body(without_child, WATCHDOG).await.0, 400);
    assert!(fixture.seen.lock().unwrap().is_empty());
    let mut other = request("other_sample");
    other["client_metadata"]["x-codex-turn-metadata"] = json!(json!({
        "thread_source":"composer_predictions", "turn_trigger":"other_sample",
        "prediction_source_thread_id":source
    }).to_string());
    *fixture.host.denied_prediction_account.lock().unwrap() = Some("0".into());
    assert_eq!(fixture.request_with_body(other, WATCHDOG).await.0, 200);
    assert_eq!(fixture.request_with_body(request("other_sample"), WATCHDOG).await.0, 200);
    *fixture.host.denied_prediction_account.lock().unwrap() = None;
    assert_eq!(fixture.request_with_body(request("composer_predictions"), WATCHDOG).await.0, 200);
    assert_eq!(fixture.seen.lock().unwrap().len(), 3);
    fixture.finish().await;
}

#[tokio::test]
async fn websocket_shared_proxy_skip_does_not_remove_a_peer_from_quota_retries() {
    use crate::modules::codex_native_api::{mapping, server::AppState};
    let fixture = Fixture::start(policy(), false, |_, _| success()).await;
    let (state, _stop) = AppState::test_state(
        fixture.host.clone(), fixture._temp.path().join("routes.sqlite"),
    ).await;
    let caller = fixture.host.authorize("fixture-only").await.unwrap();
    let mut prepared = mapping::prepare(
        &state, &caller, &HeaderMap::new(),
        json!({"model":"model", "input":[{"role":"user","content":"hi"}]}), None,
    ).await.unwrap();
    assert_eq!(prepared.route.account_id, "0");
    // Peer 1 shares the failed path, but only for this dial failure.
    assert!(mapping::retry_different_transport(&state, &mut prepared, |route| {
        route.account_id != "1"
    }).await.unwrap());
    assert_eq!(prepared.route.account_id, "2");
    mapping::retry_other_account(&state, &mut prepared).await.unwrap();
    assert_eq!(prepared.route.account_id, "1");
    drop(prepared);
    drop(state);
    fixture.finish().await;
}

#[tokio::test]
async fn compaction_model_applies_to_standalone_compact() {
    let fixture = Fixture::start_capturing(
        ExecutionPolicy { compaction_model: Some("gpt-6-luna".into()), ..policy() },
        false,
        |_, _| Reply::Json {
            status: 200,
            body: json!({"id":"cmp_1","object":"response.compaction","output":[
                {"type":"compaction","encrypted_content":"fixture"}
            ]}),
            delay: Duration::ZERO,
        },
    ).await;
    let response = reqwest::Client::builder().no_proxy().timeout(WATCHDOG).build().unwrap()
        .post(format!("http://{}/v1/responses/compact", fixture.handle.addr))
        .bearer_auth("synthetic-fixture")
        .json(&json!({"model":"gpt-6.3-astra","input":[{"role":"user","content":"history"}]}))
        .send().await.unwrap();
    assert_eq!(response.status(), 200);
    let _ = response.bytes().await.unwrap();
    fixture.wait_idle().await;
    assert_eq!(fixture.captured.lock().unwrap()[0].as_ref().unwrap()["model"], "gpt-6-luna");
    fixture.finish().await;
}

#[tokio::test]
async fn compaction_model_changes_only_summary_requests_on_the_wire() {
    for target in [Some("gpt-6-luna"), Some("other-small"), None] {
        let fixture = Fixture::start_capturing(
            ExecutionPolicy { compaction_model: target.map(str::to_owned), ..policy() },
            false,
            |_, _| success(),
        ).await;
        let main = "gpt-6.3-astra";
        for kind in ["turn", "auto", "manual", "v2", "turn"] {
            let mut body = json!({
                "model":main,
                "input":[{"role":"user","content":"Summarize this conversation."}],
                "stream":false
            });
            if kind == "v2" {
                body["input"].as_array_mut().unwrap().push(json!({"type":"compaction_trigger"}));
            } else {
                body["client_metadata"] = json!({"x-codex-turn-metadata":json!({
                    "request_kind":if kind == "turn" { "turn" } else { "compaction" },
                    "compaction_trigger":kind
                }).to_string()});
            }
            let (status, response) = fixture.request_with_body(body, WATCHDOG).await;
            assert_eq!(status, 200, "{kind}: {response}");
        }
        fixture.wait_idle().await;
        let captured = fixture.captured.lock().unwrap().clone();
        let summary = target.unwrap_or(main);
        assert_eq!(captured.len(), 5);
        for (request, expected) in captured.iter().zip([main, summary, summary, summary, main]) {
            assert_eq!(request.as_ref().unwrap()["model"], expected);
        }
        fixture.finish().await;
    }
}

#[tokio::test]
async fn local_compaction_restores_tools_from_the_same_session() {
    let fixture = Fixture::start_capturing(policy(), false, |_, _| success()).await;
    let tools = json!([{"type":"function","name":"search","parameters":{"type":"object"}}]);
    let normal = json!({
        "model":"model",
        "input":[{"role":"user","content":"turn"}],
        "prompt_cache_key":"compaction-cache",
        "client_metadata":{"x-codex-turn-metadata":compaction_metadata("turn")},
        "tools":tools,
        "parallel_tool_calls":true,
        "stream":false
    });
    let compact = json!({
        "model":"model",
        "input":[{"role":"user","content":"summary"}],
        "prompt_cache_key":"compaction-cache",
        "client_metadata":{"x-codex-turn-metadata":compaction_metadata("compaction")},
        "tools":[],
        "stream":false
    });

    assert_eq!(fixture.request_with_body(normal, WATCHDOG).await.0, 200);
    let mut different_thread = compact.clone();
    different_thread["client_metadata"]["x-codex-turn-metadata"] = json!(json!({
        "request_kind":"compaction", "thread_id":"another-thread"
    }).to_string());
    assert_eq!(fixture.request_with_body(different_thread, WATCHDOG).await.0, 200);
    assert_eq!(fixture.request_with_body(compact, WATCHDOG).await.0, 200);
    fixture.wait_idle().await;
    let captured = fixture.captured.lock().unwrap().clone();
    assert_eq!(captured[1].as_ref().unwrap()["tools"], json!([]));
    let body = captured[2].as_ref().unwrap();
    assert_eq!(body["tools"], tools);
    assert_eq!(body["parallel_tool_calls"], true);
    assert_eq!(body["tool_choice"], "none");
    fixture.finish().await;
}

#[tokio::test]
async fn local_compaction_retries_without_tools_after_a_pre_execution_400() {
    let fixture = Fixture::start_capturing(policy(), false, |sequence, _| {
        if sequence == 1 {
            rejection(400, "unsupported_tool_choice")
        } else {
            success()
        }
    })
    .await;
    let normal = json!({
        "model":"model",
        "input":[{"role":"user","content":"turn"}],
        "prompt_cache_key":"fallback-cache",
        "client_metadata":{"x-codex-turn-metadata":compaction_metadata("turn")},
        "tools":[{"type":"function","name":"search"}],
        "parallel_tool_calls":false,
        "stream":false
    });
    let compact = json!({
        "model":"model",
        "input":[{"role":"user","content":"summary"}],
        "prompt_cache_key":"fallback-cache",
        "client_metadata":{"x-codex-turn-metadata":compaction_metadata("compaction")},
        "tools":[],
        "stream":false
    });

    assert_eq!(fixture.request_with_body(normal, WATCHDOG).await.0, 200);
    assert_eq!(fixture.request_with_body(compact, WATCHDOG).await.0, 200);
    fixture.wait_idle().await;
    let captured = fixture.captured.lock().unwrap().clone();
    assert_eq!(captured.len(), 3);
    assert_eq!(captured[1].as_ref().unwrap()["tools"].as_array().unwrap().len(), 1);
    assert!(captured[1].as_ref().unwrap()["tool_choice"].is_string());
    assert_eq!(captured[2].as_ref().unwrap()["tools"], json!([]));
    assert!(captured[2].as_ref().unwrap().get("tool_choice").is_none());
    fixture.finish().await;
}

#[tokio::test]
async fn local_compaction_never_replays_unrelated_400_or_executed_rejections() {
    for executed in [false, true] {
        let fixture = Fixture::start_capturing(policy(), false, move |sequence, _| match sequence {
            1 if executed => Reply::Json {
                status: 400,
                body: json!({"error":{"code":"unsupported_tool_choice"},"executed":true}),
                delay: Duration::ZERO,
            },
            1 => rejection(400, "invalid_input"),
            _ => success(),
        }).await;
        let turn = |kind, tools| json!({
            "model":"model","input":[{"role":"user","content":"sample"}],"stream":false,
            "client_metadata":{"x-codex-turn-metadata":compaction_metadata(kind)}, "tools":tools
        });
        let normal = turn("turn", json!([{"type":"function","name":"search"}]));
        assert_eq!(fixture.request_with_body(normal, WATCHDOG).await.0, 200);
        let reply = fixture.request_with_body(turn("compaction", json!([])), WATCHDOG).await;
        assert_eq!(reply.0, 400, "executed={executed}: {reply:?}");
        fixture.wait_idle().await;
        let captured = fixture.captured.lock().unwrap().clone();
        assert_eq!(captured.len(), 2);
        assert_eq!(captured[1].as_ref().unwrap()["tool_choice"], "none");
        fixture.finish().await;
    }
}
