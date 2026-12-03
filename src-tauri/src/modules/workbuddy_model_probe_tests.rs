use super::*;
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
struct Fixture {
    fail_selection: bool,
    fail_cleanup: bool,
    stream_replies: bool,
    event_stream: Arc<Mutex<Option<tokio::sync::mpsc::UnboundedReceiver<String>>>>,
    events: tokio::sync::mpsc::UnboundedSender<String>,
    calls: Arc<Mutex<Vec<String>>>,
}

async fn server(
    fail_selection: bool,
    fail_cleanup: bool,
    stream_replies: bool,
) -> (String, Fixture, tokio::task::JoinHandle<()>) {
    let (events, event_stream) = tokio::sync::mpsc::unbounded_channel();
    let state = Fixture {
        fail_selection,
        fail_cleanup,
        stream_replies,
        event_stream: Arc::new(Mutex::new(Some(event_stream))),
        events,
        calls: Default::default(),
    };
    let app = Router::new()
        .route("/console/as/conversations/", post(|State(state): State<Fixture>, Json(body): Json<Value>| async move {
            state.calls.lock().unwrap().push("create".into());
            assert_eq!(body["model"], "chosen-model");
            assert_eq!(body["plugins"], json!([]));
            Json(json!({"code":0,"data":{"id":"test-conversation"}}))
        }))
        .route("/console/as/conversations/test-conversation/session", get(|headers: HeaderMap| async move {
            Json(json!({"data":{"link":format!("http://{}/acp",headers["host"].to_str().unwrap()),"token":"synthetic-session-token","sessionId":"session"}}))
        }))
        .route("/console/as/conversations/test-conversation/delete", post(|State(state): State<Fixture>, Json(body): Json<Value>| async move {
            assert_eq!(body["id"], "test-conversation");
            state.calls.lock().unwrap().push("delete".into());
            if state.fail_cleanup { (StatusCode::SERVICE_UNAVAILABLE, "failure") }
            else { (StatusCode::NO_CONTENT, "") }
        }))
        .route("/acp", get(|State(state): State<Fixture>| async move {
            let receiver = state.event_stream.lock().unwrap().take().unwrap();
            let events = futures_util::stream::unfold(receiver, |mut receiver| async {
                let event = receiver.recv().await?;
                Some((Ok::<_, std::io::Error>(event), receiver))
            });
            axum::response::Response::builder().header("content-type", "text/event-stream")
                .body(axum::body::Body::from_stream(events)).unwrap()
        }).post(|State(state): State<Fixture>, Json(body): Json<Value>| async move {
            let method = body["method"].as_str().unwrap();
            state.calls.lock().unwrap().push(method.into());
            let ack = if method == "session/set_model" && state.fail_selection {
                json!({"jsonrpc":"2.0","id":body["id"],"error":{"message":"selected model rejected"}})
            } else {
                json!({"jsonrpc":"2.0","id":body["id"],"result":{}})
            };
            if method == "session/set_model" {
                assert_eq!(body["params"]["modelId"], "chosen-model");
            }
            let event = |value: &Value| format!("data: {value}\n\n");
            if method == "session/prompt" {
                let update = json!({"params":{"sessionId":"session","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"OK"}}}});
                if state.stream_replies {
                    state.events.send(event(&ack)).unwrap();
                    let events = state.events.clone();
                    let update = event(&update);
                    tokio::spawn(async move {
                        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                        let _ = events.send(update);
                    });
                    return StatusCode::OK.into_response();
                }
                // Direct POST replies must finish even when the GET channel is idle.
                return ([("content-type","text/event-stream")], event(&update)).into_response();
            }
            if state.stream_replies {
                state.events.send(event(&ack)).unwrap();
                return StatusCode::OK.into_response();
            }
            Json(ack).into_response()
        }))
        .with_state(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (base, state, task)
}

fn account() -> crate::models::workbuddy::WorkbuddyAccount {
    serde_json::from_value(json!({"id":"fixture","email":"synthetic@example.invalid",
        "access_token":"synthetic-access-token","uid":"synthetic-user","created_at":0,"last_used":0})).unwrap()
}

#[tokio::test]
async fn direct_prompt_reply_requires_model_selection_and_reports_cleanup_failure() {
    let (base, fixture, task) = server(false, true, false).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let account = account();
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        probe_with_client(
            &client,
            &base,
            &ProbeAccount::from_workbuddy(&account),
            "chosen-model",
            false,
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(result.status, "available");
    assert_eq!(result.reply, "OK");
    assert!(!result.conversation_deleted);
    assert!(result.cleanup_error.is_some());
    assert_eq!(
        *fixture.calls.lock().unwrap(),
        [
            "create",
            "initialize",
            "session/load",
            "session/set_model",
            "session/prompt",
            "delete"
        ]
    );
    task.abort();
}

#[tokio::test]
async fn failed_model_selection_never_sends_prompt_and_still_deletes_the_conversation() {
    let (base, fixture, task) = server(true, false, false).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let account = account();
    let result = probe_with_client(
        &client,
        &base,
        &ProbeAccount::from_workbuddy(&account),
        "chosen-model",
        false,
    )
    .await
    .unwrap();
    assert_eq!(result.status, "error");
    assert!(result.reply.is_empty());
    assert!(result.conversation_deleted);
    assert_eq!(
        *fixture.calls.lock().unwrap(),
        [
            "create",
            "initialize",
            "session/load",
            "session/set_model",
            "delete"
        ]
    );
    task.abort();
}

#[tokio::test]
async fn empty_handshake_allows_prompt_and_keeps_the_conversation_when_requested() {
    let (base, fixture, task) = server(false, false, true).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let account = account();
    let result = probe_with_client(
        &client,
        &base,
        &ProbeAccount::from_workbuddy(&account),
        "chosen-model",
        true,
    )
    .await
    .unwrap();
    assert_eq!(result.status, "available");
    assert!(!result.conversation_deleted);
    assert!(!fixture
        .calls
        .lock()
        .unwrap()
        .iter()
        .any(|method| method == "delete"));
    task.abort();
}

#[tokio::test]
async fn empty_posts_use_stream_acknowledgments_and_return_the_model_reply() {
    let (base, fixture, task) = server(false, false, true).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let account = account();
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        probe_with_client(
            &client,
            &base,
            &ProbeAccount::from_workbuddy(&account),
            "chosen-model",
            false,
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(result.status, "available", "{}", result.message);
    assert_eq!(result.reply, "OK");
    assert!(result.conversation_deleted);
    assert_eq!(
        *fixture.calls.lock().unwrap(),
        [
            "create",
            "initialize",
            "session/load",
            "session/set_model",
            "session/prompt",
            "delete"
        ]
    );
    task.abort();
}

struct CloudModelsFixture {
    requests: Arc<Mutex<Vec<(String, HeaderMap)>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for CloudModelsFixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn cloud_models_server(status: StatusCode, body: String) -> (String, CloudModelsFixture) {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let recorded = requests.clone();
    let app = Router::new().route(
        "/console/enterprises/{scope}/models",
        get(
            move |axum::extract::OriginalUri(uri): axum::extract::OriginalUri,
                  headers: HeaderMap| {
                let recorded = recorded.clone();
                let body = body.clone();
                async move {
                    recorded.lock().unwrap().push((uri.to_string(), headers));
                    (status, [("content-type", "application/json")], body)
                }
            },
        ),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (base, CloudModelsFixture { requests, task })
}

#[tokio::test]
async fn cloud_models_fetch_uses_personal_or_encoded_enterprise_scope_and_billing_headers() {
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for enterprise in [None, Some("   "), Some(" team/one ")] {
        let (base, fixture) = cloud_models_server(
            StatusCode::OK,
            json!({"code": 0, "data": {"models": [{"id": " actual-model "}]}}).to_string(),
        )
        .await;
        let mut source = account();
        source.enterprise_id = enterprise.map(str::to_owned);
        source.domain = Some("synthetic-domain".into());
        let result =
            fetch_cloud_models_with_client(&client, &base, &ProbeAccount::from_workbuddy(&source))
                .await
                .unwrap();
        assert_eq!(result[0].id, "actual-model");
        let requests = fixture.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        let (path, headers) = &requests[0];
        assert_eq!(headers["authorization"], "Bearer synthetic-access-token");
        assert_eq!(headers["x-user-id"], "synthetic-user");
        assert_eq!(headers["x-domain"], "synthetic-domain");
        assert_eq!(headers["accept"], "application/json");
        assert_eq!(headers["accept-language"], "zh");
        if enterprise == Some(" team/one ") {
            assert_eq!(path, "/console/enterprises/team%2Fone/models");
            assert_eq!(headers["x-enterprise-id"], "team/one");
            assert_eq!(headers["x-tenant-id"], "team/one");
        } else {
            assert_eq!(path, "/console/enterprises/personal/models");
            assert!(!headers.contains_key("x-enterprise-id"));
            assert!(!headers.contains_key("x-tenant-id"));
        }
    }
}

#[tokio::test]
async fn cloud_models_fetch_rejects_http_json_schema_and_business_errors() {
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let source = account();
    for (status, body, expected) in [
        (StatusCode::UNAUTHORIZED, "{}".to_string(), "401"),
        (StatusCode::OK, "not-json".to_string(), "decod"),
        (StatusCode::OK, json!({"code": 17, "message": "synthetic denied", "data": {"models": [{"id": "not-authorized"}]}}).to_string(), "code=17"),
        (StatusCode::OK, json!({"data": {"error": {"message": "synthetic nested error"}, "models": [{"id": "not-authorized"}]}}).to_string(), "synthetic nested error"),
        (StatusCode::OK, json!({"models": {}}).to_string(), "WORKBUDDY_PROBE_INVALID_RESPONSE"),
        (StatusCode::OK, json!({"models": []}).to_string(), "WORKBUDDY_PROBE_INVALID_RESPONSE"),
        (StatusCode::OK, json!({"data": {"models": [{"id": " "}, {"id": 17}]}}).to_string(), "WORKBUDDY_PROBE_INVALID_RESPONSE"),
    ] {
        let (base, fixture) = cloud_models_server(status, body).await;
        let error = fetch_cloud_models_with_client(
            &client, &base, &ProbeAccount::from_workbuddy(&source),
        ).await.err().expect("invalid catalogs must not become successful empty lists");
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("synthetic-access-token"));
        assert!(!error.contains(&base));
        assert_eq!(fixture.requests.lock().unwrap().len(), 1);
    }
}

#[test]
fn cloud_models_parser_normalizes_ids_and_promotes_only_the_first_default_stably() {
    let parsed = parse_cloud_models(&json!({"code": "0", "data": {"models": [
        {"id": " first ", "name": "First", "description": "fallback description"},
        {"id": "second", "isDefault": true, "name": "Second", "credits": "x0.15", "descriptionZh": "描述", "supportsImages": true},
        {"id": " first ", "name": "duplicate loses", "isDefault": true},
        {"id": "third", "isDefault": true},
        {"id": "\t "}, {"id": 17}, {}, null,
        {"id": "fourth"}
    ]}})).unwrap();
    assert_eq!(
        parsed
            .iter()
            .map(|model| model.id.as_str())
            .collect::<Vec<_>>(),
        ["second", "first", "third", "fourth"]
    );
    assert_eq!(parsed.iter().filter(|model| model.is_default).count(), 1);
    assert!(parsed[0].is_default);
    assert_eq!(parsed[0].name.as_deref(), Some("Second"));
    assert_eq!(parsed[0].credits.as_deref(), Some("x0.15"));
    assert_eq!(parsed[0].description.as_deref(), Some("描述"));
    assert!(parsed[0].supports_images);
    assert_eq!(parsed[1].name.as_deref(), Some("First"));
    assert_eq!(
        parsed[1].description.as_deref(),
        Some("fallback description")
    );
    assert!(!parsed[1].supports_images);
    assert!(!parsed[2].is_default);
    let public = serde_json::to_value(&parsed[0]).unwrap();
    assert_eq!(public["supportsImages"], true);
    assert_eq!(public["isDefault"], true);
}

#[test]
fn cloud_models_parser_preserves_order_without_a_default_and_first_duplicate_metadata() {
    let parsed = parse_cloud_models(&json!({"models": [
        {"id": " b "}, {"id": "a"}, {"id": "b", "isDefault": true}
    ]}))
    .unwrap();
    assert_eq!(
        parsed
            .iter()
            .map(|model| model.id.as_str())
            .collect::<Vec<_>>(),
        ["b", "a"]
    );
    assert!(parsed.iter().all(|model| !model.is_default));
}

#[test]
fn cloud_models_parser_fails_closed_for_invalid_envelopes_or_empty_valid_models() {
    for value in [
        json!(null),
        json!([]),
        json!({}),
        json!({"models": []}),
        json!({"data": null, "models": [{"id": "must-not-fallback"}]}),
        json!({"data": []}),
        json!({"data": {"models": "bad"}}),
        json!({"code": "bad", "models": [{"id": "must-not-fallback"}]}),
        json!({"models": [{"id": "\n\t"}, {"id": false}, {}]}),
    ] {
        assert!(parse_cloud_models(&value).is_err(), "{value}");
    }
}
