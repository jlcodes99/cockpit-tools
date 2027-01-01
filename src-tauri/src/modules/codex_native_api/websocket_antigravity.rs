use super::{
    error_event, history, next_create, protocol, send_error, timed, while_connected, AppState,
    Caller, ClientHeartbeat, Deadline, ExecutionPolicy, HeaderMap, Message, RequestTracker,
    ServiceError, Value, WebSocket,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use std::{collections::VecDeque, sync::Arc};

// After a model switch Codex sends additional_tools in the full history, then
// only the new input on each response.create. Keep the declarations on that
// exact continuation. The normal ACP promotion and member filters still apply.
fn inherit_tool_declarations(
    headers: &HeaderMap,
    previous: &Value,
    body: &mut Value,
    completed: &str,
) {
    if body["previous_response_id"].as_str() != Some(completed)
        || !super::super::antigravity_acp::is_model(body)
        || body["model"] != previous["model"]
    {
        return;
    }
    let mut declarations = previous["input"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| super::super::workbuddy_delegate_protocol::additional_tools(item))
        .peekable();
    if declarations.peek().is_none()
        || !body["tools"]
            .as_array()
            .is_some_and(|tools| !tools.is_empty())
        || body["tools"] != previous["tools"]
    {
        return;
    }
    let (Ok((prior, _)), Ok((current, _))) = (
        super::super::identity::acp_ids(headers, previous),
        super::super::identity::acp_ids(headers, body),
    ) else {
        return;
    };
    if prior != current {
        return;
    }
    let Some(input) = body["input"].as_array_mut() else {
        return;
    };
    if input.iter().any(|item| item["type"] == "additional_tools") {
        return;
    }
    // Do not copy old messages, identifiers or receipts. Keep the current
    // instruction last for summary detection and queued tool follow-ups.
    input.splice(
        ..0,
        declarations.map(|item| json!({"type":"additional_tools","tools":item["tools"]})),
    );
}

#[test]
fn antigravity_acp_only_carries_declarations_on_the_matching_response_and_thread() {
    let headers = HeaderMap::new();
    let base = json!([{"type":"function","name":"exec_command"}]);
    let extra = json!([{"type":"function","name":"inspect"}]);
    let mut previous = json!({
        "model":"antigravity/fixture-model", "tools":base,
        "client_metadata":{"thread_id":"first","turn_id":"one"},
        "input":[
            {"type":"additional_tools","id":"old","role":"developer","tools":extra},
            {"type":"function_call_output","call_id":"finished","output":"done"},
            {"role":"user","content":"old question"}
        ]
    });
    let question = json!({"role":"user","content":"current question"});
    let delta = json!({
        "model":previous["model"], "tools":base, "previous_response_id":"resp_wb_current",
        "client_metadata":{"thread_id":"first","turn_id":"two"}, "input":[question]
    });
    let mut continued = delta.clone();
    inherit_tool_declarations(&headers, &previous, &mut continued, "resp_wb_current");
    assert_eq!(
        continued["input"],
        json!([{"type":"additional_tools","tools":extra}, question])
    );
    for (field, change) in [
        ("previous_response_id", json!("resp_wb_stale")),
        ("client_metadata", json!({"thread_id":"other"})),
        ("model", json!("antigravity/fixture-second")),
        ("tools", json!([{"type":"function","name":"other"}])),
        ("tools", json!([])),
        (
            "input",
            json!([{"type":"additional_tools","tools":[]},question]),
        ),
    ] {
        let mut request = delta.clone();
        request[field] = change;
        let original = request.clone();
        inherit_tool_declarations(&headers, &previous, &mut request, "resp_wb_current");
        assert_eq!(request, original, "{field}");
    }
    previous["input"][0]["call_id"] = json!("unresolved");
    let mut request = delta.clone();
    inherit_tool_declarations(&headers, &previous, &mut request, "resp_wb_current");
    assert_eq!(request, delta);
}

pub(super) async fn run(
    state: &Arc<AppState>,
    caller: Caller,
    headers: &HeaderMap,
    socket: &mut WebSocket,
    tracker: RequestTracker,
    policy: &ExecutionPolicy,
    first: Value,
    size: super::super::diagnostics::RequestSize,
    mut pending: VecDeque<String>,
) {
    let peer = tracker.peer_ip();
    let mut tracker = Some(tracker);
    let mut heartbeat = ClientHeartbeat::new(policy.websocket_heartbeat);
    let mut history = history::History::default();
    let mut previous = None;
    let mut last_response = None;
    let mut previous_completed = false;
    let mut headers = headers.clone();
    // A new socket can continue an HTTP request by response ID alone.
    // A generated thread would hide its original response-to-thread lookup.
    if !first["previous_response_id"].is_string()
        && matches!(super::super::identity::acp_ids(&headers, &first), Ok((None, _))) {
        let thread = uuid::Uuid::new_v4()
            .to_string()
            .parse()
            .expect("UUID is a valid header value");
        headers.insert("thread-id", thread);
    }
    let mut next = Some((first, size));
    loop {
        let incoming = if let Some(first) = next.take() {
            Ok(first)
        } else if let Some(text) = pending.pop_front() {
            super::super::request_body::websocket_json_measured(state, text.into())
                .await
                .and_then(|(body, size)| {
                    protocol::normalize_create(body, previous.as_ref(), last_response.as_deref())
                        .map(|body| (body, size))
                })
        } else {
            next_create(state, socket, previous.as_ref(), last_response.as_deref()).await
        };
        let (mut body, size) = match incoming
            .and_then(|(body, size)| history.resolve_prewarm(body).map(|body| (body, size)))
        {
            Ok(values) => values,
            Err(error) => {
                if !matches!(error.code, "websocket_idle_closed" | "service_stopping") {
                    send_error(state, socket, &error).await;
                }
                return;
            }
        };
        if !super::super::antigravity_acp::is_model(&body)
            && !super::super::workbuddy_delegate::is_workbuddy_model(&body) {
            let error = ServiceError::new(
                409,
                "acp_session_model_changed",
                "Open a new Responses connection to select another provider",
            );
            send_error(state, socket, &error).await;
            return;
        }
        let mut current = match tracker.take().map(Ok).unwrap_or_else(|| state.begin()) {
            Ok(tracker) => tracker,
            Err(error) => {
                send_error(state, socket, &error).await;
                return;
            }
        };
        current.set_peer(peer);
        let capture = tokio::time::timeout(
            state.options.request_timeout,
            state.host.payload_logging_enabled(),
        )
        .await
        .unwrap_or(false);
        current.context("GET", "/v1/responses", &headers, capture);
        current.request_size(size);
        current.authorized(&caller, body["model"].as_str().unwrap_or_default());
        if body["generate"] == false {
            let events = history.prewarm(&body);
            for event in events {
                if timed(state, socket.send(Message::Text(event.to_string().into())))
                    .await
                    .is_err()
                {
                    return;
                }
            }
            current.complete_local().await;
            previous = Some(body);
            previous_completed = false;
            continue;
        }
        if let Err(error) = current
            .admit(&caller)
            .await
            .and_then(|()| current.start_turn())
        {
            current.fail(&error).await;
            send_error(state, socket, &error).await;
            return;
        }
        current.start_response_clock();
        if previous_completed {
            if let (Some(prior), Some(id)) = (&previous, last_response.as_deref()) {
                inherit_tool_declarations(&headers, prior, &mut body, id);
            }
        }
        previous_completed = false;
        previous = Some(body.clone());
        body["stream"] = Value::Bool(true);
        let input = super::super::http::Input {
            tracker: current,
            caller: caller.clone(),
            headers: headers.clone(),
            body,
            raw_chat: None,
        };
        let mut stream = match while_connected(
            state,
            socket,
            &mut pending,
            &mut heartbeat,
            Deadline::NONE,
            None,
            super::super::http::dispatch(state.clone(), input, false),
        )
        .await
        {
            Ok(response) => response.into_body().into_data_stream(),
            Err(error) => {
                if !matches!(error.code, "client_disconnected" | "service_stopping") {
                    send_error(state, socket, &error).await;
                }
                return;
            }
        };
        let mut decoder =
            super::super::events::SseDecoder::without_output_repair(state.options.max_event_bytes);
        let mut active_response = None;
        let mut sequence = 0;
        loop {
            let next = while_connected(
                state,
                socket,
                &mut pending,
                &mut heartbeat,
                Deadline::NONE,
                active_response.as_deref(),
                async { Ok(stream.next().await) },
            )
            .await;
            let (events, done) = match next {
                Ok(Some(Ok(bytes))) => (decoder.push(&bytes), false),
                Ok(None) => (decoder.finish(), true),
                Err(error) if error.code == "client_interrupted" => {
                    // Dropping the body cancels the ACP prompt and releases its
                    // thread gate. Only completed replies can anchor an append.
                    drop(stream);
                    let interrupted = serde_json::json!({
                        "type":"response.incomplete", "sequence_number":sequence,
                        "response":{"id":active_response,"status":"incomplete",
                            "incomplete_details":{"reason":"interrupted"},"output":[]}
                    });
                    if timed(state, socket.send(Message::Text(interrupted.to_string().into())))
                        .await.is_err()
                    {
                        return;
                    }
                    break;
                }
                Ok(Some(Err(_))) => (
                    Err(ServiceError::new(
                        502,
                        "acp_response_invalid",
                        "Unable to read ACP response events",
                    )),
                    true,
                ),
                Err(error) => (Err(error), true),
            };
            let events = match events {
                Ok(events) => events,
                Err(error) => {
                    if !matches!(error.code, "client_disconnected" | "service_stopping") {
                        let _ = timed(
                            state,
                            socket.send(Message::Text(error_event(&error).to_string().into())),
                        )
                        .await;
                    }
                    return;
                }
            };
            for event in events {
                if event["type"] == "response.created" {
                    active_response = event["response"]["id"].as_str().map(str::to_owned);
                } else if let Some(kind) = super::super::events::response_terminal_kind(&event) {
                    active_response = None;
                    if kind == "response.completed" {
                        last_response = event["response"]["id"].as_str().map(str::to_owned);
                        previous_completed = true;
                    }
                }
                sequence += 1;
                if timed(state, socket.send(Message::Text(event.to_string().into())))
                    .await
                    .is_err()
                {
                    return;
                }
            }
            if done {
                break;
            }
        }
    }
}
