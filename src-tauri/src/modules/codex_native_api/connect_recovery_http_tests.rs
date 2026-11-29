//! Real refused loopback connections before any HTTP request reaches upstream.
//! A bound, non-listening socket owns the port until the synthetic service recovers.
//! No external hosts, account credentials, proxy settings or user history are used.
use super::{contract::*, start, Options};
use axum::{body::Bytes, extract::DefaultBodyLimit, http::HeaderMap, routing::post, Router};
use futures_util::future::BoxFuture;
use serde_json::{json, Value};
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tokio::{
    net::TcpSocket,
    sync::{Notify, Semaphore},
};

const WATCHDOG: Duration = Duration::from_secs(45);

#[path = "connect_recovery_boundary_tests.rs"]
mod boundary_tests;

struct ConnectHost {
    base: String,
    client: reqwest::Client,
    failed_connections: AtomicUsize,
    recovery_ready: Arc<Notify>,
    authorizations: AtomicUsize,
    routes: Mutex<Vec<RouteRequest>>,
    reports: Mutex<Vec<RequestReport>>,
    account_count: usize,
    recover_after: usize,
    permits: Arc<Semaphore>,
}

impl Host for ConnectHost {
    fn authorize<'a>(&'a self, token: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>> {
        Box::pin(async move {
            assert_eq!(token, "synthetic-connect-recovery");
            self.authorizations.fetch_add(1, Ordering::SeqCst);
            Ok(Caller {
                id: "connect-fixture-caller".into(),
                label: "Synthetic connect recovery".into(),
            })
        })
    }

    fn models<'a>(&'a self, _: &'a Caller) -> BoxFuture<'a, Result<Value, ServiceError>> {
        Box::pin(async { Ok(json!({"data": []})) })
    }

    fn route<'a>(
        &'a self,
        _: &'a Caller,
        request: RouteRequest,
    ) -> BoxFuture<'a, Result<Route, ServiceError>> {
        Box::pin(async move {
            // Five eligible routes expose the old request-wide cap of four.
            // Every route shares the same temporarily unavailable local service.
            let account = (0..self.account_count)
                .map(|index| format!("connect-account-{index}"))
                .find(|id| {
                    request
                        .preferred_account_id
                        .as_ref()
                        .is_none_or(|wanted| wanted == id)
                        && !request.excluded_account_ids.contains(id)
                })
                .ok_or_else(|| {
                    ServiceError::new(503, "no_available_account", "Synthetic pool exhausted")
                })?;
            self.routes.lock().unwrap().push(request.clone());
            let permit = self.permits.clone().acquire_owned().await.unwrap();
            Ok(Route {
                transport_identity: Some(format!("connect-transport-{account}")),
                account_id: account.clone(),
                continuity_account_id: None,
                owner_id: format!("owner-{account}"),
                installation_profile: None,
                official_authorization_revision: None,
                official_registration_id: None,
                official_fallback_registration_id: None,
                official_fallback_authorization_revision: None,
                authorization_scope_fingerprint: None,
                official_fallback_failure: None,
                base_url: self.base.clone(),
                model: request.model,
                headers: HeaderMap::new(),
                client: self.client.clone(),
                proxy_url: None,
                proxy_route: None,
                chatgpt: false,
                chatgpt_plan: false,
                wire_api: WireApi::Responses,
                compact_endpoint: None,
                websocket_endpoint: None,
                default_service_tier: None,
                permit: Some(Arc::new(permit)),
            })
        })
    }

    fn invalidate_transport(&self, identity: &str) -> bool {
        assert!(identity.starts_with("connect-transport-connect-account-"));
        if self.failed_connections.fetch_add(1, Ordering::SeqCst) + 1 == self.recover_after {
            self.recovery_ready.notify_one();
        }
        true
    }

    fn execution_policy(&self) -> BoxFuture<'_, Result<ExecutionPolicy, ServiceError>> {
        Box::pin(async {
            Ok(ExecutionPolicy {
                open_timeout: Duration::from_secs(5),
                idle_timeout: Duration::from_secs(5),
                total_timeout: Duration::ZERO,
                network_recovery_timeout: Duration::from_secs(30),
                network_recovery_max_failures: 4,
                credential_retries: 0,
                send_retries: 0,
                status_retries: 0,
                ..Default::default()
            })
        })
    }

    fn record(&self, report: RequestReport) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.reports.lock().unwrap().push(report);
        })
    }

    fn record_rejection(&self, report: RequestReport) -> BoxFuture<'_, ()> {
        self.record(report)
    }
}

#[tokio::test]
async fn unsent_connect_failures_recover_after_four_failures_without_client_replay() {
    recovered_case(5, 4).await;
}

#[tokio::test]
async fn unsent_connect_single_owner_recovers_after_more_than_four_failures() {
    recovered_case(1, 5).await;
}

#[tokio::test]
async fn proxy_connect_407_and_untrusted_certificate_do_not_gain_extended_recovery() {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut head = [0u8; 4096];
        let count = socket.read(&mut head).await.unwrap();
        assert!(head[..count].starts_with(b"CONNECT "));
        socket.write_all(b"HTTP/1.1 407 Proxy Authentication Required\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await.unwrap();
    });
    let result = reqwest::Client::builder()
        .no_proxy()
        .proxy(reqwest::Proxy::all(format!("http://{address}")).unwrap())
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap()
        .post("https://127.0.0.1:1/responses")
        .body("synthetic")
        .send()
        .await;
    task.await.unwrap();
    assert!(!super::retry::transient_unsent_connect(
        &result.unwrap_err()
    ));

    let certificate = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![certificate.cert.der().clone()],
        rustls::pki_types::PrivatePkcs8KeyDer::from(certificate.key_pair.serialize_der()).into(),
    )
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        let (socket, _) = listener.accept().await.unwrap();
        let _ = tokio_rustls::TlsAcceptor::from(Arc::new(config))
            .accept(socket)
            .await;
    });
    let result = reqwest::Client::builder()
        .no_proxy()
        .tls_built_in_root_certs(false)
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap()
        .get(format!("https://{address}/responses"))
        .send()
        .await;
    task.await.unwrap();
    assert!(!super::retry::transient_unsent_connect(
        &result.unwrap_err()
    ));
    let error = reqwest::Client::builder()
        .no_proxy()
        .build()
        .unwrap()
        .get("not a valid URL")
        .send()
        .await
        .unwrap_err();
    assert!(error.is_builder());
    assert!(!super::retry::transient_unsent_connect(&error));
}

async fn recovered_case(account_count: usize, recover_after: usize) {
    let socket = TcpSocket::new_v4().unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let address = socket.local_addr().unwrap();
    let base = format!("http://{address}");
    let client = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(2))
        .timeout(WATCHDOG)
        .build()
        .unwrap();

    // Verify the operating system/reqwest classification on the exact bound
    // endpoint. No listener exists, so this probe cannot deliver an HTTP body.
    let error = client
        .get(format!("{base}/classification-probe"))
        .send()
        .await
        .unwrap_err();
    assert!(
        error.is_connect(),
        "fixture must produce a real connect failure: {error}"
    );
    assert!(
        !error.is_builder(),
        "a malformed request is not a connect outage: {error}"
    );
    assert!(super::retry::transient_unsent_connect(&error));

    let recovery_ready = Arc::new(Notify::new());
    let host = Arc::new(ConnectHost {
        base,
        client,
        failed_connections: AtomicUsize::new(0),
        recovery_ready: recovery_ready.clone(),
        authorizations: AtomicUsize::new(0),
        routes: Mutex::new(Vec::new()),
        reports: Mutex::new(Vec::new()),
        account_count,
        recover_after,
        permits: Arc::new(Semaphore::new(1)),
    });
    let received = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
    let observed = received.clone();
    let upstream = tokio::spawn(async move {
        recovery_ready.notified().await;
        // Recovery is after the old fourth-failure fence, not a race with it.
        tokio::time::sleep(Duration::from_millis(50)).await;
        let listener = socket.listen(8).unwrap();
        let app = Router::new()
            .route(
                "/responses",
                post(move |body: Bytes| {
                    let observed = observed.clone();
                    async move {
                        let marker = b"synthetic connect recovery request";
                        assert!(body.len() <= 4096);
                        assert!(body.windows(marker.len()).any(|part| part == marker));
                        observed.lock().unwrap().push(body.to_vec());
                        let event = json!({"type":"response.completed","response":{
                            "id":"connect-recovered","status":"completed","output":[]
                        }});
                        (
                            [("content-type", "text/event-stream")],
                            format!("data: {event}\n\n"),
                        )
                    }
                }),
            )
            .layer(DefaultBodyLimit::max(4096));
        axum::serve(listener, app).await.unwrap();
    });
    let temp = tempfile::tempdir().unwrap();
    let mut handle = start(
        "127.0.0.1:0".parse().unwrap(),
        host.clone(),
        temp.path().join("identity.sqlite"),
        Options::default(),
    )
    .await
    .unwrap();
    let output = tokio::time::timeout(WATCHDOG, async {
        let response = reqwest::Client::builder()
            .no_proxy()
            .timeout(WATCHDOG)
            .build()
            .unwrap()
            .post(format!("http://{}/v1/responses", handle.addr))
            .bearer_auth("synthetic-connect-recovery")
            .json(&json!({
                "model":"model", "stream":false,
                "input":[{"role":"user","content":"synthetic connect recovery request"}]
            }))
            .send()
            .await
            .map_err(|error| error.to_string())?;
        let status = response.status().as_u16();
        Ok::<_, String>((
            status,
            response.text().await.map_err(|error| error.to_string())?,
        ))
    })
    .await;

    // Release listeners and workers even when the expected old-code failure
    // occurs. Assertions below intentionally fail until recovery is corrected.
    let shutdown = handle.shutdown(Duration::from_secs(2)).await;
    upstream.abort();
    let upstream = upstream.await;
    assert!(upstream.is_ok() || upstream.as_ref().is_err_and(|error| error.is_cancelled()));
    shutdown.unwrap();
    let (status, body) = output
        .expect("bounded connect recovery exceeded the watchdog")
        .unwrap();
    let failures = host.failed_connections.load(Ordering::SeqCst);
    assert!(
        failures >= recover_after,
        "the fixture must cross the old four-failure boundary"
    );
    assert_eq!(
        status, 200,
        "one client request must survive {failures} confirmed-unsent failures; received {body}"
    );
    assert!(body.contains("connect-recovered"), "{body}");
    assert_eq!(
        host.authorizations.load(Ordering::SeqCst),
        1,
        "the client must never retry or create a second gateway request"
    );
    assert_eq!(
        received.lock().unwrap().len(),
        1,
        "only one business POST may reach the recovered upstream"
    );
    assert!(
        host.routes
            .lock()
            .unwrap()
            .iter()
            .all(|route| !route.force_refresh),
        "connection recovery must not force a credential refresh"
    );
    assert_eq!(handle.active_requests(), 0);
    assert_eq!(host.permits.available_permits(), 1);
    if account_count == 1 {
        assert!(host.routes.lock().unwrap().iter().all(|route| route
            .preferred_account_id
            .as_deref()
            .is_none_or(|id| id == "connect-account-0")));
        assert!(host
            .reports
            .lock()
            .unwrap()
            .iter()
            .any(|report| report.success && report.account_id == "connect-account-0"));
    }
}
