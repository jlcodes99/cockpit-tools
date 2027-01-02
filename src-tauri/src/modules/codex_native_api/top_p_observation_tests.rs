use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use axum::{
    body::Body,
    extract::ws::{Message, WebSocketUpgrade},
    http::{header, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Router,
};
use futures_util::{future::BoxFuture, SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, Message as ClientMessage};

use super::{
    contract::*,
    diagnostics::{
        compute_top_p_drift_warning, extract_observed_top_p, DiagnosticAttempt,
    },
    start, Options,
};

struct TopPTestHost {
    base: String,
    failures: Mutex<Vec<(String, u16)>>,
    reports: Mutex<Vec<RequestReport>>,
}

impl Host for TopPTestHost {
    fn authorize<'a>(&'a self, _key: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>> {
        Box::pin(async {
            Ok(Caller {
                id: "key-top-p".into(),
                label: "top-p-test".into(),
            })
        })
    }

    fn route<'a>(
        &'a self,
        _caller: &'a Caller,
        request: RouteRequest,
    ) -> BoxFuture<'a, Result<Route, ServiceError>> {
        let base = self.base.clone();
        Box::pin(async move {
            Ok(Route {
                client_tool_search: None,
                session_affinity: None,
                account_id: "acct-top-p".into(),
                continuity_account_id: None,
                owner_id: "owner-top-p".into(),
                installation_profile: None,
                transport_identity: None,
                official_authorization_revision: None,
                official_registration_id: None,
                official_fallback_registration_id: None,
                official_fallback_authorization_revision: None,
                authorization_scope_fingerprint: None,
                official_fallback_failure: None,
                base_url: base,
                model: request.model,
                headers: axum::http::HeaderMap::new(),
                client: reqwest::Client::builder().no_proxy().build().unwrap(),
                proxy_url: None,
                proxy_route: None,
                chatgpt: true,
                chatgpt_plan: false,
                wire_api: WireApi::Responses,
                compact_endpoint: None,
                websocket_endpoint: None,
                default_service_tier: None,
                permit: None,
            })
        })
    }

    fn models<'a>(&'a self, _caller: &'a Caller) -> BoxFuture<'a, Result<Value, ServiceError>> {
        Box::pin(async { Ok(json!({"object":"list","data":[]})) })
    }

    fn execution_policy(&self) -> BoxFuture<'_, Result<ExecutionPolicy, ServiceError>> {
        Box::pin(async {
            Ok(ExecutionPolicy {
                total_timeout: Duration::from_secs(5),
                ..Default::default()
            })
        })
    }

    fn route_failed<'a>(
        &'a self,
        account: &'a str,
        status: u16,
        _wait: Option<Duration>,
    ) -> BoxFuture<'a, ()> {
        self.failures
            .lock()
            .unwrap()
            .push((account.to_string(), status));
        Box::pin(async {})
    }

    fn record(&self, report: RequestReport) -> BoxFuture<'_, ()> {
        self.reports.lock().unwrap().push(report);
        Box::pin(async {})
    }
}

fn sse_body(created_top_p: Option<f64>, completed_top_p: Option<f64>) -> String {
    let mut created_resp = json!({"id":"resp_top_p","status":"in_progress","model":"gpt-5.4"});
    if let Some(v) = created_top_p {
        created_resp["top_p"] = json!(v);
    }
    let mut completed_resp = json!({
        "id": "resp_top_p",
        "status": "completed",
        "model": "gpt-5.4",
        "output": [{"type":"message","role":"assistant","content":[{"type":"output_text","text":"ok"}]}],
        "usage": {"input_tokens": 5, "output_tokens": 2, "total_tokens": 7}
    });
    if let Some(v) = completed_top_p {
        completed_resp["top_p"] = json!(v);
    }
    format!(
        "event: response.created\ndata: {}\n\nevent: response.completed\ndata: {}\n\n",
        json!({"type":"response.created","response":created_resp}),
        json!({"type":"response.completed","response":completed_resp}),
    )
}

async fn run_http_sse_case(
    client_body: Value,
    created_top_p: Option<f64>,
    completed_top_p: Option<f64>,
) -> (RequestReport, usize, Vec<(String, u16)>) {
    let upstream_hits = Arc::new(AtomicUsize::new(0));
    let hits = upstream_hits.clone();
    let app = Router::new().route(
        "/responses",
        post(move || {
            let hits = hits.clone();
            async move {
                hits.fetch_add(1, Ordering::SeqCst);
                (
                    StatusCode::OK,
                    [(header::CONTENT_TYPE, "text/event-stream")],
                    Body::from(sse_body(created_top_p, completed_top_p)),
                )
            }
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let upstream = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let host = Arc::new(TopPTestHost {
        base: format!("http://{addr}"),
        failures: Mutex::new(Vec::new()),
        reports: Mutex::new(Vec::new()),
    });
    let root = tempfile::tempdir().unwrap();
    let mut service = start(
        "127.0.0.1:0".parse().unwrap(),
        host.clone(),
        root.path().join("identity.sqlite"),
        Options::default(),
    )
    .await
    .unwrap();
    let resp = reqwest::Client::builder()
        .no_proxy()
        .build()
        .unwrap()
        .post(format!("http://{}/v1/responses", service.addr))
        .bearer_auth("fixture")
        .json(&client_body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let text = resp.text().await.unwrap();
    assert!(text.contains("response.completed"), "{text}");
    service.shutdown(Duration::from_secs(3)).await.unwrap();
    upstream.abort();

    let reports = host.reports.lock().unwrap();
    assert_eq!(reports.len(), 1);
    let failures = host.failures.lock().unwrap().clone();
    (
        reports[0].clone(),
        upstream_hits.load(Ordering::SeqCst),
        failures,
    )
}

async fn run_ws_case(
    client_body: Value,
    created_top_p: Option<f64>,
    completed_top_p: Option<f64>,
) -> (RequestReport, usize, Vec<(String, u16)>) {
    let upstream_hits = Arc::new(AtomicUsize::new(0));
    let hits = upstream_hits.clone();
    let app = Router::new().route(
        "/responses",
        get(move |ws: WebSocketUpgrade| {
            let hits = hits.clone();
            async move {
                ws.on_upgrade(move |mut socket| async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    let _ = socket.recv().await;
                    let mut created_resp =
                        json!({"id":"resp_ws_top_p","status":"in_progress","model":"gpt-5.4"});
                    if let Some(v) = created_top_p {
                        created_resp["top_p"] = json!(v);
                    }
                    let mut completed_resp = json!({
                        "id": "resp_ws_top_p",
                        "status": "completed",
                        "model": "gpt-5.4",
                        "output": [{"type":"message","role":"assistant","content":[{"type":"output_text","text":"ok"}]}],
                        "usage": {"input_tokens": 5, "output_tokens": 2, "total_tokens": 7}
                    });
                    if let Some(v) = completed_top_p {
                        completed_resp["top_p"] = json!(v);
                    }
                    let _ = socket
                        .send(Message::Text(
                            json!({"type":"response.created","response":created_resp})
                                .to_string()
                                .into(),
                        ))
                        .await;
                    let _ = socket
                        .send(Message::Text(
                            json!({"type":"response.completed","response":completed_resp})
                                .to_string()
                                .into(),
                        ))
                        .await;
                })
                .into_response()
            }
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let upstream = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let host = Arc::new(TopPTestHost {
        base: format!("http://{addr}"),
        failures: Mutex::new(Vec::new()),
        reports: Mutex::new(Vec::new()),
    });
    let root = tempfile::tempdir().unwrap();
    let mut service = start(
        "127.0.0.1:0".parse().unwrap(),
        host.clone(),
        root.path().join("identity.sqlite"),
        Options::default(),
    )
    .await
    .unwrap();
    let mut req = format!("ws://{}/v1/responses", service.addr)
        .into_client_request()
        .unwrap();
    req.headers_mut().insert(
        header::AUTHORIZATION,
        axum::http::HeaderValue::from_static("Bearer fixture"),
    );
    let (mut ws_stream, _) = tokio_tungstenite::connect_async(req).await.unwrap();
    ws_stream
        .send(ClientMessage::Text(client_body.to_string().into()))
        .await
        .unwrap();
    let mut saw_completed = false;
    while let Some(Ok(msg)) = ws_stream.next().await {
        if let ClientMessage::Text(text) = msg {
            let v: Value = serde_json::from_str(&text).unwrap();
            if v["type"] == "response.completed" {
                saw_completed = true;
                break;
            }
        }
    }
    assert!(saw_completed, "expected response.completed over websocket");
    let _ = ws_stream.close(None).await;
    service.shutdown(Duration::from_secs(3)).await.unwrap();
    upstream.abort();

    let reports = host.reports.lock().unwrap();
    assert_eq!(reports.len(), 1);
    let failures = host.failures.lock().unwrap().clone();
    (
        reports[0].clone(),
        upstream_hits.load(Ordering::SeqCst),
        failures,
    )
}

#[tokio::test]
async fn http_sse_omitted_top_p_echoing_one_has_no_warning() {
    let body = json!({"model":"gpt-5.4","input":"hello","stream":true});
    let (report, hits, failures) = run_http_sse_case(body, Some(1.0), Some(1.0)).await;
    assert_eq!(hits, 1);
    assert!(failures.is_empty());
    assert!(!report.client_sent_top_p);
    assert_eq!(report.observed_top_p, Some(1.0));
    assert!(!report.top_p_drift_warning);
    let attempt = &report.diagnostics.as_ref().unwrap().attempts[0];
    assert!(!attempt.client_sent_top_p);
    assert_eq!(attempt.observed_top_p, Some(1.0));
    assert!(!attempt.top_p_drift_warning);
}

#[tokio::test]
async fn http_sse_omitted_top_p_echoing_drifted_warns_without_cooling_or_extra_requests() {
    // response.completed (0.98) takes precedence over response.created (1.0).
    let body = json!({"model":"gpt-5.4","input":"hello","stream":true});
    let (report, hits, failures) = run_http_sse_case(body, Some(1.0), Some(0.98)).await;
    assert_eq!(hits, 1, "zero extra upstream requests");
    assert!(failures.is_empty(), "must never cool down or fail the account");
    assert!(report.success);
    assert!(!report.client_sent_top_p);
    assert_eq!(report.observed_top_p, Some(0.98));
    assert!(report.top_p_drift_warning);
    let attempt = &report.diagnostics.as_ref().unwrap().attempts[0];
    assert!(!attempt.client_sent_top_p);
    assert_eq!(attempt.observed_top_p, Some(0.98));
    assert!(attempt.top_p_drift_warning);

    // Fallback: if response.completed omits top_p, response.created observation is preserved.
    let body_null = json!({"model":"gpt-5.4","input":"hello","stream":true,"top_p":null});
    let (report_created_only, hits2, failures2) =
        run_http_sse_case(body_null, Some(0.98), None).await;
    assert_eq!(hits2, 1);
    assert!(failures2.is_empty());
    assert!(!report_created_only.client_sent_top_p);
    assert_eq!(report_created_only.observed_top_p, Some(0.98));
    assert!(report_created_only.top_p_drift_warning);
}

#[tokio::test]
async fn http_sse_explicit_client_top_p_never_warns() {
    let body = json!({"model":"gpt-5.4","input":"hello","stream":true,"top_p":0.98});
    let (report, hits, failures) = run_http_sse_case(body, Some(0.98), Some(0.98)).await;
    assert_eq!(hits, 1);
    assert!(failures.is_empty());
    assert!(report.client_sent_top_p);
    assert_eq!(report.observed_top_p, Some(0.98));
    assert!(!report.top_p_drift_warning);
    let attempt = &report.diagnostics.as_ref().unwrap().attempts[0];
    assert!(attempt.client_sent_top_p);
    assert_eq!(attempt.observed_top_p, Some(0.98));
    assert!(!attempt.top_p_drift_warning);
}

#[tokio::test]
async fn websocket_top_p_observation_warns_only_when_omitted_and_drifted() {
    // 1) Omitted top_p + echoed 1.0 -> no warning
    let req_normal = json!({"type":"response.create","model":"gpt-5.4","input":"hello"});
    let (report_normal, hits_normal, failures_normal) =
        run_ws_case(req_normal, Some(1.0), Some(1.0)).await;
    assert_eq!(hits_normal, 1);
    assert!(failures_normal.is_empty());
    assert!(!report_normal.client_sent_top_p);
    assert_eq!(report_normal.observed_top_p, Some(1.0));
    assert!(!report_normal.top_p_drift_warning);

    // 2) Omitted top_p + echoed 0.98 -> warning only, zero cooldown/failures
    let req_drift = json!({"type":"response.create","model":"gpt-5.4","input":"hello"});
    let (report_drift, hits_drift, failures_drift) =
        run_ws_case(req_drift, Some(1.0), Some(0.98)).await;
    assert_eq!(hits_drift, 1, "zero extra upstream websocket requests");
    assert!(failures_drift.is_empty(), "must never cool down or fail the account");
    assert!(report_drift.success);
    assert!(!report_drift.client_sent_top_p);
    assert_eq!(report_drift.observed_top_p, Some(0.98));
    assert!(report_drift.top_p_drift_warning);
    let attempt = &report_drift.diagnostics.as_ref().unwrap().attempts[0];
    assert!(!attempt.client_sent_top_p);
    assert_eq!(attempt.observed_top_p, Some(0.98));
    assert!(attempt.top_p_drift_warning);

    // 3) Client explicitly sent top_p=0.98 + echoed 0.98 -> never warns
    let req_explicit =
        json!({"type":"response.create","model":"gpt-5.4","input":"hello","top_p":0.98});
    let (report_explicit, hits_explicit, failures_explicit) =
        run_ws_case(req_explicit, Some(0.98), Some(0.98)).await;
    assert_eq!(hits_explicit, 1);
    assert!(failures_explicit.is_empty());
    assert!(report_explicit.client_sent_top_p);
    assert_eq!(report_explicit.observed_top_p, Some(0.98));
    assert!(!report_explicit.top_p_drift_warning);
}

#[test]
fn top_p_threshold_and_legacy_diagnostic_json_compatibility() {
    assert!(!compute_top_p_drift_warning(false, Some(1.0)));
    assert!(!compute_top_p_drift_warning(false, Some(0.996)));
    assert!(compute_top_p_drift_warning(false, Some(0.995)));
    assert!(compute_top_p_drift_warning(false, Some(1.005)));
    assert!(compute_top_p_drift_warning(false, Some(0.98)));
    assert!(!compute_top_p_drift_warning(true, Some(0.98)));
    assert!(!compute_top_p_drift_warning(false, Some(f64::NAN)));
    assert!(!compute_top_p_drift_warning(false, Some(f64::INFINITY)));
    assert_eq!(extract_observed_top_p(&json!({"response":{"top_p":"0.98"}})), None);
    assert_eq!(extract_observed_top_p(&json!({"response":{"top_p":null}})), None);
    assert_eq!(extract_observed_top_p(&json!({"response":{"top_p":0.98}})), Some(0.98));

    // Legacy DiagnosticAttempt JSON without new top_p fields deserializes cleanly.
    let legacy_json = json!({
        "sequence": 1,
        "accountId": "legacy-acct",
        "modelId": "gpt-5.4",
        "transport": "http",
        "startedAtMs": 1700000000000_i64,
        "latencyMs": 120,
        "status": 200,
        "success": true
    });
    let attempt: DiagnosticAttempt = serde_json::from_value(legacy_json).unwrap();
    assert!(!attempt.client_sent_top_p);
    assert_eq!(attempt.observed_top_p, None);
    assert!(!attempt.top_p_drift_warning);

    // Default false/None fields are omitted on serialization to keep payloads compact.
    let serialized = serde_json::to_value(&attempt).unwrap();
    assert!(serialized.get("clientSentTopP").is_none());
    assert!(serialized.get("observedTopP").is_none());
    assert!(serialized.get("topPDriftWarning").is_none());
}
