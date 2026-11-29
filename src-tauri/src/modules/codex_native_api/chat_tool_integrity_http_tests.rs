//! Exercise tool sealing through real loopback HTTP and downstream WS delivery.
use super::*;
use axum::response::IntoResponse;

#[derive(Clone, Copy, Debug)]
enum Delivery {
    Json,
    Sse,
    WebSocket,
}

#[tokio::test]
async fn gemini_thought_signature_restores_full_codex_replay_after_restart() {
    for streamed in [false, true] {
        let captured = Arc::new(Mutex::new(Vec::<Value>::new()));
        let app = Router::new().route("/v1/chat/completions", post({
            let captured = captured.clone();
            move |axum::Json(body): axum::Json<Value>| {
                let captured = captured.clone();
                async move {
                    let id = uuid::Uuid::now_v7().to_string();
                    let tool = json!({"id":"call-search","type":"function",
                        "function":{"name":"lookup","arguments":"{}"},
                        "extra_content":{"google":{"thought_signature":"opaque-signed-call"}}});
                    if body["messages"].as_array().unwrap().iter().any(|message| message["role"] == "tool") {
                        captured.lock().unwrap().push(body);
                        return axum::Json(json!({"id":id,"choices":[{
                            "message":{"role":"assistant","content":"done"},"finish_reason":"stop"}]})).into_response();
                    }
                    if body["stream"] == true {
                        let mut tool = tool;
                        tool["index"] = json!(0);
                        let event = json!({"id":id,"choices":[{"index":0,
                            "delta":{"tool_calls":[tool]},"finish_reason":"tool_calls"}]});
                        ([("content-type","text/event-stream")], format!("data: {event}\n\ndata: [DONE]\n\n")).into_response()
                    } else {
                        axum::Json(json!({"id":id,"choices":[{
                            "message":{"role":"assistant","tool_calls":[tool]},"finish_reason":"tool_calls"}]})).into_response()
                    }
                }
            }
        }));
        let (mut handle, host, task, dir) = fixture(app, WireApi::Chat, false, native::Options::default()).await;
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let send_body = |addr, session, body: Value| client.post(format!("http://{addr}/v1/responses"))
            .bearer_auth("key").header("session_id", session).json(&body).send();
        let initial = json!({"model":"m","stream":streamed,"input":[{"role":"user","content":"look up"}],
            "tools":[{"type":"function","name":"lookup","parameters":{"type":"object"}}]});
        let response = send_body(handle.addr, "signed-thread", initial.clone()).await.unwrap();
        let response = response.error_for_status().unwrap();
        let response = if streamed {
            response.text().await.unwrap().lines().filter_map(|line| line.strip_prefix("data: "))
                .filter_map(|line| serde_json::from_str::<Value>(line).ok())
                .find(|event| event["type"] == "response.completed").unwrap()["response"].clone()
        } else { response.json::<Value>().await.unwrap() };
        let returned = &response["output"][0];
        assert_eq!(returned["extra_content"]["google"]["thought_signature"], "opaque-signed-call");
        // Match the fields serialized by the official Codex FunctionCall type.
        let mut call = json!({"type":"function_call","call_id":returned["call_id"],
            "name":returned["name"],"arguments":returned["arguments"]});
        let result = json!({"type":"function_call_output","call_id":returned["call_id"],"output":"found"});
        let mut replay = initial;
        replay["stream"] = json!(false);
        replay["input"].as_array_mut().unwrap().extend([call.clone(), result]);
        handle.shutdown(Duration::from_secs(2)).await.unwrap();
        let mut handle = native::start("127.0.0.1:0".parse().unwrap(), host, dir.path().join("identity.sqlite"), native::Options::default()).await.unwrap();
        for session in ["signed-thread", "another-thread"] {
            send_body(handle.addr, session, replay.clone()).await.unwrap().error_for_status().unwrap();
        }
        call["arguments"] = json!(r#"{"query":"changed"}"#);
        replay["input"][1] = call;
        send_body(handle.addr, "signed-thread", replay).await.unwrap().error_for_status().unwrap();
        let signature = |body: &Value| body["messages"][1]["tool_calls"][0]["extra_content"]["google"]["thought_signature"].clone();
        let result = captured.lock().unwrap().iter().map(signature).collect::<Vec<_>>();
        assert_eq!(result, vec![json!("opaque-signed-call"), Value::Null, Value::Null]);
        handle.shutdown(Duration::from_secs(2)).await.unwrap();
        task.abort();
    }
}

#[tokio::test]
async fn chat_collaboration_plaintext_markers_reach_clients_before_identity_persistence() {
    for delivery in [Delivery::Json, Delivery::Sse, Delivery::WebSocket] {
        for name in ["spawn_agent", "send_message", "followup_task"] {
            let app = Router::new().route(
                "/v1/chat/completions",
                post(move || async move {
                    let chunk = json!({"id":"parent","choices":[{"index":0,"delta":{"tool_calls":[{
                        "index":0,"id":"call-plain","type":"function","function":{
                        "name":format!("collaboration__{name}"),"arguments":"{\"message\":\"Please inspect the code\"}"}}]},
                        "finish_reason":"tool_calls"}]});
                    ([("content-type", "text/event-stream")], format!("data: {chunk}\n\ndata: [DONE]\n\n"))
                }),
            );
            let (mut handle, host, task, dir) =
                fixture(app, WireApi::Chat, false, native::Options::default()).await;
            let body = json!({"model":"m","stream":!matches!(delivery,Delivery::Json),
                "client_metadata":{"session_id":"parent","thread_id":"parent"},
                "input":[{"role":"user","content":"delegate"}],"tools":[{
                    "type":"namespace","name":"collaboration","tools":[{
                    "type":"function","name":name,"parameters":{"type":"object",
                    "properties":{"message":{"type":"string","encrypted":true}}}}]}]});
            let response = if matches!(delivery, Delivery::WebSocket) {
                let mut ws = socket(&handle).await;
                let mut body = body;
                body["type"] = json!("response.create");
                send(&mut ws, body).await;
                let event = terminal(&mut ws).await;
                assert_eq!(event["type"], "response.completed", "{event}");
                event["response"].clone()
            } else {
                let result = reqwest::Client::builder()
                    .no_proxy()
                    .build()
                    .unwrap()
                    .post(format!("http://{}/v1/responses", handle.addr))
                    .bearer_auth("key")
                    .json(&body)
                    .send()
                    .await
                    .unwrap();
                assert!(result.status().is_success(), "{delivery:?}: {name}");
                if matches!(delivery, Delivery::Json) {
                    result.json::<Value>().await.unwrap()
                } else {
                    result
                        .text()
                        .await
                        .unwrap()
                        .lines()
                        .filter_map(|line| line.strip_prefix("data: "))
                        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
                        .find(|event| event["type"] == "response.completed")
                        .unwrap()["response"]
                        .clone()
                }
            };
            assert_eq!(response["output"][0]["encrypted_function_args"], json!([]));
            assert_eq!(response["output"][0]["namespace"], "collaboration");
            assert_eq!(response["output"][0]["name"], name);
            reports(&host, 1).await;
            assert!(host.reports.lock().unwrap()[0].success);
            let connection =
                rusqlite::Connection::open(dir.path().join("identity.sqlite")).unwrap();
            let encrypted: i64 = connection
                .query_row(
                    "SELECT COUNT(*) FROM native_opaque_v1 WHERE kind='encrypted'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(
                encrypted, 0,
                "Plaintext must not acquire ciphertext ownership: {delivery:?} {name}"
            );
            handle.shutdown(Duration::from_secs(2)).await.unwrap();
            task.abort();
        }
    }
}

#[tokio::test]
async fn truncated_chat_function_arguments_never_create_a_client_success_or_checkpoint() {
    for delivery in [Delivery::Json, Delivery::Sse, Delivery::WebSocket] {
        for done in [false, true] {
            let app = Router::new().route("/v1/chat/completions", post(move || async move {
                let event = json!({"id":"truncated","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"broken-call","type":"function","function":{"name":"lookup","arguments":"{\"x\":"}}]},"finish_reason":"tool_calls"}]});
                let body = format!("data: {event}\n\n{}",if done {"data: [DONE]\n\n"} else {""});
                ([("content-type","text/event-stream")],body)
            }));
            let (mut handle, host, task, dir) =
                fixture(app, WireApi::Chat, false, native::Options::default()).await;
            let request = json!({"model":"m","stream":!matches!(delivery,Delivery::Json),"input":[{"role":"user","content":"use lookup"}],"tools":[{"type":"function","name":"lookup","parameters":{"type":"object"}}]});
            let events: Vec<Value> = if matches!(delivery, Delivery::WebSocket) {
                let mut ws = socket(&handle).await;
                let mut create = request.clone();
                create["type"] = json!("response.create");
                send(&mut ws, create).await;
                let mut events = vec![];
                tokio::time::timeout(Duration::from_secs(5), async {
                    loop {
                        match ws.next().await.unwrap().unwrap() {
                            Message::Text(text) => {
                                let event: Value = serde_json::from_str(&text).unwrap();
                                let failed = matches!(
                                    event["type"].as_str(),
                                    Some("error" | "response.failed" | "response.incomplete")
                                );
                                events.push(event);
                                if failed {
                                    break;
                                }
                            }
                            Message::Ping(value) => ws.send(Message::Pong(value)).await.unwrap(),
                            _ => {}
                        }
                    }
                })
                .await
                .unwrap();
                events
            } else {
                let response = reqwest::Client::builder()
                    .no_proxy()
                    .build()
                    .unwrap()
                    .post(format!("http://{}/v1/responses", handle.addr))
                    .bearer_auth("key")
                    .json(&request)
                    .send()
                    .await
                    .unwrap();
                if matches!(delivery, Delivery::Json) {
                    assert!(!response.status().is_success(), "{delivery:?} done={done}");
                    vec![response.json().await.unwrap()]
                } else {
                    let text = response
                        .text()
                        .await
                        .expect("truncated tools need a readable failure");
                    text.lines()
                        .filter_map(|line| line.strip_prefix("data: "))
                        .filter_map(|line| serde_json::from_str(line).ok())
                        .collect()
                }
            };
            assert!(!events.is_empty(), "{delivery:?} done={done}");
            assert!(
                events
                    .iter()
                    .all(|event| event["type"] != "response.completed"
                        && event["type"] != "response.function_call_arguments.done"
                        && event["type"] != "response.output_item.done"),
                "{delivery:?} done={done}: {events:?}"
            );
            let last = events.last().unwrap();
            assert!(
                last.get("error").is_some() || last.pointer("/response/error").is_some(),
                "{last}"
            );
            reports(&host, 1).await;
            assert!(!host.reports.lock().unwrap()[0].success);
            let connection =
                rusqlite::Connection::open(dir.path().join("identity.sqlite")).unwrap();
            for query in [
                "SELECT COUNT(*) FROM native_opaque_v1 WHERE kind='response'",
                "SELECT COUNT(*) FROM native_rebuild_checkpoints_v1",
                "SELECT COUNT(*) FROM native_rebuild_portable_v1",
            ] {
                let count: i64 = connection.query_row(query, [], |row| row.get(0)).unwrap();
                assert_eq!(count, 0, "{delivery:?} done={done}: {query}");
            }
            handle.shutdown(Duration::from_secs(2)).await.unwrap();
            task.abort();
        }
    }
}
