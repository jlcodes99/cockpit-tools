#[path = "network_recovery_http_tests.rs"]
mod network_recovery_http_tests;
use super::super::{contract::*, start, Options};
use super::*;
use axum::{
    body::{Body, Bytes},
    extract::{Path, State},
    http::HeaderMap,
    response::Response,
    routing::post,
    Router,
};
use futures_util::future::BoxFuture;
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
    time::Duration,
};

fn overload() -> Value {
    json!({"type":"error","error":{"type":"service_unavailable_error","code":"server_is_overloaded","message":"Our servers are currently overloaded. Please try again later."}})
}
fn created() -> Value {
    json!({"type":"response.created","response":{"id":"temporary","status":"in_progress"}})
}
fn completed() -> Value {
    json!({"type":"response.completed","response":{"id":"done","status":"completed","output":[]}})
}

struct FixtureHost {
    base: String,
    policy: ExecutionPolicy,
    failing: usize,
    before_error: Vec<Value>,
    recover_on_same: bool,
    delayed_opening: u8,
    release_error: tokio::sync::Notify,
    calls: [AtomicUsize; 3],
    requests: Mutex<Vec<(usize, HeaderMap, Value)>>,
    failures: Mutex<Vec<(String, u16)>>,
    reports: Mutex<Vec<RequestReport>>,
}
impl Host for FixtureHost {
    fn authorize<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>> {
        Box::pin(async {
            Ok(Caller {
                id: "caller".into(),
                label: "fixture".into(),
            })
        })
    }
    fn route<'a>(
        &'a self,
        _: &'a Caller,
        request: RouteRequest,
    ) -> BoxFuture<'a, Result<Route, ServiceError>> {
        Box::pin(async move {
            if request.capability_fallback_from.is_some() {
                return Err(ServiceError::new(503, "capability_fallback_no_compatible_account",
                    "No compatible account is available within this API key's model scope"));
            }
            let index = (0..3)
                .find(|index| {
                    let id = index.to_string();
                    request
                        .preferred_account_id
                        .as_ref()
                        .is_none_or(|preferred| preferred == &id)
                        && !request.excluded_account_ids.contains(&id)
                })
                .ok_or_else(|| ServiceError::new(503, "no_available_account", "Pool exhausted"))?;
            let wire_api = if request.model == "chat-only" { WireApi::Chat } else { WireApi::Responses };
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
                account_id: index.to_string(),
                owner_id: format!("owner-{index}"),
                base_url: format!("{}/{}", self.base, index),
                model: request.model,
                client: reqwest::Client::builder().no_proxy().build().unwrap(),
                headers: HeaderMap::new(),
                proxy_url: None,
                proxy_route: None,
                chatgpt: false,
                chatgpt_plan: false,
                wire_api,
                compact_endpoint: None,
                websocket_endpoint: None,
                default_service_tier: None,
                permit: None,
            })
        })
    }
    fn capability_fallback_decision<'a>(
        &'a self, _: &'a Caller, route: &'a Route, request: &'a RouteRequest,
    ) -> BoxFuture<'a, Result<CapabilityFallbackDecision, ServiceError>> {
        Box::pin(async move {
            Ok(CapabilityFallbackDecision {
                enabled: matches!(route.model.as_str(), "chat-only" | "responses-only"),
                unsupported: request.required_capabilities.iter()
                    .filter(|id| route.wire_api == WireApi::Chat && *id == "web_search")
                    .cloned().collect(),
            })
        })
    }
    fn execution_policy(&self) -> BoxFuture<'_, Result<ExecutionPolicy, ServiceError>> {
        Box::pin(async { Ok(self.policy.clone()) })
    }
    fn models<'a>(&'a self, _: &'a Caller) -> BoxFuture<'a, Result<Value, ServiceError>> {
        Box::pin(async { Ok(json!({"data":[]})) })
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
    fn record(&self, report: RequestReport) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.reports.lock().unwrap().push(report);
        })
    }
}
#[tokio::test]
async fn realtime_v3_and_v2_use_separate_websocket_paths() {
    use tokio_tungstenite::{connect_async, tungstenite::client::IntoClientRequest};

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = Arc::new(FixtureHost {
        base: format!("http://{}", listener.local_addr().unwrap()),
        policy: ExecutionPolicy::default(),
        failing: 0,
        before_error: vec![],
        recover_on_same: false,
        delayed_opening: 0,
        release_error: tokio::sync::Notify::new(),
        calls: Default::default(),
        requests: Mutex::new(vec![]),
        failures: Mutex::new(vec![]),
        reports: Mutex::new(vec![]),
    });
    let temp = tempfile::tempdir().unwrap();
    let mut handle = start(
        "127.0.0.1:0".parse().unwrap(),
        host,
        temp.path().join("identity.sqlite"),
        Options::default(),
    )
    .await
    .unwrap();
    for path in [
        "live?model=gpt-live-1.1-codex",
        "realtime?model=gpt-realtime",
    ] {
        let mut request = format!("ws://{}/v1/{path}", handle.addr)
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("authorization", "Bearer fixture".parse().unwrap());
        let upstream = async {
            let (stream, _) = listener.accept().await.unwrap();
            tokio_tungstenite::accept_hdr_async(
                stream,
                |req: &tokio_tungstenite::tungstenite::handshake::server::Request, response| {
                    assert_eq!(req.uri().to_string(), format!("/0/{path}"));
                    Ok(response)
                },
            )
            .await
            .unwrap()
        };
        let client = async { connect_async(request).await.unwrap() };
        let (_upstream, (_, response)) = tokio::time::timeout(Duration::from_secs(5), async {
            tokio::join!(upstream, client)
        })
        .await
        .unwrap();
        assert_eq!(response.status(), 101);
    }
    handle.shutdown(Duration::from_secs(2)).await.unwrap();
}

async fn upstream(
    State(host): State<Arc<FixtureHost>>,
    Path(index): Path<usize>,
    headers: HeaderMap,
    axum::Json(body): axum::Json<Value>,
) -> Response {
    let attempt = host.calls[index].fetch_add(1, Ordering::SeqCst);
    let reject = body["model"] == "responses-only";
    host.requests.lock().unwrap().push((index, headers, body));
    if reject {
        return Response::builder().status(400).header("content-type", "application/json")
            .body(Body::from(json!({"error":{"type":"invalid_request_error","code":"unsupported_tool",
                "param":"tools[0]","message":"web_search is not supported"}}).to_string())).unwrap();
    }
    let events = if index < host.failing && !(host.recover_on_same && attempt > 0) {
        let mut events = host.before_error.clone();
        if !events.last().is_some_and(|v| matches!(v["type"].as_str(), Some("response.incomplete" | "response.completed"))) {
            events.push(overload());
        }
        events
    } else {
        vec![json!({"type":"response.created","response":{"id":format!("account-{index}-response"),"status":"in_progress"}}), completed()]
    };
    if index < host.failing && host.delayed_opening != 0 {
        let rejection = format!("data: {}\n\n", overload());
        let (first, last) = match host.delayed_opening {
            1 => (Bytes::from_static(b": connecting\n\n"), Bytes::from(rejection)),
            2 => (Bytes::copy_from_slice(&rejection.as_bytes()[..12]), Bytes::copy_from_slice(&rejection.as_bytes()[12..])),
            _ => (Bytes::from(format!("data: {}\n\n", created())), Bytes::from(rejection)),
        };
        let chunks = stream::once(async move { Ok::<_, std::io::Error>(first) })
            .chain(stream::once(async move {
                if host.delayed_opening == 3 {
                    host.release_error.notified().await;
                } else {
                    tokio::time::sleep(Duration::from_millis(400)).await;
                }
                Ok::<_, std::io::Error>(last)
            }));
        return Response::builder().header("content-type", "text/event-stream")
            .body(Body::from_stream(chunks)).unwrap();
    }
    // Deliberately split frames across transport chunks, including JSON tokens.
    let raw = events
        .into_iter()
        .map(|v| format!("data: {v}\n\n"))
        .collect::<String>();
    let chunks = raw
        .as_bytes()
        .chunks(11)
        .map(Bytes::copy_from_slice)
        .map(Ok::<_, std::io::Error>)
        .collect::<Vec<_>>();
    Response::builder()
        .header("content-type", "text/event-stream")
        .body(Body::from_stream(stream::iter(chunks)))
        .unwrap()
}
async fn run(
    limit: u16,
    before_error: Vec<Value>,
    failing: usize,
    same_retry: bool,
    stream: bool,
) -> (Arc<FixtureHost>, u16, String) {
    run_delayed(limit, before_error, failing, same_retry, stream, 0).await
}
async fn run_delayed(
    limit: u16,
    before_error: Vec<Value>,
    failing: usize,
    same_retry: bool,
    stream: bool,
    delayed_opening: u8,
) -> (Arc<FixtureHost>, u16, String) {
    run_request(limit, before_error, failing, same_retry, stream, delayed_opening, false).await
}

async fn run_request(
    limit: u16,
    before_error: Vec<Value>,
    failing: usize,
    same_retry: bool,
    stream: bool,
    delayed_opening: u8,
    chat: bool,
) -> (Arc<FixtureHost>, u16, String) {
    let (path, body) = if chat {
        ("chat/completions", json!({"model":"model","messages":[{"role":"user","content":"test"}],"stream":stream}))
    } else {
        ("responses", json!({"model":"model","input":[],"stream":stream}))
    };
    run_endpoint(limit, before_error, failing, same_retry, delayed_opening, path, body).await
}

async fn run_endpoint(
    limit: u16,
    before_error: Vec<Value>,
    failing: usize,
    same_retry: bool,
    delayed_opening: u8,
    path: &str,
    body: Value,
) -> (Arc<FixtureHost>, u16, String) {
    run_with_headers(limit, before_error, failing, same_retry, delayed_opening, path, body, HeaderMap::new()).await
}

async fn run_with_headers(
    limit: u16,
    before_error: Vec<Value>,
    failing: usize,
    same_retry: bool,
    delayed_opening: u8,
    path: &str,
    body: Value,
    headers: HeaderMap,
) -> (Arc<FixtureHost>, u16, String) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = Arc::new(FixtureHost {
        base: format!("http://{}", listener.local_addr().unwrap()),
        policy: ExecutionPolicy {
            credential_retries: limit,
            status_retries: u8::from(same_retry),
            status_retry_base_delay: Duration::from_millis(1),
            retry_max_delay: Duration::from_millis(20),
            total_timeout: Duration::from_secs(3),
            ..Default::default()
        },
        failing,
        before_error,
        recover_on_same: same_retry,
        delayed_opening,
        release_error: tokio::sync::Notify::new(),
        calls: Default::default(),
        requests: Mutex::new(vec![]),
        failures: Mutex::new(vec![]),
        reports: Mutex::new(vec![]),
    });
    let app = Router::new()
        .route("/{index}/responses", post(upstream))
        .with_state(host.clone());
    let task = tokio::spawn(async move {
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
    let mut response = reqwest::Client::builder()
        .no_proxy()
        .build()
        .unwrap()
        .post(format!("http://{}/v1/{path}", handle.addr))
        .bearer_auth("fixture")
        .header("session-id", "client-session")
        .header("thread-id", "client-thread")
        .headers(headers)
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    let first = if delayed_opening == 3 {
        let first = tokio::time::timeout(Duration::from_secs(2), response.chunk())
            .await.expect("response.created must be delivered before the upstream can send its error")
            .unwrap().unwrap();
        assert!(String::from_utf8_lossy(&first).contains("response.created"));
        host.release_error.notify_one();
        String::from_utf8(first.to_vec()).unwrap()
    } else { String::new() };
    let text = first + &response.text().await.unwrap();
    handle.shutdown(Duration::from_secs(2)).await.unwrap();
    task.abort();
    (host, status, text)
}

#[tokio::test]
async fn zero_tries_all_distinct_accounts_positive_limits_include_first_for_stream_and_json() {
    for stream in [true, false] {
        for (limit, expected_calls, expected_status) in
            [(0, 3, 200), (1, 4, 503), (2, 5, 503), (3, 3, 200)]
        {
            let (host, status, text) = run(limit, vec![created()], 2, false, stream).await;
            assert_eq!(status, expected_status, "limit {limit}: {text}");
            assert_eq!(
                host.calls
                    .iter()
                    .map(|c| c.load(Ordering::SeqCst))
                    .sum::<usize>(),
                expected_calls
            );
            if status == 200 {
                assert!(!text.contains("server_is_overloaded"));
                let requests = host.requests.lock().unwrap();
                assert_eq!(requests[0].1["session-id"], requests[1].1["session-id"]);
                assert_eq!(requests[0].1["thread-id"], requests[1].1["thread-id"]);
            }
            assert!(host
                .failures
                .lock()
                .unwrap()
                .iter()
                .all(|(_, status)| *status == 503));
        }
    }
}

#[tokio::test]
async fn same_account_status_budget_recovers_without_rotating_ids() {
    let (host, status, _) = run(1, vec![created()], 1, true, true).await;
    assert_eq!(status, 200);
    assert_eq!(host.calls[0].load(Ordering::SeqCst), 2);
    assert_eq!(host.calls[1].load(Ordering::SeqCst), 0);
    let requests = host.requests.lock().unwrap();
    assert_eq!(requests[0].1["session-id"], requests[1].1["session-id"]);
    assert_eq!(requests[0].1["thread-id"], requests[1].1["thread-id"]);
}

#[tokio::test]
async fn overload_recovery_rotates_again_after_exhausting_the_first_pool_round() {
    let (host, status, _) = run(0, vec![created()], 3, false, true).await;
    assert_eq!(status, 503);
    let requests = host.requests.lock().unwrap();
    let accounts = requests.iter().map(|request| request.0).collect::<Vec<_>>();
    assert_eq!(accounts, [0, 1, 2, 0, 1, 0]);
}

#[tokio::test]
async fn no_replay_after_output_or_handshake_limit() {
    for before in [
        vec![
            created(),
            json!({"type":"response.output_text.delta","delta":"hello"}),
        ],
        vec![
            created(),
            json!({"type":"response.function_call_arguments.delta","delta":"{}"}),
        ],
        vec![created(); MAX_EVENTS + 1],
    ] {
        let (host, status, text) = run(0, before, 1, false, true).await;
        assert_eq!(status, 200);
        assert!(text.contains("server_is_overloaded"));
        assert_eq!(host.calls[0].load(Ordering::SeqCst), 1);
        assert_eq!(host.calls[1].load(Ordering::SeqCst), 0);
        let reports = host.reports.lock().unwrap();
        assert_eq!(reports[0].status, 503);
        assert!(!reports[0].success);
    }
}

#[test]
fn input_faults_win_over_capacity_and_quota_hints() {
    assert_eq!(
        rejection(&json!({"type":"error","code":"server_is_overloaded","message":"overload"}))
            .unwrap()
            .0,
        503
    );
    assert!(rejection(&json!({"type":"error","error":{"type":"service_unavailable_error","message":"Context length exceeded"}})).is_none());
    for code in [
        "invalid_encrypted_content",
        "context_length_exceeded",
        "previous_response_not_found",
    ] {
        assert!(rejection(&json!({"type":"response.failed","response":{"error":{"code":code,"type":"service_unavailable_error"}}})).is_none());
    }
    for (code, status) in [
        ("account_disabled", 403),
        ("quota_exceeded", 429),
        ("server_is_overloaded", 503),
    ] {
        assert_eq!(
            rejection(&json!({"type":"response.failed","response":{"error":{"code":code}}}))
                .unwrap()
                .0,
            status
        );
    }
    assert!(rejection(
        &json!({"type":"response.output_text.delta","delta":"server_is_overloaded"})
    )
    .is_none());
}

#[test]
fn empty_incomplete_rejects_only_unexplained_absent_or_zero_usage() {
    let mut event = json!({"type":"response.incomplete","response":{"output":[]}});
    assert_eq!(rejection(&event).unwrap().0, 502);
    for usage in [Value::Null, json!({"output_tokens":0}), json!({"input_tokens":0,"output_tokens":0})] {
        event["response"]["usage"] = usage;
        assert_eq!(rejection(&event).unwrap().0, 502);
    }
    for reason in ["interrupted","max_output_tokens","content_filter"] {
        event["response"]["incomplete_details"] = json!({"reason":reason});
        assert!(rejection(&event).is_none());
    }
    event["response"]["incomplete_details"] = json!({"reason":"unknown"});
    for value in [Value::Null, json!("0"), json!(0.5), json!(1)] {
        event["response"]["usage"]["output_tokens"] = value;
        assert!(rejection(&event).is_none());
    }
    event["response"]["usage"] = json!({"input_tokens":1,"output_tokens":0});
    assert!(rejection(&event).is_none());
    event["response"]["usage"] = Value::Null;
    event["response"]["output"] = json!([{"type":"function_call","name":"write"}]);
    assert!(rejection(&event).is_none());
}

#[tokio::test]
async fn buffered_incomplete_rejects_silent_terminal_but_keeps_semantic_results() {
    for (reason, usage, expected) in [
        ("unknown", Value::Null, 502),
        ("", json!({"input_tokens":0,"output_tokens":0}), 502),
        ("max_output_tokens",Value::Null,200),
        ("content_filter",json!({"output_tokens":0}),200),
        ("unknown",json!({"input_tokens":20,"output_tokens":0}),200),
    ] {
        // Leave the pre-business recovery window before the terminal event.
        let events = vec![created(), json!({"type":"response.custom_metadata"}),
            json!({"type":"response.incomplete","response":{"id":"temporary","status":"incomplete",
                "incomplete_details":{"reason":reason},"usage":usage,"output":[]}})];
        if expected == 502 {
            let (_, chat_status, chat_text) = run_request(1,events.clone(),1,false,false,0,true).await;
            assert_eq!(chat_status,502,"{chat_text}");
            assert!(!chat_text.contains("finish_reason"),"{chat_text}");
        }
        let (host,status,text) = run(1,events,1,false,false).await;
        assert_eq!(status,expected,"{text}");
        assert!(text.contains(if expected == 502 {"empty_incomplete_stream"} else {"incomplete_details"}),"{text}");
        assert_eq!(host.calls[1].load(Ordering::SeqCst), 0);
    }
}

#[tokio::test]
async fn final_local_rejection_preserves_actual_attempt_and_records_client_status() {
    let (host, _, _) = run(1,vec![],0,false,false).await;
    let (_keep, stop) = tokio::sync::watch::channel(false);
    use super::super::lifecycle::{RequestTracker,StopSignal};
    let mut tracker = RequestTracker::new(Default::default(),host.clone(),StopSignal(stop),None);
    tracker.context("POST","/v1/responses",&HeaderMap::new(),false);
    let caller = host.authorize("fixture").await.unwrap();
    let route = host.route(&caller,RouteRequest {
        model:"model".into(),session_id:None,thread_id:None,parent_thread_id:None,explicit_subagent:false,
        preferred_account_id:None,soft_preferred_account_id:None,target_account_id:None,
        force_refresh:false,image_generation_requested:false,image_input:false,
        excluded_account_ids:vec![],requires_permit:false,auxiliary:None,
        required_capabilities:vec![],capability_fallback_from:None,
    }).await.unwrap();
    tracker.routed(&caller, &route,"model");
    tracker.begin_attempt("http");
    tracker.attempt_error(&ServiceError::new(504,"upstream_connect_timeout","timeout"));
    tracker.fail(&ServiceError::new(429,"usage_limit_reached","private fixture")).await;
    let reports = host.reports.lock().unwrap();
    let report = reports.last().unwrap();
    assert_eq!(report.status,504);
    let attempts = &report.diagnostics.as_ref().unwrap().attempts;
    assert_eq!(attempts.len(),1);
    assert_eq!(attempts[0].status,Some(504));
    assert_eq!(json!(attempts[0])["clientOutcome"],
        json!({"status":429,"code":"usage_limit_reached","localRejection":true}));
}

#[tokio::test]
async fn comments_or_partial_json_do_not_spend_the_response_id_hold_budget() {
    for (opening, streaming) in [(1, true), (2, true), (1, false), (2, false)] {
        let (host, status, text) = run_delayed(0, vec![], 1, false, streaming, opening).await;
        assert_eq!(status, 200, "{text}");
        assert!(!text.contains("server_is_overloaded"), "{text}");
        if streaming { assert_eq!(text.matches("response.created").count(), 1); }
        assert_eq!(host.calls[0].load(Ordering::SeqCst), 1);
        assert_eq!(host.calls[1].load(Ordering::SeqCst), 1);
        let requests = host.requests.lock().unwrap();
        assert_eq!(requests[0].1["session-id"], requests[1].1["session-id"]);
        assert_eq!(requests[0].1["thread-id"], requests[1].1["thread-id"]);
    }
}

#[tokio::test]
async fn published_created_retains_pre_business_recovery_after_visibility_budget() {
    let (host, status, text) = run_delayed(0, vec![], 1, false, true, 3).await;
    assert_eq!(status, 200);
    assert!(!text.contains("server_is_overloaded"));
    assert_eq!(text.matches("response.created").count(), 2);
    assert_eq!(host.calls[0].load(Ordering::SeqCst), 1);
    assert_eq!(host.calls[1].load(Ordering::SeqCst), 1);
}

#[path = "nonofficial_pre_business_http_tests.rs"]
mod nonofficial_pre_business_http_tests;

#[path = "overload_http_tests.rs"]
mod overload_http_tests;

#[tokio::test]
async fn capability_no_backup_explains_preflight_and_preserves_upstream_rejection() {
    for (model, expected, sends) in [("chat-only", 503, 0), ("responses-only", 400, 1)] {
        let body = json!({"model":model,"input":"hello","tools":[{"type":"web_search"}]});
        let (host, status, text) = run_endpoint(1, vec![], 0, false, 0, "responses", body).await;
        assert_eq!(host.requests.lock().unwrap().len(), sends, "{text}");
        assert_eq!(status, expected, "{text}");
        assert!(text.contains("web_search"), "{text}");
        if sends == 0 {
            assert!(text.contains("Chat") && text.contains("capability_fallback_no_compatible_account"), "{text}");
            assert!(text.contains("standalone_web_search") && text.contains("web_search"), "{text}");
        } else {
            assert!(text.contains("unsupported_tool") && text.contains("tools[0]"), "{text}");
        }
    }
}

#[tokio::test]
async fn gpt_handoff_after_acp_compaction_never_forwards_tool_data_or_live_references() {
    for kind in ["compaction", "turn"] {
        for paired in [true, false] {
            let mut headers = HeaderMap::new();
            headers.insert("x-codex-turn-metadata", json!({"request_kind":kind}).to_string().parse().unwrap());
            let mut body = json!({"model":"gpt-6.3-astra","stream":true,"store":false,"tools":[],
                "input":[{"role":"user","content":"Synthetic local test."},
                  {"type":"function_call","name":"dummy","arguments":"{}","call_id":"call_wb_0123456789abcdef0123456789abcdef"},
                  {"type":"function_call_output","call_id":"call_wb_0123456789abcdef0123456789abcdef","output":"PRIVATE_DUMMY_OUTPUT"},
                  {"role":"user","content":"Summarize this test."}]});
            if !paired {
                body["input"].as_array_mut().unwrap().remove(2);
            }
            let (host, status, text) = run_with_headers(1, vec![], 0, false, 0, "responses", body, headers).await;
            let requests = host.requests.lock().unwrap();
            if paired {
                assert_eq!(status, 200, "{text}");
                assert_eq!(requests.len(), 1);
                let upstream = requests[0].2.to_string();
                assert!(upstream.contains("Summarize this test."));
                assert!(!upstream.contains("call_wb_") && !upstream.contains("PRIVATE_DUMMY_OUTPUT"));
            } else {
                assert_eq!(status, 409);
                assert!(text.contains("workbuddy_delegate_grant_unavailable"));
                assert!(requests.is_empty());
            }
        }
    }
}

#[tokio::test]
async fn reasoning_only_http_preserves_usage_and_never_replays() {
    for stream in [false, true] {
        for endpoint in ["responses", "chat/completions", "messages"] {
            let event = json!({"type":"response.completed","response":{
                "id":"resp_empty","status":"completed","output":[{"type":"reasoning","summary":[]}],
                "usage":{"input_tokens":3,"output_tokens":14,"total_tokens":17,
                    "output_tokens_details":{"reasoning_tokens":12}}
            }});
            let request = match endpoint {
                "responses" => json!({"model":"model","input":[],"stream":stream}),
                _ => json!({"model":"model","messages":[{"role":"user","content":"test"}],
                    "max_tokens":128,"stream":stream}),
            };
            let (host, status, body) = run_endpoint(2, vec![created(),event],1,false,0,endpoint,request).await;
            assert_eq!(status, if stream { 200 } else { 502 }, "{endpoint}: {body}");
            assert!(body.contains("empty_response_output") || body.contains("without a visible answer"), "{endpoint}: {body}");
            // Only the upstream diagnostic may mention completion. The downstream
            // response must still fail and must never carry a successful stop.
            assert!(!body.contains(r#""type":"response.completed""#)
                && !body.contains("event: response.completed")
                && !body.contains(r#""finish_reason":"stop""#)
                && !body.contains("message_stop"), "{endpoint}: {body}");
            assert!(body.contains(r#""upstream_event":"response.completed""#)
                && body.contains(r#""upstream_status":"completed""#)
                && body.contains(r#""upstream_usage""#)
                && body.contains(r#""reasoning_tokens":12"#), "{endpoint}: {body}");
            assert_eq!(host.requests.lock().unwrap().len(),1);
            let reports = host.reports.lock().unwrap();
            assert_eq!(reports.len(),1);
            assert!(!reports[0].success);
            assert_eq!(reports[0].usage.as_ref().unwrap()["output_tokens"],14);
        }
    }
}

#[tokio::test]
async fn chat_context_rebuild_recovers_evicted_checkpoint_only_on_its_live_socket() {
    use futures_util::SinkExt;
    use tokio_tungstenite::{connect_async, tungstenite::{client::IntoClientRequest, Message}};

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = Arc::new(FixtureHost {
        base: format!("http://{}", listener.local_addr().unwrap()),
        policy: ExecutionPolicy { account_switch_rebuild: true, ..Default::default() },
        failing: 0,
        before_error: vec![],
        recover_on_same: false,
        delayed_opening: 0,
        release_error: tokio::sync::Notify::new(),
        calls: Default::default(),
        requests: Mutex::new(vec![]),
        failures: Mutex::new(vec![]),
        reports: Mutex::new(vec![]),
    });
    let app = Router::new().route("/0/chat/completions", post(
        |State(host): State<Arc<FixtureHost>>, headers: HeaderMap, axum::Json(body): axum::Json<Value>| async move {
            let mut requests = host.requests.lock().unwrap();
            requests.push((0, headers, body));
            let seq = requests.len();
            let choice = if seq == 1 {
                json!({"index":0,"delta":{"role":"assistant","tool_calls":[{"index":0,
                    "type":"function","id":"call_list","function":{"name":"list","arguments":"{}"}}]},
                    "finish_reason":"tool_calls"})
            } else {
                json!({"index":0,"delta":{"role":"assistant","content":format!("reply {seq}")},"finish_reason":"stop"})
            };
            let chunk = json!({"id":format!("chatcmpl_evicted_{seq}"),"model":"chat-only","choices":[choice]});
            Response::builder().header("content-type", "text/event-stream")
                .body(Body::from(format!("data: {chunk}\n\ndata: [DONE]\n\n"))).unwrap()
        },
    )).with_state(host.clone());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("identity.sqlite");
    let mut handle = start("127.0.0.1:0".parse().unwrap(), host.clone(), path.clone(), Options::default()).await.unwrap();
    let connect = || {
        let mut request = format!("ws://{}/v1/responses", handle.addr).into_client_request().unwrap();
        for (name, value) in [("authorization", "Bearer fixture"), ("session-id", "chat-session"), ("thread-id", "chat-thread")] {
            request.headers_mut().insert(name, value.parse().unwrap());
        }
        connect_async(request)
    };
    async fn turn(
        socket: &mut tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
        body: Value,
    ) -> Value {
        socket.send(Message::Text(body.to_string().into())).await.unwrap();
        loop {
            let frame = tokio::time::timeout(Duration::from_secs(5), socket.next()).await.unwrap().unwrap().unwrap();
            if let Message::Text(text) = frame {
                let event: Value = serde_json::from_str(text.as_str()).unwrap();
                if matches!(event["type"].as_str(), Some("response.completed" | "response.failed" | "error")) {
                    return event;
                }
            }
        }
    }

    let (mut socket, _) = connect().await.unwrap();
    let first = turn(&mut socket, json!({"type":"response.create","model":"chat-only","store":false,
        "tools":[{"type":"function","name":"list","parameters":{"type":"object"}}],
        "input":[{"type":"message","role":"user","content":"list files"}]})).await;
    assert_eq!(first["type"], "response.completed", "{first}");
    let parent = first["response"]["id"].as_str().unwrap();
    // Simulate the eviction performed by the bounded shared checkpoint cache.
    assert_eq!(rusqlite::Connection::open(&path).unwrap().execute(
        "DELETE FROM native_rebuild_checkpoints_v1 WHERE response=?1", [parent]).unwrap(), 1);
    let continuation = json!({"type":"response.create","model":"chat-only","store":false,
        "previous_response_id":parent,"input":[{"type":"function_call_output","call_id":"call_list","output":"README.md"}]});
    let (mut other, _) = connect().await.unwrap();
    let denied = turn(&mut other, continuation.clone()).await;
    assert_eq!(denied["type"], "error", "{denied}");
    assert_eq!(host.requests.lock().unwrap().len(), 1);
    let second = turn(&mut socket, continuation).await;
    assert_eq!(second["type"], "response.completed", "{second}");
    socket.close(None).await.unwrap();

    // The restored turn should publish a fresh checkpoint for a later reconnect.
    let (mut reconnected, _) = connect().await.unwrap();
    let third = turn(&mut reconnected, json!({"type":"response.create","model":"chat-only","store":false,
        "previous_response_id":second["response"]["id"],"input":"summarize output"})).await;
    assert_eq!(third["type"], "response.completed", "{third}");
    {
        let sent = host.requests.lock().unwrap();
        assert_eq!(sent.len(), 3);
        for (_, _, body) in &sent[1..] {
            assert_eq!(body["tools"][0]["function"]["name"], "list");
            let messages = body["messages"].to_string();
            assert!(messages.contains("list files"), "{messages}");
            assert_eq!(messages.matches("README.md").count(), 1, "{messages}");
            assert_eq!(messages.matches("call_list").count(), 2, "{messages}");
        }
        assert!(sent[2].2["messages"].to_string().contains("reply 2"));
    }
    reconnected.close(None).await.unwrap();
    handle.shutdown(Duration::from_secs(2)).await.unwrap();
    server.abort();
}

#[tokio::test]
async fn chat_context_rebuild_allows_plain_history_and_rejects_encrypted() {
    struct RebuildChatHost {
        base: String,
        chat_requests: Mutex<Vec<Value>>,
    }
    impl Host for RebuildChatHost {
        fn authorize<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>> {
            Box::pin(async {
                Ok(Caller {
                    id: "caller".into(),
                    label: "rebuild-chat".into(),
                })
            })
        }
        fn route<'a>(
            &'a self,
            _: &'a Caller,
            request: RouteRequest,
        ) -> BoxFuture<'a, Result<Route, ServiceError>> {
            Box::pin(async move {
                let (account_id, wire_api) = match request.model.as_str() {
                    "responses-first" => ("0", WireApi::Responses),
                    "chat-only" => ("1", WireApi::Chat),
                    "chat-failover" => {
                        let candidate = ["1", "2"]
                            .into_iter()
                            .find(|id| {
                                request
                                    .preferred_account_id
                                    .as_deref()
                                    .is_none_or(|preferred| preferred == *id)
                                    && !request.excluded_account_ids.iter().any(|ex| ex == id)
                            });
                        match candidate {
                            Some(id) => (id, WireApi::Chat),
                            None if request.preferred_account_id.is_some() => {
                                return Err(ServiceError::new(
                                    409,
                                    "account_binding_unavailable",
                                    "Bound account does not serve the requested model",
                                ));
                            }
                            None => {
                                return Err(ServiceError::new(
                                    503,
                                    "no_available_account",
                                    "Pool exhausted",
                                ));
                            }
                        }
                    }
                    _ => return Err(ServiceError::new(404, "model_not_found", "Unknown model")),
                };
                if request
                    .preferred_account_id
                    .as_deref()
                    .is_some_and(|preferred| preferred != account_id)
                {
                    return Err(ServiceError::new(
                        409,
                        "account_binding_unavailable",
                        "Bound account does not serve the requested model",
                    ));
                }
                if request.excluded_account_ids.iter().any(|id| id == account_id) {
                    return Err(ServiceError::new(503, "no_available_account", "Pool exhausted"));
                }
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
                    account_id: account_id.into(),
                    owner_id: format!("owner-{account_id}"),
                    base_url: format!("{}/{}", self.base, account_id),
                    model: request.model,
                    client: reqwest::Client::builder().no_proxy().build().unwrap(),
                    headers: HeaderMap::new(),
                    proxy_url: None,
                    proxy_route: None,
                    chatgpt: false,
                    chatgpt_plan: false,
                    wire_api,
                    compact_endpoint: None,
                    websocket_endpoint: None,
                    default_service_tier: None,
                    permit: None,
                })
            })
        }
        fn execution_policy(&self) -> BoxFuture<'_, Result<ExecutionPolicy, ServiceError>> {
            Box::pin(async {
                Ok(ExecutionPolicy {
                    account_switch_rebuild: true,
                    ..ExecutionPolicy::default()
                })
            })
        }
        fn models<'a>(&'a self, _: &'a Caller) -> BoxFuture<'a, Result<Value, ServiceError>> {
            Box::pin(async { Ok(json!({"data":[]})) })
        }
        fn route_failed<'a>(&'a self, _: &'a str, _: u16, _: Option<Duration>) -> BoxFuture<'a, ()> {
            Box::pin(async {})
        }
        fn record(&self, _: RequestReport) -> BoxFuture<'_, ()> {
            Box::pin(async {})
        }
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = Arc::new(RebuildChatHost {
        base: format!("http://{}", listener.local_addr().unwrap()),
        chat_requests: Mutex::new(vec![]),
    });
    let app = Router::new()
        .route(
            "/0/responses",
            post(|axum::Json(body): axum::Json<Value>| async move {
                let encrypted = body["input"].to_string().contains("encrypt-me");
                let response = if encrypted {
                    json!({
                        "id": "resp_enc_1",
                        "object": "response",
                        "status": "completed",
                        "output": [
                            {"id": "rs_1", "type": "reasoning", "encrypted_content": "gAAAAA_opaque", "summary": []},
                            {"id": "msg_1", "type": "message", "role": "assistant", "status": "completed", "content": [{"type": "output_text", "text": "thought"}]}
                        ]
                    })
                } else {
                    json!({
                        "id": "resp_plain_1",
                        "object": "response",
                        "status": "completed",
                        "output": [
                            {"id": "fc_1", "type": "function_call", "call_id": "call_ls_1", "name": "ls", "arguments": "{}", "status": "completed"}
                        ]
                    })
                };
                Response::builder()
                    .header("content-type", "application/json")
                    .body(Body::from(response.to_string()))
                    .unwrap()
            }),
        )
        .route(
            "/1/chat/completions",
            post(|State(host): State<Arc<RebuildChatHost>>, axum::Json(body): axum::Json<Value>| async move {
                host.chat_requests.lock().unwrap().push(body.clone());
                if body["model"] == "chat-failover" {
                    return Response::builder()
                        .status(429)
                        .header("content-type", "application/json")
                        .body(Body::from(
                            json!({"error":{"type":"insufficient_quota","code":"insufficient_quota","message":"quota exhausted"}}).to_string(),
                        ))
                        .unwrap();
                }
                let seq = host.chat_requests.lock().unwrap().len();
                let reply = json!({
                    "id": format!("chatcmpl_rebuilt_{seq}"),
                    "object": "chat.completion",
                    "model": body["model"],
                    "choices": [{
                        "index": 0,
                        "message": {"role": "assistant", "content": format!("rebuilt ok {seq}")},
                        "finish_reason": "stop"
                    }],
                    "usage": {"prompt_tokens": 5, "completion_tokens": 3, "total_tokens": 8}
                });
                Response::builder()
                    .header("content-type", "application/json")
                    .body(Body::from(reply.to_string()))
                    .unwrap()
            }),
        )
        .route(
            "/2/chat/completions",
            post(|State(host): State<Arc<RebuildChatHost>>, axum::Json(body): axum::Json<Value>| async move {
                host.chat_requests.lock().unwrap().push(body.clone());
                let reply = json!({
                    "id": "chatcmpl_backup_2",
                    "object": "chat.completion",
                    "model": body["model"],
                    "choices": [{
                        "index": 0,
                        "message": {"role": "assistant", "content": "backup chat ok"},
                        "finish_reason": "stop"
                    }],
                    "usage": {"prompt_tokens": 5, "completion_tokens": 3, "total_tokens": 8}
                });
                Response::builder()
                    .header("content-type", "application/json")
                    .body(Body::from(reply.to_string()))
                    .unwrap()
            }),
        )
        .with_state(host.clone());
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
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
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let url = format!("http://{}/v1/responses", handle.addr);

    // 1. Plain multi-turn tool continuation rebuilt onto a Chat account succeeds.
    let tools = json!([{"type": "function", "name": "ls", "parameters": {"type": "object"}}]);
    let turn1 = client
        .post(&url)
        .bearer_auth("fixture")
        .header("session-id", "sess-plain")
        .json(&json!({
            "model": "responses-first",
            "store": false,
            "tools": tools,
            "input": [{"type": "message", "role": "user", "content": "list files"}]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(turn1.status(), 200);
    let turn1_body: Value = turn1.json().await.unwrap();
    let prev_id = turn1_body["id"].as_str().unwrap().to_owned();

    let turn2 = client
        .post(&url)
        .bearer_auth("fixture")
        .header("session-id", "sess-plain")
        .json(&json!({
            "model": "chat-only",
            "store": false,
            "previous_response_id": prev_id,
            "tools": tools,
            "input": [{"type": "function_call_output", "call_id": "call_ls_1", "output": "README.md"}]
        }))
        .send()
        .await
        .unwrap();
    let status2 = turn2.status();
    let text2 = turn2.text().await.unwrap();
    assert_eq!(status2, 200, "{text2}");
    assert!(text2.contains("rebuilt ok 1"), "{text2}");
    let turn2_body: Value = serde_json::from_str(&text2).unwrap();
    let turn2_id = turn2_body["id"].as_str().unwrap().to_owned();
    {
        let sent = host.chat_requests.lock().unwrap();
        assert_eq!(sent.len(), 1);
        let serialized = sent[0].to_string();
        assert!(serialized.contains("list files"), "{serialized}");
        assert!(serialized.contains("README.md"), "{serialized}");
    }

    // 1b. A third HTTP turn referencing turn 2's Chat response_id expands and succeeds.
    let turn3 = client
        .post(&url)
        .bearer_auth("fixture")
        .header("session-id", "sess-plain")
        .json(&json!({
            "model": "chat-only",
            "store": false,
            "previous_response_id": turn2_id,
            "tools": tools,
            "input": [{"type": "message", "role": "user", "content": "summarize output"}]
        }))
        .send()
        .await
        .unwrap();
    let status3 = turn3.status();
    let text3 = turn3.text().await.unwrap();
    assert_eq!(status3, 200, "{text3}");
    assert!(text3.contains("rebuilt ok 2"), "{text3}");
    {
        let sent = host.chat_requests.lock().unwrap();
        assert_eq!(sent.len(), 2);
        let serialized = sent[1].to_string();
        assert!(serialized.contains("README.md"), "{serialized}");
        assert!(serialized.contains("rebuilt ok 1"), "{serialized}");
        assert!(serialized.contains("summarize output"), "{serialized}");
    }

    // 1c. Hard quota 429 on rebuilt Chat account fails over to backup Chat account.
    let failover = client
        .post(&url)
        .bearer_auth("fixture")
        .header("session-id", "sess-plain")
        .json(&json!({
            "model": "chat-failover",
            "store": false,
            "previous_response_id": prev_id,
            "tools": tools,
            "input": [{"type": "function_call_output", "call_id": "call_ls_1", "output": "README.md"}]
        }))
        .send()
        .await
        .unwrap();
    let failover_status = failover.status();
    let failover_text = failover.text().await.unwrap();
    assert_eq!(failover_status, 200, "{failover_text}");
    assert!(failover_text.contains("backup chat ok"), "{failover_text}");

    // 2. Encrypted reasoning history still requires a Responses account.
    let enc1 = client
        .post(&url)
        .bearer_auth("fixture")
        .header("session-id", "sess-enc")
        .json(&json!({
            "model": "responses-first",
            "store": false,
            "input": [{"type": "message", "role": "user", "content": "encrypt-me"}]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(enc1.status(), 200);
    let enc1_body: Value = enc1.json().await.unwrap();
    let enc_prev_id = enc1_body["id"].as_str().unwrap().to_owned();

    let enc2 = client
        .post(&url)
        .bearer_auth("fixture")
        .header("session-id", "sess-enc")
        .json(&json!({
            "model": "chat-only",
            "store": false,
            "previous_response_id": enc_prev_id,
            "input": [{"type": "message", "role": "user", "content": "follow up"}]
        }))
        .send()
        .await
        .unwrap();
    let enc_status2 = enc2.status();
    let enc_text2 = enc2.text().await.unwrap();
    assert_eq!(enc_status2, 503, "{enc_text2}");
    assert!(enc_text2.contains("rebuild_protocol_unavailable"), "{enc_text2}");

    handle.shutdown(Duration::from_secs(2)).await.unwrap();
    server.abort();
}

#[tokio::test]
async fn ordinary_responses_forward_user_metadata_without_replay() {
    for stream in [true, false] {
        let metadata = json!({"customer": "fixture", "agtools_source": "user-supplied"});
        let body =
            json!({"model":"model","input":"Reply only OK","stream":stream,"metadata":metadata});
        let (host, status, text) = run_endpoint(1, vec![], 0, false, 0, "responses", body).await;
        assert_eq!(status, 200, "{text}");
        let requests = host.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].2["metadata"], metadata);
    }
}
