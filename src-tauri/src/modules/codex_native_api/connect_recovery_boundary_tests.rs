//! Additional gateway tests sharing one real account semaphore with a healthy
//! request. All sockets and request bodies are bounded synthetic loopback data.
use super::*;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

struct BoundaryHost {
    inner: ConnectHost,
    policy: ExecutionPolicy,
    healthy_base: String,
    first_base: Option<String>,
    alternate_error: Option<ServiceError>,
    change_owner: bool,
    native: std::sync::atomic::AtomicBool,
    use_closed_proxy: std::sync::atomic::AtomicBool,
}

impl Host for BoundaryHost {
    fn authorize<'a>(&'a self, bearer: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>> {
        self.inner.authorize(bearer)
    }
    fn models<'a>(&'a self, caller: &'a Caller) -> BoxFuture<'a, Result<Value, ServiceError>> {
        self.inner.models(caller)
    }
    fn execution_policy(&self) -> BoxFuture<'_, Result<ExecutionPolicy, ServiceError>> {
        Box::pin(async { Ok(self.policy.clone()) })
    }
    fn route<'a>(
        &'a self,
        caller: &'a Caller,
        request: RouteRequest,
    ) -> BoxFuture<'a, Result<Route, ServiceError>> {
        Box::pin(async move {
            if !request.excluded_account_ids.is_empty() {
                if let Some(error) = &self.alternate_error {
                    return Err(error.clone());
                }
            }
            let healthy = request.model == "healthy";
            let mut route = self.inner.route(caller, request).await?;
            route.chatgpt = self.native.load(Ordering::SeqCst);
            if !healthy && self.use_closed_proxy.load(Ordering::SeqCst) {
                let proxy = self.inner.base.clone();
                route.client = reqwest::Client::builder()
                    .no_proxy()
                    .proxy(reqwest::Proxy::all(&proxy).unwrap())
                    .connect_timeout(Duration::from_secs(4))
                    .build()
                    .unwrap();
                route.proxy_url = Some(proxy);
                route.proxy_route = Some(json!({"kind":"proxy","name":"synthetic-closed-proxy"}));
                route.base_url = "https://127.0.0.1:1".into();
            }
            if healthy {
                route.base_url = self.healthy_base.clone();
            } else if route.account_id == "connect-account-0" {
                if let Some(base) = &self.first_base {
                    route.base_url = base.clone();
                }
            }
            if self.change_owner && self.inner.failed_connections.load(Ordering::SeqCst) > 0 {
                route.owner_id = "unexpected-new-owner".into();
            }
            Ok(route)
        })
    }
    fn invalidate_transport(&self, identity: &str) -> bool {
        self.inner.invalidate_transport(identity)
    }
    fn record(&self, report: RequestReport) -> BoxFuture<'_, ()> {
        self.inner.record(report)
    }
    fn record_rejection(&self, report: RequestReport) -> BoxFuture<'_, ()> {
        self.inner.record(report)
    }
}

fn policy() -> ExecutionPolicy {
    ExecutionPolicy {
        open_timeout: Duration::from_secs(5),
        idle_timeout: Duration::from_secs(5),
        network_recovery_timeout: Duration::from_secs(30),
        network_recovery_max_failures: 4,
        immediate_sse: true,
        keepalive: Duration::from_millis(10),
        credential_retries: 0,
        ..Default::default()
    }
}

struct Fixture {
    handle: super::super::Handle,
    host: Arc<BoundaryHost>,
    healthy_requests: Arc<AtomicUsize>,
    healthy: tokio::task::JoinHandle<()>,
    closed: Option<TcpSocket>,
    _temp: tempfile::TempDir,
}

impl Fixture {
    async fn new(
        accounts: usize,
        policy: ExecutionPolicy,
        fatal: Option<ServiceError>,
        changed: bool,
        first_base: Option<String>,
    ) -> Self {
        let closed = TcpSocket::new_v4().unwrap();
        closed.bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let base = format!("http://{}", closed.local_addr().unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let healthy_base = format!("http://{}", listener.local_addr().unwrap());
        let healthy_requests = Arc::new(AtomicUsize::new(0));
        let received = healthy_requests.clone();
        let healthy = tokio::spawn(async move {
            let app = Router::new().route("/responses", post(move |body: Bytes| {
                let received = received.clone();
                async move {
                    assert!(body.len() <= 4096);
                    received.fetch_add(1, Ordering::SeqCst);
                    ([("content-type", "text/event-stream")],
                        "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"healthy-response\",\"status\":\"completed\",\"output\":[]}}\n\n")
                }
            })).layer(DefaultBodyLimit::max(4096));
            axum::serve(listener, app).await.unwrap();
        });
        let host = Arc::new(BoundaryHost {
            inner: ConnectHost {
                base,
                client: reqwest::Client::builder()
                    .no_proxy()
                    .connect_timeout(Duration::from_millis(500))
                    .build()
                    .unwrap(),
                failed_connections: AtomicUsize::new(0),
                recovery_ready: Arc::new(Notify::new()),
                authorizations: AtomicUsize::new(0),
                routes: Mutex::new(vec![]),
                reports: Mutex::new(vec![]),
                account_count: accounts,
                recover_after: usize::MAX,
                permits: Arc::new(Semaphore::new(1)),
            },
            policy,
            healthy_base,
            first_base,
            alternate_error: fatal,
            change_owner: changed,
            native: std::sync::atomic::AtomicBool::new(false),
            use_closed_proxy: std::sync::atomic::AtomicBool::new(false),
        });
        let temp = tempfile::tempdir().unwrap();
        let handle = start(
            "127.0.0.1:0".parse().unwrap(),
            host.clone(),
            temp.path().join("identity.sqlite"),
            Options {
                max_in_flight: 4,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        Self {
            handle,
            host,
            healthy_requests,
            healthy,
            closed: Some(closed),
            _temp: temp,
        }
    }
    async fn failed_once(&self) -> Result<(), &'static str> {
        tokio::time::timeout(Duration::from_secs(4), async {
            while self.host.inner.failed_connections.load(Ordering::SeqCst) == 0 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .map_err(|_| "first real connect failure was not observed")
    }
    async fn finish(&mut self) {
        let stopped = self.handle.shutdown(Duration::from_secs(2)).await;
        self.healthy.abort();
        let healthy = (&mut self.healthy).await;
        assert!(healthy.is_ok() || healthy.as_ref().is_err_and(|e| e.is_cancelled()));
        stopped.unwrap();
        assert_eq!(self.handle.active_requests(), 0);
        assert_eq!(self.host.inner.permits.available_permits(), 1);
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.healthy.abort();
    }
}

async fn request(
    addr: std::net::SocketAddr,
    model: &str,
    stream: bool,
) -> Result<(u16, String), String> {
    let response = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(10)).build().unwrap()
        .post(format!("http://{addr}/v1/responses")).bearer_auth("synthetic-connect-recovery")
        .json(&json!({"model":model,"input":[{"role":"user","content":"synthetic boundary"}],"stream":stream}))
        .send().await.map_err(|e| e.to_string())?;
    let status = response.status().as_u16();
    Ok((status, response.text().await.map_err(|e| e.to_string())?))
}

#[tokio::test]
async fn backoff_releases_real_account_permit_for_concurrent_healthy_request_and_stop() {
    let mut fixture = Fixture::new(1, policy(), None, false, None).await;
    let address = fixture.handle.addr;
    let failing = tokio::spawn(request(address, "failing", true));
    let observed = fixture.failed_once().await;
    // A is now in its 500ms backoff. B uses exactly the same one-slot semaphore.
    let healthy = tokio::time::timeout(
        Duration::from_millis(400),
        request(address, "healthy", false),
    )
    .await;
    let stopped_at = tokio::time::Instant::now();
    fixture.finish().await;
    let failed = failing.await;
    observed.unwrap();
    let (status, body) = healthy
        .expect("backoff retained the shared account slot")
        .unwrap();
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("healthy-response"), "{body}");
    assert_eq!(fixture.healthy_requests.load(Ordering::SeqCst), 1);
    assert!(stopped_at.elapsed() < Duration::from_secs(3));
    assert!(failed.is_ok());
    assert!(fixture
        .host
        .inner
        .reports
        .lock()
        .unwrap()
        .iter()
        .any(|r| r.error.as_deref() == Some("service_stopping")));
}

#[tokio::test]
async fn client_cancel_during_connect_backoff_releases_all_slots() {
    let mut fixture = Fixture::new(1, policy(), None, false, None).await;
    let mut socket = TcpStream::connect(fixture.handle.addr).await.unwrap();
    let body = r#"{"model":"failing","input":[],"stream":true}"#;
    socket.write_all(format!("POST /v1/responses HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer synthetic-connect-recovery\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
    let observed = fixture.failed_once().await;
    drop(socket);
    let released = tokio::time::timeout(Duration::from_secs(2), async {
        while fixture.handle.active_requests() != 0
            || fixture.host.inner.permits.available_permits() != 1
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    let failures = fixture.host.inner.failed_connections.load(Ordering::SeqCst);
    let healthy = request(fixture.handle.addr, "healthy", false).await;
    fixture.finish().await;
    observed.unwrap();
    released.expect("cancelled backoff must release request and account capacity");
    assert_eq!(healthy.unwrap().0, 200);
    assert_eq!(
        fixture.host.inner.failed_connections.load(Ordering::SeqCst),
        failures,
        "cancelled recovery must not perform another connection attempt"
    );
}

#[tokio::test]
async fn alternate_acl_failure_and_same_owner_change_propagate_without_more_attempts() {
    for (fatal, change, code) in [
        (
            Some(ServiceError::new(
                403,
                "model_forbidden",
                "Synthetic ACL refusal",
            )),
            false,
            "model_forbidden",
        ),
        (None, true, "refresh_owner_changed"),
    ] {
        let mut fixture = Fixture::new(1, policy(), fatal, change, None).await;
        let output = request(fixture.handle.addr, "failing", false).await;
        fixture.finish().await;
        let (status, body) = output.unwrap();
        assert!(matches!(status, 403 | 409), "{status}: {body}");
        assert!(body.contains(code), "{body}");
        assert_eq!(
            fixture.host.inner.failed_connections.load(Ordering::SeqCst),
            1
        );
        assert_eq!(fixture.healthy_requests.load(Ordering::SeqCst), 0);
        assert!(fixture
            .host
            .inner
            .routes
            .lock()
            .unwrap()
            .iter()
            .all(|r| !r.force_refresh));
    }
}

#[tokio::test]
async fn recovery_deadline_interrupts_backoff_before_another_send() {
    let mut policy = policy();
    policy.network_recovery_timeout = Duration::from_millis(100);
    let mut fixture = Fixture::new(1, policy, None, false, None).await;
    let output = request(fixture.handle.addr, "failing", false).await;
    fixture.finish().await;
    let (status, body) = output.unwrap();
    assert_eq!(status, 504, "{body}");
    assert!(body.contains("network_recovery_exhausted"), "{body}");
    assert_eq!(
        fixture.host.inner.failed_connections.load(Ordering::SeqCst),
        1
    );
}

#[tokio::test]
async fn closed_local_proxy_recovery_is_bounded_and_retains_unsent_diagnostics() {
    let mut policy = policy();
    policy.network_recovery_timeout = Duration::from_millis(100);
    let mut fixture = Fixture::new(1, policy, None, false, None).await;
    fixture.host.use_closed_proxy.store(true, Ordering::SeqCst);
    let started = tokio::time::Instant::now();
    let output = request(fixture.handle.addr, "failing", false).await;
    fixture.finish().await;
    let (status, body) = output.unwrap();
    assert_eq!(status, 504, "{body}");
    assert!(body.contains("network_recovery_exhausted"), "{body}");
    assert!(started.elapsed() < Duration::from_secs(8));
    assert_eq!(
        fixture.host.inner.failed_connections.load(Ordering::SeqCst),
        1
    );
    assert_eq!(fixture.healthy_requests.load(Ordering::SeqCst), 0);
    assert!(fixture
        .host
        .inner
        .routes
        .lock()
        .unwrap()
        .iter()
        .all(|r| !r.force_refresh));
    let reports = fixture.host.inner.reports.lock().unwrap();
    let context = reports.last().unwrap().diagnostics.as_ref().unwrap();
    assert!(
        context.attempts.is_empty(),
        "no inference request reached the proxy target"
    );
    let recovery = context.connection_recovery.as_ref().unwrap();
    assert_eq!(recovery.total_attempts, 1);
    assert_eq!(
        recovery.stop_reason,
        Some(super::super::diagnostics::ConnectionRecoveryStopReason::RecoveryDeadline)
    );
    assert!(recovery.attempts[0].failure.is_connect);
    assert!(!recovery.attempts[0].failure.is_builder);
}

#[tokio::test]
async fn sent_business_request_followed_by_connect_failures_keeps_original_four_failure_cap() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let posts = Arc::new(AtomicUsize::new(0));
    let seen = posts.clone();
    let upstream = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut bytes = Vec::new();
        let mut block = [0u8; 1024];
        loop {
            let count = socket.read(&mut block).await.unwrap();
            assert!(count > 0 && bytes.len() + count <= 8192);
            bytes.extend_from_slice(&block[..count]);
            let Some(end) = bytes
                .windows(4)
                .position(|p| p == b"\r\n\r\n")
                .map(|n| n + 4)
            else {
                continue;
            };
            let head = std::str::from_utf8(&bytes[..end]).unwrap();
            assert!(head.starts_with("POST /responses "));
            let size: usize = head
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(key, _)| key.eq_ignore_ascii_case("content-length"))
                .unwrap()
                .1
                .trim()
                .parse()
                .unwrap();
            if bytes.len() - end >= size {
                break;
            }
        }
        // The synthetic business side effect has happened. Deliberately lose
        // the response, leaving execution unknown to the gateway.
        seen.fetch_add(1, Ordering::SeqCst);
    });
    let mut policy = policy();
    policy.immediate_sse = false;
    let mut fixture = Fixture::new(5, policy, None, false, Some(base)).await;
    let output = request(fixture.handle.addr, "failing", false).await;
    let upstream = upstream.await;
    fixture.finish().await;
    upstream.unwrap();
    let (status, body) = output.unwrap();
    assert_eq!(status, 504, "{body}");
    assert!(body.contains("network_recovery_exhausted"), "{body}");
    assert!(body.contains("\"transport_failures\":4"), "{body}");
    assert_eq!(
        posts.load(Ordering::SeqCst),
        1,
        "business side effect cannot repeat"
    );
    let reports = fixture.host.inner.reports.lock().unwrap();
    let report = reports.last().unwrap();
    assert_eq!(
        report.diagnostics.as_ref().unwrap().attempts.len(),
        1,
        "later unsent failures must not erase the earlier dispatched attempt"
    );
}

#[tokio::test]
async fn first_unsent_connect_failure_preserves_the_existing_one_shot_metadata_stream_recovery() {
    use axum::body::Body;
    use axum::response::Response;
    use futures_util::{stream, StreamExt};
    let mut fixture = Fixture::new(1, policy(), None, false, None).await;
    fixture.host.native.store(true, Ordering::SeqCst);
    let addr = fixture.handle.addr;
    let published = Arc::new(Notify::new());
    let client_published = published.clone();
    let client = tokio::spawn(async move {
        let response = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(10)).build().unwrap()
            .post(format!("http://{addr}/v1/responses")).bearer_auth("synthetic-connect-recovery")
            .header("user-agent", "codex_cli_rs/0.171.0")
            .json(&json!({"model":"failing","input":[{"role":"user","content":"synthetic boundary"}],"stream":true}))
            .send().await.unwrap();
        let status = response.status().as_u16();
        let mut bytes = response.bytes_stream();
        let mut output = String::new();
        while let Some(chunk) = bytes.next().await {
            output.push_str(&String::from_utf8_lossy(&chunk.unwrap()));
            if output.contains("control-only") {
                client_published.notify_one();
            }
        }
        (status, output)
    });
    let observed = fixture.failed_once().await;
    let listener = fixture.closed.take().unwrap().listen(8).unwrap();
    let bodies = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
    let received = bodies.clone();
    let upstream = tokio::spawn(async move {
        let app = Router::new().route("/responses", post(move |bytes: Bytes| {
            let received = received.clone();
            let published = published.clone();
            async move {
                let attempt = {
                    let mut bodies = received.lock().unwrap();
                    bodies.push(bytes.to_vec());
                    bodies.len()
                };
                let created = Bytes::from_static(b"data: {\"type\":\"response.created\",\"response\":{\"id\":\"control-only\",\"status\":\"in_progress\"}}\n\n");
                let body = if attempt == 1 {
                    let first = stream::once(async { Ok::<_, std::io::Error>(created) });
                    let failure = stream::once(async move {
                        // Disconnect only after the Codex client received the metadata.
                        published.notified().await;
                        Err::<Bytes, _>(std::io::Error::from(std::io::ErrorKind::ConnectionReset))
                    });
                    Body::from_stream(first.chain(failure))
                } else {
                    Body::from("data: {\"type\":\"response.completed\",\"response\":{\"id\":\"metadata-recovered\",\"status\":\"completed\",\"output\":[]}}\n\n")
                };
                Response::builder().header("content-type", "text/event-stream").body(body).unwrap()
            }
        })).layer(DefaultBodyLimit::max(4096));
        axum::serve(listener, app).await.unwrap();
    });
    let output = client.await;
    fixture.finish().await;
    upstream.abort();
    let ended = upstream.await;
    observed.unwrap();
    assert!(ended.is_ok() || ended.as_ref().is_err_and(|e| e.is_cancelled()));
    let (status, output) = output.unwrap();
    assert_eq!(status, 200, "{output}");
    assert!(
        output.contains("control-only"),
        "created metadata must be visible before recovery: {output}"
    );
    assert!(output.contains("metadata-recovered"), "{output}");
    assert!(!output.contains("response.failed"), "{output}");
    let bodies = bodies.lock().unwrap();
    assert_eq!(
        bodies.len(),
        2,
        "exactly the existing one metadata replay remains available"
    );
    assert_eq!(
        bodies[0], bodies[1],
        "same owner recovery preserves the exact request body"
    );
    assert_eq!(fixture.host.inner.authorizations.load(Ordering::SeqCst), 1);
    assert!(fixture
        .host
        .inner
        .routes
        .lock()
        .unwrap()
        .iter()
        .all(|r| !r.force_refresh));
}
