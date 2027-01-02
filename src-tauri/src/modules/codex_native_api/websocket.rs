use crate::modules::codex_native_api::deadline::{self, Deadline};
use std::{collections::VecDeque, sync::Arc};

use axum::{
    extract::{
        ws::Message,
        State,
    },
    http::{HeaderMap, HeaderValue},
    response::Response,
};
use futures_util::{FutureExt, SinkExt, StreamExt};
use super::diagnostics::ReasoningSnapshot;
use super::websocket_io::ClientSocket as WebSocket;
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::protocol::Message as UpstreamMessage;

use super::{
    contract::{Caller, ExecutionPolicy, ServiceError},
    events::ResponseObservation,
    lifecycle::{stopping_error, RequestTracker},
    mapping::{self, Prepared},
    server::AppState,
};

#[path = "websocket_antigravity.rs"]
mod antigravity;
#[path = "websocket_history.rs"]
mod history;
#[path = "websocket_protocol.rs"]
mod protocol;
#[path = "websocket_transport.rs"]
mod transport_bridge;
#[path = "websocket_continuation.rs"]
mod continuation;
#[path = "websocket_steering.rs"]
mod steering;
#[path = "websocket_context_seed.rs"]
mod context_seed;

struct ConnectionIdentity {
    diagnostic: super::diagnostics::HeaderIdentity,
    codex_routing_hint: Option<HeaderValue>,
}

pub(super) async fn upgrade(
    State(state): State<Arc<AppState>>,
    peer: Option<axum::Extension<axum::extract::ConnectInfo<std::net::SocketAddr>>>,
    mut headers: HeaderMap,
    ws: yawc::IncomingUpgrade,
) -> Result<Response, ServiceError> {
    headers.remove("x-cockpit-compat-source");
    headers.remove(super::compat_http::CLAUDE_CACHE_SCOPE);
    clear_routing_header_markers(&mut headers);
    let mut tracker = state.begin_with_peer(peer.map(|axum::Extension(info)| info.0))?;
    let capture = tokio::time::timeout(
        state.options.request_timeout,
        state.host.payload_logging_enabled(),
    )
    .await
    .unwrap_or(false);
    tracker.context("GET", "/v1/responses", &headers, capture);
    let caller = match state.authorize(&headers).await {
        Ok(caller) => caller,
        Err(error) => {
            tracker.fail(&error).await;
            return Err(error);
        }
    };
    tracker.authorized(&caller, "");
    let policy = match super::retry::execution_policy(&state).await {
        Ok(policy) => policy,
        Err(error) => {
            tracker.fail(&error).await;
            return Err(error);
        }
    };
    let mut stop = state.stop.clone();
    let enabled = tokio::select! {
        _ = stop.wait() => Err(stopping_error()),
        result = tokio::time::timeout(state.options.request_timeout, state.host.websockets_enabled()) => result
            .map_err(|_| ServiceError::new(504, "websocket_policy_timeout", "WebSocket policy lookup timed out")).and_then(|v|v),
    };
    let enabled = match enabled {
        Ok(value) => value,
        Err(error) => {
            tracker.fail(&error).await;
            return Err(error);
        }
    };
    if !enabled {
        let error = ServiceError::new(
            426,
            "websockets_disabled",
            "Use HTTP Responses because WebSockets are disabled",
        );
        tracker.transport_fallback(&error).await;
        return Err(error);
    }
    // The handshake has no model. Select only after the first create message,
    // otherwise a heterogeneous pool can become pinned to an incompatible account.
    tracker.idle();
    let max = state.options.max_body_bytes;
    let (response, upgrade) = ws.upgrade(super::websocket_io::options(max, policy.websocket_fragment_timeout))
        .map_err(|error| ServiceError::new(400, "invalid_websocket_handshake", error.to_string()))?;
    tokio::spawn(async move {
        match upgrade.await {
            Ok(socket) => run(state, caller, headers, WebSocket::new(socket), tracker, policy).await,
            Err(error) => tracker.fail(&ServiceError::new(499, "client_disconnected", error.to_string())).await,
        }
    });
    Ok(response.map(axum::body::Body::new))
}

async fn run(
    state: Arc<AppState>,
    caller: Caller,
    mut headers: HeaderMap,
    mut socket: WebSocket,
    mut tracker: RequestTracker,
    mut policy: ExecutionPolicy,
) {
    let client_headers = headers.clone();
    let (first, request_size) = match first_create(&state, &mut socket).await {
        Ok(body) => body,
        Err(error) => {
            // Shutdown may race a client's Close frame. Until a valid create
            // starts a turn, either event closes only the idle transport.
            if matches!(error.code, "websocket_idle_closed" | "service_stopping") {
                tracker.complete_local().await;
            } else {
                tracker.fail(&error).await;
                send_error(&state, &mut socket, &error).await;
            }
            return;
        }
    };
    if super::antigravity_acp::is_model(&first) || super::workbuddy_delegate::is_workbuddy_model(&first) {
        antigravity::run(&state, caller, &headers, &mut socket, tracker, &policy, first, request_size, VecDeque::new()).await;
        return;
    }
    tracker.desktop_switches(super::acp_local_history::resolve(
        &state, tracker.peer_ip(), &client_headers, &first,
    ).await.as_ref());
    tracker.request_size(request_size);
    if let Err(error) = tracker.admit(&caller).await {
        tracker.fail(&error).await;
        send_error(&state, &mut socket, &error).await;
        return;
    }
    if let Err(error) = tracker.start_turn() {
        tracker.fail(&error).await;
        send_error(&state, &mut socket, &error).await;
        return;
    }
    if let Err(error) = refresh_rebuild_policy(&state, &tracker, &mut policy).await {
        tracker.fail(&error).await;
        send_error(&state, &mut socket, &error).await;
        return;
    }
    let mut history = history::History::default();
    let mut requested_model = first
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let execution = super::execution::Execution::new(&tracker, &policy);
    let mut prepared = match execution
        .run(super::execution::prepare(
            &state,
            mapping::prepare_websocket(&state, &caller, &headers, first),
        ))
        .await
    {
        Ok(prepared) => prepared,
        Err(error) => {
            tracker.fail(&error).await;
            send_error(&state, &mut socket, &error).await;
            return;
        }
    };
    tracker.routed(&caller, &prepared.route, &requested_model);
    tracker.routing_identity(&prepared.request);
    tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
    tracker.prepared_metadata(&prepared);
    // Generic WS clients may omit all Codex metadata. Their connection still
    // represents one logical thread, including retries and shorthand creates.
    for ((name, marker), value) in ROUTING_HEADERS.into_iter().zip([
        prepared.request.session_id.as_deref(),
        prepared.request.thread_id.as_deref(),
    ]) {
        if !headers.contains_key(name) {
            if let Some(value) =
                value.and_then(|value| value.parse::<axum::http::HeaderValue>().ok())
            {
                headers.insert(name, value.clone());
                prepared.source_headers.insert(name, value);
                headers.insert(marker, axum::http::HeaderValue::from_static("1"));
                prepared.source_headers.insert(marker, axum::http::HeaderValue::from_static("1"));
            }
        }
    }
    let mut turn_deadline = execution.total_deadline;
    let mut pending_messages = VecDeque::<String>::new();
    let mut heartbeat = ClientHeartbeat::new(policy.websocket_heartbeat);
    let opened = match while_connected(
        &state,
        &mut socket,
        &mut pending_messages,
        &mut heartbeat,
        turn_deadline,
        None,
        transport_bridge::open(
            &state,
            &caller,
            &mut prepared,
            &mut tracker,
            &policy,
            turn_deadline,
            &mut history,
        ),
    )
    .await
    {
        Ok(value) => value,
        Err(error) if upstream_connection_lost(&error) => lost_transport(error),
        Err(error) => {
            tracker.fail(&error).await;
            send_error(&state, &mut socket, &error).await;
            return;
        }
    };
    let (mut client_sink, mut client_stream) = socket.split();
    let mut upstream_sink = opened.sink;
    let mut upstream_stream = opened.stream;
    let mut upstream_events = VecDeque::new();
    let mut upstream_http = opened.http;
    let mut upstream_local = opened.local;
    let mut connection_identity = opened.identity;
    let mut opening_retries = opened.opening_retries;
    let mut active = true;
    let mut steering = steering::Steering::default();
    let mut upstream_lost = false;
    let mut upstream_idle_lost = false;
    let mut reused_turn = false;
    let mut reused_received_any_event = false;
    let mut reused_reconnect_attempted = false;
    let mut wire = super::response_wire::ResponseWire::default();
    let mut response_id: Option<String> = None;
    let mut full_replay_parent: Option<String> = None;
    let mut completed_ids: VecDeque<String> = VecDeque::new();
    let mut last_completed_id: Option<String> = None;
    let mut last_local_checkpoint_id: Option<String> = None;
    let mut interrupt_pending: Option<(u64, Option<Value>)> = None;
    let mut observation = ResponseObservation::default();
    let mut output_items = super::output_items::OutputCollector::new();
    // Publishing an idle handshake makes response.interrupt possible, but does
    // not prove execution. Retain the bounded pre-business fence after both
    // fresh opens and reused response.create sends, even after MAX_HOLD.
    let mut probe_reused = opened.probe_reused && pre_business_enabled(&prepared, upstream_local);
    let mut reused_handshake = Vec::<(Value, String)>::new();
    let mut reused_bytes = 0usize;
    let mut reused_events = 0usize;
    let mut reused_hold_deadline = tokio::time::Instant::now();
    let mut client_deadline = tokio::time::Instant::now() + policy.websocket_idle_timeout;
    let mut upstream_deadline = client_deadline;
    let mut acp_turn = None;
    let result: Result<(), ServiceError> = Box::pin(async {
        loop {
            let mut stop = state.stop.clone();
            tokio::select! {
                _ = stop.wait() => return Err(stopping_error()),
                _ = deadline::sleep_until(client_deadline), if !active => return Err(ServiceError::new(408, "websocket_idle_timeout", "Client WebSocket is idle")),
                _ = deadline::sleep_until(upstream_deadline), if active => return Err(ServiceError::new(504, "upstream_idle_timeout", "Upstream WebSocket stopped responding")),
                _ = deadline::sleep_until(turn_deadline), if active => return Err(super::retry::total_timeout()),
                _ = deadline::sleep_until(tracker.overload.deadline(turn_deadline)), if active && probe_reused && tracker.overload.retries > 0 => return Err(super::retry::total_timeout()),
                _ = deadline::sleep_until(reused_hold_deadline), if probe_reused && !reused_handshake.is_empty() => {
                    // Make the active ID available for response.interrupt without
                    // treating elapsed time as evidence of model/tool execution.
                    let mut events = Vec::new();
                    for (event, _text) in std::mem::take(&mut reused_handshake) {
                        for restored in restore_ws_events(&mut prepared, upstream_http, event)? {
                            let text = restored.to_string();
                            events.push((restored, text));
                        }
                    }
                    for (mut event, _text) in events {
                        tracker.first_response_event(&event);
                        mapping::observe_event(&state, &prepared, &event).await?;
                        history.observe(&prepared, &event);
                        if event["type"] == "response.created" {
                            response_id = event.pointer("/response/id").and_then(Value::as_str).map(str::to_string);
                            if let Some(id) = response_id.as_deref() { steering.remember(id, &prepared); }
                        }
                        tracker.quota_event(&event);
                        wire.stamp_event(&mut event);
                        if !super::response_wire::visible(&event, super::output_error::is_codex_client(&client_headers)) { continue; }
                        let text = event.to_string();
                        tracker.payload("upstream_response", "websocket", &HeaderMap::new(), &text);
                        timed_client_until(&state, turn_deadline.instant(), client_sink.send(Message::Text(text.into()))).await?;
                    }
                },
                _ = heartbeat.tick() => {
                    if let Some(sink) = &mut upstream_sink {
                        let result = timed_until(&state, active.then_some(turn_deadline).and_then(Deadline::instant), sink.send(UpstreamMessage::Ping(Vec::new().into()))).await;
                        retain_after_write_loss(result, &mut upstream_stream, &mut upstream_events)?;
                    }
                    timed_client_until(&state, active.then_some(turn_deadline).and_then(Deadline::instant), client_sink.send(Message::Ping(Vec::new().into()))).await?;
                },
                next = async {
                    if !active && steering.ready() {
                        if let Some(text) = pending_messages.pop_front() {
                            return Some(Ok(Message::Text(text.into())));
                        }
                    }
                    if response_id.is_some() {
                        if let Some(index) = pending_messages.iter().position(|text| steering::is_steer(text)) {
                            return Some(Ok(Message::Text(pending_messages.remove(index).unwrap().into())));
                        }
                    }
                    client_stream.next().await
                }, if upstream_events.is_empty() => {
                    client_deadline = tokio::time::Instant::now() + policy.websocket_idle_timeout;
                    match next {
                        None | Some(Ok(Message::Close(_))) | Some(Err(_)) => {
                            return if active { Err(ServiceError::new(499, "client_disconnected", "Client WebSocket disconnected")) } else { Ok(()) };
                        }
                        Some(Ok(Message::Ping(value))) => {
                            timed_client_until(&state, active.then_some(turn_deadline).and_then(Deadline::instant), client_sink.send(Message::Pong(value))).await?;
                        }
                        Some(Ok(Message::Pong(_))) => {}
                        Some(Ok(Message::Binary(_))) => {
                            let error = ServiceError::new(400, "invalid_websocket_message", "Responses WebSocket requires JSON text messages");
                            timed_client_until(&state, active.then_some(turn_deadline).and_then(Deadline::instant), client_sink.send(Message::Text(error_event(&error).to_string().into()))).await?;
                        },
                        Some(Ok(Message::Text(text))) => {
                            let (body, request_size) = match super::request_body::websocket_json_measured(&state, text.clone()).await {
                                Ok(body) => body,
                                Err(error) => {
                                    timed_client_until(&state, active.then_some(turn_deadline).and_then(Deadline::instant), client_sink.send(Message::Text(error_event(&error).to_string().into()))).await?;
                                    continue;
                                }
                            };
                            match body.get("type").and_then(Value::as_str) {
                                Some("response.create" | "response.append") => {
                                    if active || !steering.ready() {
                                        if let Some(error) = enqueue_request(&mut pending_messages, text.as_str()) {
                                            timed_client_until(&state, turn_deadline.instant(), client_sink.send(Message::Text(error_event(&error).to_string().into()))).await?;
                                        }
                                        continue;
                                    }
                                    if (upstream_lost && (body["type"] == "response.append" || !body.get("model").and_then(Value::as_str).is_some_and(|model| !model.is_empty()) || body.get("previous_response_id").is_some_and(|id| !id.is_null() && id != "")))
                                        || (upstream_idle_lost && (body["type"] == "response.append" || !body.get("model").and_then(Value::as_str).is_some_and(|model| !model.is_empty())))
                                    {
                                        let error = ServiceError::new(400, "previous_response_not_found", "The upstream WebSocket was lost; send a complete response.create without previous_response_id");
                                        let mut event = error_event(&error);
                                        if let Some(id) = body.get("event_id") { event["event_id"] = id.clone(); }
                                        timed_client_until(&state, None, client_sink.send(Message::Text(event.to_string().into()))).await?;
                                        continue;
                                    }
                                    let body = match protocol::normalize_create(body, Some(prepared.replay_body()), steering.waiting().or(last_completed_id.as_deref()).or(last_local_checkpoint_id.as_deref())).and_then(|body| history.resolve_prewarm(body)) {
                                        Ok(body) => body,
                                        Err(error) if error.status == 400 => {
                                            timed_client_until(&state, None, client_sink.send(Message::Text(error_event(&error).to_string().into()))).await?;
                                            continue;
                                        }
                                        Err(error) => return Err(error),
                                    };
                                    if let Some(waiting) = steering.waiting() {
                                        if body["previous_response_id"].as_str() != Some(waiting) {
                                            let error = ServiceError::new(409, "steer_continuation_required", "Continue the response waiting for required input before starting another turn");
                                            timed_client_until(&state, None, client_sink.send(Message::Text(error_event(&error).to_string().into()))).await?;
                                            continue;
                                        }
                                    }
                                    // Codex can change models on an idle GPT connection. The
                                    // native ACP bridge, not the GPT router, owns this turn.
                                    if super::antigravity_acp::is_model(&body) || super::workbuddy_delegate::is_workbuddy_model(&body) {
                                        if steering.waiting_parent().is_some() {
                                            let error = ServiceError::new(409, "steer_continuation_required",
                                                "Complete the pending tool request before changing providers");
                                            timed_client_until(&state, None, client_sink.send(Message::Text(error_event(&error).to_string().into()))).await?;
                                            continue;
                                        }
                                        // Incomplete HTTP anchors require the original route.
                                        // Only a verified completed GPT transcript can change
                                        // providers. Native ACP IDs have their own owner lookup.
                                        let body = match history.completed_replay(&prepared, &body)? {
                                            Some(full) => full,
                                            None if body["previous_response_id"].as_str().is_some_and(|id|
                                                !id.is_empty() && !id.starts_with("resp_wb_")) => {
                                                let error = ServiceError::new(400, "previous_response_not_found",
                                                    "Send the full conversation without previous_response_id to change providers");
                                                timed_client_until(&state, None, client_sink.send(Message::Text(error_event(&error).to_string().into()))).await?;
                                                continue;
                                            }
                                            None => body,
                                        };
                                        acp_turn = Some((body, request_size));
                                        return Ok(());
                                    }
                                    requested_model = body["model"].as_str().unwrap_or_default().to_owned();
                                    tracker.start_turn()?;
                                    refresh_rebuild_policy(&state, &tracker, &mut policy).await?;
                                    let execution = super::execution::Execution::new(&tracker, &policy);
                                    turn_deadline = execution.total_deadline;
                                    let partial_history = if policy.account_switch_rebuild && steering.waiting_parent().is_none() {
                                        match execution.run(super::execution::prepare(&state,
                                            mapping::expand_partial_history(&state, &caller, &headers, &body))).await {
                                            Ok(full) => full,
                                            Err(error) => {
                                                tracker.fail(&error).await;
                                                timed_client_until(&state, None, client_sink.send(Message::Text(error_event(&error).to_string().into()))).await?;
                                                continue;
                                            }
                                        }
                                    } else { None };
                                    let (body, interrupted_owner) = if partial_history.is_some() {
                                        (body, None)
                                    } else { history.resolve_local(&prepared, body)? };
                                    let capture = deadline::timeout_at((tokio::time::Instant::now()+state.options.request_timeout).min(execution.prepare_deadline()), state.host.payload_logging_enabled()).await.unwrap_or(false);
                                    tracker.context("GET", "/v1/responses", &client_headers, capture);
                                    tracker.desktop_switches(super::acp_local_history::resolve(
                                        &state, tracker.peer_ip(), &client_headers, &body,
                                    ).await.as_ref());
                                    tracker.request_size(request_size);
                                    tracker.authorized(&caller, &requested_model);
                                    if let Err(error) = tracker.admit(&caller).await {
                                        tracker.fail(&error).await;
                                        timed_client_until(&state, None, client_sink.send(Message::Text(error_event(&error).to_string().into()))).await?;
                                        continue;
                                    }
                                    let preferred = interrupted_owner.as_ref().map(|owner| owner.account.as_str())
                                        .or_else(|| ((upstream_lost || upstream_idle_lost) && partial_history.is_none()).then_some(prepared.route.account_id.as_str()));
                                    let next = match execution.run(super::execution::prepare(&state, async {
                                        if let Some(parent) = steering.waiting_parent() {
                                            mapping::prepare_control(&state, &caller, &headers, &parent, body).await
                                        } else {
                                            prepare_next_turn(&state, &caller, &headers, body, preferred, &prepared, &history).await
                                        }
                                    })).await {
                                        Ok(next) => next,
                                        Err(error) => {
                                            tracker.fail(&error).await;
                                            timed_client_until(&state, None, client_sink.send(Message::Text(error_event(&error).to_string().into()))).await?;
                                            continue;
                                        }
                                    };
                                    if (upstream_lost || upstream_idle_lost) && partial_history.is_none() && (prepared.route.account_id != next.route.account_id || prepared.route.owner_id != next.route.owner_id) {
                                        let error = ServiceError::new(409, "continuation_owner_mismatch", "Reconnect must retain the previous upstream account and owner");
                                        tracker.fail(&error).await;
                                        timed_client_until(&state, None, client_sink.send(Message::Text(error_event(&error).to_string().into()))).await?;
                                        continue;
                                    }
                                    if interrupted_owner.as_ref().is_some_and(|owner| !owner.matches(&next)) {
                                        return Err(ServiceError::new(409, "continuation_owner_mismatch", "Partial HTTP history cannot move to a different account, owner or thread"));
                                    }
                                    let previous_multi_agent_context = prepared.multi_agent_context.clone();
                                    let route_changed = websocket_route_changed(&prepared, &next);
                                    if route_changed {
                                        tracing::info!(target: "codex_api", request_id=tracker.diagnostic_request_id(),
                                            account_changed=prepared.route.account_id != next.route.account_id,
                                            owner_changed=prepared.route.owner_id != next.route.owner_id,
                                            transport_identity_changed=prepared.route.transport_identity != next.route.transport_identity,
                                            host_headers_changed=prepared.route.headers != next.route.headers,
                                            connection_headers=?websocket_connection_header_changes(&prepared.headers, &next.headers),
                                            "[NativeAPI][websocket] reconnect_identity");
                                    }
                                    let may_move_idle_turn = steering.waiting().is_none()
                                        && interrupted_owner.is_none()
                                        && preferred.is_none();
                                    let passthrough = transport_bridge::passthrough(&state, &caller, &next).await?;
                                    let mut reconnect = upstream_lost || upstream_idle_lost || upstream_http || route_changed || !passthrough;
                                    let mut reconnect_reason = if upstream_lost { "upstream_lost" } else if upstream_idle_lost { "upstream_idle_lost" } else if upstream_http { "http_bridge" } else if route_changed { "route_or_connection_headers_changed" } else { "transport_policy_changed" };
                                    let previous = std::mem::replace(&mut prepared, next);
                                    tracker.routed(&caller, &prepared.route, &requested_model);
                                    tracker.routing_identity(&prepared.request);
                                    tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
                                    tracker.prepared_metadata(&prepared);
                                    // A new upstream socket cannot resolve a prior socket/HTTP response ID.
                                    // Expand only the authenticated completed chain before sending.
                                    let has_previous = prepared.replay_body()["previous_response_id"]
                                        .as_str()
                                        .is_some_and(|id| !id.is_empty());
                                    let from_http = upstream_http && !upstream_local && has_previous && passthrough;
                                    let fresh_route_reconnect = route_changed && !upstream_lost && !upstream_http && has_previous && passthrough;
                                    if (upstream_idle_lost || from_http || fresh_route_reconnect)
                                        && !prepare_fresh_socket_replay(
                                            &state,
                                            &mut prepared,
                                            &history,
                                            &mut tracker,
                                            &caller,
                                            &requested_model,
                                            turn_deadline,
                                        )
                                        .await?
                                    {
                                        let error = fresh_socket_history_required_error();
                                        let request_event_id = prepared.source_body.get("event_id").cloned();
                                        tracker.fail(&error).await;
                                        prepared = previous;
                                        let mut event = error_event(&error);
                                        if let Some(id) = request_event_id {
                                            event["event_id"] = id;
                                        }
                                        timed_client_until(&state, None, client_sink.send(Message::Text(event.to_string().into()))).await?;
                                        continue;
                                    }
                                    // Prepare the reused connection's frame before its final gate.
                                    // A local rejection can only move a portable or validated
                                    // rebuilt turn, via a newly opened socket.
                                    let mut reused_wire = None;
                                    let mut reused_seed = None;
                                    full_replay_parent = None;
                                    if !reconnect {
                                        let mut wire_headers = prepared.headers.clone();
                                        let opening = prepared.execution.clone();
                                        let mut wire_body = opening.run(prepare_ws_body(&state, &mut prepared, &mut wire_headers, &mut tracker.field_compat)).await?;
                                        tracker.field_compat.apply(&prepared.route, &mut wire_body);
                                        if super::multi_agent_compat::is_codex_client(
                                            client_headers.get("user-agent").and_then(|v| v.to_str().ok()).unwrap_or("")
                                        ) && previous.route.model == prepared.route.model
                                            && previous.request.model == prepared.request.model
                                            && previous.multi_agent_policy.options.optimize == prepared.multi_agent_policy.options.optimize
                                            && previous.multi_agent_policy.options.is_compat == prepared.multi_agent_policy.options.is_compat
                                            && previous.multi_agent_policy.options.orphan_delegation == prepared.multi_agent_policy.options.orphan_delegation
                                            && previous.multi_agent_policy.options.tools_prepared == prepared.multi_agent_policy.options.tools_prepared {
                                            if let Some(reduced) = history.reduce_full_replay(
                                                &prepared, last_completed_id.as_deref(), &mut wire_body,
                                            ) {
                                                let digest = format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(reduced.previous_id.as_bytes()));
                                                tracing::info!(target: "codex_api", "[NativeAPI][websocket] request_id={} continuation=restored_full_prefix prefix_items={} delta_items={} previous_digest={}",
                                                    tracker.diagnostic_request_id(), reduced.prefix_items, reduced.delta_items, &digest[..16]);
                                                full_replay_parent = Some(reduced.previous_id);
                                            }
                                        }
                                        let parent = previous.reasoning_ceiling_proof.filter(|_| {
                                            previous.route.model == prepared.route.model
                                                && last_completed_id.as_deref().is_some_and(|id|
                                                    prepared.source_body["previous_response_id"].as_str() == Some(id)
                                                        || full_replay_parent.as_deref() == Some(id))
                                        });
                                        let proof = opening.run(super::reasoning_policy::check_dispatch_with_parent(
                                            &state, &caller, &prepared.route, &prepared.source_body, &wire_body,
                                            super::contract::WireApi::Responses, parent,
                                        )).await;
                                        prepared.reasoning_ceiling_proof = match proof {
                                            Ok(proof) => proof,
                                            Err(error) => {
                                                tracker.fail(&error).await;
                                                prepared = previous;
                                                timed_client_until(&state, None, client_sink.send(Message::Text(error_event(&error).to_string().into()))).await?;
                                                continue;
                                            }
                                        };
                                        apply_websocket_endpoint_headers(&mut wire_headers, &prepared.route);
                                        let routing_hint_changed = connection_identity.as_ref().is_some_and(|identity| {
                                            identity.codex_routing_hint.as_ref() != codex_routing_hint(&wire_headers, &prepared.route)
                                        });
                                        if let Err(error) = while_split_connected(
                                            &state, &mut client_sink, &mut client_stream, &mut pending_messages, &mut heartbeat,
                                            turn_deadline, None, context_seed::check_quota(&state, &tracker, turn_deadline),
                                        ).await {
                                            let switched = if may_move_idle_turn {
                                                while_split_connected(
                                                    &state, &mut client_sink, &mut client_stream, &mut pending_messages, &mut heartbeat,
                                                    turn_deadline, None,
                                                    retry_local_quota_opening(&state, &mut prepared, &mut tracker, turn_deadline, &error),
                                                ).await?
                                            } else { false };
                                            if !switched { return Err(error); }
                                            reconnect = true;
                                            reconnect_reason = "local_quota_reselect";
                                        } else if routing_hint_changed {
                                            if prepare_fresh_socket_replay(
                                                &state,
                                                &mut prepared,
                                                &history,
                                                &mut tracker,
                                                &caller,
                                                &requested_model,
                                                turn_deadline,
                                            )
                                            .await?
                                            {
                                                reconnect = true;
                                                reconnect_reason = "codex_routing_hint_changed";
                                            } else {
                                                tracing::info!(target: "codex_api", "[NativeAPI][websocket] request_id={} reconnect=aborted reason=codex_routing_hint_changed code=previous_response_not_found", tracker.diagnostic_request_id());
                                                let error = fresh_socket_history_required_error();
                                                let request_event_id = prepared.source_body.get("event_id").cloned();
                                                tracker.fail(&error).await;
                                                prepared = previous;
                                                let mut event = error_event(&error);
                                                if let Some(id) = request_event_id {
                                                    event["event_id"] = id;
                                                }
                                                timed_client_until(&state, None, client_sink.send(Message::Text(event.to_string().into()))).await?;
                                                continue;
                                            }
                                        } else {
                                            if !super::multi_agent_compat::has_namespace_conflict(&prepared.body) {
                                                prepared.multi_agent_context.optimized_namespace |= previous_multi_agent_context.optimized_namespace;
                                            }
                                            if wire_body.get("previous_response_id").and_then(Value::as_str).is_some_and(|id| !id.trim().is_empty()) {
                                                prepared.multi_agent_context.inherit_plaintext(&previous_multi_agent_context);
                                            }
                                            let reasoning = ReasoningSnapshot::capture(&wire_body);
                                            let wire_text = wire_body.to_string();
                                            if wire_text.len() > context_seed::MESSAGE_BYTES
                                                && context_seed::eligible(&prepared, &wire_body) {
                                                // Codex commonly opens with generate:false and no
                                                // input, then sends a full side-chat history. It
                                                // needs the same bounded bootstrap as a cold open.
                                                reconnect = true;
                                                reconnect_reason = "oversized_full_history";
                                            } else if wire_text.len() > context_seed::MESSAGE_BYTES
                                                && context_seed::supports(&prepared)
                                                && previous.route.model == prepared.route.model
                                                && history.can_seed_append(&prepared, last_completed_id.as_deref(), &wire_body) {
                                                drop(wire_text);
                                                let (body, plan) = super::blocking::run(
                                                    state.stop.clone(), state.options.request_timeout,
                                                    move || {
                                                        let plan = context_seed::Plan::build(&wire_body, context_seed::MESSAGE_BYTES);
                                                        Ok((wire_body, plan))
                                                    },
                                                ).await?;
                                                match plan {
                                                    Ok(Some(plan)) => {
                                                        reused_seed = Some((body, Ok(plan)));
                                                        reused_wire = Some((wire_headers, String::new(), reasoning));
                                                    }
                                                    Ok(None) => reused_wire = Some((wire_headers, body.to_string(), reasoning)),
                                                    Err(error) => {
                                                        // An indivisible tool group or image may
                                                        // exceed the budget; use full HTTP replay.
                                                        reused_seed = Some((body, Err(error)));
                                                        reused_wire = Some((wire_headers, String::new(), reasoning));
                                                    }
                                                }
                                            } else {
                                                reused_wire = Some((wire_headers, wire_text, reasoning));
                                            }
                                        }
                                    } else if let Err(error) = prepared.execution.run(super::reasoning_policy::check_dispatch_with_parent(
                                        &state, &caller, &prepared.route, &prepared.source_body, &prepared.body,
                                        super::contract::WireApi::Responses,
                                        state.reasoning_proofs.parent(&prepared, &prepared.body),
                                    )).await {
                                        tracker.fail(&error).await;
                                        prepared = previous;
                                        timed_client_until(&state, None, client_sink.send(Message::Text(error_event(&error).to_string().into()))).await?;
                                        continue;
                                    }
                                    drop(previous);
                                    wire = super::response_wire::ResponseWire::default();
                                    active = true; response_id = None; interrupt_pending = None; observation = ResponseObservation::default(); last_local_checkpoint_id = None;
                                    output_items = super::output_items::OutputCollector::new();
                                    probe_reused = pre_business_enabled(&prepared, upstream_local);
                                    reused_turn = false;
                                    reused_received_any_event = false;
                                    reused_reconnect_attempted = false;
                                    opening_retries = OpeningRetries::default();
                                    reused_handshake.clear();
                                    reused_bytes = 0;
                                    reused_events = 0;
                                    reused_hold_deadline = tokio::time::Instant::now() + super::bootstrap::MAX_HOLD;
                                    upstream_deadline = tokio::time::Instant::now() + policy.websocket_initial_timeout;
                                    if reconnect {
                                        full_replay_parent = None;
                                        tracing::info!(target: "codex_api", "[NativeAPI][websocket] request_id={} reconnect=true reason={}",
                                            tracker.diagnostic_request_id(), reconnect_reason);
                                        if let Some(sink) = &mut upstream_sink { let _ = tokio::time::timeout(std::time::Duration::from_secs(1), sink.close()).await; }
                                        let opened = while_split_connected(
                                            &state, &mut client_sink, &mut client_stream, &mut pending_messages, &mut heartbeat,
                                            turn_deadline, None,
                                            transport_bridge::open(&state, &caller, &mut prepared, &mut tracker, &policy, turn_deadline, &mut history),
                                        ).await;
                                        let opened = match opened {
                                            Ok(opened) => opened,
                                            Err(error) if upstream_connection_lost(&error) => lost_transport(error),
                                            Err(error) => return Err(error),
                                        };
                                        upstream_lost = false;
                                        upstream_idle_lost = false;
                                        upstream_sink = opened.sink;
                                        upstream_events.clear();                                        upstream_stream = opened.stream;
                                        upstream_http = opened.http;
                                        upstream_local = opened.local;
                                        connection_identity = opened.identity;
                                        opening_retries = opened.opening_retries;
                                        probe_reused = opened.probe_reused && pre_business_enabled(&prepared, upstream_local);
                                        reused_hold_deadline = tokio::time::Instant::now();
                                    } else {
                                        reused_turn = true;
                                        let (wire_headers, mut wire_text, mut reasoning) = reused_wire.ok_or_else(|| ServiceError::new(500, "websocket_transport_unavailable", "WebSocket frame is unavailable"))?;
                                        let sink = upstream_sink.as_mut().ok_or_else(|| ServiceError::new(500, "websocket_transport_unavailable", "Upstream transport is unavailable"))?;
                                        history.begin(&prepared);
                                        let mut seeded_bytes = 0;
                                        if let Some((body, plan)) = reused_seed {
                                            tracker.quota_request_started();
                                            tracker.begin_attempt("websocket");
                                            tracker.capability_fallback(prepared.capability_fallback.clone());
                                            if let Some(identity) = &connection_identity { tracker.upstream_identity(identity.diagnostic.clone()); }
                                            let seed = match &plan {
                                                Ok(plan) => while_split_connected(
                                                    &state, &mut client_sink, &mut client_stream, &mut pending_messages, &mut heartbeat,
                                                    turn_deadline, None,
                                                    context_seed::prime_parts(&state, sink, &mut upstream_stream, &body, plan, &mut tracker, &policy, turn_deadline),
                                                ).await,
                                                Err(error) => Err(error.clone()),
                                            };
                                            match seed {
                                                Ok(seed) => {
                                                    let plan = plan.expect("successful seed has a valid plan");
                                                    tracing::info!(target: "codex_api", request_id=tracker.diagnostic_request_id(),
                                                        chunks=plan.ranges.len(), seeded_bytes=seed.bytes, largest_message_bytes=seed.largest_message,
                                                        preload_input_tokens=seed.input_tokens, preload_cached_tokens=seed.cached_tokens,
                                                        "[NativeAPI][websocket] bootstrap=segmented_append");
                                                    let final_body = plan.final_body(&body, &seed.previous_id);
                                                    reasoning = ReasoningSnapshot::capture(&final_body);
                                                    wire_text = final_body.to_string();
                                                    seeded_bytes = seed.bytes;
                                                }
                                                Err(error) if error.code == "websocket_context_seed_unavailable" => {
                                                    tracker.attempt_error(&error);
                                                    let _ = tokio::time::timeout(std::time::Duration::from_secs(1), sink.close()).await;
                                                    prepared.execution = prepared.execution.renew_open();
                                                    let opened = while_split_connected(
                                                        &state, &mut client_sink, &mut client_stream, &mut pending_messages, &mut heartbeat,
                                                        turn_deadline, None,
                                                        transport_bridge::open_http(&state, &caller, &mut prepared, &mut tracker, &policy, turn_deadline, &mut history),
                                                    ).await?;
                                                    upstream_sink = opened.sink;
                                                    upstream_events.clear();                                                    upstream_stream = opened.stream;
                                                    upstream_http = opened.http;
                                                    upstream_local = opened.local;
                                                    connection_identity = opened.identity;
                                                    opening_retries = opened.opening_retries;
                                                    probe_reused = opened.probe_reused && pre_business_enabled(&prepared, upstream_local);
                                                    reused_hold_deadline = tokio::time::Instant::now();
                                                    upstream_deadline = tokio::time::Instant::now() + policy.websocket_initial_timeout;
                                                    continue;
                                                }
                                                Err(error) if error.code == "quota_reserved" && error.upstream_not_sent => {
                                                    // All hidden preloads completed with empty
                                                    // output. No model/tool generation was sent.
                                                    tracker.attempt_error(&error);
                                                    let _ = tokio::time::timeout(std::time::Duration::from_secs(1), sink.close()).await;
                                                    let switched = while_split_connected(
                                                        &state, &mut client_sink, &mut client_stream, &mut pending_messages, &mut heartbeat,
                                                        turn_deadline, None,
                                                        retry_local_quota_opening(&state, &mut prepared, &mut tracker, turn_deadline, &error),
                                                    ).await?;
                                                    if !switched { return Err(error); }
                                                    let opened = while_split_connected(
                                                        &state, &mut client_sink, &mut client_stream, &mut pending_messages, &mut heartbeat,
                                                        turn_deadline, None,
                                                        transport_bridge::open(&state, &caller, &mut prepared, &mut tracker, &policy, turn_deadline, &mut history),
                                                    ).await?;
                                                    upstream_sink = opened.sink; upstream_events.clear(); upstream_stream = opened.stream;
                                                    upstream_http = opened.http; upstream_local = opened.local;
                                                    connection_identity = opened.identity; opening_retries = opened.opening_retries;
                                                    probe_reused = opened.probe_reused && pre_business_enabled(&prepared, upstream_local);
                                                    reused_hold_deadline = tokio::time::Instant::now();
                                                    upstream_deadline = tokio::time::Instant::now() + policy.websocket_initial_timeout;
                                                    continue;
                                                }
                                                Err(error) if upstream_connection_lost(&error) => {
                                                    tracker.attempt_error(&error);
                                                    tracker.network_recovery.observe(&error, &policy);
                                                    tracker.network_recovery.check()?;
                                                    let _ = tokio::time::timeout(std::time::Duration::from_secs(1), sink.close()).await;
                                                    prepared.execution = prepared.execution.renew_open();
                                                    if prepare_fresh_socket_replay(
                                                        &state,
                                                        &mut prepared,
                                                        &history,
                                                        &mut tracker,
                                                        &caller,
                                                        &requested_model,
                                                        turn_deadline,
                                                    )
                                                    .await?
                                                    {
                                                        reused_reconnect_attempted = true;
                                                        reused_turn = false;
                                                        full_replay_parent = None;
                                                        let opened = while_split_connected(
                                                            &state, &mut client_sink, &mut client_stream, &mut pending_messages, &mut heartbeat,
                                                            turn_deadline, None,
                                                            transport_bridge::open_with_retries(&state, &caller, &mut prepared, &mut tracker, &policy, turn_deadline, &mut history, std::mem::take(&mut opening_retries)),
                                                        ).await;
                                                        let opened = match opened {
                                                            Ok(opened) => opened,
                                                            Err(error) if upstream_connection_lost(&error) => lost_transport(error),
                                                            Err(error) => return Err(error),
                                                        };
                                                        upstream_lost = false;
                                                        upstream_idle_lost = false;
                                                        upstream_sink = opened.sink;
                                                        upstream_events.clear();
                                                        upstream_stream = opened.stream;
                                                        upstream_http = opened.http;
                                                        upstream_local = opened.local;
                                                        connection_identity = opened.identity;
                                                        opening_retries = opened.opening_retries;
                                                        probe_reused = opened.probe_reused && pre_business_enabled(&prepared, upstream_local);
                                                        reused_hold_deadline = tokio::time::Instant::now();
                                                        upstream_deadline = tokio::time::Instant::now() + policy.websocket_initial_timeout;
                                                        continue;
                                                    }
                                                    upstream_events.clear();
                                                    upstream_stream = futures_util::stream::once(async { Err(error) }).boxed();
                                                    continue;
                                                }
                                                Err(error) => return Err(error),
                                            }
                                        }
                                        upstream_deadline = tokio::time::Instant::now() + policy.websocket_initial_timeout;
                                        let sent = timed_until(&state, turn_deadline.instant(), async {
                                            if tokio::time::Instant::now() >= turn_deadline { return Err(tokio_tungstenite::tungstenite::Error::Io(std::io::Error::new(std::io::ErrorKind::TimedOut, "WebSocket write timed out"))); }
                                            tracker.quota_request_started();
                                            if seeded_bytes == 0 { tracker.begin_attempt("websocket"); }
                                            tracker.capability_fallback(prepared.capability_fallback.clone());
                                            if let Some(identity) = &connection_identity { tracker.upstream_identity(identity.diagnostic.clone()); }
                                            tracker.upstream_request_bytes(seeded_bytes.saturating_add(wire_text.len()));
                                            tracker.upstream_reasoning(reasoning);
                                            tracker.payload("upstream_request", "websocket", &wire_headers, &wire_text);
                                            sink.send(UpstreamMessage::Text(wire_text.into())).await
                                        }).await;
                                        if let Err(error) = sent {
                                            upstream_events.clear();
                                            upstream_stream = futures_util::stream::once(async { Err(error) }).boxed();
                                        }
                                    }
                                }
                                Some("response.steer") => {
                                    let event_id = body.get("event_id").cloned();
                                    let outcome = async {
                                        if upstream_http || upstream_lost || upstream_idle_lost || upstream_sink.is_none() {
                                            return Err(ServiceError::new(409, "steer_transport_unavailable", "response.steer requires the original upstream WebSocket"));
                                        }
                                        let mut parent = steering.parent(&body)?;
                                        if parent.route.permit.is_none() { parent.route.permit = prepared.route.permit.clone(); }
                                        let control = tokio::time::timeout(state.options.request_timeout,
                                            mapping::prepare_control(&state, &caller, &headers, &parent, body.clone())).await
                                            .map_err(|_| ServiceError::new(504, "request_policy_timeout", "Steering validation timed out"))??;
                                        // xAI's Responses socket serializes create turns and does
                                        // not implement the OpenAI steering control contract.
                                        if super::grok_errors::applies(&control.route) {
                                            return Err(ServiceError::new(400, "steering_not_supported", "The selected xAI upstream does not support response.steer"));
                                        }
                                        state.host.check_quota_before_send(&control.route.account_id, &caller, &control.route.model)?;
                                        let wire_text = control.body.to_string();
                                        tracker.payload("upstream_request", "websocket", &control.headers, &wire_text);
                                        // No create defaults, synthesized ack, HTTP emulation or replay.
                                        steering.submitted(&body, control.route.permit.clone(), control.reasoning_ceiling_proof);
                                        probe_reused = false;
                                        prepared.binding.abort_rebuild();
                                        history.invalidate_rebuild_proof();
                                        let result = timed_until(&state, active.then_some(turn_deadline).and_then(Deadline::instant), async {
                                            state.host.quota_request_started(&control.route.account_id);
                                            upstream_sink.as_mut().unwrap().send(UpstreamMessage::Text(wire_text.into())).await
                                        }).await;
                                        retain_after_write_loss(result, &mut upstream_stream, &mut upstream_events)
                                    }.await;
                                    if let Err(error) = outcome {
                                        let mut event = error_event(&error);
                                        if let Some(id) = event_id { event["event_id"] = id; }
                                        timed_client_until(&state, active.then_some(turn_deadline).and_then(Deadline::instant), client_sink.send(Message::Text(event.to_string().into()))).await?;
                                    }
                                }
                                Some("response.interrupt") => {
                                    let target = body.get("response_id").and_then(Value::as_str);
                                    if target.is_some_and(|id| completed_ids.iter().any(|completed| completed == id)) && (!active || target != response_id.as_deref()) { continue; }
                                    if !active || target.is_none() || target != response_id.as_deref() {
                                        let error = ServiceError::new(409, "unknown_interrupt_response", "Interrupt must refer to this connection's active response");
                                        timed_client_until(&state, active.then_some(turn_deadline).and_then(Deadline::instant), client_sink.send(Message::Text(error_event(&error).to_string().into()))).await?;
                                        continue;
                                    }
                                    if !upstream_http && super::grok_errors::applies(&prepared.route) {
                                        let error = ServiceError::new(400, "interrupt_not_supported", "The selected xAI upstream does not support response.interrupt");
                                        let mut event = error_event(&error);
                                        if let Some(id) = body.get("event_id") { event["event_id"] = id.clone(); }
                                        timed_client_until(&state, turn_deadline.instant(), client_sink.send(Message::Text(event.to_string().into()))).await?;
                                        continue;
                                    }
                                    if upstream_http {
                                        let id = target.unwrap().to_owned();
                                        let incomplete = history.interrupted(&prepared, &id)?;
                                        tracing::info!(target: "codex_api", request_id=tracker.diagnostic_request_id(),
                                            upstream="http", phase="interrupted_locally", visible_output=observation.visible_product,
                                            "[NativeAPI][interrupt]");
                                        // Dropping the boxed HTTP body cancels this turn only. Never
                                        // promote a local interruption to a durable completed response.
                                        upstream_events.clear();
                                        upstream_stream = futures_util::stream::empty().boxed();
                                        last_completed_id = None;
                                        last_local_checkpoint_id = Some(id.clone());
                                        if completed_ids.back() != Some(&id) { completed_ids.push_back(id); }
                                        if completed_ids.len() > 256 { completed_ids.pop_front(); }
                                        active = false;
                                        interrupt_pending = None;
                                        response_id = None;
                                        tracker.payload_with("upstream_response", "websocket", &HeaderMap::new(), || incomplete.to_string());
                                        tracker.complete(499, false, observation.usage.take(), Some("client_interrupted".into())).await;
                                        prepared.route.permit = None;
                                        client_deadline = tokio::time::Instant::now() + policy.websocket_idle_timeout;
                                        timed_client_until(&state, None, client_sink.send(Message::Text(incomplete.to_string().into()))).await?;
                                        continue;
                                    }
                                    if interrupt_pending.is_none() {
                                        // An explicit client interrupt is not a retryable rejection.
                                        probe_reused = false;
                                        if let Some(sink) = &mut upstream_sink {
                                            let result = timed_until(&state, turn_deadline.instant(), sink.send(UpstreamMessage::Text(text.to_string().into()))).await;
                                            retain_after_write_loss(result, &mut upstream_stream, &mut upstream_events)?;
                                        }
                                        interrupt_pending = Some((steering.next_control_order(), body.get("event_id").cloned()));
                                        tracing::info!(target: "codex_api", request_id=tracker.diagnostic_request_id(),
                                            upstream="websocket", phase="awaiting_terminal", visible_output=observation.visible_product,
                                            "[NativeAPI][interrupt]");
                                    }
                                }
                                _ => {
                                    let error = ServiceError::new(400, "unsupported_websocket_event", "Expected response.create, response.append, response.steer or response.interrupt");
                                    timed_client_until(&state, active.then_some(turn_deadline).and_then(Deadline::instant), client_sink.send(Message::Text(error_event(&error).to_string().into()))).await?;
                                },
                            }
                        }
                    }
                }
                next = next_upstream_event(&mut upstream_stream, &mut upstream_events, upstream_http), if active || (!upstream_http && !upstream_lost && !upstream_idle_lost) => {
                    // A Pong only confirms the socket is alive. After an explicit
                    // interrupt, only a protocol event can advance the pending turn.
                    if interrupt_pending.is_none() || matches!(&next, Some(Ok(UpstreamMessage::Text(_)))) {
                        upstream_deadline = tokio::time::Instant::now() + policy.websocket_idle_timeout;
                    }
                    let loss = match &next {
                        None | Some(Ok(UpstreamMessage::Close(None))) => true,
                        Some(Ok(UpstreamMessage::Close(Some(frame)))) => u16::from(frame.code) != 1009,
                        Some(Err(error)) => websocket_error_close(error).is_none(),
                        _ => false,
                    };
                    if loss && !upstream_http {
                        if !active && steering.ready() && pending_messages.is_empty() {
                            tracing::info!(
                                target: "codex_api",
                                request_id = tracker.diagnostic_request_id(),
                                "[NativeAPI][websocket] idle upstream socket closed; deferring reconnect to next turn"
                            );
                            prepared.binding.abort_rebuild();
                            prepared.route.permit = None;
                            upstream_sink = None;
                            upstream_events.clear();
                            upstream_stream = futures_util::stream::empty().boxed();
                            upstream_idle_lost = true;
                            interrupt_pending = None;
                            probe_reused = false;
                            reused_turn = false;
                            reused_received_any_event = false;
                            reused_handshake.clear();
                            client_deadline = tokio::time::Instant::now() + policy.websocket_idle_timeout;
                            continue;
                        }
                        let mut error = ServiceError::new(502, "upstream_websocket_lost", "Upstream WebSocket disconnected; send a complete request to reconnect");
                        match &next {
                            Some(Ok(UpstreamMessage::Close(Some(frame)))) => {
                                error = error.with_error_details(close_details(frame));
                            }
                            Some(Err(cause)) => {
                                if let Some(details) = cause.response_error.as_ref().filter(|details| details.get("upstream_close_code").is_some()) {
                                    error = error.with_error_details(json!({
                                        "upstream_close_code":details["upstream_close_code"],
                                        "upstream_close_reason":details["upstream_close_reason"],
                                    }));
                                }
                            }
                            _ => {},
                        }
                        let can_reconnect_reused = active
                            && reused_turn
                            && !reused_received_any_event
                            && !reused_reconnect_attempted
                            && probe_reused
                            && response_id.is_none()
                            && reused_handshake.is_empty()
                            && interrupt_pending.is_none()
                            && steering.ready()
                            && !state.stop.stopped()
                            && tokio::time::Instant::now() < turn_deadline;
                        if can_reconnect_reused {
                            let observed = match &next {
                                Some(Err(cause)) => cause,
                                _ => &error,
                            };
                            tracker.attempt_error(observed);
                            tracker.network_recovery.observe(observed, &policy);
                            tracker.network_recovery.check()?;
                            prepared.execution = prepared.execution.renew_open();
                            if prepare_fresh_socket_replay(
                                &state,
                                &mut prepared,
                                &history,
                                &mut tracker,
                                &caller,
                                &requested_model,
                                turn_deadline,
                            )
                            .await?
                            {
                                tracing::info!(
                                    target: "codex_api",
                                    request_id = tracker.diagnostic_request_id(),
                                    cause = observed.code,
                                    "[NativeAPI][websocket] stale reused upstream socket lost before first event; reconnecting"
                                );
                                reused_reconnect_attempted = true;
                                reused_turn = false;
                                full_replay_parent = None;
                                if let Some(sink) = &mut upstream_sink {
                                    let _ = tokio::time::timeout(std::time::Duration::from_secs(1), sink.close()).await;
                                }
                                upstream_sink = None;
                                upstream_events.clear();
                                upstream_stream = futures_util::stream::empty().boxed();
                                let reopened = while_split_connected(
                                    &state,
                                    &mut client_sink,
                                    &mut client_stream,
                                    &mut pending_messages,
                                    &mut heartbeat,
                                    turn_deadline,
                                    None,
                                    transport_bridge::open_with_retries(
                                        &state,
                                        &caller,
                                        &mut prepared,
                                        &mut tracker,
                                        &policy,
                                        turn_deadline,
                                        &mut history,
                                        std::mem::take(&mut opening_retries),
                                    ),
                                )
                                .await;
                                match reopened {
                                    Ok(opened) => {
                                        upstream_lost = false;
                                        upstream_idle_lost = false;
                                        upstream_sink = opened.sink;
                                        upstream_events.clear();
                                        upstream_stream = opened.stream;
                                        upstream_http = opened.http;
                                        upstream_local = opened.local;
                                        connection_identity = opened.identity;
                                        opening_retries = opened.opening_retries;
                                        probe_reused = opened.probe_reused && pre_business_enabled(&prepared, upstream_local);
                                        reused_handshake.clear();
                                        reused_events = 0;
                                        reused_bytes = 0;
                                        reused_hold_deadline = tokio::time::Instant::now();
                                        upstream_deadline = tokio::time::Instant::now() + policy.websocket_initial_timeout;
                                        continue;
                                    }
                                    Err(open_err) if upstream_connection_lost(&open_err) => {
                                        error = ServiceError::new(
                                            502,
                                            "upstream_websocket_lost",
                                            "Upstream WebSocket disconnected; send a complete request to reconnect",
                                        );
                                        if let Some(details) = open_err
                                            .response_error
                                            .as_ref()
                                            .filter(|details| details.get("upstream_close_code").is_some())
                                        {
                                            error = error.with_error_details(json!({
                                                "upstream_close_code": details["upstream_close_code"],
                                                "upstream_close_reason": details["upstream_close_reason"],
                                            }));
                                        }
                                    }
                                    Err(open_err) => return Err(open_err),
                                }
                            }
                        }
                        if active { tracker.fail(&error).await; }
                        prepared.binding.abort_rebuild();
                        prepared.route.permit = None;
                        // Fence input already received before reporting the loss. It must
                        // never be replayed against a new socket with an unknown outcome.
                        let mut abandoned = std::mem::take(&mut pending_messages);
                        while let Some(ready) = client_stream.next().now_or_never() {
                            match ready {
                                Some(Ok(Message::Text(text))) => {
                                    if abandoned.len() >= 8 { return Err(ServiceError::new(409, "websocket_queue_full", "Too many requests queued before upstream disconnect")); }
                                    abandoned.push_back(text.to_string());
                                }
                                Some(Ok(Message::Ping(value))) => { timed_client_until(&state, None, client_sink.send(Message::Pong(value))).await?; }
                                Some(Ok(Message::Pong(_))) => {},
                                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return Ok(()),
                                _ => {},
                            }
                        }
                        let mut event = error_event(&error);
                        event["error"]["full_context_required"] = json!(true);
                        if let Some(id) = response_id.take() { event["response_id"] = json!(id); }
                        if let Some(id) = prepared.source_body.get("event_id") { event["event_id"] = id.clone(); }
                        timed_client_until(&state, None, client_sink.send(Message::Text(event.to_string().into()))).await?;
                        for text in abandoned {
                            let mut event = error_event(&error);
                            event["error"]["not_sent"] = json!(true);
                            let id = super::blocking::run(state.stop.clone(), state.options.request_timeout, move || {
                                Ok(serde_json::from_str::<Value>(&text).ok().and_then(|body| body.get("event_id").cloned()))
                            }).await?;
                            if let Some(id) = id { event["event_id"] = id; }
                            timed_client_until(&state, None, client_sink.send(Message::Text(event.to_string().into()))).await?;
                        }
                        for id in steering.lost() {
                            let mut event = error_event(&error);
                            event["event_id"] = id;
                            event["error"]["full_context_required"] = json!(true);
                            timed_client_until(&state, None, client_sink.send(Message::Text(event.to_string().into()))).await?;
                        }
                        upstream_sink = None;
                        upstream_events.clear();
                        upstream_stream = futures_util::stream::empty().boxed();
                        upstream_lost = true;
                        upstream_idle_lost = false;
                        active = false;
                        reused_turn = false;
                        reused_received_any_event = false;
                        interrupt_pending = None;
                        probe_reused = false;
                        reused_handshake.clear();
                        last_completed_id = None;
                        last_local_checkpoint_id = None;
                        client_deadline = tokio::time::Instant::now() + policy.websocket_idle_timeout;
                        continue;
                    }
                    match next {
                        Some(Ok(UpstreamMessage::Close(Some(frame)))) if u16::from(frame.code) == 1009 => {
                            return Err(message_too_big_error(&frame.reason));
                        }
                        None | Some(Ok(UpstreamMessage::Close(_))) => {
                            return if active { Err(ServiceError::new(502, "incomplete_upstream_stream", "Upstream closed before completing the response")) } else { Ok(()) };
                        }
                        Some(Err(error)) => return Err(error),
                        Some(Ok(UpstreamMessage::Ping(value))) => { if let Some(sink) = &mut upstream_sink {
                            let result = timed_until(&state, turn_deadline.instant(), sink.send(UpstreamMessage::Pong(value))).await;
                            retain_after_write_loss(result, &mut upstream_stream, &mut upstream_events)?;
                        } }
                        Some(Ok(UpstreamMessage::Pong(_))) | Some(Ok(UpstreamMessage::Frame(_))) => {}
                        Some(Ok(UpstreamMessage::Binary(_))) => return Err(ServiceError::new(502, "invalid_upstream_event", "Upstream Responses WebSocket returned a binary message")),
                        Some(Ok(UpstreamMessage::Text(text))) => {
                            reused_received_any_event = true;
                            tracker.network_recovery.recovered();
                            let mut event: Value = serde_json::from_str(text.as_str()).map_err(|_| ServiceError::new(502, "invalid_upstream_event", "Upstream returned invalid JSON"))?;
                            if super::grok_errors::applies(&prepared.route) {
                                super::grok_errors::normalize_event(&mut event);
                            }
                            if prepared.route.chatgpt_plan {
                                super::official_fallback::normalize_sharing_quota_error(&mut event);
                            }
                            super::upstream_errors::normalize_response_error(&mut event);
                            if steering.interrupt_rejected(&event, interrupt_pending.as_ref()) {
                                tracing::info!(target: "codex_api", request_id=tracker.diagnostic_request_id(),
                                    upstream="websocket", phase="interrupt_rejected", "[NativeAPI][interrupt]");
                                if let Some((_, Some(id))) = interrupt_pending.take() {
                                    if event.get("event_id").is_none() { event["event_id"] = id; }
                                }
                                timed_client_until(&state, turn_deadline.instant(), client_sink.send(Message::Text(event.to_string().into()))).await?;
                                continue;
                            }
                            if steering.control_event(&mut event) {
                                wire.stamp_event(&mut event);
                                tracker.payload("upstream_response", "websocket", &HeaderMap::new(), text.as_str());
                                timed_client_until(&state, active.then_some(turn_deadline).and_then(Deadline::instant), client_sink.send(Message::Text(event.to_string().into()))).await?;
                                continue;
                            }
                            if event["type"] == "response.created" {
                                if !active {
                                    if let Some(mut successor) = steering.successor(&event) {
                                        tracker.start_turn()?;
                                        successor.execution = super::execution::Execution::new(&tracker, &policy);
                                        turn_deadline = successor.execution.total_deadline;
                                        prepared = successor;
                                        requested_model = prepared.request.model.clone();
                                        let capture = tokio::time::timeout(state.options.request_timeout, state.host.payload_logging_enabled()).await.unwrap_or(false);
                                        tracker.context("GET", "/v1/responses", &client_headers, capture);
                                        tracker.desktop_switches(super::acp_local_history::resolve(
                                            &state, tracker.peer_ip(), &client_headers, &prepared.source_body,
                                        ).await.as_ref());
                                        tracker.routed(&caller, &prepared.route, &requested_model);
                                        tracker.routing_identity(&prepared.request);
                                        tracker.prepared_metadata(&prepared);
                                        tracker.begin_attempt("websocket");
                                        observation = ResponseObservation::default();
                                        output_items = super::output_items::OutputCollector::new();
                                        wire = super::response_wire::ResponseWire::default();
                                        history.begin(&prepared);
                                        history.invalidate_rebuild_proof();
                                        active = true;
                                        probe_reused = false;
                                    }
                                } else {
                                    // An explicit continuation can consume pending steering too.
                                    steering.successor(&event);
                                }
                                if let Some(id) = event.pointer("/response/id").and_then(Value::as_str) { steering.remember(id, &prepared); }
                            }
                            if let Some(error) = super::upstream_errors::chat_failure(&event, 0)
                                .filter(|error| websocket_error_close(error).is_some()) {
                                return Err(error);
                            }
                            if !upstream_local {
                                if let Some(code) = super::quota_exhaustion::code(&event) {
                                    let wait = observation.retry_after.max(super::events::retry_after_event(&event));
                                    super::quota_exhaustion::record(&state, &mut tracker, &prepared.route, code, 429, wait, turn_deadline).await?;
                                }
                            }
                            if super::overload::event(&event) {
                                tracker.observe_overload();
                                tracing::info!(target: "codex_api",
                                    event_status = super::upstream_errors::explicit_error_status(&event),
                                    retry_after_ms_hint = super::overload::diagnostics::event_hint_ms(&event),
                                    "[NativeAPI][recovery] request_id={} downstream=websocket upstream={} category=overload",
                                    tracker.diagnostic_request_id(),
                                    if upstream_local { "local" } else if upstream_http { "http" } else { "websocket" });
                            }
                            if !probe_reused { tracker.overload.recovered(); }
                            if probe_reused {
                                if !upstream_http && first_event_rejection(&UpstreamMessage::Text(text.clone()), false).is_some_and(|(error, _)| error.status == 400) {
                                    let mut wire_headers = prepared.headers.clone();
                                    let mut body = prepared
                                        .execution
                                        .clone()
                                        .run(prepare_ws_body(&state, &mut prepared, &mut wire_headers, &mut tracker.field_compat))
                                        .await?;
                                    tracker.field_compat.apply(&prepared.route, &mut body);
                                    if tracker.field_compat.rejected_for(&prepared, &body, 400, &event) {
                                        tracker.field_compat.commit_reasoning(&mut prepared);
                                        tracker.attempt_result(400, false, Some(tracker.field_compat.reason()));
                                        prepared.execution = prepared.execution.renew_open();
                                        if let Some(sink) = &mut upstream_sink { let _ = tokio::time::timeout(std::time::Duration::from_secs(1), sink.close()).await; }
                                        prepared.execution = prepared.execution.renew_open();
                                        let opened = while_split_connected(&state, &mut client_sink, &mut client_stream, &mut pending_messages, &mut heartbeat, turn_deadline, None,
                                            transport_bridge::open_with_retries(&state, &caller, &mut prepared, &mut tracker, &policy, turn_deadline, &mut history, std::mem::take(&mut opening_retries))).await?;
                                        upstream_sink = opened.sink; upstream_events.clear(); upstream_stream = opened.stream;
                                        upstream_http = opened.http; upstream_local = opened.local; connection_identity = opened.identity;
                                        opening_retries = opened.opening_retries;
                                        response_id = None; wire = Default::default();
                                        probe_reused = opened.probe_reused && pre_business_enabled(&prepared, upstream_local); reused_handshake.clear();
                                        reused_events = 0; reused_bytes = 0; reused_hold_deadline = tokio::time::Instant::now();
                                        continue;
                                    }
                                }
                                if prepared.capability_fallback_enabled && super::bootstrap::pre_execution(&event) && super::capabilities::pre_execution_rejection(400, &event) {
                                    tracker.attempt_result(400, false, Some("unsupported_capability"));
                                    if mapping::retry_capability(&state, &mut prepared).await? {
                                        tracker.routed(&caller, &prepared.route, &requested_model);
                                        tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
                                        if let Some(sink) = &mut upstream_sink { let _ = tokio::time::timeout(std::time::Duration::from_secs(1), sink.close()).await; }
                                        let opened = while_split_connected(&state, &mut client_sink, &mut client_stream, &mut pending_messages, &mut heartbeat, turn_deadline, None,
                                            transport_bridge::open(&state, &caller, &mut prepared, &mut tracker, &policy, turn_deadline, &mut history)).await?;
                                        upstream_sink = opened.sink; upstream_events.clear(); upstream_stream = opened.stream;
                                        upstream_http = opened.http; upstream_local = opened.local; connection_identity = opened.identity;
                                        opening_retries = opened.opening_retries;
                                        response_id = None;
                                        probe_reused = opened.probe_reused && pre_business_enabled(&prepared, upstream_local); reused_handshake.clear();
                                        reused_events = 0; reused_bytes = 0;
                                        reused_hold_deadline = tokio::time::Instant::now();
                                        continue;
                                    }
                                }
                                if let Some((error, wait)) = super::grok_errors::applies(&prepared.route).then(|| super::grok_errors::rejection(&event)).flatten().or_else(|| super::bootstrap::rejection(&event))
                                    .or_else(|| continuation::rejection(&event).then(|| (400, event.clone())))
                                    .and_then(|_| first_event_rejection(&UpstreamMessage::Text(text.clone()), super::grok_errors::applies(&prepared.route))) {
                                    tracker.attempt_error(&error);
                                    // HTTP bridge opening already shares the HTTP retry engine;
                                    // its published-metadata continuation must share its actual
                                    // account budget as well, rather than restart socket counters.
                                    let retry = if !upstream_http && continuation::rejection(&event) {
                                        if !active || interrupt_pending.is_some() { false } else {
                                            while_split_connected(&state, &mut client_sink, &mut client_stream, &mut pending_messages, &mut heartbeat, turn_deadline, None,
                                                continuation::recover(&state, &mut prepared, &mut tracker, &event, turn_deadline, "reused_socket", full_replay_parent.as_deref(), &history)).await?
                                        }
                                    } else {
                                        // Large histories may have no durable checkpoint. Only a
                                        // confirmed pre-execution 429 may use this
                                        // socket's complete, owner-checked transcript to fail over.
                                        let check_socket_history = !upstream_http
                                            && active && reused_turn && steering.ready()
                                            && interrupt_pending.is_none()
                                            && error.status == 429
                                            && prepared.execution.selected_account().is_none()
                                            && policy.account_switch_rebuild
                                            && !prepared.transport_pinned
                                            && !prepared.continuation_recovered
                                            && prepared.request.target_account_id.is_none()
                                            && prepared.request.capability_fallback_from.is_none()
                                            && prepared.rebuild_plan.is_none();
                                        let recovery = Box::pin(async {
                                            if upstream_http {
                                                super::retry::recover_before_output(&state, &mut prepared, &mut tracker, &event, error.status, wait, &policy, turn_deadline).await
                                            } else {
                                                if check_socket_history {
                                                    if let Some(body) = history.completed_rate_limit_replay(&prepared)? {
                                                        match mapping::websocket_checkpoint_plan(&state, &prepared, body).await {
                                                            Ok(plan) => prepared.rebuild_plan = plan,
                                                            Err(error) if state.stop.stopped() || tokio::time::Instant::now() >= turn_deadline => return Err(error),
                                                            Err(_) => {}
                                                        }
                                                    }
                                                }
                                                retry_opening_failure(&state, &mut prepared, &mut tracker, &policy, turn_deadline,
                                                    &mut opening_retries, &error, OpeningFailure::Status, wait).await
                                            }
                                        });
                                        if check_socket_history || (policy.continuous_overload_retry && super::overload::event(&event)) {
                                            while_split_connected(&state, &mut client_sink, &mut client_stream, &mut pending_messages, &mut heartbeat,
                                                turn_deadline, response_id.as_deref(), recovery).await?
                                        } else {
                                            recovery.await?
                                        }
                                    };
                                    if retry {
                                        if let Some(sink) = &mut upstream_sink { let _ = tokio::time::timeout(std::time::Duration::from_secs(1), sink.close()).await; }
                                        let recovery_policy = if upstream_http {
                                            super::retry::remaining_credential_policy(&prepared, &tracker, &policy)
                                        } else { policy.clone() };
                                        let attempts = tracker.upstream_attempt_count();
                                        let reopened = while_split_connected(&state, &mut client_sink, &mut client_stream,
                                            &mut pending_messages, &mut heartbeat, turn_deadline,
                                            if policy.continuous_overload_retry && super::overload::event(&event) { response_id.as_deref() } else { None },
                                            transport_bridge::open_with_retries(&state, &caller, &mut prepared, &mut tracker, &recovery_policy, turn_deadline, &mut history, std::mem::take(&mut opening_retries))).await;
                                        let opened = match reopened {
                                            Err(ref failure) if failure.status != 499 && !state.stop.stopped() && tokio::time::Instant::now() < turn_deadline && tracker.upstream_attempt_count() == attempts => return Err(error),
                                            value => value?,
                                        };
                                        upstream_sink = opened.sink;
                                        upstream_events.clear();                                        upstream_stream = opened.stream;
                                        upstream_http = opened.http;
                                        upstream_local = opened.local;
                                        connection_identity = opened.identity;
                                        opening_retries = opened.opening_retries;
                                        response_id = None;
                                        probe_reused = opened.probe_reused && pre_business_enabled(&prepared, upstream_local);
                                        reused_handshake.clear();
                                        reused_events = 0; reused_bytes = 0;
                                        reused_hold_deadline = tokio::time::Instant::now();
                                        upstream_deadline = tokio::time::Instant::now() + policy.websocket_idle_timeout;
                                        continue;
                                    }
                                }
                                if super::bootstrap::handshake(&event) {
                                    reused_bytes = reused_bytes.saturating_add(text.len());
                                    reused_events = reused_events.saturating_add(1);
                                    if reused_events >= super::bootstrap::MAX_EVENTS || reused_bytes >= super::bootstrap::MAX_BYTES {
                                        probe_reused = false;
                                    }
                                    reused_handshake.push((event, text.to_string()));
                                    continue;
                                }
                                probe_reused = false;
                            }
                            tracker.first_response_event(&event);
                            tracker.payload("upstream_response", "websocket", &HeaderMap::new(), text.as_str());
                            if active && !upstream_local && !observation.terminal {
                                tracker.record_response_model(&prepared.route, &event);
                            }
                            let mut events = Vec::new();
                            for (event, _text) in std::mem::take(&mut reused_handshake).into_iter().chain(std::iter::once((event, text.to_string()))) {
                                for restored in restore_ws_events(&mut prepared, upstream_http, event)? {
                                    let text = restored.to_string();
                                    events.push((restored, text));
                                }
                            }
                            for (mut event, mut text) in events {
                                let mut downstream = None;
                                let original = (!upstream_local && matches!(event["type"].as_str(),
                                    Some("response.completed" | "response.done" | "response.incomplete")))
                                    .then(|| event.clone());
                                let identity_restored = !upstream_local && output_items.can_restore_identity(&event);
                                let output_changed = !upstream_local && output_items.observe(&mut event)?;
                                let empty = active && !upstream_local && !prepared.compact
                                    && observation.check_product(&mut event, &prepared.source_body);
                                let presentation_only = !empty && output_changed && !identity_restored;
                                if presentation_only {
                                    // Repair the client transcript without treating a missing or
                                    // contradictory terminal as proof for cross-account replay.
                                    history.invalidate_rebuild_proof();
                                    prepared.binding.abort_rebuild();
                                }
                                let usage_changed = super::output_usage::normalize_usage_details(&mut event);
                                if empty || output_changed || usage_changed { text = event.to_string(); }
                                if !upstream_local {
                                    mapping::observe_event(&state, &prepared,
                                        original.as_ref().filter(|_| presentation_only).unwrap_or(&event)).await?;
                                    history.observe(&prepared, &event);
                                }
                                if event.get("type").and_then(Value::as_str) == Some("response.created") {
                                    response_id = event.pointer("/response/id").and_then(Value::as_str).map(str::to_string);
                            if let Some(id) = response_id.as_deref() { steering.remember(id, &prepared); }
                                }
                                let partial_checkpoint = if upstream_http && !upstream_local {
                                    history.incomplete_anchor(&prepared, &event)
                                } else { None };
                                tracker.quota_event(&event);
                                observation.observe(&event);
                                tracker.capture_response_error(observation.error_message.as_deref(), observation.credential_scope);
                                tracker.capture_request_fault(observation.request_scoped);
                                tracker.capture_transient_rate_limit(observation.transient_rate_limit);
                                tracker.response_tier(observation.service_tier.as_deref());
                                tracker.capture_usage(&observation.usage);
                                let wire_changed = super::replay_wire::instructions(&prepared.source_body, &mut event) | wire.stamp_event(&mut event);
                                if !upstream_local && super::response_wire::visible(&event, super::output_error::is_codex_client(&client_headers)) {
                                    for notice in wire.present_switch(&mut event, &tracker, &prepared).await {
                                        timed_client_until(&state, active.then_some(turn_deadline).and_then(Deadline::instant),
                                            client_sink.send(Message::Text(notice.to_string().into()))).await?;
                                    }
                                }
                                if wire_changed || wire.has_switch_notice() { text = event.to_string(); }
                                if active && observation.terminal {
                                    if interrupt_pending.is_some() {
                                        tracing::info!(target: "codex_api", request_id=tracker.diagnostic_request_id(),
                                            upstream="websocket", phase="terminal", success=observation.succeeded,
                                            terminal=super::events::response_terminal_kind(&event),
                                            visible_output=observation.visible_product, "[NativeAPI][interrupt]");
                                    }
                                    steering.completed(event.pointer("/response/id").and_then(Value::as_str).or(response_id.as_deref()));
                                    if prepared.continuation_recovered {
                                        tracing::info!(target: "codex_api", "[NativeAPI][continuation] request_id={} recovery=finished success={} status={}",
                                            tracker.diagnostic_request_id(), observation.succeeded, observation.http_status.unwrap_or(200));
                                    }
                                    last_completed_id = observation.succeeded.then(|| event.pointer("/response/id").and_then(Value::as_str).or(response_id.as_deref()).map(str::to_owned)).flatten();
                                    if let Some(id) = response_id.as_deref().or_else(|| event.pointer("/response/id").and_then(Value::as_str)) {
                                        if completed_ids.back().is_none_or(|previous| previous != id) { completed_ids.push_back(id.to_owned()); }
                                        if completed_ids.len() > 256 { completed_ids.pop_front(); }
                                    }
                                    interrupt_pending = None;
                                    last_local_checkpoint_id = partial_checkpoint;
                                    tracker.set_retry_after(observation.retry_after);
                                    if upstream_local { tracker.complete_local().await; }
                                    else {
                                        downstream = Some(tracker.defer_downstream());
                                        tracker.complete(observation.http_status.unwrap_or(200), observation.succeeded, observation.usage.take(), observation.error.take()).await;
                                    }
                                    prepared.route.permit = None;
                                    active = false;
                                    if upstream_http { upstream_stream = futures_util::stream::empty().boxed(); }
                                    client_deadline = tokio::time::Instant::now() + policy.websocket_idle_timeout;
                                }
                                if !super::response_wire::visible(&event, super::output_error::is_codex_client(&client_headers)) { continue; }
                                match timed_client_until(&state, active.then_some(turn_deadline).and_then(Deadline::instant), client_sink.send(Message::Text(text.into()))).await {
                                    Ok(()) => { if let Some(outcome) = downstream.as_mut() { outcome.success(); } },
                                    Err(error) => { if let Some(outcome) = downstream.as_mut() { outcome.fail(&error); } return Err(error); },
                                }
                            }
                        }
                    }
                }
            }
        }
    }).await;
    if let Err(error) = &result {
        if active && !observation.terminal {
            tracing::info!(target: "codex_api", request_id=tracker.diagnostic_request_id(),
                upstream=if upstream_http { "http" } else if upstream_local { "local" } else { "websocket" },
                interrupt_pending=interrupt_pending.is_some(), response_started=response_id.is_some(),
                visible_output=observation.visible_product, code=error.code, status=error.status,
                "[NativeAPI][stream_ended_before_terminal]");
        }
    }
    if state.stop.stopped() {
        if let Err(error) = result {
            tracker.fail(&error).await;
        }
        return;
    }
    if let Err(error) = result {
        tracker.fail(&error).await;
        let message = websocket_error_close(&error).map_or_else(
            || Message::Text(error_event(&error).to_string().into()),
            |frame| Message::Close(Some(frame)),
        );
        let _ = tokio::time::timeout(std::time::Duration::from_secs(1), client_sink.send(message))
            .await;
    }
    if let Some(sink) = &mut upstream_sink {
        let _ = tokio::time::timeout(std::time::Duration::from_secs(1), sink.close()).await;
    }
    if let Some((body, size)) = acp_turn {
        // Release the GPT connection and its route permit before the ACP session
        // starts. Forward frames already buffered while GPT was still streaming.
        drop((prepared, history, upstream_sink, upstream_stream));
        match client_sink.reunite(client_stream) {
            Ok(mut socket) => {
                Box::pin(antigravity::run(
                    &state, caller, &client_headers, &mut socket, tracker, &policy,
                    body, size, pending_messages,
                )).await;
            }
            Err(_) => tracker.fail(&ServiceError::new(499, "client_disconnected",
                "Could not resume the Responses connection")).await,
        }
        return;
    }
    let _ = tokio::time::timeout(std::time::Duration::from_secs(1), client_sink.close()).await;
}

struct ClientHeartbeat {
    interval: std::time::Duration,
    next: tokio::time::Instant,
}

impl ClientHeartbeat {
    fn new(interval: std::time::Duration) -> Self {
        Self { interval, next: tokio::time::Instant::now() + interval }
    }

    async fn tick(&mut self) {
        if self.interval.is_zero() {
            std::future::pending::<()>().await;
        }
        tokio::time::sleep_until(self.next).await;
        self.next = tokio::time::Instant::now() + self.interval;
    }
}

fn while_connected<'a, T: Send + 'a>(
    state: &'a AppState,
    socket: &'a mut WebSocket,
    pending: &'a mut VecDeque<String>,
    heartbeat: &'a mut ClientHeartbeat,
    deadline: Deadline,
    interrupt_target: Option<&'a str>,
    future: impl std::future::Future<Output = Result<T, ServiceError>> + Send + 'a,
) -> futures_util::future::BoxFuture<'a, Result<T, ServiceError>> {
    Box::pin(async move {
    tokio::pin!(future);
    loop {
        tokio::select! {
            result = &mut future => return result,
            _ = heartbeat.tick() => timed_client_until(state, deadline.instant(), socket.send(Message::Ping(Vec::new().into()))).await?,
            next = socket.recv() => match next {
                Some(Ok(Message::Ping(value))) => timed_until(state, deadline.instant(), socket.send(Message::Pong(value))).await?,
                Some(Ok(Message::Pong(_))) => {},
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return Err(ServiceError::new(499, "client_disconnected", "Client WebSocket disconnected")),
                Some(Ok(Message::Text(text))) => {
                    if let Some(error) = opening_control(state, text, pending, interrupt_target).await {
                        if error.code == "client_interrupted" { return Err(error); }
                        timed_client_until(state, deadline.instant(), socket.send(Message::Text(error_event(&error).to_string().into()))).await?;
                    }
                },
                Some(Ok(Message::Binary(_))) => {
                    let error = ServiceError::new(400, "invalid_websocket_message", "Responses WebSocket requires JSON text messages");
                    timed_client_until(state, deadline.instant(), socket.send(Message::Text(error_event(&error).to_string().into()))).await?;
                },
            }
        }
    }
    })
}

fn pre_business_enabled(prepared: &Prepared, local: bool) -> bool {
    !local && !prepared.route.chatgpt_plan
        && prepared.route.wire_api == super::contract::WireApi::Responses
        && prepared.raw_chat.is_none()
}

fn websocket_route_changed(previous: &Prepared, next: &Prepared) -> bool {
    let base_url = next.route.websocket_endpoint.as_ref().map_or(
        next.route.base_url.as_str(), |endpoint| endpoint.base_url.as_str(),
    );
    websocket_transport_changed(&previous.route, &next.route)
        || websocket_connection_headers_changed(&previous.headers, &next.headers)
        || (super::opencode_go::is_opencode_go_base_url(base_url)
            && (previous.headers.get(super::opencode_go::SESSION_HEADER)
                != next.headers.get(super::opencode_go::SESSION_HEADER)
                || previous.binding.session_id() != next.binding.session_id()))
}

// Connection-local routing hints are retained across turns and retries. They
// are never forwarded as client-supplied headers on a passthrough route.
pub(super) const ROUTING_HEADERS: [(&str, &str); 2] = [
    ("session-id", "x-cockpit-internal-routing-session"),
    ("thread-id", "x-cockpit-internal-routing-thread"),
];

pub(super) fn clear_routing_header_markers(headers: &mut HeaderMap) {
    for (_, marker) in ROUTING_HEADERS {
        headers.remove(marker);
    }
}

pub(super) fn websocket_transport_changed(
    previous: &super::contract::Route,
    next: &super::contract::Route,
) -> bool {
    let stable_assertion = previous
        .transport_identity
        .as_deref()
        .is_some_and(|identity| !identity.is_empty())
        && previous.transport_identity == next.transport_identity;
    let endpoint_changed = match (&previous.websocket_endpoint, &next.websocket_endpoint) {
        (None, None) => false,
        (Some(previous), Some(next)) => {
            previous.base_url != next.base_url
                || websocket_host_headers_changed(
                    &previous.headers,
                    &next.headers,
                    stable_assertion,
                )
        }
        _ => true,
    };
    previous.account_id != next.account_id
        || previous.continuity_id() != next.continuity_id()
        || previous.official_registration_id != next.official_registration_id
        || previous.owner_id != next.owner_id
        || previous.transport_identity != next.transport_identity
        || previous.installation_profile != next.installation_profile
        || previous.proxy_url != next.proxy_url
        || previous.base_url != next.base_url
        || previous.wire_api != next.wire_api
        || previous.chatgpt != next.chatgpt
        || endpoint_changed
        || websocket_host_headers_changed(&previous.headers, &next.headers, stable_assertion)
}

fn websocket_host_headers_changed(
    previous: &HeaderMap,
    next: &HeaderMap,
    stable_assertion: bool,
) -> bool {
    if previous == next {
        return false;
    }
    let is_assertion = |headers: &HeaderMap| {
        headers
            .get("authorization")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with("AgentAssertion "))
    };
    if stable_assertion && is_assertion(previous) && is_assertion(next) {
        // The host's digest covers runtime/task/private-key generation. A fresh
        // timestamp signature alone does not require closing the same session.
        let mut previous = previous.clone();
        let mut next = next.clone();
        previous.remove("authorization");
        next.remove("authorization");
        return previous != next;
    }
    // Hosts without a transport digest still cannot keep a socket authenticated
    // with the previous Bearer token after routing returns new credentials.
    true
}

fn websocket_connection_headers_changed(previous: &HeaderMap, next: &HeaderMap) -> bool {
    !websocket_connection_header_changes(previous, next).is_empty()
}

fn websocket_connection_header_changes(previous: &HeaderMap, next: &HeaderMap) -> Vec<&'static str> {
    [
        "session-id",
        "session_id",
        "thread-id",
        "thread_id",
        "x-grok-conv-id",
        "x-codex-installation-id",
        "installation-id",
        "user-agent",
        "originator",
        "version",
        "openai-beta",
        "x-codex-beta-features",
        "chatgpt-account-id",
        "x-openai-fedramp",
    ]
    .into_iter()
    .filter(|name| previous.get_all(*name).iter().ne(next.get_all(*name).iter()))
    .collect()
}
fn while_split_connected<'a, T: Send + 'a>(
    state: &'a AppState,
    sink: &'a mut futures_util::stream::SplitSink<WebSocket, Message>,
    stream: &'a mut futures_util::stream::SplitStream<WebSocket>,
    pending: &'a mut VecDeque<String>,
    heartbeat: &'a mut ClientHeartbeat,
    deadline: Deadline,
    interrupt_target: Option<&'a str>,
    future: impl std::future::Future<Output = Result<T, ServiceError>> + Send + 'a,
) -> futures_util::future::BoxFuture<'a, Result<T, ServiceError>> {
    Box::pin(async move {
    tokio::pin!(future);
    loop {
        tokio::select! {
            result = &mut future => return result,
            _ = heartbeat.tick() => timed_client_until(state, deadline.instant(), sink.send(Message::Ping(Vec::new().into()))).await?,
            next = stream.next() => match next {
                Some(Ok(Message::Ping(value))) => timed_until(state, deadline.instant(), sink.send(Message::Pong(value))).await?,
                Some(Ok(Message::Pong(_))) => {},
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return Err(ServiceError::new(499, "client_disconnected", "Client WebSocket disconnected")),
                Some(Ok(Message::Text(text))) => {
                    if let Some(error) = opening_control(state, text, pending, interrupt_target).await {
                        if error.status == 499 { return Err(error); }
                        timed_client_until(state, deadline.instant(), sink.send(Message::Text(error_event(&error).to_string().into()))).await?;
                    }
                },
                Some(Ok(Message::Binary(_))) => {
                    let error = ServiceError::new(400, "invalid_websocket_message", "Responses WebSocket requires JSON text messages");
                    timed_client_until(state, deadline.instant(), sink.send(Message::Text(error_event(&error).to_string().into()))).await?;
                },
            }
        }
    }
    })
}

async fn open_response(
    state: &Arc<AppState>,
    prepared: &mut Prepared,
    tracker: &mut RequestTracker,
    policy: &ExecutionPolicy,
    deadline: Deadline,
    mut retries: OpeningRetries,
    history: &history::History,
) -> Result<
    (
        super::websocket_io::UpstreamSocket,
        Vec<UpstreamMessage>,
        ConnectionIdentity,
        OpeningRetries,
    ),
    ServiceError,
> {
    if prepared.route.wire_api != super::contract::WireApi::Responses {
        return Err(ServiceError::new(
            426,
            "websockets_unsupported",
            "Use HTTP Responses for this provider account",
        ));
    }
    // Candidate exclusions can come from preparation without an upstream send.
    let mut previous_open_deadline = None;
    loop {
        if state.stop.stopped() {
            return Err(stopping_error());
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(super::retry::total_timeout());
        }
        tracker.network_recovery.check()?;
        if previous_open_deadline == Some(prepared.execution.open_deadline) {
            prepared.execution = prepared.execution.renew_open();
        }
        previous_open_deadline = Some(prepared.execution.open_deadline);
        if prepared.route.wire_api != super::contract::WireApi::Responses {
            return Err(ServiceError::new(
                426,
                "websockets_unsupported",
                "The replacement account does not support Responses WebSockets",
            ));
        }
        let mut headers = prepared.headers.clone();
        let opening = prepared.execution.clone();
        let mut wire_body = opening.run(prepare_ws_body(state, prepared, &mut headers, &mut tracker.field_compat)).await?;
        tracker.field_compat.apply(&prepared.route, &mut wire_body);
        let parent = state.reasoning_proofs.parent(prepared, &wire_body);
        prepared.reasoning_ceiling_proof = opening
            .run(super::reasoning_policy::check_dispatch_with_parent(
                state, &prepared.caller, &prepared.route, &prepared.source_body, &wire_body,
                super::contract::WireApi::Responses, parent,
            ))
            .await?;
        // A new side chat can inherit hundreds of MB of images. Prime the
        // same authenticated socket in bounded, non-generating messages;
        // retain the complete source for recovery and history validation.
        let seed_plan = if context_seed::eligible(prepared, &wire_body) {
            let (body, plan) = super::blocking::run(
                state.stop.clone(), state.options.request_timeout,
                move || {
                    let plan = context_seed::Plan::build(&wire_body, context_seed::MESSAGE_BYTES);
                    Ok((wire_body, plan))
                },
            ).await?;
            wire_body = body;
            plan?
        } else { None };
        let endpoint = prepared.route.websocket_endpoint.as_ref();
        let base_url = endpoint.map_or(prepared.route.base_url.as_str(), |endpoint| {
            endpoint.base_url.as_str()
        });
        let deadline = tracker.overload.deadline(deadline);
        let url = format!("{}/responses", base_url.trim_end_matches('/'));
        apply_websocket_endpoint_headers(&mut headers, &prepared.route);
        super::opencode_go::apply_session_header(
            base_url, &prepared.caller.id, &prepared.binding, &mut tracker.opencode_go_session, &mut headers,
        );
        let headers = websocket_headers(&headers, prepared.route.chatgpt);
        let wire_headers = headers.clone();
        let upstream_identity = super::diagnostics::capture_header_identity(&headers);
        if let Err(error) = context_seed::check_quota(state, tracker, deadline).await {
            if retry_local_quota_opening(state, prepared, tracker, deadline, &error).await? {
                // Preserve the original opening deadline across local skips.
                previous_open_deadline = None;
                continue;
            }
            return Err(retries.last_upstream_failure.clone().unwrap_or(error));
        }
        let connected = super::transport::connect_websocket_tracked(
            &prepared.route,
            &url,
            headers,
            state.options.max_event_bytes,
            policy.websocket_fragment_timeout,
            policy.websocket_connect_timeout.min(
                deadline.cap(opening.prepare_deadline())
                    .saturating_duration_since(tokio::time::Instant::now()),
            ),
            state.stop.clone(),
            |headers| {
                tracker.begin_attempt("websocket");
                tracker.capability_fallback(prepared.capability_fallback.clone());
                tracker.upstream_headers(headers);
            },
        )
        .await;
        let (mut upstream, response_headers) = match connected {
            Ok(value) => value,
            Err(error) => {
                if error.upstream_not_sent {
                    tracker.discard_unsent_attempt();
                } else {
                    tracker.attempt_error(&error);
                }
                if !state.stop.stopped() && tokio::time::Instant::now() < deadline {
                    tracker.network_recovery.observe(&error, policy);
                    tracker.network_recovery.check()?;
                }
                tracker.set_retry_after(error.retry_after);
                let kind = if error.upstream_not_sent { OpeningFailure::Send } else { match error.code {
                    "websocket_upstream_rejected" | "upstream_model_unavailable" => {
                        OpeningFailure::Status
                    }
                    "websocket_connect_failed" | "websocket_connect_timeout" => {
                        OpeningFailure::Send
                    }
                    _ => OpeningFailure::Fatal,
                }};
                if retry_opening_failure(
                    state,
                    prepared,
                    tracker,
                    policy,
                    deadline,
                    &mut retries,
                    &error,
                    kind,
                    error.retry_after,
                )
                .await?
                {
                    continue;
                }
                return Err(if error.upstream_not_sent {
                    retries.last_upstream_failure.clone().unwrap_or(error)
                } else { error });
            }
        };
        tracker.quota_headers(&response_headers);
        tracker.upstream_response_headers(&response_headers);
        mapping::observe_headers(state, prepared, &response_headers).await?;
        if let Err(error) = context_seed::check_quota(state, tracker, deadline).await {
            // The upgrade reached upstream; no response.create has been sent.
            // Roll back inference accounting while retaining that distinction
            // in transport tracing, then close before changing credentials.
            let unstarted = tracker.discard_unstarted_websocket_attempt();
            let close_deadline = deadline
                .cap(prepared.execution.prepare_deadline())
                .min(tokio::time::Instant::now() + std::time::Duration::from_secs(1));
            let _ = tokio::time::timeout_at(close_deadline, upstream.close()).await;
            if unstarted
                && retry_local_quota_opening(state, prepared, tracker, deadline, &error).await?
            {
                previous_open_deadline = None;
                continue;
            }
            return Err(retries.last_upstream_failure.clone().unwrap_or(error));
        }
        let seeded_bytes = if let Some(plan) = seed_plan {
            tracker.quota_request_started();
            match context_seed::prime(state, &mut upstream, &wire_body, &plan, tracker, policy, deadline).await {
                Ok(seed) => {
                    tracing::info!(target: "codex_api", request_id=tracker.diagnostic_request_id(),
                        chunks=plan.ranges.len(), seeded_bytes=seed.bytes, largest_message_bytes=seed.largest_message,
                        preload_input_tokens=seed.input_tokens, preload_cached_tokens=seed.cached_tokens,
                        "[NativeAPI][websocket] bootstrap=segmented_context");
                    wire_body = plan.final_body(&wire_body, &seed.previous_id);
                    seed.bytes
                }
                Err(error) => {
                    tracker.attempt_error(&error);
                    let _ = tokio::time::timeout(std::time::Duration::from_secs(1), upstream.close()).await;
                    if error.code == "quota_reserved" && error.upstream_not_sent
                        && retry_local_quota_opening(state, prepared, tracker, deadline, &error).await? {
                        previous_open_deadline = None;
                        continue;
                    }
                    return Err(error);
                }
            }
        } else { 0 };
        let wire_text = wire_body.to_string();
        tracker.upstream_reasoning(ReasoningSnapshot::capture(&wire_body));
        tracker.upstream_request_bytes(seeded_bytes.saturating_add(wire_text.len()));
        tracker.payload("upstream_request", "websocket", &wire_headers, &wire_text);
        let initial = async {
            timed_until(state, deadline.instant(), async {
                tracker.quota_request_started();
                upstream.send(UpstreamMessage::Text(wire_text.into())).await
            }).await?;
            let initial_deadline = deadline.cap(tokio::time::Instant::now() + policy.websocket_initial_timeout);
            let mut buffered = Vec::new();
            let mut size = 0usize;
            let mut hold_deadline = None;
            loop {
                let mut stop = state.stop.clone();
                let next = tokio::select! {
                    _ = stop.wait() => return Err(stopping_error()),
                    _ = deadline::sleep_until(hold_deadline.unwrap_or(initial_deadline)), if hold_deadline.is_some() => return Ok(buffered),
                    result = deadline::timeout_at(initial_deadline, upstream.next()) => result.map_err(|_| {
                        if tokio::time::Instant::now() >= deadline { super::retry::total_timeout() }
                        else { ServiceError::new(504, "websocket_initial_timeout", "Upstream WebSocket did not send its first event") }
                    })?,
                };
                match next {
                    Some(Ok(message @ UpstreamMessage::Text(_))) => {
                        let mut all_handshake = true;
                        for message in super::event_documents::websocket(message) {
                            let UpstreamMessage::Text(text) = &message else { unreachable!() };
                            let event: Value = serde_json::from_str(text.as_str()).map_err(|_| ServiceError::new(502, "invalid_upstream_event", "Upstream returned invalid JSON"))?;
                            if super::bootstrap::handshake(&event) {
                                size = size.saturating_add(text.len());
                            } else {
                                all_handshake = false;
                            }
                            buffered.push(message);
                        }
                        hold_deadline.get_or_insert(tokio::time::Instant::now() + super::bootstrap::MAX_HOLD);
                        if !all_handshake || buffered.len() > super::bootstrap::MAX_EVENTS || size >= super::bootstrap::MAX_BYTES { return Ok(buffered); }
                    },
                    Some(Ok(UpstreamMessage::Ping(value))) => timed_until(state, Some(initial_deadline), upstream.send(UpstreamMessage::Pong(value))).await?,
                    Some(Ok(UpstreamMessage::Pong(_))) | Some(Ok(UpstreamMessage::Frame(_))) => {},
                    Some(Ok(UpstreamMessage::Binary(_))) => return Err(ServiceError::new(502, "invalid_upstream_event", "Upstream Responses WebSocket returned a binary message")),
                    Some(Ok(UpstreamMessage::Close(Some(frame)))) if u16::from(frame.code) == 1009 => return Err(message_too_big_error(&frame.reason)),
                    Some(Ok(UpstreamMessage::Close(Some(frame)))) => return Err(upstream_closed(&frame, buffered.is_empty())),
                    Some(Err(error)) => return Err(initial_frame_error(&error)),
                    _ => return Err(ServiceError::new(502, "incomplete_upstream_stream", "Upstream closed before its first response event")),
                }
            }
        }.await;
        match initial {
            Ok(initial) => {
                let last = initial.last().expect("opening always buffers a message");
                let within_fence = initial.len() <= super::bootstrap::MAX_EVENTS
                    && initial.iter().enumerate().map(|(index, message)| match message {
                        UpstreamMessage::Text(text) if index + 1 < initial.len()
                            || serde_json::from_str::<Value>(text).is_ok_and(|event| super::bootstrap::handshake(&event)) => text.len(),
                        _ => 0,
                    }).sum::<usize>() < super::bootstrap::MAX_BYTES;
                if within_fence && initial.iter().take(initial.len().saturating_sub(1)).all(|message| {
                    matches!(message, UpstreamMessage::Text(text) if serde_json::from_str::<Value>(text).is_ok_and(|event| super::bootstrap::handshake(&event)))
                }) {
                    if let UpstreamMessage::Text(text) = last {
                        if let Ok(event) = serde_json::from_str::<Value>(text) {
                            let status = first_event_rejection(last, false).map(|(error, _)| error.status).unwrap_or(0);
                            if tracker.field_compat.rejected_for(&prepared, &wire_body, status, &event) {
                                tracker.field_compat.commit_reasoning(prepared);
                                tracker.attempt_result(400, false, Some(tracker.field_compat.reason()));
                                let _ = tokio::time::timeout(std::time::Duration::from_secs(1), upstream.close()).await;
                                continue;
                            }
                        }
                    }
                }
                let capability_rejection = within_fence && prepared.capability_fallback_enabled
                    && initial.iter().enumerate().all(|(index, message)| {
                        let UpstreamMessage::Text(text) = message else {
                            return false;
                        };
                        let Ok(event) = serde_json::from_str::<Value>(text.as_str()) else {
                            return false;
                        };
                        if index + 1 == initial.len() {
                            super::bootstrap::pre_execution(&event) && super::capabilities::pre_execution_rejection(400, &event)
                        } else {
                            super::bootstrap::handshake(&event)
                        }
                    });
                if capability_rejection {
                    tracker.attempt_result(400, false, Some("unsupported_capability"));
                    if mapping::retry_capability(state, prepared).await? {
                        tracker.routed(&prepared.caller, &prepared.route, &prepared.request.model);
                        tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
                        // Re-open through the shared HTTP bridge so a replacement
                        // need not support the source's authenticated socket.
                        return Err(ServiceError::new(
                            426,
                            "websocket_upstream_rejected",
                            "The replacement account will use HTTP Responses",
                        ));
                    }
                }
                let retryable = within_fence && (initial.len() == 1
                    || match last {
                        UpstreamMessage::Text(text) => serde_json::from_str::<Value>(text.as_str())
                            .ok()
                            .is_some_and(|mut event| {
                                super::upstream_errors::normalize_response_error(&mut event);
                                super::bootstrap::rejection(&event).is_some()
                                    || (super::grok_errors::applies(&prepared.route)
                                        && super::grok_errors::rejection(&event).is_some())
                            }),
                        _ => false,
                    });
                // Initial metadata may already have been buffered. Replay only
                // if every preceding frame is a proven pre-execution handshake.
                let continuation_event = within_fence.then(|| continuation::initial_rejection(&initial)).flatten();
                if let Some(event) = continuation_event {
                    if continuation::recover(state, prepared, tracker, &event, deadline, "new_socket", None, history).await? {
                        let _ = tokio::time::timeout(std::time::Duration::from_secs(1), upstream.close()).await;
                        continue;
                    }
                }
                if let Some((error, wait)) = retryable
                    .then(|| {
                        first_event_rejection(last, super::grok_errors::applies(&prepared.route))
                    })
                    .flatten()
                {
                    tracker.attempt_error(&error);
                    tracker.set_retry_after(wait);
                    if let UpstreamMessage::Text(text) = last {
                        tracker.payload(
                            "upstream_response",
                            "websocket",
                            &HeaderMap::new(),
                            text.as_str(),
                        );
                    }
                    if retry_opening_failure(
                        state,
                        prepared,
                        tracker,
                        policy,
                        deadline,
                        &mut retries,
                        &error,
                        OpeningFailure::Status,
                        wait,
                    )
                    .await?
                    {
                        continue;
                    }
                }
                tracker.network_recovery.recovered();
                let identity = ConnectionIdentity {
                    diagnostic: upstream_identity,
                    codex_routing_hint: codex_routing_hint(&wire_headers, &prepared.route).cloned(),
                };
                return Ok((upstream, initial, identity, retries));
            }
            Err(error) => {
                tracker.attempt_error(&error);
                if !state.stop.stopped() && tokio::time::Instant::now() < deadline {
                    tracker.network_recovery.observe(&error, policy);
                    tracker.network_recovery.check()?;
                }
                let kind = match error.code {
                    "invalid_upstream_event" | "message_too_big" | "websocket_pool_unavailable" => OpeningFailure::Fatal,
                    "websocket_send_failed" | "websocket_send_timeout" => OpeningFailure::Send,
                    _ => OpeningFailure::Bootstrap,
                };
                if !retry_opening_failure(
                    state,
                    prepared,
                    tracker,
                    policy,
                    deadline,
                    &mut retries,
                    &error,
                    kind,
                    None,
                )
                .await?
                {
                    return Err(error);
                }
            }
        }
    }
}

#[derive(Default)]
struct OpeningRetries {
    refreshed: bool,
    credentials: usize,
    send: u8,
    status: u8,
    bootstrap: u8,
    cooldown_round: bool,
    last_upstream_failure: Option<ServiceError>,
    failed_egresses: Vec<mapping::ProxyEgress>,
}

/// A local quota gate can skip a candidate only before inference is sent and
/// only where the same identity and history fences permit account replay.
async fn retry_local_quota_opening(
    state: &AppState,
    prepared: &mut Prepared,
    tracker: &mut RequestTracker,
    deadline: Deadline,
    error: &ServiceError,
) -> Result<bool, ServiceError> {
    if error.code != "quota_reserved"
        || !error.upstream_not_sent
        || prepared.transport_pinned
        || prepared.request.target_account_id.is_some()
    {
        return Ok(false);
    }
    if !mapping::local_quota_prepared_replay_is_safe(prepared)
        && prepared.execution.policy.account_switch_rebuild
        && prepared.replay_body().get("previous_response_id").is_some_and(Value::is_string) {
        // The next turn has not generated output. Expand only a durable,
        // complete caller/owner-checked parent before considering another owner.
        match deadline::timeout_at(deadline, mapping::recover_previous(state, prepared)).await {
            Ok(Ok(())) => {},
            Ok(Err(error)) if state.stop.stopped() => return Err(error),
            Ok(Err(_)) => return Ok(false),
            Err(_) => return Err(super::retry::total_timeout()),
        }
    }
    if !mapping::local_quota_prepared_replay_is_safe(prepared) { return Ok(false); }
    tracker.release_route();
    let mut stop = state.stop.clone();
    let replacement = tokio::select! {
        _ = stop.wait() => return Err(stopping_error()),
        result = deadline::timeout_at(deadline, mapping::retry_local_quota_account(state, prepared)) =>
            result.map_err(|_| super::retry::total_timeout())?,
    };
    match replacement {
        Ok(()) => {
            tracker.routed(&prepared.caller, &prepared.route, &prepared.request.model);
            tracker.routing_identity(&prepared.request);
            tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
            tracker.prepared_metadata(prepared);
            Ok(true)
        }
        Err(error)
            if !state.stop.stopped()
                && tokio::time::Instant::now() < deadline
                && matches!(error.code, "no_available_account" | "quota_reserved") => Ok(false),
        Err(error) => Err(error),
    }
}

#[derive(Clone, Copy)]
enum OpeningFailure {
    Send,
    Status,
    Bootstrap,
    Fatal,
}

#[allow(clippy::too_many_arguments)]
async fn retry_opening_failure(
    state: &AppState,
    prepared: &mut Prepared,
    tracker: &mut RequestTracker,
    policy: &ExecutionPolicy,
    deadline: Deadline,
    retries: &mut OpeningRetries,
    error: &ServiceError,
    kind: OpeningFailure,
    wait: Option<std::time::Duration>,
) -> Result<bool, ServiceError> {
    if prepared.route.chatgpt && crate::modules::codex_device_restrictions::explicit_message(&error.message) {
        return Ok(false);
    }
    if !tracker.overload.continuous() {
        retries.credentials = retries.credentials.max(tracker.upstream_account_ids().len().saturating_sub(1));
    }
    if !error.upstream_not_sent {
        retries.last_upstream_failure = Some(error.clone().with_retry_after(wait.max(error.retry_after)));
    }
    if state.stop.stopped() {
        return Err(stopping_error());
    }
    if tokio::time::Instant::now() >= deadline {
        return Err(super::retry::total_timeout());
    }
    let exhausted = if matches!(kind, OpeningFailure::Status) && !error.upstream_not_sent {
        error.response_error.as_ref().and_then(super::quota_exhaustion::code)
    } else {
        None
    };
    if let Some(code) = exhausted {
        super::quota_exhaustion::record(state, tracker, &prepared.route, code, error.status, wait.max(error.retry_after), deadline).await?;
    }
    if matches!(kind, OpeningFailure::Fatal) || upstream_connection_lost(error) {
        return Ok(false);
    }
    if prepared.continuation_recovered {
        return Ok(false);
    }
    if error.code == super::upstream_errors::REQUEST_SCOPED {
        return Ok(false);
    }
    let model_capacity = matches!(kind, OpeningFailure::Status)
        && exhausted.is_none()
        && error.transient_rate_limit
        && !error.response_error.as_ref().is_some_and(super::overload::excluded);
    let overload = (policy.continuous_overload_retry || !error.transient_rate_limit)
        && matches!(kind, OpeningFailure::Status) && super::overload::failure(error);
    let failed_route = overload.then(|| {
        let mut route = prepared.route.clone();
        route.permit = None;
        route
    });
    let model_unavailable = error.code == "upstream_model_unavailable"
        || super::upstream_errors::model_unavailable_message(
            error.status,
            &error.message,
            &prepared.route.model,
        );
    if matches!(kind, OpeningFailure::Status)
        && error.status == 401
        && exhausted.is_none()
        && !retries.refreshed
        && !model_unavailable
        && super::retry::can_refresh_credentials(prepared)
    {
        tracker.release_route();
        let mut stop = state.stop.clone();
        let refresh = tokio::select! {
            _ = stop.wait() => return Err(stopping_error()),
            result = deadline::timeout_at(deadline, mapping::refresh(state, prepared)) => result.map_err(|_| super::retry::total_timeout())?,
        };
        retries.refreshed = true;
        match refresh {
            Ok(()) => {
                tracker.routed(&prepared.caller, &prepared.route, &prepared.request.model);
                tracker.routing_identity(&prepared.request);
                tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
                tracker.prepared_metadata(&prepared);
                return Ok(true);
            }
            Err(error)
                if state.stop.stopped()
                    || tokio::time::Instant::now() >= deadline
                    || matches!(error.code, "refresh_owner_changed" | "official_fallback_authorization_changed") =>
            {
                return Err(error)
            }
            Err(_) => {}
        }
    }
    let backoff = match kind {
        OpeningFailure::Send if !error.upstream_not_sent && retries.send < policy.send_retries => {
            retries.send += 1;
            Some((
                policy
                    .retry_base_delay
                    .saturating_mul(1u32 << u32::from(retries.send.saturating_sub(1).min(8))),
                policy.send_retry_max_delay,
            ))
        }
        OpeningFailure::Status
            if matches!(error.status, 408 | 500 | 502 | 503 | 504)
                && exhausted.is_none()
                && !model_unavailable
                && !(policy.continuous_overload_retry && overload)
                && retries.status < policy.status_retries =>
        {
            retries.status += 1;
            Some((
                wait.unwrap_or_else(|| {
                    policy
                        .status_retry_base_delay
                        .saturating_mul(1u32 << u32::from(retries.status.saturating_sub(1).min(8)))
                }),
                policy.status_retry_max_delay,
            ))
        }
        OpeningFailure::Bootstrap if retries.bootstrap < policy.bootstrap_retries => {
            retries.bootstrap += 1;
            Some((policy.retry_base_delay, policy.retry_max_delay))
        }
        _ => None,
    };
    let is_dial_failure = matches!(kind, OpeningFailure::Send)
        && matches!(
            error.code,
            "websocket_connect_timeout" | "websocket_connect_failed"
        );
    if let Some((delay, maximum)) = backoff {
        if is_dial_failure {
            tracker.show_reconnecting();
        }
        super::retry::delay(state, delay, maximum, deadline).await?;
        if error.transport_failure_kind().is_some() {
            super::retry::renew_transport_after_failure(state, prepared, tracker, error).await?;
        } else {
            prepared.execution = prepared.execution.renew_open();
        }
        return Ok(true);
    }
    if exhausted.is_none() && !overload && matches!(kind, OpeningFailure::Status)
        && (model_unavailable
            || matches!(
                error.status,
                401 | 402 | 403 | 408 | 429 | 500 | 502 | 503 | 504
            ))
    {
        let mut stop = state.stop.clone();
        tokio::select! {
            _ = stop.wait() => return Err(stopping_error()),
            result = deadline::timeout_at(deadline, async {
                if error.transient_rate_limit { state.host.route_transient_rate_limited(&prepared.route, &prepared.route.model, wait).await; }
                else { state.host.route_failed_attempt(&prepared.route, &prepared.route.model, if model_unavailable { 404 } else { error.status }, wait, error.credential_scope, Some(&error.message)).await; }
            }) => result.map_err(|_| super::retry::total_timeout())?,
        }
        tracker.mark_failure_cooldown_recorded(&prepared.route.account_id);
    }
    // Authentication failures and throttling must never spend network retries.
    // A self-contained opening can move to another route; opaque continuation
    // requests have a hard preferred account and cannot cross owner boundaries.
    if (exhausted.is_some() || model_unavailable
        || matches!(
            error.status,
            401 | 402 | 403 | 408 | 429 | 500 | 502 | 503 | 504
        ))
        && (model_capacity || exhausted.is_some() || error.upstream_not_sent
            || super::retry::credential_limit_allows(policy, retries.credentials))
        && super::retry::can_switch_account(prepared)
    {
        if is_dial_failure {
            let egress = mapping::ProxyEgress::from_route(&prepared.route);
            if !retries.failed_egresses.contains(&egress) {
                retries.failed_egresses.push(egress);
            }
        }
        tracker.release_route();
        let mut stop = state.stop.clone();
        let replacement = tokio::select! {
            _ = stop.wait() => return Err(stopping_error()),
            result = deadline::timeout_at(
                deadline,
                mapping::retry_other_account_excluding_egress(
                    state,
                    prepared,
                    if is_dial_failure {
                        &retries.failed_egresses
                    } else {
                        &[]
                    },
                ),
            ) => result.map_err(|_| super::retry::total_timeout())?,
        };
        match replacement {
            Ok(()) => {
                if let Some(route) = &failed_route {
                    super::retry::note_failed_route(state,tracker,route,503,wait,error.credential_scope,Some(&error.message),deadline).await?;
                }
                if !error.upstream_not_sent { retries.credentials += 1; }
                retries.send = 0;
                retries.status = 0;
                retries.bootstrap = 0;
                retries.refreshed = false;
                tracker.routed(&prepared.caller, &prepared.route, &prepared.request.model);
                tracker.routing_identity(&prepared.request);
                tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
                tracker.prepared_metadata(&prepared);
                return Ok(true);
            }
            Err(error) if state.stop.stopped() || tokio::time::Instant::now() >= deadline => {
                return Err(error)
            }
            // Return the original upstream failure if the alternate pool has
            // been exhausted, including the original first-event JSON bytes.
            Err(_) => {}
        }
    }
    if let Some(route) = &failed_route {
        if let Some(recovery) = super::overload::retry(state,prepared,tracker,wait.max(error.retry_after),deadline,policy).await? {
            if policy.continuous_overload_retry {
                retries.credentials = usize::from(recovery == super::overload::RetryRoute::Alternate);
            }
            if recovery == super::overload::RetryRoute::Alternate {
                retries.send = 0;
                retries.status = 0;
                retries.bootstrap = 0;
                retries.refreshed = false;
            }
            return Ok(true);
        }
        super::retry::note_failed_route(state,tracker,route,503,wait,error.credential_scope,Some(&error.message),deadline).await?;
        return Ok(false);
    }
    if !model_capacity && exhausted.is_none()
        && matches!(kind, OpeningFailure::Status) && !retries.cooldown_round {
        retries.cooldown_round = true;
        if super::retry::cooldown_round(state, prepared, tracker, policy, deadline, error.status)
            .await?
        {
            retries.credentials = 0;
            retries.send = 0;
            retries.status = 0;
            retries.bootstrap = 0;
            retries.refreshed = false;
            return Ok(true);
        }
    }
    Ok(false)
}

// Keep raw frame boundaries available to preloading. Ordinary response
// handling still receives each JSON event individually.
async fn next_upstream_event(
    source: &mut futures_util::stream::BoxStream<'static, Result<UpstreamMessage, ServiceError>>,
    pending: &mut VecDeque<UpstreamMessage>,
    http: bool,
) -> Option<Result<UpstreamMessage, ServiceError>> {
    if let Some(event) = pending.pop_front() {
        return Some(Ok(event));
    }
    match source.next().await? {
        Ok(frame) if !http => {
            pending.extend(super::event_documents::websocket(frame));
            pending.pop_front().map(Ok)
        }
        other => Some(other),
    }
}

fn retain_after_write_loss(
    result: Result<(), ServiceError>,
    source: &mut futures_util::stream::BoxStream<'static, Result<UpstreamMessage, ServiceError>>,
    pending: &mut VecDeque<UpstreamMessage>,
) -> Result<(), ServiceError> {
    match result {
        Err(error) if upstream_connection_lost(&error) => {
            pending.clear();
            *source = futures_util::stream::once(async { Err(error) }).boxed();
            Ok(())
        }
        result => result,
    }
}

fn upstream_connection_lost(error: &ServiceError) -> bool {
    !error.upstream_not_sent && matches!(error.code,
        "incomplete_upstream_stream" | "upstream_stream_error" | "websocket_send_failed" | "websocket_send_timeout" | "websocket_pool_unavailable")
}

fn close_details(frame: &tokio_tungstenite::tungstenite::protocol::CloseFrame) -> Value {
    json!({"upstream_close_code":u16::from(frame.code),"upstream_close_reason":frame.reason.as_str()})
}

fn upstream_closed(frame: &tokio_tungstenite::tungstenite::protocol::CloseFrame, before_events: bool) -> ServiceError {
    // sub2api can accept the client upgrade before discovering that its WS
    // pool has no eligible account. This explicit admission rejection is the
    // only close-frame signal used for HTTP fallback; an EOF is ambiguous.
    let error = if before_events && u16::from(frame.code) == 1013
        && frame.reason.trim().eq_ignore_ascii_case("no available account") {
        ServiceError::new(503, "websocket_pool_unavailable", "Upstream WebSocket pool has no available account")
    } else {
        ServiceError::new(502, "incomplete_upstream_stream", "Upstream closed before completing the response")
    };
    error.with_error_details(close_details(frame))
}

fn lost_transport(error: ServiceError) -> transport_bridge::Transport {
    transport_bridge::Transport {
        sink: None, stream: futures_util::stream::once(async { Err(error) }).boxed(),
        http: false, local: false, probe_reused: false, identity: None,
        opening_retries: OpeningRetries::default(),
    }
}

fn first_event_rejection(
    message: &UpstreamMessage,
    grok: bool,
) -> Option<(ServiceError, Option<std::time::Duration>)> {
    let UpstreamMessage::Text(text) = message else {
        return None;
    };
    let mut event: Value = serde_json::from_str(text.as_str()).ok()?;
    if grok {
        super::grok_errors::normalize_event(&mut event);
    }
    super::official_fallback::normalize_sharing_quota_error(&mut event);
    super::upstream_errors::normalize_response_error(&mut event);
    if !matches!(
        super::events::response_terminal_kind(&event),
        Some("error" | "response.failed" | "response.incomplete" | "response.cancelled")
    ) || !super::bootstrap::pre_execution(&event)
    {
        return None;
    }
    let mut observation = ResponseObservation::default();
    observation.observe(&event);
    // Observation uses 502 as a reporting fallback for an unknown error.
    // That fallback alone is not evidence that an opening can be retried.
    // Reuse the shared parser for both integers and numeric strings. A zero
    // fallback distinguishes absent status from a real upstream 502.
    let status = super::quota_exhaustion::code(&event).map(|_| 429).or_else(|| {
        super::upstream_errors::chat_failure(&event, 0).map(|error| error.status)
    })
        .filter(|status| (400..600).contains(status))
        .or_else(|| super::bootstrap::rejection(&event).map(|(status, _)| status))
        .or_else(|| {
            (observation.request_scoped
                || super::upstream_errors::model_unavailable(400, &event, ""))
            .then_some(observation.http_status)
            .flatten()
        })?;
    (400..600).contains(&status).then(|| {
        (
            ServiceError::new(
                status,
                if super::upstream_errors::request_fault(status, &event) {
                    super::upstream_errors::REQUEST_SCOPED
                } else if super::upstream_errors::model_unavailable(status, &event, "") {
                    "upstream_model_unavailable"
                } else {
                    "upstream_websocket_error"
                },
                observation
                    .error_message
                    .as_deref()
                    .unwrap_or("Upstream rejected the opening response request"),
            )
            .with_credential_scope(observation.credential_scope)
            .with_error_details(super::diagnostics::error_object(&event).clone()),
            observation.retry_after,
        )
    })
}

fn restore_ws_events(
    prepared: &mut Prepared,
    upstream_http: bool,
    mut event: Value,
) -> Result<Vec<Value>, ServiceError> {
    // The HTTP bridge already restores these events before forwarding them.
    if !upstream_http {
        prepared.multi_agent_context.restore(&mut event);
        if let Some(context) = prepared.grok_context.as_mut() {
            return super::grok_wire::restore_event(context, event);
        }
        if let Some(context) = prepared.plan_tools_context.as_mut() {
            return super::chatgpt_plan_tools::restore_event(context, event);
        }
    }
    Ok(vec![event])
}

async fn prepare_ws_body(
    state: &AppState,
    prepared: &mut Prepared,
    headers: &mut HeaderMap,
    budget: &mut super::request_compat::Budget,
) -> Result<Value, ServiceError> {
    if prepared.route.chatgpt_plan {
        return Err(ServiceError::new(
            400,
            "subscription_sharing_unsupported_capability",
            "ChatGPT plan accounts support HTTP Responses inference only",
        ));
    }
    let mut body = super::anthropic_compact::expand_wire(state, budget.attempt_body(prepared)).await?;
    if prepared.route.chatgpt {
        body["store"] = Value::Bool(false);
        body["stream"] = Value::Bool(true);
    }
    super::multi_agent_transport::sanitize_reasoning(prepared, &mut body);
    if super::grok_errors::applies(&prepared.route) {
        super::multi_agent_transport::prepare(prepared, &mut body)?;
    }
    prepared.grok_context = if super::grok_errors::applies(&prepared.route) {
        let (wire_body, context) = super::grok_wire::prepare(body)?;
        body = wire_body;
        prepared.binding.retain_transmitted_input_blobs(&body);
        Some(context)
    } else {
        None
    };
    super::codex_wire::normalize_websocket(
        headers,
        &mut body,
        prepared.route.chatgpt && !prepared.route.headers.contains_key("x-xai-token-auth"),
    )?;
    if !super::grok_errors::applies(&prepared.route) {
        super::multi_agent_transport::prepare(prepared, &mut body)?;
    }
    let codex_backend = prepared.route.chatgpt && !super::grok_errors::applies(&prepared.route);
    if codex_backend { super::codex_cpa_wire::sanitize_input_ids(&mut body); }
    super::codex_wire::finalize_routing_hint(headers, &body, codex_backend, &prepared.route.headers)?;
    prepared.multi_agent_context.capture_final(&body);
    // Undeclared WebSocket routes keep their negotiated pass-through behavior.
    prepared.plan_tools_context = if prepared.route.client_tool_search.is_some() {
        let base_url = prepared.route.websocket_endpoint.as_ref()
            .map_or(prepared.route.base_url.as_str(), |endpoint| endpoint.base_url.as_str());
        super::retry::prepare_responses_search(
            &prepared.route, &mut body,
            crate::modules::codex_account::is_official_deepseek_base_url(base_url),
        )?
    } else {
        None
    };
    prepared.binding.retain_transmitted_input_blobs(&body);
    Ok(body)
}

fn apply_websocket_endpoint_headers(headers: &mut HeaderMap, route: &super::contract::Route) {
    if let Some(endpoint) = &route.websocket_endpoint {
        for name in route.headers.keys() {
            headers.remove(name);
        }
        headers.extend(endpoint.headers.clone());
    }
}

fn codex_routing_hint<'a>(
    headers: &'a HeaderMap,
    route: &super::contract::Route,
) -> Option<&'a HeaderValue> {
    if route.chatgpt && !super::grok_errors::applies(route) {
        headers.get(super::codex_wire::ROUTING_HINT)
    } else {
        None
    }
}

fn websocket_headers(headers: &HeaderMap, chatgpt: bool) -> HeaderMap {
    let mut headers = headers.clone();
    headers.remove("x-codex-turn-state");
    if chatgpt {
        let mut beta = headers
            .get("openai-beta")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty() && !item.starts_with("responses_websockets="))
            .map(str::to_string)
            .collect::<Vec<_>>();
        beta.push("responses_websockets=2026-02-06".to_string());
        if let Ok(value) = beta.join(", ").parse() {
            headers.insert("openai-beta", value);
        }
    }
    headers
}

fn enqueue_request(pending: &mut VecDeque<String>, text: &str) -> Option<ServiceError> {
    const MAX_PENDING: usize = 8;
    const MAX_PENDING_BYTES: usize = 32 * 1024 * 1024;
    let bytes = pending.iter().map(String::len).sum::<usize>();
    // Bound pipelining without treating one valid large conversation as a
    // request-size violation. Further creates wait until it leaves the queue.
    if pending.len() >= MAX_PENDING
        || (!pending.is_empty() && bytes.saturating_add(text.len()) > MAX_PENDING_BYTES)
    {
        return Some(ServiceError::new(
            409,
            "websocket_queue_full",
            "The pending response queue is full; wait for an active response to complete",
        ));
    }
    pending.push_back(text.to_owned());
    None
}
async fn opening_control(
    state: &AppState,
    text: axum::extract::ws::Utf8Bytes,
    pending: &mut VecDeque<String>,
    interrupt_target: Option<&str>,
) -> Option<ServiceError> {
    match super::request_body::websocket_json(state, text.clone()).await {
        Err(error) => Some(error),
        Ok(body) => match body.get("type").and_then(Value::as_str) {
            Some("response.create" | "response.append" | "response.steer") => enqueue_request(pending, text.as_str()),
            Some("response.interrupt") if interrupt_target.is_some_and(|id| body["response_id"].as_str() == Some(id)) =>
                Some(ServiceError::new(499, "client_interrupted", "Client interrupted the response")),
            Some("response.interrupt") => Some(ServiceError::new(
                409,
                "unknown_interrupt_response",
                "Wait for the active response ID before interrupting it",
            )),
            _ => Some(ServiceError::new(
                400,
                "unsupported_websocket_event",
                "Expected response.create, response.append, response.steer or response.interrupt",
            )),
        },
    }
}

async fn first_create(
    state: &AppState,
    socket: &mut WebSocket,
) -> Result<(Value, super::diagnostics::RequestSize), ServiceError> {
    next_create(state, socket, None, None).await
}

async fn next_create(
    state: &AppState,
    socket: &mut WebSocket,
    previous: Option<&Value>,
    last_response: Option<&str>,
) -> Result<(Value, super::diagnostics::RequestSize), ServiceError> {
    let deadline = Deadline::NONE;
    loop {
        let mut stop = state.stop.clone();
        let next = tokio::select! {
            _ = stop.wait() => return Err(stopping_error()),
            result = deadline::timeout_at(deadline, socket.recv()) => result.map_err(|_| ServiceError::new(408, "websocket_start_timeout", "No response.create was received before the deadline"))?,
        };
        match next {
            Some(Ok(Message::Text(text))) => {
                let parsed = super::request_body::websocket_json_measured(state, text).await;
                match parsed.and_then(|(body, size)| protocol::normalize_create(body, previous, last_response).map(|body| (body, size))) {
                    Ok(body) => return Ok(body),
                    Err(error) if error.status == 400 => {
                        timed_client_until(
                            state,
                            deadline.instant(),
                            socket.send(Message::Text(error_event(&error).to_string().into())),
                        )
                        .await?;
                    }
                    Err(error) => return Err(error),
                }
            }
            Some(Ok(Message::Binary(_))) => {
                let error = ServiceError::new(
                    400,
                    "invalid_websocket_message",
                    "Responses WebSocket requires JSON text messages",
                );
                timed_client_until(
                    state,
                    deadline.instant(),
                    socket.send(Message::Text(error_event(&error).to_string().into())),
                )
                .await?;
            }
            Some(Ok(Message::Ping(value))) => {
                timed_client_until(state, deadline.instant(), socket.send(Message::Pong(value)))
                    .await?;
            }
            Some(Ok(Message::Pong(_))) => {}
            _ => {
                return Err(ServiceError::new(
                    499,
                    "websocket_idle_closed",
                    "The idle WebSocket connection closed before its first request",
                ))
            }
        }
    }
}

async fn timed<T, E: std::error::Error + 'static>(
    state: &AppState,
    future: impl std::future::Future<Output = Result<T, E>>,
) -> Result<T, ServiceError> {
    timed_until(state, None, future).await
}

fn initial_frame_error(error: &tokio_tungstenite::tungstenite::Error) -> ServiceError {
    if matches!(error, tokio_tungstenite::tungstenite::Error::Capacity(_)) { return message_too_big_error("Decompressed upstream message exceeds its size limit"); }
    super::diagnostics::transport_failure(
        502,
        "incomplete_upstream_stream",
        "Upstream closed before its first response event",
        error,
    )
}

async fn timed_client_until<T, E: std::error::Error + 'static>(
    state: &AppState,
    deadline: Option<tokio::time::Instant>,
    future: impl std::future::Future<Output = Result<T, E>>,
) -> Result<T, ServiceError> {
    timed_until(state, deadline, future)
        .await
        .map_err(|mut error| {
            if error.code == "websocket_send_failed" {
                error.status = 499;
                error.code = "client_disconnected";
            }
            error
        })
}

async fn timed_until<T, E: std::error::Error + 'static>(
    state: &AppState,
    deadline: Option<tokio::time::Instant>,
    future: impl std::future::Future<Output = Result<T, E>>,
) -> Result<T, ServiceError> {
    timed_write(
        state.stop.clone(),
        state.options.request_timeout,
        deadline,
        future,
    )
    .await
}

async fn timed_write<T, E: std::error::Error + 'static>(
    mut stop: super::lifecycle::StopSignal,
    write_timeout: std::time::Duration,
    deadline: Option<tokio::time::Instant>,
    future: impl std::future::Future<Output = Result<T, E>>,
) -> Result<T, ServiceError> {
    let write_deadline = (tokio::time::Instant::now() + write_timeout)
        .min(deadline.unwrap_or_else(|| tokio::time::Instant::now() + write_timeout));
    if tokio::time::Instant::now() >= write_deadline {
        return Err(ServiceError::new(504, "websocket_send_timeout", "WebSocket write timed out"));
    }
    tokio::select! {
        biased;
        _ = stop.wait() => Err(stopping_error()),
        result = deadline::timeout_at(write_deadline, future) => result
            .map_err(|_| ServiceError::new(504, "websocket_send_timeout", "WebSocket write timed out"))?
            .map_err(|error| super::diagnostics::transport_failure(502, "websocket_send_failed", "WebSocket write failed", &error)),
    }
}

fn error_event(error: &ServiceError) -> Value {
    let mut event = super::output_error::json_error(error);
    event["type"] = json!("error");
    event["status"] = json!(error.status);
    if let Some(delay) = error.retry_after {
        event["retry_after"] = json!(delay.as_secs_f64());
    }
    event
}

fn message_too_big_error(reason: &str) -> ServiceError {
    let reason = if reason.is_empty() {
        "message too big"
    } else {
        reason
    };
    ServiceError::new(413, "message_too_big", reason)
        .with_error_details(json!({"code":"message_too_big", "message":reason}))
}

/// Preserve only the protocol signal that the Go handler uses for SSE fallback.
/// A generic 413 is not evidence that this connection needs that fallback.
fn websocket_error_close(error: &ServiceError) -> Option<axum::extract::ws::CloseFrame> {
    if error.status != 413
        || (error.code != "message_too_big"
            && error
                .response_error
                .as_ref()
                .and_then(|value| value.get("code"))
                .and_then(Value::as_str)
                != Some("message_too_big"))
    {
        return None;
    }
    let reason = error
        .response_error
        .as_ref()
        .and_then(|value| value.get("message"))
        .and_then(Value::as_str)
        .filter(|reason| !reason.is_empty())
        .unwrap_or("message too big");
    let mut reason = super::diagnostics::sanitize_error_text(reason);
    let mut end = reason.len().min(123);
    while !reason.is_char_boundary(end) {
        end -= 1;
    }
    reason.truncate(end);
    Some(axum::extract::ws::CloseFrame {
        code: 1009,
        reason: reason.into(),
    })
}

async fn send_error(state: &AppState, socket: &mut WebSocket, error: &ServiceError) {
    let message = websocket_error_close(error).map_or_else(
        || Message::Text(error_event(error).to_string().into()),
        |frame| Message::Close(Some(frame)),
    );
    let _ = timed(state, socket.send(message)).await;
    let _ = tokio::time::timeout(std::time::Duration::from_secs(1), socket.close()).await;
}

// Refresh the internal host capability within the existing preparation budget.
// The application always enables rebuilding; other socket policy stays unchanged.
async fn refresh_rebuild_policy(
    state: &AppState,
    tracker: &RequestTracker,
    policy: &mut ExecutionPolicy,
) -> Result<(), ServiceError> {
    let deadline = super::execution::Execution::new(tracker, policy).prepare_deadline();
    let current = deadline::timeout_at(deadline, super::retry::execution_policy(state))
        .await
        .map_err(|_| {
            ServiceError::new(
                504,
                "execution_policy_timeout",
                "Execution policy lookup timed out",
            )
        })??;
    policy.account_switch_rebuild = current.account_switch_rebuild;
    policy.continuous_overload_retry = current.continuous_overload_retry;
    Ok(())
}

async fn prepare_fresh_socket_replay(
    state: &Arc<AppState>,
    prepared: &mut Prepared,
    history: &history::History,
    tracker: &mut RequestTracker,
    caller: &Caller,
    requested_model: &str,
    deadline: Deadline,
) -> Result<bool, ServiceError> {
    if prepared
        .replay_body()
        .get("previous_response_id")
        .and_then(Value::as_str)
        .is_none_or(|id| id.trim().is_empty())
    {
        return Ok(true);
    }
    if let Some(full) = history.completed_replay(prepared, prepared.replay_body())? {
        let rewritten = deadline::timeout_at(
            deadline,
            mapping::rewrite_body(state, prepared, full.clone()),
        )
        .await
        .map_err(|_| super::retry::total_timeout())??;
        prepared.headers.remove("x-codex-turn-state");
        prepared.body = rewritten;
        prepared.reasoning_ceiling_proof = None;
        if !prepared.rebuild_applied {
            prepared.bridge_body = Some(full);
        }
        return Ok(true);
    }
    if prepared.execution.policy.account_switch_rebuild
        && !prepared.compact
        && prepared.raw_chat.is_none()
        && !prepared.route.chatgpt_plan
        && prepared.route.wire_api == super::contract::WireApi::Responses
    {
        match deadline::timeout_at(deadline, mapping::recover_previous(state, prepared)).await {
            Ok(Ok(())) => {
                prepared.reasoning_ceiling_proof = None;
                tracker.routed(caller, &prepared.route, requested_model);
                tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
                tracker.prepared_metadata(prepared);
                return Ok(true);
            }
            Ok(Err(_)) if !state.stop.stopped() && tokio::time::Instant::now() < deadline => {}
            Ok(Err(error)) => return Err(error),
            Err(_) => return Err(super::retry::total_timeout()),
        }
    }
    Ok(!prepared.route.chatgpt)
}

fn fresh_socket_history_required_error() -> ServiceError {
    let message = "Cannot restore the previous response on a fresh WebSocket; send a complete response.create without previous_response_id";
    ServiceError::new(400, "previous_response_not_found", message).with_error_details(json!({
        "code": "previous_response_not_found",
        "message": message,
        "full_context_required": true,
    }))
}

async fn prepare_next_turn(
    state: &AppState,
    caller: &Caller,
    headers: &HeaderMap,
    body: Value,
    preferred: Option<&str>,
    previous: &Prepared,
    history: &history::History,
) -> Result<Prepared, ServiceError> {
    let enabled = super::execution::current()
        .is_some_and(|execution| execution.policy.account_switch_rebuild);
    let original = body.clone();
    // The shared checkpoint can be evicted while this socket still owns the
    // complete Chat transcript. This is same-owner continuation, independent
    // of whether the user has enabled rebuilding across accounts.
    let missing_chat_checkpoint = |error: &ServiceError| {
        error.code == "continuation_history_incomplete"
            && previous.route.wire_api == super::contract::WireApi::Chat
    };
    match mapping::prepare_websocket_preferred(state, caller, headers, body, preferred).await {
        Ok(next) => Ok(next),
        Err(error)
            if missing_chat_checkpoint(&error) || (enabled
                && preferred.is_none()
                && (error.owner_quota.is_some() || matches!(
                    error.code,
                    "account_binding_unavailable" | "account_cooling" | "no_available_account" | "quota_reserved"
                        | "thread_account_history_required"
                ))) =>
        {
            let Some(full) = history.completed_replay(previous, &original)? else {
                return Err(error);
            };
            let chat = missing_chat_checkpoint(&error);
            if chat && state.options.max_body_bytes != usize::MAX
                && super::request_metrics::json_bytes(&full) > state.options.max_body_bytes
            {
                return Err(ServiceError::new(413, "continuation_history_too_large",
                    "Expanded conversation exceeds the request size limit; existing history was preserved"));
            }
            let mut next =
                mapping::prepare_websocket_preferred(state, caller, headers, full.clone(), preferred)
                    .await?;
            if chat && (next.route.wire_api != super::contract::WireApi::Chat
                || !history::ReplayOwner::from_prepared(previous).matches(&next))
            {
                return Err(error);
            }
            // Keep the original client message for diagnostics and a separate
            // full logical request for retries and connection-local history.
            next.source_body = original;
            if !next.rebuild_applied {
                next.bridge_body = Some(full);
            }
            Ok(next)
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
#[path = "websocket_retry_tests.rs"]
mod retry_tests;
