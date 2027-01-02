use super::*;

fn invalid_previous() -> Value {
    json!({"type":"error","status":400,"error":{"type":"invalid_request_error","message":"Invalid `previous_response_id`."}})
}

fn root() -> Value {
    let mut body = request();
    body["input"] = json!([{"role":"user","content":"original context"}]);
    body["instructions"] = json!("preserve instructions");
    body["tools"] = json!([]);
    body
}

fn next() -> Value {
    json!({"type":"response.create","model":"model","previous_response_id":"completed",
        "input":[{"role":"user","content":"next turn"}],
        "client_metadata":{"session_id":"root","thread_id":"root"}})
}

pub(super) async fn serve(
    state: &Upstream,
    headers: &HeaderMap,
    socket: &mut axum::extract::ws::WebSocket,
    mut body: Value,
) {
    let Behavior::Continuation {
        error,
        delayed,
        business,
        always,
    } = &state.behavior
    else {
        unreachable!()
    };
    loop {
        if body.get("previous_response_id").is_some()
            || (*always && state.attempts.load(Ordering::SeqCst) > 1)
        {
            if *delayed {
                if socket
                    .send(Message::Text(
                        json!({"type":"response.created","response":{"id":"rejected","output":[]}})
                            .to_string()
                            .into(),
                    ))
                    .await
                    .is_err()
                {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(350)).await;
            }
            if let Some(event) = business {
                if socket
                    .send(Message::Text(event.to_string().into()))
                    .await
                    .is_err()
                {
                    return;
                }
            }
            if socket
                .send(Message::Text(error.to_string().into()))
                .await
                .is_err()
            {
                return;
            }
        } else {
            let id = if state.attempts.load(Ordering::SeqCst) > 1 {
                "recovered"
            } else {
                "completed"
            };
            let event = json!({"type":"response.completed","response":{"id":id,"status":"completed",
                "output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"previous answer"}]}]}});
            if socket
                .send(Message::Text(event.to_string().into()))
                .await
                .is_err()
            {
                return;
            }
        }
        loop {
            match socket.recv().await {
                Some(Ok(Message::Text(text))) => {
                    body = serde_json::from_str(text.as_str()).unwrap();
                    state
                        .requests
                        .lock()
                        .unwrap()
                        .push((headers.clone(), body.clone()));
                    break;
                }
                Some(Ok(Message::Ping(data))) => {
                    let _ = socket.send(Message::Pong(data)).await;
                }
                Some(Ok(Message::Pong(_))) => {}
                _ => return,
            }
        }
    }
}

type ClientSocket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect(fixture: &Fixture) -> ClientSocket {
    connect_with_originator(fixture, None).await
}

async fn connect_with_originator(
    fixture: &Fixture,
    originator: Option<&'static str>,
) -> ClientSocket {
    let mut request = format!("ws://{}/v1/responses", fixture.handle.addr)
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("authorization", HeaderValue::from_static("Bearer local"));
    if let Some(originator) = originator {
        request
            .headers_mut()
            .insert("originator", HeaderValue::from_static(originator));
    }
    tokio_tungstenite::connect_async(request).await.unwrap().0
}

async fn terminal(socket: &mut ClientSocket) -> Vec<Value> {
    terminal_with_timeout(socket, Duration::from_secs(3)).await
}

async fn terminal_with_timeout(socket: &mut ClientSocket, timeout: Duration) -> Vec<Value> {
    let mut events = Vec::new();
    loop {
        let frame = tokio::time::timeout(timeout, socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        if let ClientMessage::Text(text) = frame {
            let event: Value = serde_json::from_str(text.as_str()).unwrap();
            let terminal = matches!(
                event["type"].as_str(),
                Some("error" | "response.completed" | "response.failed")
            );
            events.push(event);
            if terminal {
                return events;
            }
        }
    }
}

#[tokio::test]
async fn invalid_continuation_recovers_complete_history_on_new_and_reused_sockets() {
    for reconnect in [false, true] {
        for delayed in [false, true] {
            let fixture = Fixture::start(
                Behavior::Continuation {
                    error: invalid_previous(),
                    delayed,
                    business: None,
                    always: false,
                },
                policy(),
                false,
            )
            .await;
            let mut socket = connect(&fixture).await;
            socket
                .send(ClientMessage::Text(root().to_string().into()))
                .await
                .unwrap();
            assert_eq!(
                terminal(&mut socket).await.last().unwrap()["type"],
                "response.completed"
            );
            if reconnect {
                let _ = socket.close(None).await;
                socket = connect(&fixture).await;
            }
            socket
                .send(ClientMessage::Text(next().to_string().into()))
                .await
                .unwrap();
            let events = terminal(&mut socket).await;
            assert_eq!(
                events.last().unwrap()["response"]["id"],
                "recovered",
                "{events:?}"
            );
            assert!(!events.iter().any(|event| event["type"] == "error"));
            {
                let sent = fixture.first.requests.lock().unwrap();
                assert_eq!(sent.len(), 3);
                let original = &sent[0].1;
                let replay = &sent[2].1;
                assert!(replay.get("previous_response_id").is_none());
                assert_eq!(replay["input"].as_array().unwrap().len(), 3);
                assert_eq!(replay["input"][0]["content"], "original context");
                assert_eq!(replay["input"][1]["role"], "assistant");
                assert_eq!(replay["input"][2]["content"], "next turn");
                assert_eq!(replay["instructions"], original["instructions"]);
                assert_eq!(replay["tools"], original["tools"]);
                assert_eq!(sent[0].0.get("thread-id"), sent[2].0.get("thread-id"));
                assert_eq!(sent[0].0.get("session-id"), sent[2].0.get("session-id"),
                    "recovery must not remap an already-mapped session");
                assert_eq!(
                    sent[0].0.get("authorization"),
                    sent[2].0.get("authorization")
                );
            }
            assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
            assert!(fixture.host.failures.lock().unwrap().is_empty());
            {
                let reports = fixture.host.reports.lock().unwrap();
                let report = reports.last().unwrap();
                assert!(report.success);
                let diagnostics = report.diagnostics.as_ref().unwrap();
                assert_eq!(diagnostics.attempts.len(), 2);
                assert!(diagnostics
                    .attempts
                    .iter()
                    .all(|attempt| attempt.account_id == "a"));
                assert!(diagnostics.payloads.is_empty());
            }
            let _ = socket.close(None).await;
            fixture.finish().await;
        }
    }
}

fn rate_limited() -> Value {
    json!({
        "type": "error",
        "status": 429,
        "error": {"code": "rate_limit_exceeded", "message": "Too many requests"},
        "headers": {"retry-after": "11"}
    })
}

fn exhausted(seconds: u64) -> Value {
    json!({
        "type": "error",
        "status": 429,
        "error": {
            "type": "usage_limit_reached",
            "message": "The usage limit has been reached",
            "resets_in_seconds": seconds
        }
    })
}

async fn prime_large_connection(fixture: &Fixture) -> (ClientSocket, Value) {
    prime_large_connection_with_input(fixture, Vec::new()).await
}

fn oversized_root() -> Value {
    use base64::Engine;
    use rand::{RngCore, SeedableRng};

    let mut initial = root();
    // Keep the fixture above the durable checkpoint limit even after compression.
    let mut bytes = vec![0; 9 * 1024 * 1024];
    rand::rngs::StdRng::seed_from_u64(42).fill_bytes(&mut bytes);
    initial["input"][0]["content"] = json!(base64::engine::general_purpose::STANDARD.encode(bytes));
    initial
}

async fn prime_large_connection_with_input(
    fixture: &Fixture,
    additional_input: Vec<Value>,
) -> (ClientSocket, Value) {
    let mut socket = connect(fixture).await;
    let mut initial = oversized_root();
    initial["input"].as_array_mut().unwrap().extend(additional_input);
    socket
        .send(ClientMessage::Text(initial.to_string().into()))
        .await
        .unwrap();
    let events = terminal_with_timeout(&mut socket, Duration::from_secs(15)).await;
    assert_eq!(events.last().unwrap()["response"]["id"], "completed");
    {
        let db = rusqlite::Connection::open(fixture.path.join("identity.sqlite")).unwrap();
        let durable: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM native_rebuild_checkpoints_v1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            durable, 0,
            "fixture must exercise the connection-local checkpoint"
        );
    }
    (socket, initial)
}

#[tokio::test]
async fn reused_websocket_usage_limit_exceeded_rebuilds_only_before_output() {
    for error in [
        json!({"type":"error","status":429,"error":{
            "code":"usage_limit_exceeded","message":"The usage limit has been reached"
        }}),
        json!({"type":"response.failed","response":{"id":"rejected","status":"failed",
            "output":[],"error":{"code":"usage_limit_exceeded","message":"The usage limit has been reached"}
        }}),
    ] {
        let fixture = Fixture::start(
            Behavior::Continuation {
                error: error.clone(), delayed: false, business: None, always: false,
            },
            ExecutionPolicy { credential_retries: 0, ..policy() },
            false,
        ).await;
        let mut socket = connect(&fixture).await;
        socket.send(ClientMessage::Text(root().to_string().into())).await.unwrap();
        assert_eq!(terminal(&mut socket).await.last().unwrap()["response"]["id"], "completed");
        socket.send(ClientMessage::Text(next().to_string().into())).await.unwrap();
        let events = terminal(&mut socket).await;
        assert_eq!(events.last().unwrap()["response"]["id"], "completed-b", "{events:?}");
        {
            let backup = fixture.second.requests.lock().unwrap();
            assert_eq!(backup.len(), 1);
            assert!(backup[0].1.get("previous_response_id").is_none());
            assert_eq!(backup[0].1["input"][2]["content"], "next turn");
        }
        let _ = socket.close(None).await;
        let host = fixture.host.clone();
        fixture.finish().await;
        assert!(host.reports.lock().unwrap().iter()
            .filter_map(|report| report.diagnostics.as_ref())
            .flat_map(|details| &details.attempts)
            .any(|attempt| attempt.quota_failover == Some(QuotaFailover::Switched)),
            "missing quota failover decision: Switched");
        assert_no_replay_after_tool_output(error).await;
    }
}

#[tokio::test]
async fn websocket_quota_failover_uses_large_connection_checkpoint() {
    let fixture = Fixture::start(
        Behavior::Continuation {
            error: exhausted(60),
            delayed: false,
            business: None,
            always: false,
        },
        ExecutionPolicy {
            credential_retries: 0,
            total_timeout: Duration::from_secs(15),
            ..policy()
        },
        false,
    )
    .await;
    let (mut socket, initial) = prime_large_connection(&fixture).await;
    socket
        .send(ClientMessage::Text(next().to_string().into()))
        .await
        .unwrap();
    let events = terminal_with_timeout(&mut socket, Duration::from_secs(15)).await;
    assert_eq!(
        events.last().unwrap()["response"]["id"],
        "completed-b",
        "{events:?}"
    );
    assert_eq!(fixture.first.requests.lock().unwrap().len(), 2);
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.second.handshakes.lock().unwrap().len(), 1);
    {
        let a = fixture.first.requests.lock().unwrap();
        let b = fixture.second.requests.lock().unwrap();
        assert_eq!(a[1].1["previous_response_id"], "completed");
        assert!(b[0].1.get("previous_response_id").is_none());
        assert_eq!(b[0].1["input"].as_array().unwrap().len(), 3);
        assert!(
            b[0].1["input"][0]["content"] == initial["input"][0]["content"],
            "the full original input must reach the replacement"
        );
        assert_eq!(b[0].1["input"][1]["role"], "assistant");
        assert_eq!(b[0].1["input"][2]["content"], "next turn");
        assert_eq!(b[0].1["instructions"], initial["instructions"]);
        assert_eq!(b[0].1["tools"], initial["tools"]);
        assert_ne!(a[0].0["session-id"], b[0].0["session-id"]);
        assert_ne!(a[0].0["thread-id"], b[0].0["thread-id"]);
    }
    assert_eq!(
        *fixture.host.failures.lock().unwrap(),
        vec![("a".into(), 429, Some(Duration::from_secs(60)))]
    );
    let _ = socket.close(None).await;
    fixture.finish().await;
}

#[tokio::test]
async fn websocket_local_owner_quota_rejection_allows_safe_connection_replay() {
    let fixture = Fixture::start(
        Behavior::Continuation {
            error: invalid_previous(),
            delayed: false,
            business: None,
            always: false,
        },
        ExecutionPolicy { total_timeout: Duration::from_secs(15), ..policy() },
        false,
    ).await;
    let (mut socket, initial) = prime_large_connection(&fixture).await;
    fixture.host.owner_quota_exhausted.store(true, Ordering::Release);
    socket.send(ClientMessage::Text(next().to_string().into())).await.unwrap();
    let events = terminal_with_timeout(&mut socket, Duration::from_secs(15)).await;
    assert_eq!(fixture.host.owner_quota_rejections.load(Ordering::Relaxed), 1);
    assert_eq!(events.last().unwrap()["response"]["id"], "completed-b", "{events:?}, routes: {:?}",
        fixture.host.selections.lock().unwrap());
    assert_eq!(fixture.first.requests.lock().unwrap().len(), 1);
    {
        let requests = fixture.second.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        let replay = &requests[0].1;
        assert!(replay.get("previous_response_id").is_none());
        assert!(replay["input"][0]["content"] == initial["input"][0]["content"]);
        assert_eq!(replay["input"][2]["content"], "next turn");
    }
    let _ = socket.close(None).await;
    fixture.finish().await;
}

#[tokio::test]
async fn websocket_owner_quota_after_reconnect_requests_full_context_for_backup() {
    let fixture = Fixture::start(
        Behavior::Continuation {
            error: invalid_previous(),
            delayed: false,
            business: None,
            always: false,
        },
        policy(),
        false,
    )
    .await;
    let mut first = connect(&fixture).await;
    let mut full = root();
    first
        .send(ClientMessage::Text(full.to_string().into()))
        .await
        .unwrap();
    let events = terminal(&mut first).await;
    let completed = &events.last().unwrap()["response"];
    assert_eq!(completed["id"], "completed");
    first.close(None).await.unwrap();
    {
        let db = rusqlite::Connection::open(fixture.path.join("identity.sqlite")).unwrap();
        assert_eq!(
            db.execute(
                "DELETE FROM native_rebuild_checkpoints_v1 WHERE response=?1",
                ["completed"],
            )
            .unwrap(),
            1
        );
    }
    fixture
        .host
        .owner_quota_exhausted
        .store(true, Ordering::Release);

    let scenarios = [
        (false, Some("Codex Desktop"), 429, "usage_limit_reached"),
        (true, None, 429, "usage_limit_reached"),
        (
            true,
            Some("Codex Desktop"),
            400,
            "previous_response_not_found",
        ),
    ];
    for (backup_available, originator, status, code) in scenarios {
        fixture
            .host
            .owner_quota_backup_available
            .store(backup_available, Ordering::Release);
        let mut resumed = connect_with_originator(&fixture, originator).await;
        resumed
            .send(ClientMessage::Text(next().to_string().into()))
            .await
            .unwrap();
        let events = terminal(&mut resumed).await;
        assert_eq!(events.last().unwrap()["status"], status, "{events:?}");
        assert_eq!(events.last().unwrap()["error"]["code"], code, "{events:?}");
        assert_eq!(fixture.first.requests.lock().unwrap().len(), 1);
        assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
    }

    // Codex retries a missing previous response on a fresh socket with full input.
    let input = full["input"].as_array_mut().unwrap();
    input.extend(completed["output"].as_array().unwrap().iter().cloned());
    input.push(next()["input"][0].clone());
    let mut retry = connect_with_originator(&fixture, Some("Codex Desktop")).await;
    retry
        .send(ClientMessage::Text(full.to_string().into()))
        .await
        .unwrap();
    let events = terminal(&mut retry).await;
    assert_eq!(events.last().unwrap()["response"]["id"], "completed-b");
    {
        let first_requests = fixture.first.requests.lock().unwrap();
        let backup_requests = fixture.second.requests.lock().unwrap();
        assert_eq!(first_requests.len(), 1);
        assert_eq!(backup_requests.len(), 1);
        let (headers, replay) = &backup_requests[0];
        assert_eq!(replay["input"], full["input"]);
        assert_eq!(replay["instructions"], full["instructions"]);
        assert_eq!(replay["tools"], full["tools"]);
        assert!(replay.get("previous_response_id").is_none());
        assert_ne!(headers["session-id"], first_requests[0].0["session-id"]);
        assert_ne!(headers["thread-id"], first_requests[0].0["thread-id"]);
    }
    let _ = retry.close(None).await;
    fixture.finish().await;
}

fn interleaved_exec_history() -> Vec<Value> {
    vec![
        json!({"type":"custom_tool_call","name":"exec","call_id":"exec-1","input":"synthetic work","status":"completed"}),
        json!({"type":"custom_tool_call_output","call_id":"exec-1","output":"first result"}),
        json!({"type":"agent_message","author":"subtask","recipient":"root","content":[{"type":"output_text","text":"subtask completed"}]}),
        json!({"type":"function_call","name":"view_image","call_id":"image-1","arguments":"{}"}),
        json!({"type":"function_call_output","call_id":"image-1","output":[{"type":"input_image","image_url":"data:image/png;base64,iVBORw0KGgo="}]}),
        json!({"type":"custom_tool_call_output","name":"exec","call_id":"exec-1","id":"ctco_019b2a57-1800-7890-8000-000000000001","output":"late completion notice"}),
    ]
}

fn assert_interleaved_exec_replay(replay: &Value) {
    assert!(replay.get("previous_response_id").is_none());
    let input = replay["input"].as_array().unwrap();
    let start = input.iter().position(|item| item["call_id"] == "exec-1").unwrap();
    let history = &input[start..];
    assert_eq!(history[1]["output"], "first result");
    assert_eq!(history[2]["type"], "agent_message");
    assert_eq!(history[2]["content"][0]["text"], "subtask completed");
    assert_eq!(history[4]["call_id"], "image-1");
    assert_eq!(history[4]["output"][0]["image_url"], "data:image/png;base64,iVBORw0KGgo=");
    assert_eq!(history.iter().filter(|item| item["output"] == "late completion notice").count(), 1);
    assert!(history[5..history.len() - 1].iter().any(|item| item["output"] == "late completion notice"));
    assert_eq!(input.last().unwrap()["content"], "next turn");
}

#[tokio::test]
async fn websocket_429_failover_preserves_interleaved_exec_notifications() {
    for (in_checkpoint, error) in [
        (false, exhausted(60)),
        (true, exhausted(60)),
        (false, rate_limited()),
        (true, rate_limited()),
    ] {
        let fixture = Fixture::start(
            Behavior::Continuation {
                error,
                delayed: false,
                business: None,
                always: false,
            },
            ExecutionPolicy {
                total_timeout: Duration::from_secs(15),
                ..policy()
            },
            false,
        )
        .await;
        let history = interleaved_exec_history();
        let (mut socket, _) = if in_checkpoint {
            prime_large_connection_with_input(&fixture, history.clone()).await
        } else {
            prime_large_connection(&fixture).await
        };
        let mut body = next();
        if !in_checkpoint {
            body["input"].as_array_mut().unwrap().splice(0..0, history);
        }
        socket.send(ClientMessage::Text(body.to_string().into())).await.unwrap();
        let events = terminal_with_timeout(&mut socket, Duration::from_secs(5)).await;
        assert_eq!(events.last().unwrap()["response"]["id"], "completed-b", "{events:?}");
        assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 1);
        assert_interleaved_exec_replay(&fixture.second.requests.lock().unwrap()[0].1);
        let _ = socket.close(None).await;
        fixture.finish().await;
    }
}

#[tokio::test]
async fn websocket_quota_failover_replays_late_exec_notice_across_a_durable_checkpoint() {
    let fixture = Fixture::start(
        Behavior::Continuation {
            error: exhausted(60),
            delayed: false,
            business: None,
            always: false,
        },
        policy(),
        false,
    )
    .await;
    let mut history = interleaved_exec_history();
    let notification = history.pop().unwrap();
    let mut initial = root();
    initial["input"].as_array_mut().unwrap().extend(history);
    let mut socket = connect(&fixture).await;
    socket.send(ClientMessage::Text(initial.to_string().into())).await.unwrap();
    assert_eq!(terminal(&mut socket).await.last().unwrap()["response"]["id"], "completed");
    let _ = socket.close(None).await;
    {
        let db = rusqlite::Connection::open(fixture.path.join("identity.sqlite")).unwrap();
        let durable: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM native_rebuild_checkpoints_v1 WHERE response='completed')",
            [],
            |row| row.get(0),
        ).unwrap();
        assert!(durable, "the next socket must use the persistent checkpoint");
    }
    let mut socket = connect(&fixture).await;
    let mut delta = next();
    delta["instructions"] = initial["instructions"].clone();
    delta["tools"] = initial["tools"].clone();
    delta["input"].as_array_mut().unwrap().insert(0, notification);
    socket.send(ClientMessage::Text(delta.to_string().into())).await.unwrap();
    let events = terminal(&mut socket).await;
    assert_eq!(events.last().unwrap()["response"]["id"], "completed-b", "{events:?}");
    assert_interleaved_exec_replay(&fixture.second.requests.lock().unwrap()[0].1);
    let _ = socket.close(None).await;
    fixture.finish().await;
}

#[tokio::test]
async fn websocket_quota_failover_rejects_interleaved_duplicate_results() {
    let fixture = Fixture::start(
        Behavior::Continuation {
            error: exhausted(60),
            delayed: false,
            business: None,
            always: false,
        },
        ExecutionPolicy {
            total_timeout: Duration::from_secs(15),
            ..policy()
        },
        false,
    )
    .await;
    let (mut socket, _) = prime_large_connection(&fixture).await;
    let mut history = interleaved_exec_history();
    history.last_mut().unwrap().as_object_mut().unwrap().remove("name");
    let mut body = next();
    body["input"].as_array_mut().unwrap().splice(0..0, history);
    socket.send(ClientMessage::Text(body.to_string().into())).await.unwrap();
    let events = terminal_with_timeout(&mut socket, Duration::from_secs(5)).await;
    assert_eq!(events.last().unwrap()["status"], 429, "{events:?}");
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
    let _ = socket.close(None).await;
    fixture.finish().await;
}

#[tokio::test]
async fn websocket_long_quota_all_candidates_exhausted_finishes_turn() {
    let fixture = Fixture::start_with_second(
        Behavior::Continuation {
            error: exhausted(3600),
            delayed: false,
            business: None,
            always: false,
        },
        Behavior::FirstError(exhausted(3600)),
        ExecutionPolicy {
            credential_retries: 0,
            retry_max_delay: Duration::from_secs(3600),
            total_timeout: Duration::ZERO,
            ..policy()
        },
        false,
    )
    .await;
    let (mut socket, _) = prime_large_connection(&fixture).await;
    socket
        .send(ClientMessage::Text(next().to_string().into()))
        .await
        .unwrap();
    let events = terminal_with_timeout(&mut socket, Duration::from_secs(5)).await;
    let error = events.last().unwrap();
    assert_eq!(error["type"], "error", "{events:?}");
    assert_eq!(error["error"]["resets_in_seconds"], 3600, "{events:?}");
    assert_eq!(fixture.first.requests.lock().unwrap().len(), 2);
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 1);
    let _ = socket.close(None).await;
    fixture.finish().await;
}

#[tokio::test]
async fn websocket_long_429_does_not_replay_after_tool_output() {
    for error in [exhausted(60), rate_limited()] {
        assert_no_replay_after_tool_output(error).await;
    }
}

async fn assert_no_replay_after_tool_output(error: Value) {
    let expected = error.clone();
    let fixture = Fixture::start(
        Behavior::Continuation {
            error,
            delayed: false,
            business: Some(json!({
                "type": "response.output_item.added",
                "output_index": 0,
                "item": {"type": "function_call", "name": "test_tool", "call_id": "call_1", "arguments": "{}"}
            })),
            always: false,
        },
        ExecutionPolicy {
            total_timeout: Duration::from_secs(15),
            ..policy()
        },
        false,
    )
    .await;
    let (mut socket, _) = prime_large_connection(&fixture).await;
    socket
        .send(ClientMessage::Text(next().to_string().into()))
        .await
        .unwrap();
    let events = terminal_with_timeout(&mut socket, Duration::from_secs(5)).await;
    assert!(events.iter().any(|event| event["type"] == "response.output_item.added"), "{events:?}");
    let terminal = events.last().unwrap();
    assert_eq!(terminal["type"], expected["type"], "{events:?}");
    if expected["status"] == 429 {
        assert_eq!(terminal["status"], 429, "{events:?}");
    } else {
        assert_eq!(terminal["response"]["error"], expected["response"]["error"]);
    }
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
    let _ = socket.close(None).await;
    let host = fixture.host.clone();
    fixture.finish().await;
    assert!(host.reports.lock().unwrap().iter()
        .filter_map(|report| report.diagnostics.as_ref())
        .flat_map(|details| &details.attempts)
        .any(|attempt| attempt.quota_failover == Some(QuotaFailover::NotReplayable)),
        "missing quota failover decision: NotReplayable");
}

#[tokio::test]
async fn invalid_continuation_with_missing_history_preserves_error() {
    let error = invalid_previous();
    let fixture = Fixture::start(
        Behavior::Continuation {
            error: error.clone(),
            delayed: false,
            business: None,
            always: false,
        },
        policy(),
        false,
    )
    .await;
    fixture.request(root(), 1).await;
    {
        let db = rusqlite::Connection::open(fixture.path.join("identity.sqlite")).unwrap();
        db.execute(
            "DELETE FROM native_rebuild_checkpoints_v1 WHERE response='completed'",
            [],
        )
        .unwrap();
    }
    let events = fixture.request(next(), 1).await;
    assert_eq!(events[0], error);
    assert_eq!(fixture.first.requests.lock().unwrap().len(), 2);
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
    fixture.finish().await;
}

#[tokio::test]
async fn invalid_continuation_retry_is_bounded_and_does_not_fail_over() {
    let error = invalid_previous();
    let fixture = Fixture::start(
        Behavior::Continuation {
            error: error.clone(),
            delayed: false,
            business: None,
            always: true,
        },
        policy(),
        false,
    )
    .await;
    fixture.request(root(), 1).await;
    let events = fixture.request(next(), 1).await;
    assert_eq!(events[0], error);
    assert_eq!(fixture.first.requests.lock().unwrap().len(), 3);
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
    assert!(fixture.host.failures.lock().unwrap().is_empty());
    fixture.finish().await;
}

#[tokio::test]
async fn invalid_continuation_after_text_or_tool_output_is_never_replayed() {
    for business in [
        json!({"type":"response.output_text.delta","delta":"already generated"}),
        json!({"type":"response.output_item.added","output_index":0,"item":{"type":"function_call","call_id":"call-1","name":"run","arguments":"{}"}}),
    ] {
        let error = invalid_previous();
        let fixture = Fixture::start(
            Behavior::Continuation {
                error: error.clone(),
                delayed: false,
                business: Some(business.clone()),
                always: false,
            },
            policy(),
            false,
        )
        .await;
        fixture.request(root(), 1).await;
        let events = fixture.request(next(), 2).await;
        assert_eq!(events, vec![business, error]);
        assert_eq!(fixture.first.requests.lock().unwrap().len(), 2);
        assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
        fixture.finish().await;
    }
}

#[test]
fn continuation_error_matching_requires_an_exact_unexecuted_rejection() {
    assert!(continuation::rejection(&invalid_previous()));
    assert!(continuation::rejection(
        &json!({"type":"response.failed","response":{"output":[],"error":{"code":"previous_response_not_found"}}})
    ));
    for event in [
        json!({"type":"error","error":{"code":"invalid_value","message":"Invalid `previous_response_id`."}}),
        json!({"type":"error","error":{"message":"Invalid previous_response_id format elsewhere"}}),
        json!({"type":"response.failed","response":{"error":{"code":"previous_response_not_found"},"output":[{"type":"function_call","name":"run"}]}}),
        json!({"type":"response.output_text.delta","delta":"Invalid `previous_response_id`."}),
    ] {
        assert!(!continuation::rejection(&event), "{event}");
    }
}

#[tokio::test]
async fn invalid_continuation_recovery_preserves_history_for_the_following_turn() {
    let fixture = Fixture::start(
        Behavior::Continuation {
            error: invalid_previous(),
            delayed: false,
            business: None,
            always: false,
        },
        policy(),
        false,
    )
    .await;
    let mut socket = connect(&fixture).await;
    socket
        .send(ClientMessage::Text(root().to_string().into()))
        .await
        .unwrap();
    terminal(&mut socket).await;
    socket
        .send(ClientMessage::Text(next().to_string().into()))
        .await
        .unwrap();
    assert_eq!(
        terminal(&mut socket).await.last().unwrap()["response"]["id"],
        "recovered"
    );
    let mut following = next();
    following["previous_response_id"] = json!("recovered");
    following["input"][0]["content"] = json!("after recovery");
    socket
        .send(ClientMessage::Text(following.to_string().into()))
        .await
        .unwrap();
    assert_eq!(
        terminal(&mut socket).await.last().unwrap()["type"],
        "response.completed"
    );
    {
        let sent = fixture.first.requests.lock().unwrap();
        assert_eq!(sent.len(), 5);
        let replay = &sent[4].1;
        assert_eq!(replay["input"].as_array().unwrap().len(), 5);
        assert_eq!(replay["input"][0]["content"], "original context");
        assert_eq!(replay["input"][4]["content"], "after recovery");
        for name in ["session-id", "thread-id"] {
            assert_eq!(sent[0].0.get(name), sent[2].0.get(name), "{name}");
            assert_eq!(sent[0].0.get(name), sent[4].0.get(name), "{name}");
        }
    }
    let _ = socket.close(None).await;
    fixture.finish().await;
}

#[tokio::test]
async fn cancelled_continuation_does_not_start_recovery() {
    let mut fixture = Fixture::start(
        Behavior::Continuation {
            error: invalid_previous(),
            delayed: true,
            business: None,
            always: false,
        },
        policy(),
        false,
    )
    .await;
    let mut socket = connect(&fixture).await;
    socket
        .send(ClientMessage::Text(root().to_string().into()))
        .await
        .unwrap();
    terminal(&mut socket).await;
    socket
        .send(ClientMessage::Text(next().to_string().into()))
        .await
        .unwrap();
    let first = tokio::time::timeout(Duration::from_secs(2), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(matches!(first, ClientMessage::Text(ref text) if text.contains("response.created")));
    let _ = socket.close(None).await;
    fixture
        .handle
        .shutdown(Duration::from_secs(2))
        .await
        .unwrap();
    assert_eq!(fixture.first.requests.lock().unwrap().len(), 2);
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
    fixture.finish().await;
}

#[tokio::test]
async fn websocket_reasoning_tracks_each_turn_and_each_recovery_frame_without_payloads() {
    use crate::modules::codex_native_api::diagnostics::RecordedEffort;
    let fixture = Fixture::start(
        Behavior::Continuation {
            error: invalid_previous(),
            delayed: false,
            business: None,
            always: false,
        },
        policy(),
        false,
    )
    .await;
    let mut socket = connect(&fixture).await;
    let mut first = root();
    first["reasoning"] = json!({"effort": "max"});
    let mut second = next();
    second["reasoning"] = json!({"effort": "disabled"});
    for body in [first, second] {
        socket
            .send(ClientMessage::Text(body.to_string().into()))
            .await
            .unwrap();
        let events = terminal(&mut socket).await;
        assert_eq!(events.last().unwrap()["type"], "response.completed");
    }
    let _ = socket.close(None).await;
    {
        let sent = fixture.first.requests.lock().unwrap();
        let reports = fixture.host.reports.lock().unwrap();
        let first = reports.first().unwrap().diagnostics.as_ref().unwrap();
        assert_eq!(
            first.attempts[0].client_reasoning.unwrap().mode,
            RecordedEffort::Max
        );
        let report = reports.last().unwrap();
        assert_eq!(report.reasoning_effort.as_deref(), Some("disabled"));
        let last = report.diagnostics.as_ref().unwrap();
        assert!(last.payloads.is_empty());
        assert_eq!(last.attempts.len(), 2);
        assert_eq!(sent.len(), 3);
        for (attempt, (_, wire)) in last.attempts.iter().zip(&sent[1..]) {
            assert_eq!(
                attempt.client_reasoning.unwrap().mode,
                RecordedEffort::Disabled
            );
            assert_eq!(
                attempt.upstream_reasoning,
                Some(ReasoningSnapshot::capture(wire))
            );
            assert_eq!(wire["reasoning"]["effort"], "disabled");
        }
    }
    fixture.finish().await;
}

fn select_for_thread(fixture: &Fixture, thread: &str, account: &str) {
    let mut conn = rusqlite::Connection::open(fixture.path.join("identity.sqlite")).unwrap();
    crate::modules::codex_native_api::identity::thread_choice::set(
        &mut conn,
        "caller",
        thread,
        0,
        Some(account),
    )
    .unwrap()
    .unwrap();
}

#[tokio::test]
async fn websocket_compaction_model_changes_and_clears_on_the_same_connection() {
    let fixture = Fixture::start(
        Behavior::Continuation {
            error: invalid_previous(), delayed: false, business: None, always: false,
        },
        policy(),
        false,
    ).await;
    let mut socket = connect(&fixture).await;
    let thread = uuid::Uuid::new_v4().to_string();
    let main = "gpt-6.3-astra";
    for (setting, kind, expected) in [
        (None, "turn", main),
        (Some("gpt-6.1-terra"), "compaction", "gpt-6.1-terra"),
        (Some("gpt-6.1-terra"), "turn", main),
        (Some("gpt-6-luna"), "compaction", "gpt-6-luna"),
        (None, "compaction", main),
    ] {
        fixture.host.policy.lock().unwrap().compaction_model = setting.map(str::to_owned);
        let mut body = root();
        body["model"] = json!(main);
        body["client_metadata"] = json!({
            "x-codex-turn-metadata": json!({"thread_id": thread, "request_kind": kind}).to_string()
        });
        socket.send(ClientMessage::Text(body.to_string().into())).await.unwrap();
        let events = terminal(&mut socket).await;
        assert_eq!(events.last().unwrap()["type"], "response.completed", "{events:?}");
        assert_eq!(fixture.first.requests.lock().unwrap().last().unwrap().1["model"], expected);
    }
    assert_eq!(fixture.first.requests.lock().unwrap().len(), 5);
    drop(socket);
    fixture.finish().await;
}

#[tokio::test]
async fn websocket_local_compaction_inherits_only_this_threads_tools_on_fresh_and_reused_sockets() {
    for reconnect in [false, true] {
        let fixture = Fixture::start(
            Behavior::Continuation { error: invalid_previous(), delayed: false, business: None, always: false },
            policy(), false,
        ).await;
        let mut socket = connect(&fixture).await;
        let mut first = root();
        let thread = uuid::Uuid::new_v4().to_string();
        let metadata = |kind: &str| json!({
            "x-codex-turn-metadata":json!({"thread_id":thread,"request_kind":kind}).to_string()
        });
        first["client_metadata"] = metadata("turn");
        first["tools"] = json!([{"type":"function","name":"lookup","parameters":{"type":"object"}}]);
        socket.send(ClientMessage::Text(first.to_string().into())).await.unwrap();
        let events = terminal(&mut socket).await;
        assert_eq!(events.last().unwrap()["type"], "response.completed", "{events:?}");
        if reconnect {
            drop(socket);
            socket = connect(&fixture).await;
        }
        let mut compact = root();
        compact["input"] = json!([{"role":"user","content":"summary"}]);
        compact["client_metadata"] = metadata("compaction");
        socket.send(ClientMessage::Text(compact.to_string().into())).await.unwrap();
        let events = terminal(&mut socket).await;
        assert_eq!(events.last().unwrap()["type"], "response.completed", "{events:?}");
        {
            let requests = fixture.first.requests.lock().unwrap();
            assert_eq!(requests.len(), 2);
            assert_eq!(requests[1].1["tools"], requests[0].1["tools"]);
            assert_eq!(requests[1].1["tools"][0]["name"], "lookup");
            assert_eq!(requests[1].1["tool_choice"], "none");
        }
        drop(socket);
        fixture.finish().await;
    }
}

#[tokio::test]
async fn conversation_choice_after_prewarm_routes_the_first_user_message_to_the_selected_member() {
    let fixture = Fixture::start(
        Behavior::Continuation { error: invalid_previous(), delayed: false, business: None, always: false },
        policy(),
        false,
    ).await;
    let thread = uuid::Uuid::new_v4().to_string();
    let mut socket = connect(&fixture).await;
    let mut warm = request();
    warm["generate"] = json!(false);
    warm["client_metadata"] = json!({"session_id":thread,"thread_id":thread});
    socket.send(ClientMessage::Text(warm.to_string().into())).await.unwrap();
    let events = terminal(&mut socket).await;
    assert_eq!(events.last().unwrap()["type"], "response.completed", "{events:?}");
    select_for_thread(&fixture, &thread, "b");
    let mut first = root();
    first["client_metadata"] = warm["client_metadata"].clone();
    socket.send(ClientMessage::Text(first.to_string().into())).await.unwrap();
    let events = terminal(&mut socket).await;
    assert_eq!(events.last().unwrap()["type"], "response.completed", "{events:?}");
    assert!(fixture.first.requests.lock().unwrap().iter().all(|(_, body)| body["generate"] == false));
    assert_eq!(fixture.second.requests.lock().unwrap()[0].1["input"], first["input"]);
    drop(socket);
    fixture.finish().await;
}

#[tokio::test]
async fn conversation_choice_prediction_uses_source_without_falling_back_on_rate_limit() {
    let fixture = Fixture::start_with_second(Behavior::Success, Behavior::Handshake(429), policy(), false).await;
    let source = uuid::Uuid::new_v4().to_string();
    let fork = uuid::Uuid::new_v4().to_string();
    select_for_thread(&fixture, &source, "b");
    let mut body = root();
    body["client_metadata"] = json!({
        "session_id":source, "thread_id":fork,
        "x-codex-turn-metadata":json!({
            "session_id":source, "thread_id":fork, "turn_trigger":"composer_predictions",
            "prediction_source_thread_id":source, "prediction_source_turn_id":"turn",
        }).to_string()
    });
    let events = fixture.request(body, 1).await;
    assert_eq!(events[0]["status"], 429, "{events:?}");
    assert_eq!(fixture.first.attempts.load(Ordering::SeqCst), 0);
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 1);
    fixture.finish().await;
}

#[tokio::test]
async fn conversation_choice_keeps_websocket_on_selected_member_after_429() {
    let fixture = Fixture::start(Behavior::Handshake(429), policy(), false).await;
    let thread = uuid::Uuid::new_v4().to_string();
    select_for_thread(&fixture, &thread, "a");
    let mut body = root();
    body["client_metadata"] = json!({"session_id":thread,"thread_id":thread});
    let event = fixture.request(body, 1).await;
    assert_eq!(event[0]["type"], "error", "{event:?}");
    assert_eq!(event[0]["status"], 429);
    assert_eq!(fixture.first.attempts.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
    let host = fixture.host.clone();
    fixture.finish().await;
    assert!(host.reports.lock().unwrap().iter()
        .filter_map(|report| report.diagnostics.as_ref())
        .flat_map(|details| &details.attempts)
        .any(|attempt| attempt.quota_failover == Some(QuotaFailover::SelectedAccount)),
        "missing quota failover decision: SelectedAccount");
}

#[tokio::test]
async fn conversation_choice_next_websocket_turn_keeps_verified_context() {
    let fixture = Fixture::start(
        Behavior::Continuation {
            error: invalid_previous(),
            delayed: false,
            business: None,
            always: false,
        },
        ExecutionPolicy {
            account_switch_rebuild: true,
            ..policy()
        },
        false,
    )
    .await;
    let thread = uuid::Uuid::new_v4().to_string();
    let mut socket = connect(&fixture).await;
    for (index, mut body) in [root(), next()].into_iter().enumerate() {
        if index == 1 {
            select_for_thread(&fixture, &thread, "b");
        }
        body["client_metadata"] = json!({"session_id":thread,"thread_id":thread});
        socket
            .send(ClientMessage::Text(body.to_string().into()))
            .await
            .unwrap();
        let events = terminal(&mut socket).await;
        assert_eq!(
            events.last().unwrap()["type"],
            "response.completed",
            "turn {index} {events:?}"
        );
    }
    assert_eq!(fixture.first.requests.lock().unwrap().len(), 1);
    {
        let calls = fixture.second.requests.lock().unwrap();
        assert_eq!(calls.len(), 1);
        let body = &calls[0].1;
        assert!(body.get("previous_response_id").is_none(), "{body}");
        for text in ["original context", "previous answer", "next turn"] {
            assert!(body["input"].to_string().contains(text), "{body}");
        }
    }
    let _ = socket.close(None).await;
    fixture.finish().await;
}

#[tokio::test]
async fn regression_http_bridge_restores_tool_pair_before_new_socket() {
    for large in [false, true] {
        check_http_tool_bridge(large).await;
    }
}

async fn check_http_tool_bridge(large: bool) {
    let fixture = Fixture::start(Behavior::Continuation {
        error: invalid_previous(), delayed: false, business: None, always: false,
    }, ExecutionPolicy { total_timeout: Duration::from_secs(25), ..policy() }, false).await;
    fixture.host.passthrough.store(false, Ordering::Release);
    let mut socket = connect(&fixture).await;
    let input = if large { oversized_root() } else { root() };
    socket.send(ClientMessage::Text(input.to_string().into())).await.unwrap();
    let received = terminal_with_timeout(&mut socket, Duration::from_secs(25)).await;
    if large {
        let db = rusqlite::Connection::open(fixture.path.join("identity.sqlite")).unwrap();
        let count: i64 = db.query_row("SELECT COUNT(*) FROM native_rebuild_checkpoints_v1", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 0);
    }
    let response = &received.last().unwrap()["response"];
    assert_eq!(response["output"][0]["call_id"], "bridge-call", "{received:?}");
    fixture.host.passthrough.store(true, Ordering::Release);
    let mut turn = next();
    turn["previous_response_id"] = response["id"].clone();
    turn["input"] = json!([{"type":"function_call_output","call_id":"bridge-call","output":"42"}]);
    socket.send(ClientMessage::Text(turn.to_string().into())).await.unwrap();
    let events = terminal_with_timeout(&mut socket, Duration::from_secs(25)).await;
    assert_eq!(events.last().unwrap()["type"], "response.completed", "{events:?}");
    {
        let requests = fixture.first.requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        let replay = &requests[1].1;
        assert!(replay.get("previous_response_id").is_none());
        assert_eq!(replay["input"][0]["content"], input["input"][0]["content"]);
        assert_eq!(replay["input"][1]["call_id"], "bridge-call");
        assert_eq!(replay["input"][2]["output"], "42");
    }
    let _ = socket.close(None).await;
    fixture.finish().await;
}

#[tokio::test]
async fn http_bridge_unknown_parent_never_dispatches_orphan_tool_result() {
    let fixture = Fixture::start(Behavior::Continuation {
        error: invalid_previous(), delayed: false, business: None, always: false,
    }, ExecutionPolicy { account_switch_rebuild: false, ..policy() }, false).await;
    fixture.host.passthrough.store(false, Ordering::Release);
    let mut socket = connect(&fixture).await;
    socket.send(ClientMessage::Text(root().to_string().into())).await.unwrap();
    let events = terminal(&mut socket).await;
    assert_eq!(events.last().unwrap()["type"], "response.completed");
    fixture.host.passthrough.store(true, Ordering::Release);
    let mut turn = next();
    turn["previous_response_id"] = json!("unrelated");
    turn["input"] = json!([{"type":"function_call_output","call_id":"bridge-call","output":"42"}]);
    socket.send(ClientMessage::Text(turn.to_string().into())).await.unwrap();
    let errors = terminal(&mut socket).await;
    assert_eq!(errors.last().unwrap()["type"], "error", "{errors:?}");
    assert_eq!(fixture.first.requests.lock().unwrap().len(), 1);
    assert!(fixture.second.requests.lock().unwrap().is_empty());
    let _ = socket.close(None).await;
    fixture.finish().await;
}

pub(super) async fn serve_routing_hint_tool(
    state: &Upstream,
    headers: &HeaderMap,
    socket: &mut axum::extract::ws::WebSocket,
    mut body: Value,
    allow_initial_previous: bool,
) {
    let mut local_ids = Vec::<String>::new();
    let mut turn_seq = 0usize;
    loop {
        turn_seq += 1;
        let previous = body
            .get("previous_response_id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty());
        let event = if let Some(prev) = previous {
            let accepted = local_ids.iter().any(|id| id == prev)
                || (allow_initial_previous && turn_seq == 1 && local_ids.is_empty());
            if !accepted {
                invalid_previous()
            } else {
                let id = format!("tool-turn-{turn_seq}");
                local_ids.push(id.clone());
                json!({
                    "type": "response.completed",
                    "response": {
                        "id": id,
                        "status": "completed",
                        "output": [{
                            "type": "function_call",
                            "call_id": "tool-1",
                            "name": "exec",
                            "arguments": "{\"cmd\":\"echo ok\"}"
                        }]
                    }
                })
            }
        } else {
            let has_tool_output = body
                .get("input")
                .and_then(Value::as_array)
                .is_some_and(|items| {
                    items
                        .iter()
                        .any(|item| item["type"] == "function_call_output")
                });
            if has_tool_output {
                let id = "tool-completed".to_string();
                local_ids.push(id.clone());
                json!({
                    "type": "response.completed",
                    "response": {
                        "id": id,
                        "status": "completed",
                        "output": [{
                            "type": "message",
                            "role": "assistant",
                            "content": [{"type": "output_text", "text": "tool finished"}]
                        }]
                    }
                })
            } else {
                let id = "tool-turn-1".to_string();
                local_ids.push(id.clone());
                json!({
                    "type": "response.completed",
                    "response": {
                        "id": id,
                        "status": "completed",
                        "output": [{
                            "type": "function_call",
                            "call_id": "tool-1",
                            "name": "exec",
                            "arguments": "{\"cmd\":\"echo ok\"}"
                        }]
                    }
                })
            }
        };
        if socket
            .send(Message::Text(event.to_string().into()))
            .await
            .is_err()
        {
            return;
        }
        loop {
            match socket.recv().await {
                Some(Ok(Message::Text(text))) => {
                    body = serde_json::from_str(text.as_str()).unwrap();
                    state
                        .requests
                        .lock()
                        .unwrap()
                        .push((headers.clone(), body.clone()));
                    break;
                }
                Some(Ok(Message::Ping(data))) => {
                    let _ = socket.send(Message::Pong(data)).await;
                }
                Some(Ok(Message::Pong(_))) => {}
                _ => return,
            }
        }
    }
}

#[tokio::test]
async fn routing_hint_change_restores_tool_pair_before_new_socket() {
    for large in [false, true] {
        let fixture = Fixture::start(
            Behavior::RoutingHintToolContinuation {
                allow_initial_previous: false,
            },
            ExecutionPolicy {
                total_timeout: Duration::from_secs(25),
                ..policy()
            },
            false,
        )
        .await;
        let mut socket = connect(&fixture).await;
        let mut turn1 = if large { oversized_root() } else { root() };
        turn1["service_tier"] = json!("priority");
        turn1["tools"] = json!([{"type":"function","name":"exec","parameters":{"type":"object","properties":{}}}]);
        socket
            .send(ClientMessage::Text(turn1.to_string().into()))
            .await
            .unwrap();
        let events1 = terminal_with_timeout(&mut socket, Duration::from_secs(25)).await;
        let response1 = &events1.last().unwrap()["response"];
        assert_eq!(response1["id"], "tool-turn-1", "{events1:?}");
        if large {
            let db = rusqlite::Connection::open(fixture.path.join("identity.sqlite")).unwrap();
            let count: i64 = db
                .query_row("SELECT COUNT(*) FROM native_rebuild_checkpoints_v1", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(count, 0, "large fixture must rely on socket-local history");
        }

        // Turn 2 returns tool result on the same account, but drops service_tier
        // so x-codex-routing-hint changes and forces a fresh upstream WebSocket.
        let mut turn2 = next();
        turn2["previous_response_id"] = response1["id"].clone();
        turn2["input"] =
            json!([{"type":"function_call_output","call_id":"tool-1","output":"ok"}]);
        socket
            .send(ClientMessage::Text(turn2.to_string().into()))
            .await
            .unwrap();
        let events2 = terminal_with_timeout(&mut socket, Duration::from_secs(25)).await;
        assert_eq!(
            events2.last().unwrap()["response"]["id"],
            "tool-completed",
            "large={large} {events2:?}"
        );
        assert!(
            !events2.iter().any(|event| event["type"] == "error"),
            "large={large} {events2:?}"
        );

        {
            let requests = fixture.first.requests.lock().unwrap();
            assert_eq!(
                requests.len(),
                2,
                "gateway must expand before opening the new socket rather than sending an orphan previous_response_id"
            );
            let handshakes = fixture.first.handshakes.lock().unwrap();
            assert_eq!(handshakes.len(), 2);
            assert_eq!(
                handshakes[0]
                    .get("x-codex-routing-hint")
                    .and_then(|v| v.to_str().ok()),
                Some("model=model;tier=priority")
            );
            assert_eq!(
                handshakes[1]
                    .get("x-codex-routing-hint")
                    .and_then(|v| v.to_str().ok()),
                Some("model=model")
            );
            let replay = &requests[1].1;
            assert!(replay.get("previous_response_id").is_none(), "{replay}");
            assert_eq!(replay["instructions"], turn1["instructions"]);
            assert_eq!(replay["tools"], turn1["tools"]);
            let input = replay["input"].as_array().unwrap();
            assert_eq!(input.len(), 3, "{input:?}");
            assert_eq!(input[0]["content"], turn1["input"][0]["content"]);
            assert_eq!(input[1]["type"], "function_call");
            assert_eq!(input[1]["call_id"], "tool-1");
            assert_eq!(input[2]["type"], "function_call_output");
            assert_eq!(input[2]["call_id"], "tool-1");
            assert_eq!(input[2]["output"], "ok");
        }
        assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
        let _ = socket.close(None).await;
        fixture.finish().await;
    }
}

#[tokio::test]
async fn routing_hint_change_with_missing_history_requests_full_context_without_upstream_send() {
    let fixture = Fixture::start(
        Behavior::RoutingHintToolContinuation {
            allow_initial_previous: true,
        },
        policy(),
        false,
    )
    .await;

    // Seed a parent turn on connection 1, then remove its SQLite checkpoint so
    // connection 2 starts from an incomplete delta chain.
    let mut first = connect(&fixture).await;
    let mut seed = root();
    seed["service_tier"] = json!("priority");
    first
        .send(ClientMessage::Text(seed.to_string().into()))
        .await
        .unwrap();
    let seed_events = terminal(&mut first).await;
    let seed_id = seed_events.last().unwrap()["response"]["id"].clone();
    let _ = first.close(None).await;
    {
        let db = rusqlite::Connection::open(fixture.path.join("identity.sqlite")).unwrap();
        db.execute("DELETE FROM native_rebuild_checkpoints_v1", [])
            .unwrap();
    }

    // Connection 2 sends a delta referencing the deleted checkpoint, receives a
    // tool call, then changes service_tier on the tool result turn.
    let mut socket = connect(&fixture).await;
    let mut turn2 = next();
    turn2["previous_response_id"] = seed_id;
    turn2["service_tier"] = json!("priority");
    socket
        .send(ClientMessage::Text(turn2.to_string().into()))
        .await
        .unwrap();
    let events2 = terminal(&mut socket).await;
    let tool_turn_id = events2.last().unwrap()["response"]["id"].clone();
    assert_eq!(tool_turn_id, "tool-turn-1", "{events2:?}");
    let requests_before = fixture.first.requests.lock().unwrap().len();

    let mut turn3 = next();
    turn3["event_id"] = json!("evt-tool-result");
    turn3["previous_response_id"] = tool_turn_id;
    turn3["input"] = json!([{"type":"function_call_output","call_id":"tool-1","output":"ok"}]);
    socket
        .send(ClientMessage::Text(turn3.to_string().into()))
        .await
        .unwrap();
    let errors = terminal(&mut socket).await;
    let err = errors.last().unwrap();
    assert_eq!(err["type"], "error", "{errors:?}");
    assert_eq!(err["status"], 400, "{errors:?}");
    assert_eq!(err["event_id"], "evt-tool-result", "{errors:?}");
    assert_eq!(
        err["error"]["code"], "previous_response_not_found",
        "{errors:?}"
    );
    assert_eq!(err["error"]["full_context_required"], true, "{errors:?}");
    assert_eq!(
        fixture.first.requests.lock().unwrap().len(),
        requests_before,
        "must not dispatch orphan previous_response_id to a new upstream socket"
    );

    // The downstream WebSocket stays open and accepts a complete resend.
    let mut full = root();
    full["input"].as_array_mut().unwrap().extend([
        json!({"type":"function_call","call_id":"tool-1","name":"exec","arguments":"{\"cmd\":\"echo ok\"}"}),
        json!({"type":"function_call_output","call_id":"tool-1","output":"ok"}),
    ]);
    socket
        .send(ClientMessage::Text(full.to_string().into()))
        .await
        .unwrap();
    let recovered = terminal(&mut socket).await;
    assert_eq!(
        recovered.last().unwrap()["response"]["id"],
        "tool-completed",
        "{recovered:?}"
    );
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
    let _ = socket.close(None).await;
    fixture.finish().await;
}

#[tokio::test]
async fn reused_socket_large_history_invalid_previous_recovers_from_socket_history() {
    let fixture = Fixture::start(
        Behavior::Continuation {
            error: invalid_previous(),
            delayed: false,
            business: None,
            always: false,
        },
        ExecutionPolicy {
            total_timeout: Duration::from_secs(25),
            ..policy()
        },
        false,
    )
    .await;
    let (mut socket, initial) = prime_large_connection(&fixture).await;
    socket
        .send(ClientMessage::Text(next().to_string().into()))
        .await
        .unwrap();
    let events = terminal_with_timeout(&mut socket, Duration::from_secs(25)).await;
    assert_eq!(
        events.last().unwrap()["response"]["id"],
        "recovered",
        "{events:?}"
    );
    assert!(!events.iter().any(|event| event["type"] == "error"));
    {
        let sent = fixture.first.requests.lock().unwrap();
        assert_eq!(sent.len(), 3);
        let replay = &sent[2].1;
        assert!(replay.get("previous_response_id").is_none());
        assert_eq!(replay["instructions"], initial["instructions"]);
        assert_eq!(replay["tools"], initial["tools"]);
        assert_eq!(replay["input"][0]["content"], initial["input"][0]["content"]);
        assert_eq!(replay["input"][2]["content"], "next turn");
    }
    assert_eq!(fixture.second.attempts.load(Ordering::SeqCst), 0);
    let _ = socket.close(None).await;
    fixture.finish().await;
}

#[tokio::test]
async fn unrecoverable_new_socket_rejection_does_not_duplicate_continuation_attempt() {
    let error = invalid_previous();
    let fixture = Fixture::start(
        Behavior::Continuation {
            error: error.clone(),
            delayed: false,
            business: None,
            always: false,
        },
        policy(),
        false,
    )
    .await;
    fixture.request(root(), 1).await;
    {
        let db = rusqlite::Connection::open(fixture.path.join("identity.sqlite")).unwrap();
        db.execute(
            "DELETE FROM native_rebuild_checkpoints_v1 WHERE response='completed'",
            [],
        )
        .unwrap();
    }
    let events = fixture.request(next(), 1).await;
    assert_eq!(events[0], error);
    assert_eq!(fixture.first.requests.lock().unwrap().len(), 2);
    {
        let reports = fixture.host.reports.lock().unwrap();
        let report = reports.last().unwrap();
        let diagnostics = report.diagnostics.as_ref().unwrap();
        assert_eq!(
            diagnostics.attempts.len(),
            1,
            "new_socket rejection must not be re-evaluated as a reused_socket attempt"
        );
    }
    fixture.finish().await;
}

#[tokio::test]
async fn completed_plugin_history_survives_a_switch_without_running_tools_again() {
    for manual in [true, false] {
        let fixture = Fixture::start(
            Behavior::Continuation { error: exhausted(60), delayed: false, business: None, always: false },
            ExecutionPolicy { account_switch_rebuild: true, ..policy() }, false,
        ).await;
        let thread = uuid::Uuid::new_v4().to_string();
        let mut socket = connect(&fixture).await;
        let mut initial = root();
        let completed = json!({
            "type":"mcp_call","id":"mcp_history","server_label":"design",
            "name":"read_node","arguments":"{\"node\":\"fixture\"}",
            "status":"completed","output":"design result","error":null
        });
        initial["input"].as_array_mut().unwrap().extend([
            json!({"type":"mcp_list_tools","id":"mcpl_history","server_label":"design",
                   "tools":[{"name":"read_node","input_schema":{"type":"object",
                        "properties":{"file_id":{"type":"string"}}}}]}),
            completed.clone(),
        ]);
        for (i, mut body) in [initial, next()].into_iter().enumerate() {
            if i == 1 && manual {
                select_for_thread(&fixture, &thread, "b");
            }
            body["client_metadata"] = json!({"session_id":thread,"thread_id":thread});
            socket.send(ClientMessage::Text(body.to_string().into())).await.unwrap();
            let events = terminal(&mut socket).await;
            assert_eq!(events.last().unwrap()["type"], "response.completed", "manual={manual} turn={i} {events:?}");
        }
        {
            let sent = fixture.second.requests.lock().unwrap();
            assert_eq!(sent.len(), 1);
            let body = &sent[0].1;
            assert!(body.get("previous_response_id").is_none());
            assert_eq!(body["input"].as_array().unwrap().iter().filter(|item| item["type"] == "mcp_call").count(), 1);
            assert!(body["input"].to_string().contains("design result"));
        }
        let _ = socket.close(None).await;
        fixture.finish().await;
    }
}
