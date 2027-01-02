use crate::modules::codex_native_api::deadline::{self, Deadline};
use std::{io::Read, sync::Arc};

use axum::{
    body::{to_bytes, Body, Bytes},
    extract::{Request, State},
    http::{header, HeaderMap, HeaderValue},
    response::{IntoResponse, Response},
};
use futures_util::{stream, StreamExt};
use serde_json::Value;

use super::{
    contract::{ExecutionPolicy, ServiceError, WireApi},
    diagnostics::transport_failure,
    events::{retry_after_headers, ResponseObservation, SseDecoder, SseFrame},
    lifecycle::{stopping_error, RequestTracker},
    mapping::{self, Prepared},
    server::{downstream_response, AppState},
};

#[path = "http_pre_business.rs"]
mod pre_business;

pub(super) async fn responses(State(state): State<Arc<AppState>>, request: Request) -> Response {
    handle(state, request, false).await
}

pub(super) async fn compact(State(state): State<Arc<AppState>>, request: Request) -> Response {
    handle(state, request, true).await
}

async fn handle(
    state: Arc<AppState>,
    request: Request,
    compact: bool,
) -> Response {
    let mut id = String::new();
    let mut response = handle_ingress(state, request, compact, &mut id).await
        .unwrap_or_else(IntoResponse::into_response);
    // Always replace, never trust client or provider correlation headers.
    if !id.is_empty() {
        if let Ok(local) = HeaderValue::from_str(&id) {
            response.headers_mut().insert("x-cockpit-request-id", local);
        }
    }
    response
}

async fn handle_ingress(
    state: Arc<AppState>,
    request: Request,
    compact: bool,
    id: &mut String,
) -> Result<Response, ServiceError> {
    let mut input = read_request_impl(&state, request, Some(id)).await?;
    if !compact {
        input.tracker.start_response_clock();
    }
    let protected = input.tracker.delivery.as_ref().is_some_and(|d| d.protected);
    match dispatch(state, input, compact).await {
        // Also cover a transparent upstream HTTP error, not only ServiceError.
        // Preserve the original status, Retry-After and body.
        Ok(mut response) if protected && matches!(response.status().as_u16(), 408 | 500..=599) => {
            response.headers_mut().insert("x-should-retry", HeaderValue::from_static("false"));
            Ok(response)
        }
        Err(error) if protected && matches!(error.code,
            "upstream_connect_timeout" | "upstream_total_timeout" | "upstream_unavailable"
            | "upstream_stream_error" | "upstream_idle_timeout" | "incomplete_upstream_stream"
              | "upstream_timeout" | "empty_incomplete_stream" | "network_recovery_exhausted") => {
            let mut response = error.into_response();
            response.headers_mut().insert("x-should-retry", HeaderValue::from_static("false"));
            Ok(response)
        }
        result => result,
    }
}

pub(super) struct Input {
    pub tracker: RequestTracker,
    pub caller: super::contract::Caller,
    pub headers: HeaderMap,
    pub body: Value,
    pub raw_chat: Option<super::native_chat::RawChat>,
}

pub(super) async fn read_request(
    state: &AppState,
    request: Request,
) -> Result<Input, ServiceError> {
    read_request_impl(state, request, None).await
}

async fn read_request_impl(
    state: &AppState,
    request: Request,
    mut correlation: Option<&mut String>,
) -> Result<Input, ServiceError> {
    let responses_ingress = correlation.is_some();
    let mut tracker = state.begin_with_peer(super::server::request_peer(request.extensions()))
        .map_err(|e| {
            if let Some(id) = correlation.as_deref_mut() {
                *id = uuid::Uuid::now_v7().to_string();
                tracing::info!(target: "codex_api",request_id=%id,phase="Ingress",
                    result=e.code,status=e.status,attempts=0,"[NativeAPI][delivery_v1]");
            }
            e
        })?;
    let (mut parts, body) = request.into_parts();
    parts.headers.remove("x-cockpit-compat-source");
    parts.headers.remove(super::compat_http::CLAUDE_CACHE_SCOPE);
    super::websocket::clear_routing_header_markers(&mut parts.headers);
    let capture = tokio::time::timeout(
        state.options.request_timeout,
        state.host.payload_logging_enabled(),
    )
    .await
    .unwrap_or(false);
    tracker.context(
        parts.method.as_str(),
        parts.uri.path(),
        &parts.headers,
        capture,
    );
    if let Some(id) = correlation {
        id.push_str(tracker.diagnostic_request_id());
    }
    let result=async {
        let caller = state.authorize(&parts.headers).await?;
        tracker.authorized(&caller,"");
        if responses_ingress {
            let compact = parts.uri.path().trim_end_matches('/').ends_with("/compact");
            let declared = parts.headers.get(header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
            let d = tracker.delivery.insert(super::delivery::Delivery::new(compact, declared));
            d.claim = match state.request_keys.claim(&caller.id, compact, &parts.headers) {
                Ok(claim) => claim,
                Err(error) => {
                    if !parts.headers.contains_key(header::EXPECT) {
                        super::delivery::discard_rejected_tail(body.into_data_stream(), state.stop.clone()).await;
                    }
                    return Err(error);
                }
            };
            d.protected |= d.claim.is_some() || super::output_error::is_codex_client(&parts.headers)
                || parts.headers.contains_key("x-codex-turn-metadata");
            d.enter(super::delivery::Stage::Reading);
        }
        tracker.admit(&caller).await?;
        let bytes = if responses_ingress {
            Box::pin(super::large_upload::read(state, &mut tracker, body, &parts.headers)).await?
        } else {
            read_buffered(state, body, &parts.headers).await?
        };
        if let Some(d) = &mut tracker.delivery { d.body(bytes.len() as u64); }
        tracker.request_size(super::diagnostics::RequestSize {
            total_bytes: bytes.len() as u64,
            ..Default::default()
        });
        let small = bytes.len() <= 64 * 1024;
        let identity = (super::opencode_session::conversation_path(parts.uri.path())
            && parts.headers.contains_key("x-opencode-session"))
            .then(|| (caller.id.clone(), parts.headers.clone()));
        let path = parts.uri.path().to_owned();
        let parse = move || {
            let (body, headers) = super::opencode_session::parse(
                &bytes,
                identity.as_ref().map(|(caller, headers)| (caller.as_str(), headers)),
            ).map_err(|_| ServiceError::new(400,"invalid_json","Request body must be a JSON object"))?;
            let size = super::request_metrics::measure(&body, bytes.len(), &path);
            Ok((body, size, headers))
        };
        let (body, size, headers) = if small { parse()? } else {
            super::blocking::run(state.stop.clone(), state.options.request_timeout, parse).await?
        };
        tracker.request_size(size);
        if !body.is_object() { return Err(ServiceError::new(400,"invalid_json","Request body must be a JSON object")); }
        Ok((caller,body,headers))
    }.await;
    match result {
        Ok((caller, body, headers)) => {
            if let Some(d) = &mut tracker.delivery {
                // Conservatively protect tool-bearing, stateful and background turns,
                // even below the queue threshold and without an idempotency key.
                d.protected |= body.get("tools").is_some_and(|v| !v.as_array().is_some_and(Vec::is_empty))
                    || body["previous_response_id"].is_string() || body["background"] == true
                    || body.get("conversation").is_some()
                    || body["input"].as_array().is_some_and(|items| items.iter().any(|i|
                        i["type"].as_str().is_some_and(|t| t.contains("call"))));
            }
            tracker.authorized(&caller, body["model"].as_str().unwrap_or(""));
            tracker.payload_with("client_request", "http", &parts.headers, || body.to_string());
            Ok(Input {
                tracker,
                caller,
                // Record the original request before supplying fallback identity
                // to the unchanged native mapping and continuation checks.
                headers: headers.unwrap_or(parts.headers),
                body,
                raw_chat: None,
            })
        }
        Err(error) => {
            tracker.fail(&error).await;
            Err(error)
        }
    }
}

// The transport and the selected provider can each own a large async state.
// Keep the provider state off the HTTP/WebSocket caller's stack.
pub(super) fn dispatch(
    state: Arc<AppState>,
    input: Input,
    compact: bool,
) -> futures_util::future::BoxFuture<'static, Result<Response, ServiceError>> {
    Box::pin(dispatch_inner(state, input, compact))
}

async fn dispatch_inner(
    state: Arc<AppState>,
    mut input: Input,
    compact: bool,
) -> Result<Response, ServiceError> {
    // Native-delegate grants must be resolved before *any* generic execution,
    // identity rebuild, account selection or fallback policy. The actor owns
    // live upstream awaits. A recovered transcript never dispatches old tools.
    let model = input.body.get("model").and_then(Value::as_str).unwrap_or_default().to_owned();
    let public_model = model.as_str();
    let acp = super::antigravity_acp::is_model(&input.body) || super::workbuddy_delegate::is_workbuddy_model(&input.body);
    let local = super::acp_local_history::resolve(
        &state, input.tracker.peer_ip(), &input.headers, &input.body,
    ).await;
    if !acp {
        input.tracker.desktop_switches(local.as_ref());
    }
    let continuation = if acp {
        match super::workbuddy_delegate::continuation(&state, &input, local.as_ref()).await {
            Ok(value) => value,
            Err(error) => {
                input.tracker.fail(&error).await;
                return Err(error);
            }
        }
    } else { None };
    let (choice, prediction) = if acp {
        let resolved = async {
            let (thread, origin, inherit, is_prediction) = super::identity::acp_choice_context(
                &input.headers, &input.body, continuation.as_ref().map(|entry| entry.thread_id.as_str()),
            )?;
            if thread.is_none() && !is_prediction { return Ok((None, None)); }
            let identity = state.identity.clone();
            let caller = input.caller.id.clone();
            let (saved, prediction) = super::blocking::run_tracked(&state, move || {
                identity.acp_thread_choice(&caller, thread.as_deref(), origin.as_deref(), inherit, is_prediction)
            }).await?;
            let choice = super::identity::thread_choice::resolve(&state, &input.caller, saved).await?;
            Ok::<_, ServiceError>((choice, prediction))
        }.await;
        match resolved {
            Ok(value) => value,
            Err(error) => {
                input.tracker.fail(&error).await;
                return Err(error);
            }
        }
    } else { (None, None) };
    let member = choice.as_deref().or_else(|| continuation.as_ref().and_then(|entry| entry.preferred.as_deref()));
    // A native compaction acts on an existing upstream session. A different
    // member can take the next prompt, but has no such session to compact.
    let require_member = choice.is_some() || continuation.as_ref().is_some_and(|entry| {
        member == Some(entry.account_id.as_str())
            && (compact || entry.source_generation.starts_with(super::workbuddy_cli::GENERATION_PREFIX))
    });
    super::desktop_effort::map_workbuddy_desktop_effort(&input.headers, &mut input.body);
    let effort = input.body.pointer("/reasoning/effort").and_then(Value::as_str);
    let mut native_stop = state.stop.clone();
    let selected = tokio::select! {
        _ = native_stop.wait() => Err(stopping_error()),
        selected = tokio::time::timeout(
            state.options.request_timeout,
            state.host.workbuddy_delegate_route(&input.caller, public_model, member, require_member, effort, &[]),
        ) => selected.unwrap_or_else(|_| Err(ServiceError::new(504, "workbuddy_grant_timeout", "Dedicated native grant lookup timed out"))),
    };
    if let (Some(prediction), Ok(Some(selection))) = (&prediction, &selected) {
        if let Err(error) = prediction.check(&state, &selection.route).await {
            input.tracker.fail(&error).await;
            return Err(error);
        }
    }
    if let (Some(requested), Ok(route)) = (&choice, &selected) {
        if route.as_ref().is_none_or(|v| &v.route.account_id != requested) {
            let error = mapping::choice_unavailable();
            input.tracker.fail(&error).await;
            return Err(error);
        }
    }
    match selected {
        Ok(Some(selection)) if !compact && super::images::is_forced_generation(&input.body) => {
            if !selection.image_generation {
                let error = ServiceError::new(403,"image_generation_disabled","Select an image source for this connection before generating images.");
                input.tracker.fail(&error).await;
                return Err(error);
            }
            // A forced image request uses the normal Images execution policy below.
        }
        Ok(Some(selection)) => {
            // This delegate owns a separate transport and a potentially long-lived actor.
            input.tracker.large_upload = None;
            return Box::pin(super::workbuddy_delegate::dispatch(
                state, input, selection, compact, local, choice.is_some(), prediction,
            )).await;
        }
        Err(error) => {
            input.tracker.fail(&error).await;
            return Err(error);
        }
        Ok(None) => {
            if super::workbuddy_delegate::has_native_reference(&input.body)
                && (acp || input.raw_chat.is_some() || !super::acp_completed_history::handoff_to_gpt(&mut input.body))
            {
                let error = ServiceError::new(
                    409,
                    "workbuddy_delegate_grant_unavailable",
                    "This conversation belongs to a native-delegate session whose dedicated grant is no longer available; it cannot be routed or replayed elsewhere",
                );
                input.tracker.fail(&error).await;
                return Err(error);
            }
        }
    }
    let policy = match input.tracker.large_upload.as_mut().and_then(|upload| upload.take_policy()) {
        Some(policy) => Ok(policy),
        None => super::retry::execution_policy(&state).await,
    };
    let mut policy = match policy {
        Ok(policy) => policy,
        Err(error) => {
            input.tracker.fail(&error).await;
            return Err(error);
        }
    };
    if mapping::image_generation_requested(&input.body)
        || super::images::is_forced_generation(&input.body)
    {
        policy = policy.for_images();
    }
    let codex_client = super::output_error::is_codex_client(&input.headers);
    // Codex needs the HTTP status to stop retrying an invalid continuation.
    // An SSE failure sent after committing 200 cannot convey that status.
    let codex_continuation = codex_client && input.body["previous_response_id"].is_string();
    // Large uploads also need to be able to return the upstream's HTTP 413.
    let immediate = !compact
        && input.body["stream"].as_bool().unwrap_or(false)
        && policy.immediate_sse
        && !input.tracker.network_recovery.is_large_request()
        && !codex_continuation;
    // A restricted key must receive a real policy error before response
    // headers are committed, including when the final wire differs.
    let immediate = if immediate {
        match super::execution::within(&state, state.host.reasoning_ceiling(&input.caller)).await {
            Ok(ceiling) => ceiling.is_none(),
            Err(error) => {
                input.tracker.fail(&error).await;
                return Err(error);
            }
        }
    } else {
        false
    };
    if !compact && policy.continuous_overload_retry && policy.keepalive.is_zero() {
        policy.keepalive = std::time::Duration::from_secs(10);
    }
    let keepalive = policy.keepalive;
    // The outer stream covers selection and credentials, so selected transports
    // must not wrap a second immediate stream around their own opening stage.
    policy.immediate_sse = false;
    let execution = super::execution::Execution::new(&input.tracker, &policy);
    let total_deadline = execution.total_deadline;
    let protocol = super::native_chat::DeferredProtocol::default();
    if immediate {
        let deferred = protocol.clone();
        let mut response = immediate_stream_for_client(
            Box::pin(async move {
                execution
                    .run(dispatch_scoped(state, input, compact, protocol))
                    .await
            }),
            keepalive,
            total_deadline,
            codex_client,
        );
        response.extensions_mut().insert(deferred);
        return Ok(response);
    }
    execution
        .run(dispatch_scoped(state, input, compact, protocol))
        .await
}

async fn dispatch_scoped(
    state: Arc<AppState>,
    mut input: Input,
    compact: bool,
    protocol: super::native_chat::DeferredProtocol,
) -> Result<Response, ServiceError> {
    mapping::apply_request_image_policy(&input.headers, &mut input.body);
    if let Some(raw) = &mut input.raw_chat {
        mapping::apply_request_image_policy(&input.headers, &mut raw.body);
    }
    if !compact && super::images::is_forced_generation(&input.body) {
        return super::images::responses(state, input).await;
    }
    dispatch_responses(state, input, compact, protocol).await
}

pub(super) async fn dispatch_responses(
    state: Arc<AppState>,
    input: Input,
    compact: bool,
    protocol: super::native_chat::DeferredProtocol,
) -> Result<Response, ServiceError> {
    let Input {
        mut tracker,
        caller,
        headers,
        body,
        raw_chat,
    } = input;
    let client_stream = !compact && body.get("stream").and_then(Value::as_bool).unwrap_or(false);
    let requested_model = body
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let prepare_started = tokio::time::Instant::now();
    let prepared = if compact {
        mapping::prepare_compact(&state, &caller, &headers, body, None).await
    } else {
        mapping::prepare(&state, &caller, &headers, body, None).await
    };
    tracker.measure_initial_local_prepare(prepare_started.elapsed());
    let mut prepared = match prepared {
        Ok(value) => value,
        Err(error) => {
            tracker.fail(&error).await;
            return Err(error);
        }
    };
    tracker.routed(&caller, &prepared.route, &requested_model);
    tracker.routing_identity(&prepared.request);
    tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
    tracker.prepared_metadata(&prepared);
    if let Some(raw) = raw_chat {
        if prepared.route.wire_api == super::contract::WireApi::Chat {
            protocol.native();
            prepared.raw_chat = Some(raw.clone());
            return super::native_chat::forward(state, prepared, tracker, raw).await;
        }
        if let Some(error) = raw.conversion_error {
            tracker.fail(&error).await;
            return Err(error);
        }
    }

    match forward(state, prepared, compact, client_stream, tracker).await {
        Ok(response) => Ok(response),
        Err(error) => Err(error),
    }
}

pub(super) async fn dispatch_selected(
    state: Arc<AppState>,
    input: Input,
    selected: super::contract::ImageRoute,
    request: super::contract::ImageRouteRequest,
) -> Result<Response, ServiceError> {
    let Input {
        mut tracker,
        caller,
        headers,
        body,
        ..
    } = input;
    let client_stream = body.get("stream").and_then(Value::as_bool).unwrap_or(false);
    let requested_model = body
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let prepared =
        match mapping::prepare_selected(&state, &caller, &headers, body, selected, request).await {
            Ok(prepared) => prepared,
            Err(error) => {
                tracker.fail(&error).await;
                return Err(error);
            }
        };
    tracker.routed(&caller, &prepared.route, &requested_model);
    tracker.routing_identity(&prepared.request);
    tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
    tracker.prepared_metadata(&prepared);
    forward(state, prepared, false, client_stream, tracker).await
}

pub(super) async fn read_buffered(
    state: &AppState,
    body: Body,
    headers: &HeaderMap,
) -> Result<Vec<u8>, ServiceError> {
    let mut stop = state.stop.clone();
    let bytes = tokio::select! {
        _ = stop.wait() => return Err(stopping_error()),
        result = tokio::time::timeout(state.options.body_timeout(), to_bytes(body, state.options.max_body_bytes)) =>
            result.map_err(|_| ServiceError::new(408, "request_body_timeout", "Timed out reading request body"))?
                .map_err(super::request_body::read_error)?,
    };
    decode_body_with_limit(state, bytes, headers, state.options.max_body_bytes).await
}

pub(super) fn content_encodings(headers: &HeaderMap) -> Result<Vec<String>, ServiceError> {
    let encodings = headers
        .get_all(header::CONTENT_ENCODING)
        .iter()
        .map(|value| value.to_str())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| {
            ServiceError::new(
                415,
                "unsupported_content_encoding",
                "Invalid content encoding",
            )
        })?
        .into_iter()
        .flat_map(|value| value.split(','))
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty() && value != "identity")
        .collect::<Vec<_>>();
    if encodings
        .iter()
        .any(|encoding| !matches!(encoding.as_str(), "identity" | "gzip" | "zstd" | "deflate" | "br"))
    {
        return Err(ServiceError::new(
            415,
            "unsupported_content_encoding",
            "Supported content encodings are identity, gzip, deflate, br and zstd",
        ));
    }
    Ok(encodings)
}

pub(super) async fn decode_body_with_limit(
    state: &AppState,
    bytes: Bytes,
    headers: &HeaderMap,
    limit: usize,
) -> Result<Vec<u8>, ServiceError> {
    let encodings = content_encodings(headers)?;
    if encodings.is_empty() {
        return Ok(bytes.into());
    }
    super::blocking::run(
        state.stop.clone(),
        state.options.request_timeout,
        move || {
            let mut input = bytes.to_vec();
            // Content-Encoding lists the order of application, so undo it in reverse.
            // Bound every intermediate layer as well as the final JSON body.
            for encoding in encodings.iter().rev() {
                let reader: Box<dyn Read + '_> = if encoding == "gzip" {
                    Box::new(flate2::read::MultiGzDecoder::new(input.as_slice()))
                } else if encoding == "deflate" {
                    Box::new(flate2::read::ZlibDecoder::new(input.as_slice()))
                } else if encoding == "br" {
                    Box::new(brotli::Decompressor::new(input.as_slice(), 4096))
                } else {
                    Box::new(
                        zstd::stream::read::Decoder::new(input.as_slice()).map_err(|_| {
                            ServiceError::new(
                                400,
                                "invalid_compressed_body",
                                "Invalid compressed request body",
                            )
                        })?,
                    )
                };
                let mut output = Vec::new();
                reader
                    .take((limit as u64).saturating_add(1))
                    .read_to_end(&mut output)
                    .map_err(|_| {
                        ServiceError::new(
                            400,
                            "invalid_compressed_body",
                            "Invalid compressed request body",
                        )
                    })?;
                if output.len() > limit {
                    return Err(ServiceError::new(
                        413,
                        "request_too_large",
                        "Decompressed request exceeds the configured size limit",
                    ));
                }
                input = output;
            }
            Ok(input)
        },
    )
    .await
}

pub(super) async fn forward(
    state: Arc<AppState>,
    prepared: Prepared,
    compact: bool,
    client_stream: bool,
    mut tracker: RequestTracker,
) -> Result<Response, ServiceError> {
    let policy = if let Some(policy) = super::execution::policy() {
        policy
    } else {
        match super::retry::execution_policy(&state).await {
            Ok(policy) => policy,
            Err(error) => {
                tracker.fail(&error).await;
                return Err(error);
            }
        }
    };
    let policy =
        if prepared.request.image_generation_requested || prepared.image_route_request.is_some() {
            policy.for_images()
        } else {
            policy
        };
    if client_stream && policy.immediate_sse && !tracker.network_recovery.is_large_request() {
        return Ok(immediate_response(
            state, prepared, compact, tracker, policy,
        ));
    }
    forward_with_policy(state, prepared, compact, client_stream, tracker, policy).await
}

async fn forward_with_policy(
    state: Arc<AppState>,
    mut prepared: Prepared,
    compact: bool,
    client_stream: bool,
    mut tracker: RequestTracker,
    policy: ExecutionPolicy,
) -> Result<Response, ServiceError> {
    let deadline = prepared
        .execution
        .total_deadline
        .min(tracker.deadline(policy.total_timeout));
    let HttpResponseStream {
        bytes: raw_upstream,
        status,
        mut headers,
        is_sse,
        canonical,
    } = match open_response_stream(
        &state,
        &mut prepared,
        compact,
        client_stream,
        &mut tracker,
        &policy,
        deadline,
    )
    .await
    {
        Ok(value) => value,
        Err(error) => {
            tracker.fail(&error).await;
            return Err(error);
        }
    };
    let canonical_sse = canonical.as_ref().map_or(is_sse, |stream| stream.is_sse);
    let upstream = canonical.map_or(raw_upstream, |stream| stream.bytes);
    let is_sse = canonical_sse;
    let inline_compaction = super::codex_wire::uses_inline_compaction(&prepared.route, compact);
    if prepared.route.chatgpt_plan && status.is_success() && !is_sse {
        let error = ServiceError::new(502, "incomplete_upstream_stream",
            "ChatGPT plan inference requires a Responses event stream");
        tracker.fail(&error).await;
        return Err(error);
    }
    if status.is_success()
        && (is_sse || (!compact && prepared.route.wire_api == super::contract::WireApi::Chat))
    {
        headers.remove(header::CONTENT_LENGTH);
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static(if is_sse {
                "text/event-stream"
            } else {
                "application/json"
            }),
        );
    }
    if is_sse && status.is_success() && client_stream {
        let event_limit = state.options.max_event_bytes;
        let fence = super::bootstrap::Fence::new(
            !prepared.route.chatgpt_plan || policy.continuous_overload_retry,
        );
        let stream_recovery = super::stream_recovery::Fence::new(tracker.stream_recovery.take());
        let stream_state = StreamingResponse {
            state,
            prepared,
            upstream,
            decoder: SseDecoder::new(event_limit),
            wire: super::response_wire::ResponseWire::default(),
            observation: ResponseObservation {
                retry_after: retry_after_headers(&headers),
                ..Default::default()
            },
            tracker,
            fence,
            stream_recovery,
            recovery_generation: 0,
            finished: false,
            sequence: 0,
            pending_error: None,
            abort_downstream: false,
            idle_deadline: tokio::time::Instant::now() + policy.idle_timeout,
            keepalive_deadline: tokio::time::Instant::now() + policy.keepalive,
            deadline,
            policy,
        };
        let continuous = stream_state.policy.continuous_overload_retry;
        let keepalive = stream_state.policy.keepalive;
        let body = Body::from_stream(stream::unfold(stream_state, move |mut current| async move {
            loop {
                if current.abort_downstream {
                    // A silent zero-token `response.incomplete` was dropped in
                    // `observe_frames`: finish the body abruptly so the client
                    // sees a premature stream end and runs its own stream
                    // reconnect instead of treating an orphan terminal as final.
                    // Checked before `finished`: the terminal observation marks
                    // the stream finished while observed frames are still due.
                    current.finished = true;
                    return Some((
                        Err(std::io::Error::new(
                            std::io::ErrorKind::UnexpectedEof,
                            "upstream ended with a silent zero-token response.incomplete",
                        )),
                        current,
                    ));
                }
                if current.finished {
                    return None;
                }
                let mut stop = current.state.stop.clone();
                let read_deadline = if current.fence.active() {
                    current.tracker.overload.deadline(current.deadline)
                } else { current.deadline };
                let next = if let Some(error) = current.pending_error.take() {
                    Err(error)
                } else {
                    tokio::select! {
                        _ = stop.wait() => Err(stopping_error()),
                        _ = deadline::sleep_until(read_deadline) => Err(super::retry::total_timeout()),
                        _ = deadline::sleep_until(current.idle_deadline) => Err(ServiceError::new(504, "upstream_idle_timeout", "Upstream stream stopped responding")),
                        _ = deadline::sleep_until(current.keepalive_deadline), if !continuous && !current.policy.keepalive.is_zero() => {
                            current.keepalive_deadline = tokio::time::Instant::now() + current.policy.keepalive;
                            return Some((Ok::<_, std::io::Error>(Bytes::from_static(b": keep-alive\n\n")), current));
                        },
                        next = current.upstream.next() => Ok(next),
                    }
                };
                let outcome = match next {
                    Ok(Some(Ok(bytes))) => {
                        if !bytes.is_empty() {
                            current.idle_deadline =
                                tokio::time::Instant::now() + current.policy.idle_timeout;
                        }
                        match current.decoder.push_frames(&bytes) {
                            Ok(frames) => current.observe_frames(frames).await,
                            Err(error) => Err(error),
                        }
                    }
                    Ok(None) => {
                        let generation = current.recovery_generation;
                        if !current.decoder.at_frame_boundary() {
                            current.stream_recovery.discard();
                        }
                        match current.decoder.finish_frames() {
                            Ok(frames) => match current.observe_frames(frames).await {
                                Ok(bytes)
                                    if current.observation.terminal
                                        || generation != current.recovery_generation =>
                                {
                                    Ok(bytes)
                                }
                                Ok(bytes) => {
                                    let error = ServiceError::new(
                                        502,
                                        "incomplete_upstream_stream",
                                        "Upstream stream ended before a terminal response",
                                    );
                                    if bytes.is_empty() {
                                        Err(error)
                                    } else {
                                        current.pending_error = Some(error);
                                        Ok(bytes)
                                    }
                                }
                                Err(error) => Err(error),
                            },
                            Err(error) => Err(error),
                        }
                    }
                    Ok(Some(Err(error))) => Err(transport_failure(
                        502,
                        "upstream_stream_error",
                        "Upstream stream disconnected",
                        &error,
                    )),
                    Err(error) => Err(error),
                };
                match outcome {
                    Ok(bytes) => {
                        if !bytes.is_empty() {
                            if let Some(d) = &mut current.tracker.delivery {
                                d.enter(super::delivery::Stage::Streaming);
                            }
                        }
                        if current.observation.terminal {
                            current.complete().await;
                        }
                        if !bytes.is_empty() {
                            return Some((Ok(bytes), current));
                        }
                        if current.abort_downstream {
                            current.finished = true;
                            return Some((
                                Err(std::io::Error::new(
                                    std::io::ErrorKind::UnexpectedEof,
                                    "upstream ended with a silent zero-token response.incomplete",
                                )),
                                current,
                            ));
                        }
                        if current.finished {
                            return None;
                        }
                    }
                    Err(mut error) => {
                        if let Some(candidate) = current.stream_recovery.take(
                            &error,
                            &current.decoder,
                            current.recovery_generation,
                        ) {
                            // Drop the failed stream before refreshing/reacquiring the route permit.
                            current.upstream = stream::empty().boxed();
                            match Box::pin(candidate.reopen(
                                &current.state,
                                &mut current.prepared,
                                &mut current.tracker,
                                &error,
                                &current.policy,
                                current.deadline,
                                current.recovery_generation,
                            ))
                            .await
                            {
                                Ok((opened, next_candidate)) => {
                                    current.recovery_generation += 1;
                                    current.stream_recovery =
                                        super::stream_recovery::Fence::new(next_candidate);
                                    current.upstream = opened.bytes;
                                    current.decoder =
                                        SseDecoder::new(current.state.options.max_event_bytes);
                                    current.wire = super::response_wire::ResponseWire::default();
                                    // A body reopen stays on its frozen route.
                                    current.fence = super::bootstrap::Fence::new(false);
                                    current.observation = ResponseObservation {
                                        retry_after: retry_after_headers(&opened.headers),
                                        ..Default::default()
                                    };
                                    current.idle_deadline =
                                        tokio::time::Instant::now() + current.policy.idle_timeout;
                                    continue;
                                }
                                Err(failure) => error = failure,
                            }
                        }
                        current.finished = true;
                        current.tracker.fail(&error).await;
                        let codex =
                            super::output_error::is_codex_client(&current.prepared.source_headers);
                        return Some((
                            Ok(super::output_error::event_sse(&current.wire.failure(&error, codex, current.sequence))),
                            current,
                        ));
                    }
                }
            }
        }));
        let body = if continuous && !keepalive.is_zero() {
            let mut tick = tokio::time::interval_at(tokio::time::Instant::now() + keepalive, keepalive);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            Body::from_stream(stream::unfold((body.into_data_stream(), tick), |(mut output, mut tick)| async move {
                let item = tokio::select! {
                    item = output.next() => item?,
                    _ = tick.tick() => Ok(Bytes::from_static(b": keep-alive\n\n")),
                };
                Some((item, (output, tick)))
            }))
        } else {
            body
        };
        return Ok(downstream_response(status, &headers, body));
    }
    if is_sse && status.is_success() {
        let mut observation =
            match collect_sse(&state, &mut prepared, upstream, &mut tracker, &policy, deadline,
                retry_after_headers(&headers)).await {
                Ok(observation) => observation,
                Err(error) => {
                    tracker.fail(&error).await;
                    return Err(error);
                }
            };
        let Some(mut response) = observation.response.take().filter(|_| observation.terminal) else {
            let error = ServiceError::new(
                502,
                "incomplete_upstream_stream",
                "Upstream stream ended without a final response",
            );
            tracker.fail(&error).await;
            return Err(error);
        };
        if !observation.succeeded && response.get("error").is_some_and(|error| !error.is_null()) {
            let event = serde_json::json!({"type":"response.failed","response":response});
            let error =
                super::output_error::event_failure(&event, observation.http_status.unwrap_or(502));
            let started = tracker.delivery.as_ref().is_some_and(|d| d.protected && d.execution_observed);
            tracker.fail(&error).await;
            if started {
                let mut response = error.into_response();
                response.headers_mut().insert("x-should-retry", HeaderValue::from_static("false"));
                return Ok(response);
            }
            return Err(error);
        }
        if inline_compaction {
            if !observation.succeeded {
                let error = ServiceError::new(
                    502, "incomplete_upstream_compaction", "Upstream did not complete compaction",
                );
                tracker.fail(&error).await;
                return Err(error);
            }
            if let Err(error) = super::codex_wire::adapt_compaction_response(&mut response) {
                tracker.fail(&error).await;
                return Err(error);
            }
        }
        super::replay_wire::instructions(&prepared.source_body, &mut response);
        tracker.record_response_model(&prepared.route, &response);
        super::response_wire::ResponseWire::default().stamp_response(&mut response);
        tracker.payload_with("upstream_response", "http", &headers, || response.to_string());
        tracker.set_retry_after(observation.retry_after);
        tracker.response_tier(observation.service_tier.as_deref());
        tracker.observe_top_p(observation.observed_top_p);
        tracker.capture_response_error(
            observation.error_message.as_deref(),
            observation.credential_scope,
        );
        tracker.capture_request_fault(observation.request_scoped);
                                tracker.capture_transient_rate_limit(observation.transient_rate_limit);
        if observation.succeeded && !compact && prepared.raw_chat.is_none()
            && super::output_error::is_codex_client(&prepared.source_headers)
        {
            super::response_wire::switch_metadata(&tracker, &mut response).await;
        }
        tracker
            .complete(
                observation.http_status.unwrap_or(status.as_u16()),
                observation.succeeded,
                observation.usage,
                observation.error,
            )
            .await;
        let mut response_headers = headers;
        response_headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        return Ok(downstream_response(
            status,
            &response_headers,
            Body::from(response.to_string()),
        ));
    }
    let bytes = match read_bounded(&state, upstream, &mut tracker, &policy, deadline).await {
        Ok(bytes) => bytes,
        Err(error) => {
            tracker.fail(&error).await;
            return Err(error);
        }
    };
    tracker.payload_with(
        "upstream_response",
        "http",
        &headers,
        || String::from_utf8_lossy(&bytes),
    );
    let mut value = serde_json::from_slice::<Value>(&bytes).ok();
    let mut normalized = false;
    if inline_compaction && status.is_success() {
        if let Some(value) = &mut value {
            if let Err(error) = super::codex_wire::adapt_compaction_response(value) {
                tracker.fail(&error).await;
                return Err(error);
            }
            normalized = true;
        }
    }
    if !compact {
        if let Some(value) = &mut value {
            if prepared.route.chatgpt_plan {
                normalized |= super::official_fallback::normalize_sharing_quota_error(value);
            }
            normalized |= super::output_usage::normalize_usage_details(value);
            if status.is_success() { normalized |= super::replay_wire::instructions(&prepared.source_body,value); normalized |= super::response_wire::ResponseWire::default().stamp_response(value); }
        }
    }
    if let Some(value) = &value {
        if let Some(code) = super::quota_exhaustion::code(value) {
            let wait = retry_after_headers(&headers).max(super::events::retry_after_event(value));
            super::quota_exhaustion::record(&state, &mut tracker, &prepared.route, code, status.as_u16(), wait, deadline).await?;
        }
        tracker.capture_upstream_error(status.as_u16(), value);
        if status.is_success() {
            if !compact && prepared.source_body["generate"] != false
                && super::response_product::empty_completion(value) {
                let error = ServiceError::new(502, super::response_product::CODE, super::response_product::MESSAGE)
                    .with_error_details(super::response_product::empty_output_error(value));
                tracker.capture_usage(&value.get("response").unwrap_or(value).get("usage").cloned());
                tracker.fail(&error).await;
                return Err(error);
            }
            if super::events::silent_incomplete_termination(value) {
                let error = empty_incomplete_error();
                tracker.fail(&error).await;
                return Err(error);
            }
            if super::upstream_errors::chat_failure(value, 502).is_some() {
                let error = super::output_error::event_failure(value, 502);
                tracker.fail(&error).await;
                return Err(error);
            }
        }
    } else if !status.is_success() {
        tracker.capture_upstream_error(
            status.as_u16(),
            &Value::String(String::from_utf8_lossy(&bytes).into_owned()),
        );
    }
    if headers
        .get("cf-mitigated")
        .is_some_and(|value| value == "challenge")
    {
        tracker.capture_response_error(Some("cloudflare challenge"), false);
        tracker.capture_request_fault(false);
    } else if value.is_none() {
        let message = super::diagnostics::cloudflare_gateway_message(status, &headers);
        tracker.capture_response_error(message.as_deref(), false);
    }
    if status.is_success()
        && !value.as_ref().is_some_and(|value| {
            value
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| !id.is_empty())
                && value.get("output").is_some_and(Value::is_array)
        })
    {
        let error = ServiceError::new(
            502,
            "invalid_upstream_response",
            "Upstream did not return a valid Responses object or event stream",
        );
        tracker.fail(&error).await;
        return Err(error);
    }
    if let Some(value) = &value {
        if status.is_success() {
            tracker.record_response_model(&prepared.route, value);
        }
        tracker.response_tier(value.get("service_tier").and_then(Value::as_str));
        tracker.observe_top_p(super::diagnostics::extract_observed_top_p(value));
        if let Err(error) = mapping::observe_event(&state, &prepared, value).await {
            tracker.fail(&error).await;
            return Err(error);
        }
    }
    let failed_terminal = value
        .as_ref()
        .and_then(|value| super::events::response_terminal_kind(value))
        .filter(|kind| !matches!(*kind, "response.completed" | "response.done"));
    if status.is_success() && failed_terminal.is_none() && !compact && prepared.raw_chat.is_none()
        && super::output_error::is_codex_client(&prepared.source_headers)
    {
        if let Some(doc) = value.as_mut() {
            normalized |= super::response_wire::switch_metadata(&tracker, doc).await;
        }
    }
    tracker
        .complete(
            status.as_u16(),
            status.is_success() && failed_terminal.is_none(),
            value.as_ref().and_then(|v| v.get("usage")).cloned(),
            failed_terminal.map(str::to_owned).or_else(|| {
                (!status.is_success()).then(|| format!("upstream_http_{}", status.as_u16()))
            }),
        )
        .await;
    let bytes = if normalized {
        value.unwrap().to_string().into_bytes()
    } else {
        bytes
    };
    Ok(downstream_response(status, &headers, Body::from(bytes)))
}

pub(super) struct HttpResponseStream {
    pub status: axum::http::StatusCode,
    pub headers: HeaderMap,
    pub bytes: super::upstream::ByteStream,
    pub is_sse: bool,
    pub canonical: Option<super::upstream::CanonicalStream>,
}

/// Open and normalize HTTP upstreams without consuming the request/session owner.
/// Both HTTP delivery and the downstream WebSocket bridge share this retry fence.
#[allow(clippy::too_many_arguments)]
pub(super) async fn open_response_stream(
    state: &Arc<AppState>,
    prepared: &mut Prepared,
    compact: bool,
    client_stream: bool,
    tracker: &mut RequestTracker,
    policy: &ExecutionPolicy,
    deadline: Deadline,
) -> Result<HttpResponseStream, ServiceError> {
    loop {
        let response = super::retry::send(state, prepared, tracker, compact, policy).await?;
        let status = response.status();
        let headers = response.headers().clone();
        tracker.quota_headers(&headers);
        tracker.set_retry_after(retry_after_headers(&headers));
        if !client_stream {
            mapping::observe_headers(state, prepared, &headers).await?;
        }
        let raw_proof = (client_stream
            && !compact
            && prepared.multi_agent_context.is_active()
            && prepared.route.wire_api == WireApi::Responses)
            .then(super::stream_recovery::RawProof::new);
        if let Some(candidate) = tracker.stream_recovery.as_mut() {
            candidate.raw_proof = raw_proof.clone();
        }
        let mut stop = state.stop.clone();
        let mut upstream = tokio::select! {
            _ = stop.wait() => Err(stopping_error()),
            result = deadline::timeout_at(deadline, super::upstream::canonical_stream(state, response, &prepared.route, compact, prepared.grok_context.clone(), prepared.plan_tools_context.clone(), prepared.multi_agent_context.clone(), &prepared.body, super::anthropic_search_cache::scope(prepared), policy.idle_timeout, raw_proof.clone())) => result.map_err(|_| super::retry::total_timeout()).and_then(|value| value),
        }?;
        if upstream.is_sse && status.is_success() && client_stream {
            let can_retry = super::retry::stream_bootstrap_can_retry(tracker, policy);
            let hold_metadata = can_retry
                && tracker.stream_bootstrap_retries == 0
                && !compact
                && super::stream_recovery::replay_safe_after_metadata(prepared, &prepared.body);
            match prefetch(
                state,
                upstream.bytes,
                policy,
                deadline,
                hold_metadata.then_some((&mut tracker.stream_metadata_retry, raw_proof.as_ref())),
            )
            .await
            {
                Ok(bytes) => upstream.bytes = bytes,
                Err(error)
                    if can_retry
                        && !state.stop.stopped()
                        && tokio::time::Instant::now() < deadline =>
                {
                    super::retry::retry_stream_bootstrap(
                        state, prepared, tracker, policy, deadline, &error,
                    )
                    .await?;
                    continue;
                }
                Err(error) => return Err(error),
            }
        }
        if client_stream {
            // Publish turn state only after selecting the stream to deliver.
            mapping::observe_headers(state, prepared, &headers).await?;
        }
        return Ok(HttpResponseStream {
            status,
            headers,
            bytes: upstream.bytes,
            is_sse: upstream.is_sse,
            canonical: None,
        });
    }
}

struct StreamingResponse {
    state: Arc<AppState>,
    prepared: Prepared,
    upstream: super::upstream::ByteStream,
    decoder: SseDecoder,
    wire: super::response_wire::ResponseWire,
    observation: ResponseObservation,
    tracker: RequestTracker,
    finished: bool,
    fence: super::bootstrap::Fence,
    stream_recovery: super::stream_recovery::Fence,
    recovery_generation: u64,
    sequence: u64,
    pending_error: Option<ServiceError>,
    abort_downstream: bool,
    policy: ExecutionPolicy,
    deadline: Deadline,
    idle_deadline: tokio::time::Instant,
    keepalive_deadline: tokio::time::Instant,
}

fn committed_reasoning(event: &Value) -> bool {
    let text = match event["type"].as_str() {
        Some("response.reasoning_summary_text.delta" | "response.reasoning_text.delta") => &event["delta"],
        Some("response.reasoning_summary_text.done" | "response.reasoning_text.done") => &event["text"],
        _ => return false,
    };
    text.as_str().is_some_and(|s| !s.trim().is_empty())
}

#[test]
fn nonempty_reasoning_closes_replay_without_claiming_a_visible_answer() {
    use serde_json::json;
    for (kind, field) in [
        ("response.reasoning_summary_text.delta", "delta"),
        ("response.reasoning_text.delta", "delta"),
        ("response.reasoning_summary_text.done", "text"),
        ("response.reasoning_text.done", "text"),
    ] {
        let mut observation = ResponseObservation::default();
        let mut fence = super::bootstrap::Fence::new(true);
        let mut event = json!({"type": kind, (field): ""});
        assert!(!committed_reasoning(&event));
        assert!(fence.observe(Some(&event), 90, false).is_none());
        assert!(fence.active());
        event[field] = json!("working");
        assert!(fence.observe(Some(&event), 100, false).is_none());
        assert!(!fence.active());
        assert!(committed_reasoning(&event));
        assert!(!observation.check_product(&mut event, &Value::Null));
        assert!(!observation.visible_product);
    }
    assert!(!committed_reasoning(&json!({"type": "response.created", "text":"hello"})));
}

impl StreamingResponse {
    // Once execution has closed *both* recovery paths, the wire copy,
    // bridge and original input are no longer used by this HTTP stream.
    // Preserve the immutable binding, partial-history fallback if needed,
    // and all non-input fields used for public output and switch notices.
    fn release_sent_input(&mut self, event: &Value) {
        if self.fence.active()
            || self.stream_recovery.has_candidate()
            || self.tracker.large_upload.is_none()
            || self.prepared.route.wire_api != WireApi::Responses
            || self.prepared.raw_chat.is_some()
            || self.prepared.image_route_request.is_some()
            || self.prepared.compact
            || self.prepared.body.is_null()
        {
            return;
        }
        // Reasoning commits the request but is not a visible answer.
        if !self.observation.visible_product && !committed_reasoning(event) {
            return;
        }
        self.prepared.body = Value::Null;
        self.prepared.bridge_body = None;
        if let Some(source) = self.prepared.source_body.as_object_mut() {
            source.remove("input");
        }
        if !self.prepared.binding.needs_partial_history_plan() {
            self.prepared.rebuild_plan = None;
        }
        if let Some(upload) = self.tracker.large_upload.as_mut() {
            upload.release_input();
        }
    }

    async fn observe_frames(&mut self, frames: Vec<SseFrame>) -> Result<Bytes, ServiceError> {
        let mut bytes = Vec::new();
        for mut frame in frames {
            // Observe original SSE names and payload before public normalization.
            self.stream_recovery.observe(&frame);
            if self.prepared.route.chatgpt_plan {
                let mut normalized = false;
                if let Some(event) = frame.value.as_mut() {
                    normalized |= super::official_fallback::normalize_sharing_quota_error(event);
                }
                if let Some(event) = frame.identity_event.as_mut() {
                    normalized |= super::official_fallback::normalize_sharing_quota_error(event);
                }
                if normalized {
                    if let Some(event) = frame.value.as_ref() {
                        frame.bytes = super::response_wire::rewrite_frame(&frame.bytes, event);
                    }
                }
            }
            if let Some(opened)=pre_business::recover(&self.state,&mut self.prepared,&mut self.tracker,
                &mut self.fence,&frame,self.observation.retry_after,&self.policy,self.deadline,true).await? {
                self.recovery_generation=self.recovery_generation.saturating_add(1);
                self.upstream=opened.bytes;
                self.decoder=SseDecoder::new(self.state.options.max_event_bytes);
                self.wire=super::response_wire::ResponseWire::default();
                self.observation=ResponseObservation { retry_after:retry_after_headers(&opened.headers),..Default::default() };
                self.idle_deadline=tokio::time::Instant::now()+self.policy.idle_timeout;
                return Ok(bytes.into());
            }
            let public_frame = super::response_wire::visible_frame(&frame.bytes, super::output_error::is_codex_client(&self.prepared.source_headers));
            let mut outgoing = frame.bytes.clone();
            if let Some(mut event) = frame.value {
                self.tracker.first_response_event(&event);
                if !self.prepared.compact && self.observation.check_product(&mut event, &self.prepared.source_body) {
                    frame.identity_event = None;
                }
                self.release_sent_input(&event);
                if self.prepared.route.chatgpt_plan {
                    super::chatgpt_plan_wire::validate_event(frame.identity_event.as_ref().unwrap_or(&event))?;
                }
                observe_late_official_rejection(
                    &self.state, &self.prepared, frame.identity_event.as_ref().unwrap_or(&event),
                    self.observation.retry_after, self.deadline,
                ).await?;
                let event_sequence = event
                    .get("sequence_number")
                    .and_then(Value::as_u64)
                    .unwrap_or(self.sequence);
                self.sequence = event
                    .get("sequence_number")
                    .and_then(Value::as_u64)
                    .map_or(self.sequence.saturating_add(1), |sequence| {
                        self.sequence.max(sequence.saturating_add(1))
                    });
                // Public repair cannot certify an empty or contradictory upstream terminal.
                // Keep server-issued IDs and ownership, but prove rebuild from original output.
                if frame.identity_event.is_some() {
                    self.prepared.binding.abort_rebuild();
                }
                mapping::observe_event(
                    &self.state,
                    &self.prepared,
                    frame.identity_event.as_ref().unwrap_or(&event),
                )
                .await?;
                self.tracker.quota_event(&event);
                self.observation.observe(&event);
                if self.observation.succeeded {
                    self.tracker.record_response_model(&self.prepared.route, frame.identity_event.as_ref().unwrap_or(&event));
                }
                let changed = super::replay_wire::instructions(&self.prepared.source_body, &mut event) | self.wire.stamp_event(&mut event);
                self.tracker
                    .response_tier(self.observation.service_tier.as_deref());
                self.tracker.observe_top_p(self.observation.observed_top_p);
                self.tracker.capture_usage(&self.observation.usage);
                self.tracker.capture_transient_rate_limit(self.observation.transient_rate_limit);
                if matches!(
                    super::events::response_terminal_kind(&event),
                    Some("error" | "response.failed")
                ) {
                    let error = super::output_error::event_failure(
                        &event,
                        self.observation.http_status.unwrap_or(502),
                    );
                    let codex = super::output_error::is_codex_client(&self.prepared.source_headers);
                    bytes.extend_from_slice(&super::output_error::event_sse(&self.wire.failure(&error, codex, event_sequence)));
                    break;
                }
                if super::events::response_terminal_kind(&event) == Some("response.incomplete")
                    && super::events::silent_incomplete_termination(&event)
                {
                    if self.tracker.delivery.as_ref().is_some_and(|d| d.protected) {
                        // Report the genuine failure instead of forcing a socket
                        // reset to encourage a blind client-side reconnect.
                        let error = empty_incomplete_error();
                        self.observation.http_status = Some(error.status);
                        self.observation.error = Some(error.code.into());
                        self.observation.succeeded = false;
                        let codex = super::output_error::is_codex_client(&self.prepared.source_headers);
                        bytes.extend_from_slice(&super::output_error::event_sse(
                            &self.wire.failure(&error, codex, event_sequence)));
                        break;
                    }
                    // An unexplained zero-token `response.incomplete` is an
                    // upstream glitch, not a semantic terminal: forwarding it
                    // makes Codex clients abort the turn as a non-retryable
                    // error (`Incomplete response returned, reason: unknown`)
                    // and skips their built-in stream reconnect. Drop the frame;
                    // the body loop aborts the stream after flushing what was
                    // already observed.
                    self.abort_downstream = true;
                    break;
                }
                if !super::response_wire::visible(&event, super::output_error::is_codex_client(&self.prepared.source_headers)) { continue; }
                if public_frame {
                    for notice in self.wire.present_switch(&mut event, &self.tracker, &self.prepared).await {
                        bytes.extend_from_slice(&super::output_error::event_sse(&notice));
                    }
                    if changed || self.wire.has_switch_notice() {
                        outgoing = super::response_wire::rewrite_frame(&frame.bytes, &event);
                    }
                }
            }
            if public_frame {
                bytes.extend_from_slice(&outgoing);
            }
            if self.observation.terminal {
                break;
            }
        }
        Ok(bytes.into())
    }

    async fn complete(&mut self) {
        if let Some(response) = &self.observation.response {
            self.tracker.payload_with(
                "upstream_response",
                "http",
                &HeaderMap::new(),
                || response.to_string(),
            );
        }
        self.tracker.set_retry_after(self.observation.retry_after);
        self.tracker.capture_response_error(
            self.observation.error_message.as_deref(),
            self.observation.credential_scope,
        );
        self.tracker
            .capture_request_fault(self.observation.request_scoped);
        self.tracker
            .complete(
                self.observation.http_status.unwrap_or(200),
                self.observation.succeeded,
                self.observation.usage.take(),
                self.observation.error.take(),
            )
            .await;
        self.finished = true;
    }
}

pub(super) async fn read_bounded(
    state: &AppState,
    mut stream: super::upstream::ByteStream,
    tracker: &mut RequestTracker,
    policy: &ExecutionPolicy,
    deadline: Deadline,
) -> Result<Vec<u8>, ServiceError> {
    let mut bytes = Vec::new();
    let mut stop = state.stop.clone();
    loop {
        let next = tokio::select! {
            _ = stop.wait() => return Err(stopping_error()),
            _ = deadline::sleep_until(deadline) => return Err(super::retry::total_timeout()),
            result = tokio::time::timeout(policy.idle_timeout, stream.next()) =>
                result.map_err(|_| ServiceError::new(504, "upstream_idle_timeout", "Upstream response stopped responding"))?,
        };
        match next {
            Some(Ok(chunk)) => {
                if !chunk.is_empty() {
                    tracker.first_response();
                }
                if bytes.len().saturating_add(chunk.len()) > state.options.max_response_bytes {
                    return Err(ServiceError::new(
                        502,
                        "upstream_response_too_large",
                        "Upstream response exceeds the configured size limit",
                    ));
                }
                bytes.extend_from_slice(&chunk);
            }
            Some(Err(error)) => {
                return Err(transport_failure(
                    502,
                    "upstream_stream_error",
                    "Unable to read the upstream response",
                    &error,
                ))
            }
            None => return Ok(bytes),
        }
    }
}

fn empty_incomplete_error() -> ServiceError {
    ServiceError::new(502, "empty_incomplete_stream", "Upstream returned an unexplained incomplete response without output")
}

async fn collect_sse(
    state: &Arc<AppState>,
    prepared: &mut Prepared,
    mut stream: super::upstream::ByteStream,
    tracker: &mut RequestTracker,
    policy: &ExecutionPolicy,
    deadline: Deadline,
    initial_retry_after: Option<std::time::Duration>,
) -> Result<ResponseObservation, ServiceError> {
    let mut decoder = SseDecoder::new(state.options.max_event_bytes);
    let mut wire = super::response_wire::ResponseWire::default();
    let mut observation = ResponseObservation {
        retry_after: initial_retry_after,
        ..Default::default()
    };
    let mut fence=super::bootstrap::Fence::new(!prepared.route.chatgpt_plan || policy.continuous_overload_retry);
    let mut total = 0usize;
    let mut stop = state.stop.clone();
    'read: loop {
        let read_deadline = if fence.active() { tracker.overload.deadline(deadline) } else { deadline };
        let next = tokio::select! {
            _ = stop.wait() => return Err(stopping_error()),
            _ = deadline::sleep_until(read_deadline) => return Err(super::retry::total_timeout()),
            result = tokio::time::timeout(policy.idle_timeout, stream.next()) =>
                result.map_err(|_| ServiceError::new(504, "upstream_idle_timeout", "Upstream response stopped responding"))?,
        };
        match next {
            Some(Ok(chunk)) => {
                total = total.saturating_add(chunk.len());
                if total > state.options.max_response_bytes {
                    return Err(ServiceError::new(
                        502,
                        "upstream_response_too_large",
                        "Upstream response exceeds the configured size limit",
                    ));
                }
                for mut frame in decoder.push_frames(&chunk)? {
                    if prepared.route.chatgpt_plan {
                        if let Some(event) = frame.value.as_mut() {
                            super::official_fallback::normalize_sharing_quota_error(event);
                        }
                        if let Some(event) = frame.identity_event.as_mut() {
                            super::official_fallback::normalize_sharing_quota_error(event);
                        }
                    }
                    if let Some(opened)=pre_business::recover(state,prepared,tracker,&mut fence,&frame,
                        observation.retry_after,policy,deadline,false).await? {
                        stream=opened.bytes;
                        decoder=SseDecoder::new(state.options.max_event_bytes);
                        observation=ResponseObservation { retry_after:retry_after_headers(&opened.headers),..Default::default() };
                        total=0;
                        continue 'read;
                    }
                    let Some(mut event) = frame.value else { continue };
                    tracker.first_response_event(&event);
                    if !prepared.compact && observation.check_product(&mut event, &prepared.source_body) {
                        frame.identity_event = None;
                        tracker.capture_usage(&event.pointer("/response/usage").cloned());
                    }
                    if super::events::silent_incomplete_termination(&event) {
                        return Err(empty_incomplete_error());
                    }
                    if prepared.route.chatgpt_plan {
                        super::chatgpt_plan_wire::validate_event(frame.identity_event.as_ref().unwrap_or(&event))?;
                    }
                    observe_late_official_rejection(
                        state, prepared, frame.identity_event.as_ref().unwrap_or(&event),
                        observation.retry_after, deadline,
                    ).await?;
                    if frame.identity_event.is_some() {
                        prepared.binding.abort_rebuild();
                    }
                    mapping::observe_event(
                        state,
                        prepared,
                        frame.identity_event.as_ref().unwrap_or(&event),
                    )
                    .await?;
                    tracker.quota_event(&event);
                    wire.stamp_event(&mut event);
                    observation.observe(&event);
                    if observation.terminal && observation.response.is_none() {
                        observation.response =
                            Some(event.get("response").unwrap_or(&event).clone());
                    }
                }
                if observation.terminal {
                    return Ok(observation);
                }
            }
            Some(Err(error)) => {
                return Err(transport_failure(
                    502,
                    "upstream_stream_error",
                    "Unable to read the upstream response",
                    &error,
                ))
            }
            None => {
                for mut frame in decoder.finish_frames()? {
                    if prepared.route.chatgpt_plan {
                        if let Some(event) = frame.value.as_mut() {
                            super::official_fallback::normalize_sharing_quota_error(event);
                        }
                        if let Some(event) = frame.identity_event.as_mut() {
                            super::official_fallback::normalize_sharing_quota_error(event);
                        }
                    }
                    if let Some(opened)=pre_business::recover(state,prepared,tracker,&mut fence,&frame,
                        observation.retry_after,policy,deadline,false).await? {
                        stream=opened.bytes;
                        decoder=SseDecoder::new(state.options.max_event_bytes);
                        observation=ResponseObservation { retry_after:retry_after_headers(&opened.headers),..Default::default() };
                        total=0;
                        continue 'read;
                    }
                    let Some(mut event) = frame.value else { continue };
                    tracker.first_response_event(&event);
                    if !prepared.compact && observation.check_product(&mut event, &prepared.source_body) {
                        frame.identity_event = None;
                        tracker.capture_usage(&event.pointer("/response/usage").cloned());
                    }
                    if super::events::silent_incomplete_termination(&event) {
                        return Err(empty_incomplete_error());
                    }
                    if prepared.route.chatgpt_plan {
                        super::chatgpt_plan_wire::validate_event(frame.identity_event.as_ref().unwrap_or(&event))?;
                    }
                    observe_late_official_rejection(
                        state, prepared, frame.identity_event.as_ref().unwrap_or(&event),
                        observation.retry_after, deadline,
                    ).await?;
                    if frame.identity_event.is_some() {
                        prepared.binding.abort_rebuild();
                    }
                    mapping::observe_event(
                        state,
                        prepared,
                        frame.identity_event.as_ref().unwrap_or(&event),
                    )
                    .await?;
                    tracker.quota_event(&event);
                    wire.stamp_event(&mut event);
                    observation.observe(&event);
                    if observation.terminal && observation.response.is_none() {
                        observation.response =
                            Some(event.get("response").unwrap_or(&event).clone());
                    }
                }
                if observation.terminal {
                    return Ok(observation);
                }
                return Err(ServiceError::new(
                    502,
                    "incomplete_upstream_stream",
                    "Upstream stream ended without a final response",
                ));
            }
        }
    }
}

// A late terminal rejection is real route-health evidence even after business
// output makes replay unsafe. This observer never selects or resends a route.
async fn observe_late_official_rejection(
    state: &AppState,
    prepared: &Prepared,
    event: &Value,
    previous_retry_after: Option<std::time::Duration>,
    deadline: Deadline,
) -> Result<(), ServiceError> {
    if !prepared.route.chatgpt_plan || !matches!(
        super::events::response_terminal_kind(event), Some("error" | "response.failed")
    ) {
        return Ok(());
    }
    if super::quota_exhaustion::code(event).is_some() {
        return Ok(());
    }
    let Some((code, status)) = super::official_fallback::explicit_rejection(event) else {
        return Ok(());
    };
    let failure = super::contract::OfficialFallbackFailure {
        trigger_stage: "upstream", status, code,
        message: super::diagnostics::upstream_error_metadata_status(status, event).0,
        retry_after: previous_retry_after.max(super::events::retry_after_event(event)),
    };
    let mut stop = state.stop.clone();
    let observation_deadline = deadline.min(tokio::time::Instant::now() + state.options.request_timeout);
    tokio::select! {
        _ = stop.wait() => Err(stopping_error()),
        result = deadline::timeout_at(observation_deadline,
            state.host.observe_official_failure(&prepared.route, &prepared.route.model, &failure)) => {
            if result.is_err() {
                crate::modules::logger::log_warn(
                    "[NativeAPI] official_health_observation_timeout; preserving upstream rejection",
                );
            }
            Ok(())
        }
    }
}

pub(super) async fn prefetch(
    state: &AppState,
    mut bytes: super::upstream::ByteStream,
    policy: &ExecutionPolicy,
    deadline: Deadline,
    metadata_retry: Option<(&mut bool, Option<&super::stream_recovery::RawProof>)>,
) -> Result<super::upstream::ByteStream, ServiceError> {
    let mut stop = state.stop.clone();
    let idle = tokio::time::Instant::now() + policy.idle_timeout;
    // Keep response IDs private while a metadata-only attempt can still be replaced.
    let mut metadata_deadline = idle;
    let mut buffered = Vec::new();
    let mut decoder = SseDecoder::without_output_repair(state.options.max_event_bytes);
    let mut buffered_bytes: usize = 0;
    let mut events = 0;
    loop {
        let next = tokio::select! {
            _ = stop.wait() => return Err(stopping_error()),
            _ = deadline::sleep_until(deadline) => return Err(super::retry::total_timeout()),
            _ = deadline::sleep_until(metadata_deadline), if !buffered.is_empty() => break,
            _ = deadline::sleep_until(idle) => return Err(ServiceError::new(504, "upstream_idle_timeout", "Upstream stream stopped responding")),
            next = bytes.next() => next,
        };
        match next {
            Some(Ok(chunk)) if chunk.is_empty() => continue,
            Some(Ok(chunk)) => {
                if buffered.is_empty() {
                    metadata_deadline = (tokio::time::Instant::now() + super::bootstrap::MAX_HOLD).min(idle);
                }
                buffered_bytes = buffered_bytes.saturating_add(chunk.len());
                let pending_metadata = metadata_retry.is_some()
                    && buffered_bytes < super::bootstrap::MAX_BYTES
                    && decoder.push_frames(&chunk).is_ok_and(|frames| {
                        events += frames.len();
                        events < super::bootstrap::MAX_EVENTS
                            && !decoder.done
                            && frames.iter().all(super::stream_recovery::control_frame)
                    });
                buffered.push(Ok(chunk));
                if !pending_metadata {
                    break;
                }
            }
            Some(Err(error)) => {
                let failure = transport_failure(
                    502,
                    "upstream_stream_error",
                    "Upstream response stream disconnected",
                    &error,
                );
                if buffered.is_empty() {
                    return Err(failure);
                }
                if let Some((metadata_retry, _raw_proof)) =
                    metadata_retry.filter(|(_, raw_proof)| {
                    tokio::time::Instant::now() < metadata_deadline
                        && decoder.at_frame_boundary()
                        && failure.transport_failure_kind().is_some()
                        && raw_proof.is_none_or(|proof| proof.permits(&failure))
                }) {
                    *metadata_retry = true;
                    return Err(failure);
                }
                buffered.push(Err(error));
                break;
            }
            None => {
                let failure = ServiceError::new(
                    502,
                    "incomplete_upstream_stream",
                    "Upstream stream ended before a terminal response",
                );
                if buffered.is_empty() {
                    return Err(failure);
                }
                if let Some((metadata_retry, _)) = metadata_retry.filter(|(_, raw_proof)| {
                    decoder.at_frame_boundary()
                        && raw_proof.is_none_or(|proof| proof.permits(&failure))
                }) {
                    *metadata_retry = true;
                    return Err(failure);
                }
                break;
            }
        }
    }
    Ok(stream::iter(buffered).chain(bytes).boxed())
}

struct ImmediateResponse {
    operation: Option<futures_util::future::BoxFuture<'static, Result<Response, ServiceError>>>,
    stream: Option<super::upstream::ByteStream>,
    initial: bool,
    keepalive: std::time::Duration,
    next_keepalive: tokio::time::Instant,
    total_deadline: Deadline,
    codex_client: bool,
}

fn immediate_response(
    state: Arc<AppState>,
    prepared: Prepared,
    compact: bool,
    tracker: RequestTracker,
    policy: ExecutionPolicy,
) -> Response {
    let keepalive = policy.keepalive;
    let deadline = prepared.execution.total_deadline;
    let codex_client = super::output_error::is_codex_client(&prepared.source_headers);
    immediate_stream_for_client(
        Box::pin(forward_with_policy(
            state, prepared, compact, true, tracker, policy,
        )),
        keepalive,
        deadline,
        codex_client,
    )
}

pub(super) fn immediate_stream(
    operation: futures_util::future::BoxFuture<'static, Result<Response, ServiceError>>,
    keepalive: std::time::Duration,
    total_deadline: Deadline,
) -> Response {
    immediate_stream_for_client(operation, keepalive, total_deadline, false)
}

fn immediate_stream_for_client(
    operation: futures_util::future::BoxFuture<'static, Result<Response, ServiceError>>,
    keepalive: std::time::Duration,
    total_deadline: Deadline,
    codex_client: bool,
) -> Response {
    let current = ImmediateResponse {
        operation: Some(operation),
        stream: None,
        initial: true,
        keepalive,
        next_keepalive: tokio::time::Instant::now() + keepalive,
        total_deadline,
        codex_client,
    };
    let bytes = stream::unfold(current, |mut current| async move {
        if current.initial {
            current.initial = false;
            return Some((
                Ok::<_, std::io::Error>(Bytes::from_static(b": keep-alive\n\n")),
                current,
            ));
        }
        if let Some(operation) = current.operation.as_mut() {
            let response = tokio::select! {
                response = operation => response,
                _ = deadline::sleep_until(current.next_keepalive), if !current.keepalive.is_zero() => {
                    current.next_keepalive = tokio::time::Instant::now() + current.keepalive;
                    return Some((Ok(Bytes::from_static(b": keep-alive\n\n")), current));
                }
            };
            current.operation = None;
            match response {
                Ok(response) if response.status().is_success() => {
                    current.stream = Some(
                        response
                            .into_body()
                            .into_data_stream()
                            .map(|item| item.map_err(std::io::Error::other))
                            .boxed(),
                    );
                }
                Ok(response) => {
                    let bytes = immediate_error_response(
                        response,
                        current.total_deadline,
                        current.codex_client,
                    )
                    .await;
                    return Some((Ok(bytes), current));
                }
                Err(error) => {
                    return Some((
                        Ok(super::output_error::responses_sse(
                            &error,
                            current.codex_client,
                            0,
                        )),
                        current,
                    ))
                }
            }
        }
        let next = current.stream.as_mut()?.next().await?;
        Some((next, current))
    });
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/event-stream"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    downstream_response(
        axum::http::StatusCode::OK,
        &headers,
        Body::from_stream(bytes),
    )
}

async fn immediate_error_response(
    response: Response,
    total_deadline: Deadline,
    codex_client: bool,
) -> Bytes {
    let status = response.status().as_u16();
    let retry_header = response.headers().get(header::RETRY_AFTER).cloned();
    let header_delay = retry_after_headers(response.headers());
    let deadline =
        total_deadline.cap(tokio::time::Instant::now() + std::time::Duration::from_secs(5));
    let body =
        match deadline::timeout_at(deadline, to_bytes(response.into_body(), 64 * 1024)).await {
            Ok(Ok(bytes)) => bytes,
            Ok(Err(_)) => Bytes::from_static(b"Unable to read the bounded upstream error response"),
            Err(_) => Bytes::from_static(b"Upstream error response read timed out"),
        };
    let value: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let source = value
        .pointer("/response/error")
        .or_else(|| value.get("error"))
        .or_else(|| value.get("detail"))
        .unwrap_or(&value);
    let message = source
        .get("message")
        .and_then(Value::as_str)
        .or_else(|| source.as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| String::from_utf8_lossy(&body).into_owned());
    let message = super::diagnostics::sanitize_error_text(&message);
    let body_delay = super::events::retry_after_event(&value);
    let delay = match (header_delay, body_delay) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    };
    let error = ServiceError::new(status, "upstream_http_error", message)
        .with_error_details(source.clone())
        .with_retry_after(delay);
    let sequence = value
        .get("sequence_number")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let mut event = super::output_error::responses_event(&error, codex_client, sequence);
    if let Some(value) = retry_header.and_then(|value| value.to_str().ok().map(str::to_owned)) {
        event["headers"] = serde_json::json!({"retry-after":value});
    }
    super::output_error::event_sse(&event)
}
