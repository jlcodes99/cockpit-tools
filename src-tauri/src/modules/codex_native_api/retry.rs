//! Bounded retries before response bytes are exposed to a caller.
use super::{
    contract::{
        recoverable_cooldown_wait_limit, ExecutionPolicy, OfficialFallbackFailure, ResponsesSearch, Route,
        ServiceError, WireApi,
    },
    events::retry_after_headers,
    lifecycle::{stopping_error, RequestTracker},
    mapping::{self, Prepared},
    server::AppState,
};
use crate::modules::codex_native_api::deadline::{self, Deadline};
use axum::http::{header, HeaderValue, StatusCode};
use futures_util::StreamExt;
use serde_json::Value;
use std::{sync::Arc, time::Duration};

pub(super) async fn execution_policy(state: &AppState) -> Result<ExecutionPolicy, ServiceError> {
    let mut stop = state.stop.clone();
    tokio::select! {
        _ = stop.wait() => Err(stopping_error()),
        result = tokio::time::timeout(state.options.request_timeout, state.host.execution_policy()) =>
            result.map_err(|_| ServiceError::new(504, "execution_policy_timeout", "Execution policy lookup timed out"))?,
    }
}

pub(super) fn total_timeout() -> ServiceError {
    ServiceError::new(
        504,
        "upstream_total_timeout",
        "Upstream request exceeded the total time limit",
    )
}

pub(super) async fn send(
    state: &Arc<AppState>,
    prepared: &mut Prepared,
    tracker: &mut RequestTracker,
    compact: bool,
    policy: &ExecutionPolicy,
) -> Result<reqwest::Response, ServiceError> {
    if let Some(raw) = prepared.raw_chat.clone() {
        if prepared.route.chatgpt || prepared.route.wire_api != WireApi::Chat {
            return Err(ServiceError::new(
                503,
                "retry_protocol_changed",
                "The selected account does not support the original native Chat request",
            ));
        }
        return Box::pin(send_bounded(
            state,
            prepared,
            tracker,
            compact,
            policy,
            Some((&raw.body, raw.endpoint)),
        ))
        .await;
    }
    // Keep the retry state machine off callers' stacks. HTTP and WebSocket
    // bridging both wrap it in their own execution deadlines.
    Box::pin(send_bounded(state, prepared, tracker, compact, policy, None)).await
}

pub(super) async fn send_native_chat(
    state: &Arc<AppState>,
    prepared: &mut Prepared,
    tracker: &mut RequestTracker,
    policy: &ExecutionPolicy,
    body: &Value,
    endpoint: &str,
) -> Result<reqwest::Response, ServiceError> {
    Box::pin(send_bounded(
        state,
        prepared,
        tracker,
        false,
        policy,
        Some((body, endpoint)),
    ))
    .await
}

async fn send_bounded(
    state: &Arc<AppState>,
    prepared: &mut Prepared,
    tracker: &mut RequestTracker,
    compact: bool,
    policy: &ExecutionPolicy,
    raw: Option<(&Value, &str)>,
) -> Result<reqwest::Response, ServiceError> {
    let recovery = tracker.network_recovery.clone();
    recovery.check()?;
    let result = tokio::select! {
        biased;
        result = Box::pin(send_inner(state, prepared, tracker, compact, policy, raw)) => result,
        _ = recovery.wait() => Err(recovery.error()),
    };
    if let Err(error) = &result {
        use super::diagnostics::ConnectionRecoveryStopReason as StopReason;
        let reason = match error.code {
            super::network_recovery::CODE => recovery.stop_reason(),
            "upstream_total_timeout" => StopReason::RequestDeadline,
            "service_stopping" => StopReason::ServiceStopping,
            "client_cancelled" | "client_disconnected" => StopReason::ClientCancelled,
            _ if matches!(error.status, 401 | 403 | 409) => StopReason::NonRetryable,
            _ => StopReason::RequestFailed,
        };
        tracker.finish_connection_recovery(reason);
    }
    result
}

pub(super) fn stream_bootstrap_can_retry(
    tracker: &RequestTracker,
    policy: &ExecutionPolicy,
) -> bool {
    tracker.stream_bootstrap_retries < policy.bootstrap_retries && !tracker.stream_metadata_retry
        && !tracker.delivery.as_ref().is_some_and(|d| d.protected)
}

fn confirmed_admission_rejection(value: &Value) -> bool {
    let error = super::diagnostics::error_object(value);
    [error.get("code"), error.get("type"), value.get("code")]
        .into_iter().flatten().filter_map(Value::as_str)
        .any(|code| matches!(code, "server_is_overloaded" | "server_overloaded"
            | "model_is_at_capacity" | "model_at_capacity" | "queue_full" | "flex_unavailable"))
}

// A generic 429 does not establish that a different credential may be
// used. A positive wait on a capacity rejection applies to this request.
// A distinct, authenticated account with confirmed exhausted quota is
// handled by quota_exhaustion, including that account's own reset timer.
fn respect_throttle(status: u16, wait: Option<Duration>, quota: bool, model_capacity: bool) -> bool {
    if quota {
        return false;
    }
    let delayed = wait.is_some_and(|duration| !duration.is_zero());
    match status {
        429 => delayed || !model_capacity,
        502..=504 => delayed,
        _ => false,
    }
}

fn responses_upstream_supports_search(route: &Route) -> bool {
    match route.client_tool_search {
        Some(ResponsesSearch::Native) => return true,
        Some(ResponsesSearch::Disabled) => return false,
        Some(ResponsesSearch::FunctionFallback) | None => {}
    }
    let Some(value) = route
        .headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let Some(key) = value
        .strip_prefix("Bearer ")
        .or_else(|| value.strip_prefix("bearer "))
    else {
        return false;
    };
    crate::modules::codex_remote_service::is_known(&route.base_url, key.trim())
        || crate::modules::codex_provider_tool_search::supported(
            &route.base_url, key, "responses", &route.model,
        )
}

/// Only the selected upstream and model can opt in. Re-evaluate on each attempt.
fn route_rejects_client_tool_search(route: &Route) -> bool {
    route.wire_api == WireApi::Responses
        && !route.chatgpt
        && !route.chatgpt_plan
        && !super::grok_errors::applies(route)
        && !responses_upstream_supports_search(route)
}

pub(super) fn prepare_responses_search(
    route: &Route,
    body: &mut Value,
    deepseek: bool,
) -> Result<Option<super::chatgpt_plan_tools::Context>, ServiceError> {
    if !route_rejects_client_tool_search(route) {
        return Ok(None);
    }
    prepare_fallback_search(
        body,
        route.client_tool_search == Some(ResponsesSearch::FunctionFallback) && !deepseek,
    )
}

// Called only for Responses routes without negotiated native search.
fn prepare_fallback_search(
    body: &mut Value,
    allow_function: bool,
) -> Result<Option<super::chatgpt_plan_tools::Context>, ServiceError> {
    use super::chatgpt_plan_tools as search;

    if allow_function {
        let replay = body.get("input").and_then(Value::as_array).is_some_and(|items| {
            items.iter().any(|item| {
                matches!(item["type"].as_str(), Some("tool_search_call" | "tool_search_output"))
                    && item["execution"] == "client"
            })
        });
        let hosted = body.get("tools").and_then(Value::as_array).is_some_and(|tools| {
            tools.iter().any(|tool| tool["type"] == "tool_search" && !search::client_declaration(tool))
        });
        if !hosted && (search::has_client_declaration(body) || replay) {
            return search::prepare_public(body).map(Some);
        }
    }
    crate::modules::codex_protocol::strip_client_tool_search(body);
    Ok(None)
}

async fn send_inner(
    state: &Arc<AppState>,
    prepared: &mut Prepared,
    tracker: &mut RequestTracker,
    compact: bool,
    policy: &ExecutionPolicy,
    raw: Option<(&Value, &str)>,
) -> Result<reqwest::Response, ServiceError> {
    if prepared.route.wire_api==WireApi::Anthropic && prepared.body["previous_response_id"].is_string() {
        mapping::recover_previous(state,prepared).await?;
    }
    let mut refreshed = false;
    // Selection can skip incompatible candidates without dispatching anything.
    // Only replacements of actual upstream attempts consume this budget.
    let mut credential_attempts = if tracker.overload.continuous() {
        // A WebSocket-to-HTTP reopen can start partway through a pool round.
        prepared.request.excluded_account_ids.len()
    } else {
        0
    };
    let mut send_attempts = 0u8;
    let mut status_attempts = 0u8;
    let mut open_attempts = 1u8;
    let mut round_attempted = false;
    let mut local_fallback_sources = std::collections::HashSet::new();
    let mut last_upstream_failure: Option<ServiceError> = None;
    let mut local_quota_rejections = std::collections::HashSet::new();
    let deadline = prepared
        .execution
        .total_deadline
        .min(tracker.deadline(policy.total_timeout));
    let mut previous_open_deadline = None;
    loop {
        tracker.network_recovery.check()?;
        let deadline = tracker.overload.deadline(deadline);
        let compact = compact
            || (prepared.route.wire_api == WireApi::Anthropic && super::anthropic_compact::triggered(&prepared.body))
            || (super::grok_errors::applies(&prepared.route)
                && super::grok_wire::compaction::triggered(&prepared.body));
        if state.stop.stopped() {
            return Err(stopping_error());
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(total_timeout());
        }
        if previous_open_deadline == Some(prepared.execution.open_deadline) {
            prepared.execution = prepared.execution.renew_open();
        }
        previous_open_deadline = Some(prepared.execution.open_deadline);
        // Send preparation reads the task-local budget. Bind it to this
        // attempt even when the caller is still scoped to the initial one.
        let attempt_execution = prepared.execution.clone();
        if raw.is_some() && (prepared.route.wire_api != WireApi::Chat || prepared.route.chatgpt) {
            return Err(ServiceError::new(
                503,
                "retry_protocol_changed",
                "The replacement account does not support this request's native Chat protocol",
            ));
        }
        if (prepared.route.chatgpt || prepared.route.chatgpt_plan) && !compact {
            prepared.body["stream"] = Value::Bool(true);
            prepared.body["store"] = Value::Bool(false);
        }
        prepared.headers.remove(header::CONTENT_ENCODING);
        prepared.headers.remove(header::PROXY_AUTHORIZATION);
        prepared.headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        let chat = prepared.route.wire_api == WireApi::Chat && (!compact || prepared.route.compact_endpoint.is_none());
        let anthropic = prepared.route.wire_api == WireApi::Anthropic;
        let inline_compaction = super::codex_wire::uses_inline_compaction(&prepared.route, compact);
        let path = if let Some((_, endpoint)) = raw {
            endpoint
        } else if chat {
            "chat/completions"
        } else if compact && !inline_compaction {
            "responses/compact"
        } else {
            "responses"
        };
        let mut body = if let Some((body, _)) = raw {
            let mut body = mapping::rewrite_body(state, prepared, body.clone()).await?;
            body["model"] = Value::String(prepared.route.model.clone());
            body
        } else {
            let mut body = tracker.field_compat.attempt_body(prepared);
            body = attempt_execution
                .run(super::anthropic_compact::expand_wire(state, body))
                .await?;
            if chat && body["input"].as_array().is_some_and(|input| input.iter().any(|item| {
                matches!(item["type"].as_str(), Some("function_call" | "custom_tool_call"))
                    && item.pointer("/extra_content/google/thought_signature").is_none()
            })) {
                if let Some(scope) = super::anthropic_search_cache::scope(prepared) {
                    let identity = state.identity.clone();
                    body = attempt_execution.run(super::blocking::run_prepared(state, move || {
                        identity.restore_chat_tool_signatures(&scope, body)
                    })).await?;
                }
            }
            if prepared.source_headers.get("x-cockpit-compat-source").is_some_and(|source| source == "claude")
                && (chat || anthropic || route_rejects_client_tool_search(&prepared.route))
            {
                super::compat::lower_claude_tool_search(&mut body)?;
            }
            if !prepared.route.chatgpt
                || prepared.route.chatgpt_plan
                || prepared.request.auxiliary.as_deref() == Some("responses.websocket")
            {
                super::responses_http_input::normalize_external_results(&mut body);
            }
            super::multi_agent_transport::sanitize_reasoning(prepared, &mut body);
            if chat || anthropic || super::grok_errors::applies(&prepared.route) {
                super::multi_agent_transport::prepare(prepared, &mut body)?;
            }
            if chat {
                if policy.chat_skip_old_reasoning && !compact && !super::anthropic_compact::triggered(&body) {
                    super::chat_upstream::project_previous_reasoning(&mut body)?;
                }
                if compact || super::anthropic_compact::triggered(&body) { super::anthropic_compact::prepare(&mut body)?; }
                if super::chatgpt_plan_tools::has_client_declaration(&body) { super::chatgpt_plan_tools::prepare(&mut body)?; }
                super::chat_upstream::responses_to_chat(&body)?
            } else { body }
        };
        if prepared.request.auxiliary.as_deref() == Some("responses.websocket") {
            // The replay retains the downstream socket envelope. Each HTTP
            // attempt, including a rebuilt local fallback, sends only Responses.
            if let Some(object) = body.as_object_mut() {
                object.remove("type");
                object.remove("generate");
            }
        }
        if chat
            && path == "chat/completions"
            && body.get("stream").and_then(Value::as_bool) == Some(true)
        {
            // Force only the per-attempt upstream copy, preserving all native
            // options and the client's original request used for later retries.
            if !body.get("stream_options").is_some_and(Value::is_object) {
                body["stream_options"] = serde_json::json!({});
            }
            body["stream_options"]["include_usage"] = Value::Bool(true);
        }
        prepared.grok_context = if super::grok_errors::applies(&prepared.route) {
            let (wire_body, context) = if compact {
                super::grok_wire::prepare_compact(body)?
            } else {
                super::grok_wire::prepare(body)?
            };
            body = wire_body;
            prepared.binding.retain_transmitted_input_blobs(&body);
            Some(context)
        } else {
            None
        };
        let endpoint = compact
            .then_some(prepared.route.compact_endpoint.as_ref())
            .flatten().cloned();
        let mut headers = prepared.headers.clone();
        // OAuth forces an upstream stream for buffered clients too. Keep the
        // client's delivery option only when it actually requested streaming.
        if prepared.route.chatgpt && prepared.source_body.get("stream") != Some(&Value::Bool(true))
        {
            if let Some(object) = body.as_object_mut() {
                object.remove("stream_options");
            }
        }
        if let Some(endpoint) = endpoint.as_ref() {
            for name in prepared.route.headers.keys() {
                headers.remove(name);
            }
            headers.extend(endpoint.headers.clone());
        }
        headers.remove(header::PROXY_AUTHORIZATION);
        if prepared.route.chatgpt_plan {
            prepared.plan_tools_context =
                Some(super::chatgpt_plan_wire::prepare_with_effort_override(
                    &mut headers,
                    &mut body,
                    compact,
                    prepared
                        .source_body
                        .get("model")
                        .and_then(Value::as_str)
                        .is_some_and(|model| super::gpt_thinking::parse_model(model).1.is_some()),
                )?);
        } else {
            prepared.plan_tools_context = None;
            if !compact
                && raw.is_none()
                && prepared.route.chatgpt
                && prepared.route.wire_api == WireApi::Responses
                && !super::grok_errors::applies(&prepared.route)
                && prepared.raw_chat.is_none()
                && prepared.image_route_request.is_none()
                && prepared.request.auxiliary.is_none()
                && !headers.contains_key("x-codex-turn-state")
                && !headers.contains_key("conversation_id")
            {
                super::codex_wire::trim_redundant_compacted_history(&mut body);
            }
            super::codex_wire::normalize(
                &mut headers,
                &mut body,
                prepared.route.chatgpt && !super::grok_errors::applies(&prepared.route),
                compact && !inline_compaction,
            )?;
            if inline_compaction {
                super::codex_wire::add_compaction_trigger(&mut body)?;
            }
        }
        if raw.is_none() && !chat && !anthropic && !super::grok_errors::applies(&prepared.route) {
            super::multi_agent_transport::prepare(prepared, &mut body)?;
        }
        if prepared.route.chatgpt && prepared.source_headers.get("x-cockpit-compat-source").is_some_and(|value| value == "claude")
            && body["max_output_tokens"].as_u64().is_some_and(|tokens| (1..16).contains(&tokens)) {
            body["max_output_tokens"] = Value::from(16);
        }
        let codex_backend = prepared.route.chatgpt && !super::grok_errors::applies(&prepared.route);
        headers.remove(super::compat_http::CLAUDE_CACHE_SCOPE);
        if !compact && !chat && !anthropic && (codex_backend || prepared.route.chatgpt_plan) {
            headers.remove("x-claude-code-session-id");
            headers.remove("x-claude-code-agent-id");
            if let Some(scope) = prepared.source_headers.get(super::compat_http::CLAUDE_CACHE_SCOPE)
                .and_then(|value| value.to_str().ok())
                .filter(|_| body.get("prompt_cache_key").is_none())
            {
                // Each upstream attempt uses its selected account and model.
                // The request's Claude session and agent never leave the gateway.
                body["prompt_cache_key"] = Value::String(super::compat_http::cache_digest([
                    "claude-code-cache",
                    &prepared.caller.id,
                    &prepared.route.owner_id,
                    body["model"].as_str().unwrap_or(&prepared.route.model),
                    scope,
                ]));
            }
        }
        if codex_backend || prepared.route.chatgpt_plan {
            super::codex_cpa_wire::sanitize_input_ids(&mut body);
        }
        super::codex_wire::finalize_routing_hint(
            &mut headers, &body, codex_backend && !prepared.route.chatgpt_plan, &prepared.route.headers,
        )?;
        prepared.multi_agent_context.capture_final(&body);
        let base_url = endpoint.as_ref().map_or(prepared.route.base_url.as_str(), |endpoint| {
            endpoint.base_url.as_str()
        });
        let deepseek_responses = path == "responses"
            && prepared.route.wire_api == WireApi::Responses
            && crate::modules::codex_account::is_official_deepseek_base_url(base_url);
        use super::deepseek_responses::compaction as deepseek_compaction;
        let deepseek_summary = deepseek_responses
            && deepseek_compaction::is_summary_request(&prepared.source_headers, &prepared.source_body)?;
        if path == "responses" && prepared.route.wire_api == WireApi::Responses {
            if !prepared.route.chatgpt_plan {
                prepared.plan_tools_context =
                    prepare_responses_search(&prepared.route, &mut body, deepseek_responses)?;
            }
            if deepseek_responses
                || crate::modules::codex_protocol::is_deepseek_model(&prepared.route.model)
            {
                if let Some(effort) = body.pointer_mut("/reasoning/effort") {
                    if let Some(normalized) = effort.as_str()
                        .and_then(crate::modules::codex_protocol::normalize_deepseek_reasoning_effort)
                    {
                        *effort = Value::String(normalized.into());
                    }
                }
            }
            if deepseek_responses {
                super::responses_tool_history::restore_deepseek_reasoning_text(&mut body);
                super::responses_tool_history::normalize_deepseek_reasoning_history(&mut body);
                super::responses_tool_history::normalize_deepseek_tool_history(&mut body);
            }
        }
        prepared.binding.retain_transmitted_input_blobs(&body);
        super::opencode_go::apply_session_header(
            base_url, &prepared.caller.id, &prepared.binding, &mut tracker.opencode_go_session, &mut headers,
        );
        let url = if anthropic {
            state.anthropic_search.restore(super::anthropic_search_cache::scope(prepared).as_deref(),&mut body);
            body = if compact { super::anthropic_compact::messages(&body)? } else { super::anthropic::responses_to_messages(&body)? };
            headers.insert("anthropic-version", HeaderValue::from_static(super::anthropic::VERSION));
            super::anthropic::endpoint(base_url, "messages")?
        } else { format!("{}/{}", base_url.trim_end_matches('/'), path) };
        let streaming = (!compact || inline_compaction)
            && body.get("stream").and_then(Value::as_bool).unwrap_or(false);
        headers.insert(
            header::ACCEPT,
            HeaderValue::from_static(if streaming {
                "text/event-stream"
            } else {
                "application/json"
            }),
        );
        tracker.field_compat.apply(&prepared.route, &mut body);
        let summary_body = if deepseek_summary {
            let (fitted, encoded) = attempt_execution
                .run(super::blocking::run_prepared(state, move || deepseek_compaction::fit(body)))
                .await?;
            body = fitted;
            prepared.binding.retain_transmitted_input_blobs(&body);
            Some(encoded)
        } else {
            None
        };
        let protocol = if anthropic {
            WireApi::Anthropic
        } else if chat || raw.is_some() {
            WireApi::Chat
        } else {
            WireApi::Responses
        };
        let parent = if protocol == WireApi::Responses {
            state.reasoning_proofs.parent(prepared, &body)
        } else {
            None
        };
        prepared.reasoning_ceiling_proof = attempt_execution
            .run(super::reasoning_policy::check_dispatch_with_parent(
                state,
                &prepared.caller,
                &prepared.route,
                &prepared.source_body,
                &body,
                protocol,
                parent,
            ))
            .await?;
        if codex_backend && !prepared.route.chatgpt_plan && !compact && protocol == WireApi::Responses {
            super::request_metrics::trace_continuation(
                tracker.diagnostic_request_id(), &prepared.source_body, &body,
            );
        }
        let request = prepared.route.client.post(url).headers(headers);
        let request = match summary_body {
            Some(encoded) => request.body(encoded),
            None => request.json(&body),
        };
        let (client, request) = request.build_split();
        let request = request.map_err(|error| {
            super::diagnostics::transport_failure(
                502,
                "upstream_request_invalid",
                "Unable to prepare the upstream request",
                &error,
            )
        })?;
        if let Some(bytes) = request.body().and_then(reqwest::Body::as_bytes) {
            tracker.network_recovery.observe_request_bytes(bytes.len() as u64);
            tracker.network_recovery.check()?;
        }
        let compress = codex_backend
            && !prepared.route.chatgpt_plan
            && !super::http_compression::has_duplicate_inline_images(&body);
        let (request, plain_request) = attempt_execution
            .run(super::http_compression::request(state, request, compress))
            .await?;
        let mut stop = state.stop.clone();
        let mut connect_failed = false;
        let mut recoverable_connect = false;
        let mut connect_failure = None;
        let mut request_bytes = request.body().and_then(reqwest::Body::as_bytes).map_or(0, <[u8]>::len);
        tracker.network_recovery.check()?;
        let mut open_deadline = deadline.cap(attempt_execution.prepare_deadline());
        let mut send_slot = None;
        let mut quota = tracker.check_quota_before_send();
        if quota.is_ok() && tokio::time::Instant::now() < open_deadline {
            if let Some(upload) = tracker.large_upload.as_mut() {
                if let Some(d) = &mut tracker.delivery { d.enter(super::delivery::Stage::WireQueue); }
                let (slot, waited) = match upload.reserve_send(&state.large_uploads, state.stop.clone(), deadline).await {
                    Ok(admission) => admission,
                    Err(error) if matches!(error.code, "large_upload_retry_busy" | "upstream_total_timeout") =>
                        return Err(last_upstream_failure.unwrap_or(error)),
                    Err(error) => return Err(error),
                };
                if let Some(d) = &mut tracker.delivery { d.enter(super::delivery::Stage::Routing); }
                if !waited.is_zero() {
                    open_deadline = deadline.cap(open_deadline + waited);
                    prepared.execution.open_deadline = open_deadline;
                    previous_open_deadline = Some(open_deadline);
                    tracker.network_recovery.check()?;
                    quota = tracker.check_quota_before_send();
                }
                if quota.is_ok() {
                    send_slot = Some(slot);
                }
            }
        }
        // Both checks share the same replay and account ownership constraints.
        if let Err(error) = quota {
            let safe_replay = mapping::local_quota_prepared_replay_is_safe(prepared);
            if error.code == "quota_reserved"
                && error.upstream_not_sent
                && !prepared.transport_pinned
                && !prepared.compact
                && prepared.image_route_request.is_none()
                && prepared.request.target_account_id.is_none()
                && safe_replay
                && local_quota_rejections.insert(prepared.route.account_id.clone())
            {
                // No upstream operation has started for this candidate. Drop
                // both references to its permit and exclude it for this request
                // without charging a credential retry or reporting a failure.
                tracker.release_route();
                let mut stop = state.stop.clone();
                let replacement = tokio::select! {
                    _ = stop.wait() => Err(stopping_error()),
                    result = deadline::timeout_at(deadline, mapping::retry_local_quota_account(state, prepared)) =>
                        result.map_err(|_| total_timeout())?,
                };
                match replacement {
                    Ok(()) => {
                        send_attempts = 0;
                        status_attempts = 0;
                        open_attempts = 1;
                        refreshed = false;
                        tracker.routed(&prepared.caller, &prepared.route, &prepared.request.model);
                        tracker.routing_identity(&prepared.request);
                        tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
                        tracker.prepared_metadata(&prepared);
                        // Preserve the original opening deadline across local
                        // skips; genuine later retry attempts may renew it.
                        previous_open_deadline = None;
                        continue;
                    }
                    Err(replacement_error)
                        if state.stop.stopped() || tokio::time::Instant::now() >= deadline =>
                    {
                        return Err(replacement_error);
                    }
                    Err(replacement_error) => {
                        return Err(last_upstream_failure.clone().unwrap_or_else(|| {
                            if matches!(replacement_error.code, "no_available_account" | "quota_reserved") {
                                error
                            } else {
                                replacement_error
                            }
                        }));
                    }
                }
            }
            return Err(last_upstream_failure.clone().unwrap_or(error));
        }
        if tokio::time::Instant::now() >= open_deadline {
            return Err(if tokio::time::Instant::now() >= deadline {
                total_timeout()
            } else {
                super::connection_error::timeout_with_request_bytes(
                    &prepared.route,
                    tracker.max_request_bytes(),
                )
            });
        }
        if let Some(upload) = tracker.large_upload.as_mut() {
            upload.start_send();
        }
        enum OpenError {
            Timeout,
            Transport(reqwest::Error),
            Local(ServiceError),
        }
        let mut opening = super::request_upload::Opening::new(open_deadline, deadline, policy.open_timeout);
        let progress_opening = super::request_upload::Opening::eligible(&request)
            || plain_request.as_ref().is_some_and(super::request_upload::Opening::eligible);
        let result = tokio::select! {
            biased;
            _ = stop.wait() => Err(stopping_error()),
            result = async {
                let mut next = request;
                let mut fallback = plain_request;
                let reasoning = super::diagnostics::ReasoningSnapshot::capture(&body);
                let mut first = true;
                loop {
                    let response = opening.run_if(progress_opening, async {
                        tracker.begin_attempt("http");
                        tracker.upstream_reasoning(reasoning);
                        // Metadata is not proof that a dispatched turn was unexecuted.
                        // Do not capture a replay body for guarded Responses calls.
                        if !tracker.delivery.as_ref().is_some_and(|d| d.protected) {
                            tracker.stream_recovery = super::stream_recovery::Candidate::capture(prepared, &body, &next, reasoning);
                        }
                        tracker.upstream_request_bytes(request_bytes);
                        if first {
                            tracker.capability_fallback(prepared.capability_fallback.clone());
                            tracker.payload_with("upstream_request", "http", next.headers(), || body.to_string());
                        }
                        tracker.upstream_headers(next.headers());
                        if first {
                            tracker.quota_request_started();
                        }
                        opening.execute(&client, next).await
                    }).await.map_err(|_| OpenError::Timeout)?.map_err(OpenError::Transport)?;
                    if let Some(d) = &mut tracker.delivery {
                        d.progress(opening.progress());
                        d.headers(response.status().as_u16());
                    }
                    if let Some(slot) = send_slot.take() {
                        slot.finish(response.status().is_success(), false);
                    }
                    let Some(plain) = fallback.take().filter(|_| matches!(response.status().as_u16(), 400 | 415)) else {
                        return Ok(response);
                    };
                    if !tracker.network_recovery.is_large_request() {
                        tracker.network_recovery.recovered();
                        tracker.finish_connection_recovery(super::diagnostics::ConnectionRecoveryStopReason::Recovered);
                    }
                    // The error body can veto replay. It never occupies an upload slot.
                    let (response, safe) = opening.run_if(progress_opening,
                        super::http_compression::rejected_before_execution(response),
                    ).await.map_err(|_| OpenError::Local(ServiceError::new(504, "upstream_idle_timeout",
                        "Upstream compression rejection body did not complete before the deadline")))?
                        .map_err(OpenError::Local)?;
                    if !safe { return Ok(response); }
                    tracker.network_recovery.check().map_err(OpenError::Local)?;
                    if let Some(upload) = tracker.large_upload.as_mut() {
                        if let Some(d) = &mut tracker.delivery { d.enter(super::delivery::Stage::WireQueue); }
                        let (slot, waited) = match upload.reserve_send(&state.large_uploads, state.stop.clone(), deadline).await {
                            Ok(admission) => admission,
                            Err(err) if matches!(err.code, "large_upload_retry_busy" | "upstream_total_timeout") => return Ok(response),
                            Err(err) => return Err(OpenError::Local(err)),
                        };
                        opening.pause_for_queue(waited, deadline);
                        if let Some(d) = &mut tracker.delivery { d.enter(super::delivery::Stage::Routing); }
                        tracker.network_recovery.check().map_err(OpenError::Local)?;
                        if !waited.is_zero() && tracker.check_quota_before_send().is_err() {
                            return Ok(response);
                        }
                        send_slot = Some(slot);
                    }
                    tracker.attempt_result(response.status().as_u16(), false, Some("compressed_request_rejected"));
                    request_bytes = plain.body().and_then(reqwest::Body::as_bytes).map_or(0, <[u8]>::len);
                    next = plain;
                    first = false;
                }
            } => match result {
                Ok(response) => Ok(response),
                Err(OpenError::Local(error)) => return Err(error),
                Err(OpenError::Transport(error)) => {
                    connect_failed = error.is_connect() || error.is_builder();
                    recoverable_connect = transient_unsent_connect(&error);
                    if error.is_connect() && !error.is_builder() {
                        connect_failure = Some(super::diagnostics::ConnectFailureMetadata::from_reqwest(&error));
                    }
                    Err(super::connection_error::request_with_request_bytes(
                        &prepared.route,
                        &error,
                        tracker.max_request_bytes(),
                    ))
                },
                Err(OpenError::Timeout) if tokio::time::Instant::now() >= deadline => Err(total_timeout()),
                Err(OpenError::Timeout) => Err(super::connection_error::timeout_with_request_bytes(
                    &prepared.route,
                    tracker.max_request_bytes(),
                )),
            }
        };
        let mut response = match result {
            Ok(value) => value,
            Err(error) => {
                if let Some(d) = &mut tracker.delivery { d.progress(opening.progress()); }
                if let Some(slot) = send_slot.take() {
                    slot.finish(false, error.transport_failure_kind().is_some());
                }
                let mut discarded = false;
                if connect_failed {
                    // This candidate has no upstream outcome to retain, but its
                    // failed pool must not be reused by the next client request.
                    if error.transport_failure_kind().is_some() {
                        if let Some(identity) = prepared.route.transport_pool() {
                            state.host.invalidate_transport(identity);
                        }
                    }
                    // reqwest proves no HTTP request reached the account.
                    // Keep any earlier real failure, but omit this candidate.
                    discarded = if let Some(failure) = connect_failure.take() {
                        tracker.discard_unsent_attempt_with_diagnostic(failure)
                    } else {
                        tracker.discard_unsent_attempt()
                    };
                } else {
                    tracker.attempt_error(&error);
                }
                if state.stop.stopped() {
                    return Err(stopping_error());
                }
                if tokio::time::Instant::now() >= deadline {
                    return Err(total_timeout());
                }
                // A body read timeout, reset or EOF before response headers
                // is not proof that upstream never received the request.
                // Continue only after the typed connect path really rolled back
                // this dispatch. Explicit server rejections use their own logic.
                if !discarded && tracker.delivery.as_ref().is_some_and(|d| d.protected) {
                    return Err(error);
                }
                let unsent_recovery = recoverable_connect
                    && discarded
                    && !tracker.has_upstream_attempt()
                    && error.transport_failure_kind().is_some();
                if unsent_recovery {
                    tracker
                        .network_recovery
                        .observe_unsent_connect(&error, policy);
                } else {
                    tracker.network_recovery.observe(&error, policy);
                }
                tracker.network_recovery.check()?;
                if unsent_recovery {
                    recover_unsent_connect(
                        state,
                        prepared,
                        tracker,
                        &error,
                        deadline,
                        &mut local_fallback_sources,
                    )
                    .await?;
                    send_attempts = 0;
                    status_attempts = 0;
                    open_attempts = 1;
                    refreshed = false;
                    continue;
                }
                let official_connect_failed = prepared.route.chatgpt_plan && connect_failed;
                if official_connect_failed && local_fallback_sources.insert(prepared.route.account_id.clone()) {
                    tracker.release_route();
                    let failure = OfficialFallbackFailure { trigger_stage: "upstream", status: error.status,
                        code: "upstream_connect_failed".into(), message: Some(error.message.clone()), retry_after: None };
                    if official_local(state, prepared, tracker, failure).await? {
                        tracker.routed(&prepared.caller, &prepared.route, &prepared.request.model);
                        tracker.routing_identity(&prepared.request);
                        tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
                        tracker.prepared_metadata(&prepared);
                        send_attempts = 0; status_attempts = 0; open_attempts = 1; refreshed = false;
                        continue;
                    }
                }
                let stream_open_failed = streaming && error.code == "upstream_connect_timeout";
                if stream_open_failed && open_attempts < policy.stream_open_max_attempts.max(1) {
                    open_attempts += 1;
                    renew_transport_after_failure(state, prepared, tracker, &error).await?;
                    continue;
                }
                let can_retry_send = !connect_failed && !stream_open_failed;
                let try_alternate = !can_retry_send || send_attempts >= 1 || policy.send_retries == 0;
                if try_alternate
                    && (connect_failed || credential_limit_allows(policy, credential_attempts))
                    && can_switch_account(prepared)
                {
                    // A transport error does not identify a bad credential.
                    // The replacement path excludes it for this request only.
                    tracker.release_route();
                    if alternate(state, prepared, deadline).await.is_ok() {
                        if !connect_failed {
                            credential_attempts += 1;
                        }
                        send_attempts = 0;
                        status_attempts = 0;
                        open_attempts = 1;
                        refreshed = false;
                        tracker.routed(&prepared.caller, &prepared.route, &prepared.request.model);
                        tracker.routing_identity(&prepared.request);
                        tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
                        tracker.prepared_metadata(&prepared);
                        continue;
                    }
                }
                if can_retry_send && send_attempts < policy.send_retries {
                    send_attempts += 1;
                    let (backoff, maximum) = retry_delay(policy, send_attempts);
                    delay(state, backoff, maximum, deadline).await?;
                    renew_transport_after_failure(state, prepared, tracker, &error).await?;
                    continue;
                }
                if !round_attempted
                    && cooldown_round(state, prepared, tracker, policy, deadline, error.status)
                        .await?
                {
                    round_attempted = true;
                    credential_attempts = 0;
                    send_attempts = 0;
                    status_attempts = 0;
                    open_attempts = 1;
                    refreshed = false;
                    continue;
                }
                return Err(if connect_failed {
                    // A candidate that could not connect cannot replace a real
                    // rejection already received earlier in this request.
                    last_upstream_failure.clone().unwrap_or_else(|| {
                        // Keep the attempted proxy and local failure explanation;
                        // exhaustion is not evidence of invalid authorization.
                        let mut error = error;
                        error.status = 503;
                        error.code = "no_available_account";
                        error
                    })
                } else {
                    error
                });
            }
        };
        tracker.network_recovery.recovered();
        tracker.finish_connection_recovery(super::diagnostics::ConnectionRecoveryStopReason::Recovered);
        if response.status() == StatusCode::PAYLOAD_TOO_LARGE {
            tracker.upstream_http_version(response.version());
            tracker.upstream_response_headers(response.headers());
            if deepseek_summary {
                return Err(deepseek_compaction::too_large(request_bytes, false));
            }
            return Err(super::connection_error::payload_too_large(request_bytes as u64));
        }
        response = super::http_compression::decode_response(response)?;
        tracker.upstream_http_version(response.version());
        tracker.upstream_response_headers(response.headers());
        tracker.quota_headers(response.headers());
        let status = response.status();
        tracker.upstream_header_status = Some(status.as_u16());
        if protocol == WireApi::Responses && status == StatusCode::BAD_REQUEST {
            tracker.responses_history_rejection(prepared, &body, compact);
        }
        if status.is_success()
            && (!compact || policy.continuous_overload_retry)
            && (prepared.route.wire_api == WireApi::Responses || (chat && streaming))
        {
            let probe = async {
                if prepared.route.chatgpt_plan {
                    super::bootstrap::probe_official(state, response, policy, deadline,
                        prepared.capability_fallback_enabled).await
                } else if chat {
                    super::bootstrap::probe_chat(state, response, policy, deadline).await
                } else if prepared.image_route_request.is_some() {
                    super::bootstrap::probe_images(state, response, policy, deadline, true).await
                } else {
                    super::bootstrap::probe_provider(
                        state,
                        response,
                        policy,
                        deadline,
                        super::grok_errors::applies(&prepared.route),
                        prepared.capability_fallback_enabled,
                    )
                    .await
                }
            };
            response = match probe.await {
                Ok(response) => response,
                Err(error)
                    if stream_bootstrap_can_retry(tracker, policy) && matches!(
                        error.code,
                        "upstream_stream_error"
                            | "incomplete_upstream_stream"
                            | "upstream_timeout"
                            | "upstream_idle_timeout"
                    ) =>
                {
                    retry_stream_bootstrap(state, prepared, tracker, policy, deadline, &error).await?;
                    continue;
                }
                Err(error) => return Err(error),
            };
        }
        let response_status = response.status();
        let mut status = response_status;
        let mut credential_scope = false;
        let mut wait = retry_after_headers(response.headers());
        let mut failure_message = None;
        let mut model_unavailable = false;
        let mut request_scoped = false;
        let mut pinned_rate_limit = false;
        let mut execution_observed = false;
        let mut capability_rejection = false;
        let mut audio_rejection = false;
        let mut official_failure = None;
        let mut explicit_capacity = false;
        let mut confirmed_capacity = false;
        let mut model_capacity = false;
        let mut image_admission_rejected = false;
        let mut capacity_excluded = false;
        let mut exhausted = None;
        if !status.is_success() {
            let audio_phase = if response.extensions().get::<super::bootstrap::StreamRejection>().is_some() {
                "sse_bootstrap"
            } else if tracker.upstream_header_status.is_some_and(|code| (200..300).contains(&code)) {
                "http_body"
            } else {
                "http_error"
            };
            let inspected = inspect_status_error(
                state,
                response,
                policy,
                deadline,
                &prepared.route.model,
                super::grok_errors::applies(&prepared.route),
                prepared.route.chatgpt_plan,
                Some(request_bytes as u64),
            )
            .await
            .map_err(|error| {
                if deepseek_summary && error.status == 413 && error.code == super::upstream_errors::REQUEST_SCOPED {
                    deepseek_compaction::too_large(request_bytes, false)
                } else {
                    error
                }
            })?;
            if deepseek_responses && inspected.0.status() == StatusCode::BAD_REQUEST
                && inspected.2.as_deref().is_some_and(
                    super::responses_tool_history::deepseek_rejected_missing_reasoning,
                )
            {
                let error = ServiceError::new(
                    400,
                    "deepseek_reasoning_replay_required",
                    "DeepSeek rejected the replay because a previous tool turn is missing the required reasoning text.",
                );
                tracker.attempt_error(&error);
                tracker.capture_request_fault(true);
                return Err(error);
            }
            if let Some(event) = inspected.10.as_ref() {
                super::diagnostics::trace_audio_error(tracker, audio_phase, event, wait, None);
            }
            exhausted = inspected.10.as_ref().and_then(super::quota_exhaustion::code);
            // A pre-execution rate-limit rejection of an opaque continuation
            // may wait for its original owner. It cannot fan out to the pool.
            pinned_rate_limit = inspected.0.status().as_u16() == 429
                && prepared.source_body["previous_response_id"].is_string()
                && prepared.request.preferred_account_id.as_deref() == Some(prepared.route.account_id.as_str())
                && prepared.request.capability_fallback_from.is_none()
                && !can_switch_account(prepared)
                && inspected.10.as_ref().is_some_and(|value|
                    super::diagnostics::error_object(value)["code"] == "rate_limit_exceeded");
            explicit_capacity = inspected.10.as_ref().is_some_and(super::overload::event);
            confirmed_capacity = inspected.10.as_ref().is_some_and(confirmed_admission_rejection);
            model_capacity = inspected.10.as_ref().is_some_and(super::transient_rate_limit::applies);
            image_admission_rejected = prepared.image_route_request.is_some()
                && inspected.10.as_ref().and_then(super::bootstrap::image_admission_status).is_some();
            model_capacity |= image_admission_rejected;
            capacity_excluded = !image_admission_rejected
                && inspected.10.as_ref().is_some_and(super::overload::excluded);
            // A field repair can immediately re-enter a full upload queue.
            // Retain the latest real upstream error before any retry branch.
            wait = retry_after_headers(inspected.0.headers()).max(inspected.3);
            let code = inspected.8.as_deref().unwrap_or("upstream_http_error");
            let message = inspected.2.clone().unwrap_or_else(|| "Upstream rejected the request".into());
            last_upstream_failure = Some(ServiceError::new(inspected.0.status().as_u16(), "upstream_http_error", message.clone())
                .with_error_details(serde_json::json!({"code":code,"message":message}))
                .with_credential_scope(inspected.1)
                .with_retry_after(wait));
            let has_execution = inspected.9 || prepared.image_route_request.is_some()
                && inspected.10.as_ref().is_some_and(super::bootstrap::image_execution_observed);
            if has_execution {
                if let Some(d) = &mut tracker.delivery {
                    d.execution_observed = true;
                }
            }
            if !(has_execution && tracker.delivery.as_ref().is_some_and(|d| d.protected))
                && match prepared.route.wire_api {
                WireApi::Responses => !prepared.route.chatgpt_plan,
                WireApi::Chat => !prepared.route.chatgpt,
                WireApi::Anthropic => false,
            } && inspected.10.as_ref().is_some_and(|error| {
                tracker.field_compat.rejected_for(
                    prepared,
                    &body,
                    inspected.0.status().as_u16(),
                    error,
                )
            }) {
                tracker.field_compat.commit_reasoning(prepared);
                tracker.attempt_result(400, false, Some(tracker.field_compat.reason()));
                continue;
            }
            response = inspected.0;
            status = response.status();
            credential_scope = inspected.1;
            tracker.capture_response_error(inspected.2.as_deref(), credential_scope);
            failure_message = inspected.2;
            model_unavailable = !compact && inspected.4;
            request_scoped = inspected.5;
            capability_rejection = inspected.6;
            audio_rejection = inspected.10.as_ref().is_some_and(|error| {
                super::request_compat::audio_rejection(prepared, status.as_u16(), error)
            });
            official_failure = inspected.7;
            execution_observed = has_execution;
            tracker.capture_request_fault(request_scoped);
            tracker.attempt_result(status.as_u16(), false, Some(if audio_rejection {
                "upstream_audio_unsupported"
            } else {
                inspected.8.as_deref().unwrap_or("upstream_http_error")
            }));
        }
        // A provider device refusal is terminal for this request. Preserve its
        // error and let the final report record the original request timestamp;
        // do not refresh tokens, rotate accounts or replay the conversation.
        if prepared.route.chatgpt && failure_message.as_deref()
            .is_some_and(crate::modules::codex_device_restrictions::explicit_message) {
            return Ok(response);
        }
        tracker.set_retry_after(wait);
        if let Some(code) = exhausted {
            super::quota_exhaustion::record(state, tracker, &prepared.route, code, status.as_u16(), wait, deadline).await?;
        }
        if tracker.delivery.as_ref().is_some_and(|d| d.protected)
            && (execution_observed || (matches!(status.as_u16(), 408 | 500..=599)
                && !confirmed_capacity && !image_admission_rejected && exhausted.is_none()))
        {
            // Generic gateway errors and textual capacity hints do not prove
            // non-execution. Return the original response, including Retry-After.
            return Ok(response);
        }
        if !status.is_success() {
            tracker.capture_transient_rate_limit(image_admission_rejected
                || last_upstream_failure.as_ref().is_some_and(|error| error.transient_rate_limit));
        }
        if tracker.delivery.as_ref().is_some_and(|d| d.protected)
            && respect_throttle(status.as_u16(), wait, exhausted.is_some(), model_capacity)
            && !(pinned_rate_limit && !request_scoped && !round_attempted
                && !prepared.route.chatgpt_plan && wait.is_none_or(|delay| delay.is_zero()))
        {
            if !prepared.route.chatgpt_plan && !request_scoped {
                note_failed(state, tracker, prepared, status.as_u16(), wait, credential_scope,
                    failure_message.as_deref(), model_capacity, deadline).await?;
            }
            return Ok(response);
        }
        let official_fallback_considered =
            prepared.route.chatgpt_plan && official_failure.is_some();
        let official_auth_failure = prepared.route.chatgpt_plan
            && official_failure.as_ref().is_some_and(|failure| {
                super::official_fallback::reason(failure) == Some("authorization_failed")
            });
        let model_capacity = model_capacity
            && exhausted.is_none()
            && !capacity_excluded
            && !model_unavailable
            && !official_auth_failure;
        let overload = !image_admission_rejected && !request_scoped
            && exhausted.is_none()
            && !model_unavailable
            && !official_auth_failure
            && !capacity_excluded
            && (matches!(status.as_u16(), 502 | 503 | 504)
                || explicit_capacity
                    && (policy.continuous_overload_retry
                        || !last_upstream_failure.as_ref().is_some_and(|error| error.transient_rate_limit)));
        if overload || model_capacity {
            tracker.observe_overload();
        }
        let mut pending_official_failure: Option<(Route, OfficialFallbackFailure)> = None;
        if let Some(failure) = official_failure.as_mut().filter(|_| prepared.route.chatgpt_plan) {
            failure.retry_after = wait;
            if exhausted.is_none() {
                // Capacity recovery needs to be able to reacquire the same account.
                if overload {
                    let mut route = prepared.route.clone();
                    route.permit = None;
                    pending_official_failure = Some((route, failure.clone()));
                } else {
                    observe_official_failure_now(state, &prepared.route, failure).await?;
                }
            }
        }
        if execution_observed && (prepared.image_route_request.is_some() || !overload || model_capacity) {
            return Ok(response);
        }
        if official_fallback_considered
            && local_fallback_sources.insert(prepared.route.account_id.clone())
        {
            let mut failure = official_failure.expect("checked above");
            failure.retry_after = wait;
            tracker.release_route();
            if official_local(state, prepared, tracker, failure).await? {
                if let Some((failed_official_route, failure)) = pending_official_failure.take() {
                    observe_official_failure_now(state, &failed_official_route, &failure).await?;
                }
                drop(response);
                tracker.routed(&prepared.caller, &prepared.route, &prepared.request.model);
                tracker.routing_identity(&prepared.request);
                tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
                tracker.prepared_metadata(&prepared);
                send_attempts = 0; status_attempts = 0; open_attempts = 1; refreshed = false;
                continue;
            }
        }
        if audio_rejection && !execution_observed {
            state.host.note_astra_audio_rejection(&prepared.caller, &prepared.route);
            if !credential_limit_allows(policy, credential_attempts)
                || prepared.request.excluded_account_ids.len() >= super::capabilities::MAX_REPLACEMENTS
            {
                return Ok(response);
            }
            tracker.release_route();
            if mapping::retry_audio(state, prepared).await? {
                drop(response);
                credential_attempts += 1;
                tracker.routed(&prepared.caller, &prepared.route, &prepared.request.model);
                tracker.routing_identity(&prepared.request);
                tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
                tracker.prepared_metadata(&prepared);
                continue;
            }
            return Ok(response);
        }
        if capability_rejection
            && prepared.capability_fallback_enabled
            && !prepared.request.required_capabilities.is_empty()
        {
            if mapping::retry_capability(state, prepared).await? {
                drop(response);
                tracker.routed(&prepared.caller, &prepared.route, &prepared.request.model);
                tracker.routing_identity(&prepared.request);
                tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
                tracker.prepared_metadata(&prepared);
                continue;
            }
        }
        // Preserve the original response before refresh, retry or cooldown can
        // penalize an account for a malformed caller request.
        if request_scoped {
            return Ok(response);
        }
        if status == StatusCode::UNAUTHORIZED
            && exhausted.is_none()
            && !image_admission_rejected
            && !refreshed
            && !model_unavailable
            && can_refresh_credentials(prepared)
        {
            tracker.release_route();
            let mut stop = state.stop.clone();
            let refresh = tokio::select! {
                _ = stop.wait() => return Err(stopping_error()),
                result = deadline::timeout_at(deadline, mapping::refresh(state, prepared)) => result.map_err(|_| total_timeout())?,
            };
            refreshed = true;
            match refresh {
                Ok(()) => {
                    drop(response);
                    tracker.routed(&prepared.caller, &prepared.route, &prepared.request.model);
                    tracker.routing_identity(&prepared.request);
                    tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
                    tracker.prepared_metadata(&prepared);
                    continue;
                }
                Err(error)
                    if state.stop.stopped()
                        || tokio::time::Instant::now() >= deadline
                        || matches!(error.code, "refresh_owner_changed" | "official_fallback_authorization_changed") =>
                {
                    return Err(error)
                }
                // Keep the original upstream failure and continue through the
                // normal owner/replay fences before considering another account.
                Err(_) => {}
            }
        }
        let retryable = exhausted.is_some()
            || image_admission_rejected
            || model_unavailable
            || official_auth_failure
            || matches!(status.as_u16(), 401 | 402 | 403 | 408 | 429 | 500 | 502 | 503 | 504);
        if status.as_u16() == 503 || overload || model_capacity {
            tracing::info!(target: "codex_api",
                retry_after_ms_hint = super::overload::diagnostics::http_hint_ms(response.headers()),
                "[NativeAPI][recovery] request_id={} transport=http response_status={} effective_status={} switch_allowed={} rebuild_available={} credential_attempts={} credential_limit={} status_attempts={} status_limit={}",
                tracker.diagnostic_request_id(), response_status.as_u16(), status.as_u16(), can_switch_account(prepared), prepared.rebuild_plan.is_some(),
                credential_attempts, policy.credential_retries, status_attempts, policy.status_retries);
        }
        // Status failures have an independent budget from transport send errors.
        // Authentication refresh is separate; invalid credentials, throttling and
        // forbidden responses are never blindly retried on the same account.
        if matches!(status.as_u16(), 408 | 500 | 502 | 503 | 504)
            && !image_admission_rejected
            && !official_fallback_considered
            && !capacity_excluded
            && exhausted.is_none()
            && !(policy.continuous_overload_retry && overload)
            && !model_unavailable
            && status_attempts < policy.status_retries
        {
            drop(response);
            status_attempts += 1;
            let backoff = policy
                .status_retry_base_delay
                .saturating_mul(1u32 << u32::from(status_attempts.saturating_sub(1).min(8)));
            delay(
                state,
                wait.unwrap_or(backoff),
                policy.status_retry_max_delay,
                deadline,
            )
            .await?;
            continue;
        }
        let failed_route = overload.then(|| {
            let mut route = prepared.route.clone();
            route.permit = None;
            route
        });
        let mut failure_recorded = exhausted.is_some();
        if retryable
            && (model_capacity
                || ((!overload || tracker.overload.retries == 0)
                    && (failure_recorded || credential_limit_allows(policy, credential_attempts))))
            && can_switch_account(prepared)
        {
            if !overload && !failure_recorded { note_failed(state, tracker,
                prepared,
                if model_unavailable {
                    404
                } else {
                    status.as_u16()
                },
                wait,
                credential_scope,
                failure_message.as_deref(),
                image_admission_rejected || last_upstream_failure.as_ref().is_some_and(|error| error.transient_rate_limit),
                deadline,
            )
            .await?;
            failure_recorded = true; }
            tracker.release_route();
            match alternate(state, prepared, deadline).await {
                Ok(()) => {
                    if let Some((failed_official_route, failure)) = pending_official_failure.take() {
                        observe_official_failure_now(state, &failed_official_route, &failure).await?;
                    }
                    if let Some(route) = &failed_route {
                        if !compact_availability_neutral(prepared, 503, credential_scope, failure_message.as_deref()) {
                            note_failed_route(state, tracker,route,503,wait,credential_scope,failure_message.as_deref(),deadline).await?;
                        }
                    }
                    drop(response);
                    credential_attempts += 1;
                    send_attempts = 0;
                    status_attempts = 0;
                    open_attempts = 1;
                    refreshed = false;
                    tracker.routed(&prepared.caller, &prepared.route, &prepared.request.model);
                    tracker.routing_identity(&prepared.request);
                    tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
                    tracker.prepared_metadata(&prepared);
                    continue;
                }
                Err(error) if state.stop.stopped() || tokio::time::Instant::now() >= deadline => {
                    tracing::info!(
                        target: "codex_api",
                        "[NativeAPI][recovery] request_id={} status={} early_exit_reason={}",
                        tracker.diagnostic_request_id(),
                        status.as_u16(),
                        if state.stop.stopped() { "service_stopping" } else { "deadline_expired" }
                    );
                    return Err(error);
                }
                // Preserve the real upstream status if the alternate pool is exhausted.
                Err(error) => {
                    tracing::info!(target: "codex_api", "[NativeAPI][recovery] request_id={} result=alternate_unavailable code={} status={}", tracker.diagnostic_request_id(), error.code, error.status);
                }
            }
        }
        if let Some(route) = &failed_route {
            if let Some(recovery) = super::overload::retry(state,prepared,tracker,wait,deadline,policy).await? {
                if recovery == super::overload::RetryRoute::Alternate {
                    if let Some((failed_official_route, failure)) = pending_official_failure.take() {
                        observe_official_failure_now(state, &failed_official_route, &failure).await?;
                    }
                }
                drop(response);
                if policy.continuous_overload_retry {
                    credential_attempts = usize::from(recovery == super::overload::RetryRoute::Alternate);
                }
                if recovery == super::overload::RetryRoute::Alternate {
                    send_attempts = 0;
                    status_attempts = 0;
                    open_attempts = 1;
                    refreshed = false;
                }
                continue;
            }
            if let Some((failed_official_route, failure)) = pending_official_failure.take() {
                observe_official_failure_now(state, &failed_official_route, &failure).await?;
            }
            if !compact_availability_neutral(prepared, 503, credential_scope, failure_message.as_deref()) {
                note_failed_route(state, tracker,route,503,wait,credential_scope,failure_message.as_deref(),deadline).await?;
            }
            return Ok(response);
        }
        // A model capacity rejection can exhaust the pool in this round.
        // Keep the tried accounts excluded for the rest of the request.
        if !model_capacity && exhausted.is_none() && retryable
            && !round_attempted
            && !compact_availability_neutral(
                prepared,
                status.as_u16(),
                credential_scope,
                failure_message.as_deref(),
            )
        {
            if !failure_recorded {
                note_failed(state, tracker,
                    prepared,
                    if model_unavailable {
                        404
                    } else {
                        status.as_u16()
                    },
                    wait,
                    credential_scope,
                    failure_message.as_deref(),
                    last_upstream_failure.as_ref().is_some_and(|error| error.transient_rate_limit),
                    deadline,
                )
                .await?;
            }
            if cooldown_round(state, prepared, tracker, policy, deadline, status.as_u16()).await? {
                drop(response);
                round_attempted = true;
                credential_attempts = 0;
                send_attempts = 0;
                status_attempts = 0;
                open_attempts = 1;
                refreshed = false;
                continue;
            }
        }
        if let Some((failed_official_route, failure)) = pending_official_failure.take() {
            observe_official_failure_now(state, &failed_official_route, &failure).await?;
        }
        if status.as_u16() == 503 {
            let reason = if exhausted.is_some() {
                "quota_exhausted"
            } else if round_attempted {
                "cooldown_round_already_attempted"
            } else {
                "not_overload_event"
            };
            tracing::info!(
                target: "codex_api",
                "[NativeAPI][recovery] request_id={} status={} early_exit_reason={}",
                tracker.diagnostic_request_id(),
                status.as_u16(),
                reason
            );
        }
        return Ok(response);
    }
}

pub(super) async fn retry_stream_bootstrap(
    state: &AppState,
    prepared: &mut Prepared,
    tracker: &mut RequestTracker,
    policy: &ExecutionPolicy,
    deadline: Deadline,
    error: &ServiceError,
) -> Result<(), ServiceError> {
    tracker.attempt_error(error);
    tracker.stream_bootstrap_retries += 1;
    let recovery = tracker.network_recovery.clone();
    recovery.observe(error, policy);
    recovery.check()?;
    let mut stop = state.stop.clone();
    tokio::select! {
        biased;
        _ = stop.wait() => Err(stopping_error()),
        _ = deadline::sleep_until(deadline) => Err(total_timeout()),
        _ = recovery.wait() => Err(recovery.error()),
        result = async {
            delay(state, policy.retry_base_delay, policy.retry_max_delay, deadline).await?;
            prepared.execution = prepared.execution.renew_open();
            renew_transport_after_failure(state, prepared, tracker, error).await?;
            Ok(())
        } => result,
    }
}

/// Called only after an existing retry fence/budget permits another attempt.
/// Do not turn transport recovery into an authorization refresh or a replay policy.
pub(super) async fn renew_transport_after_failure(
    state: &AppState,
    prepared: &mut Prepared,
    tracker: &mut RequestTracker,
    error: &ServiceError,
) -> Result<(), ServiceError> {
    if error.transport_failure_kind().is_none() {
        if !super::stream_recovery::recoverable_disconnect(error) {
            return Ok(());
        }
        // Typed transport failures have already retired the pool when recorded.
        if let Some(identity) = prepared.route.transport_pool() {
            state.host.invalidate_transport(identity);
        }
    }
    tracker.release_route();
    mapping::refresh_transport(state, prepared).await?;
    tracker.routed(&prepared.caller, &prepared.route, &prepared.request.model);
    tracker.routing_identity(&prepared.request);
    tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
    tracker.prepared_metadata(&prepared);
    Ok(())
}

pub(super) fn cooldown_round<'a>(
    state: &'a AppState,
    prepared: &'a mut Prepared,
    tracker: &'a mut RequestTracker,
    policy: &'a ExecutionPolicy,
    deadline: Deadline,
    status: u16,
) -> impl std::future::Future<Output = Result<bool, ServiceError>> + 'a {
    // Re-preparing a pinned continuation nests route selection inside the
    // active send poll. Allocate this state before the caller can embed it.
    Box::pin(cooldown_round_inner(state, prepared, tracker, policy, deadline, status))
}

async fn cooldown_round_inner(
    state: &AppState,
    prepared: &mut Prepared,
    tracker: &mut RequestTracker,
    policy: &ExecutionPolicy,
    deadline: Deadline,
    status: u16,
) -> Result<bool, ServiceError> {
    let cooldown_wait_limit = recoverable_cooldown_wait_limit(policy.retry_max_delay, status);
    let mut request = prepared.request.clone();
    request.excluded_account_ids.retain(|id| tracker.quota_exhausted_accounts.contains(id));
    if let Some(image_request) = &prepared.image_route_request {
        request.model = image_request
            .model
            .clone()
            .unwrap_or_else(|| prepared.route.model.clone());
        request.auxiliary = Some(
            if image_request.edit {
                "images.edits"
            } else {
                "images.generations"
            }
            .into(),
        );
    }
    let excluded = request.excluded_account_ids.clone();
    let wait_execution = prepared.execution.renew_open();
    let wait = wait_execution
        .run(super::execution::within(state, async {
            let mut stop = state.stop.clone();
            tokio::select! {
                _ = stop.wait() => Err(stopping_error()),
                result = deadline::timeout_at(
                    deadline,
                    state.host.retry_cooldown_wait(&prepared.caller, request, cooldown_wait_limit),
                ) => result.map_err(|_| total_timeout())?,
            }
        }))
        .await?;
    let Some(wait) = wait else {
        return Ok(false);
    };
    if wait > cooldown_wait_limit || tokio::time::Instant::now() + wait >= deadline {
        return Ok(false);
    }
    tracker.release_route();
    prepared.route.permit = None;
    delay(state, wait, cooldown_wait_limit, deadline).await?;
    let mut stop = state.stop.clone();
    tokio::select! {
        _ = stop.wait() => return Err(stopping_error()),
        result = deadline::timeout_at(deadline, mapping::retry_cooldown_round(state, prepared, excluded)) => result.map_err(|_| total_timeout())??,
    }
    tracker.routed(&prepared.caller, &prepared.route, &prepared.request.model);
    tracker.routing_identity(&prepared.request);
    tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
    tracker.prepared_metadata(&prepared);
    Ok(true)
}

// Host routes distinguish managed OAuth credentials from API keys through
// chatgpt; native xAI OAuth projections additionally carry their verified marker.
pub(super) fn can_refresh_credentials(prepared: &Prepared) -> bool {
    prepared.route.chatgpt
        || prepared.route.chatgpt_plan
        || prepared.route.headers.contains_key("x-xai-token-auth")
}

pub(super) fn can_switch_account(prepared: &Prepared) -> bool {
    if prepared.execution.selected_account().is_some() {
        return false;
    }
    // A capability replacement may only move again through the stricter
    // pre-execution capability gate, never ordinary network/status failover.
    if prepared.request.capability_fallback_from.is_some() {
        return false;
    }
    if let Some(plan) = prepared
        .rebuild_plan
        .as_ref()
        .filter(|_| prepared.raw_chat.is_none() && prepared.image_route_request.is_none())
    {
        if prepared.route.wire_api == WireApi::Responses
            || !super::capabilities::encrypted(&plan.body)
        {
            return true;
        }
    }
    prepared.request.preferred_account_id.is_none()
        && prepared
            .source_body
            .get("previous_response_id")
            .is_none_or(Value::is_null)
        && !prepared.source_headers.contains_key("x-codex-turn-state")
        && !has_opaque_content(&prepared.source_body)
}

/// Go's max-retry-credentials counts the initial credential; zero disables the
/// count cap, not failover. Each round still excludes all previously tried IDs.
pub(super) fn credential_limit_allows(policy: &ExecutionPolicy, replacements: usize) -> bool {
    policy.credential_retries == 0
        || replacements.saturating_add(1) < usize::from(policy.credential_retries)
}

fn has_opaque_content(value: &Value) -> bool {
    match value {
        Value::Object(value) => value.iter().any(|(key, value)| {
            (key == "encrypted_content" && !value.is_null()) || has_opaque_content(value)
        }),
        Value::Array(value) => value.iter().any(has_opaque_content),
        _ => false,
    }
}

fn retry_delay(policy: &ExecutionPolicy, attempt: u8) -> (Duration, Duration) {
    let mut base = policy.retry_base_delay;
    let mut maximum = policy.send_retry_max_delay;
    if base >= Duration::from_millis(200) {
        base = base.max(Duration::from_millis(500));
        maximum = maximum.max(Duration::from_secs(5));
    }
    let delay = base.saturating_mul(1u32 << u32::from(attempt.saturating_sub(1).min(8)));
    (delay, maximum)
}

async fn note_failed(
    state: &AppState, tracker: &mut RequestTracker,
    prepared: &Prepared,
    status: u16,
    wait: Option<Duration>,
    credential_scope: bool,
    message: Option<&str>,
    transient: bool,
    deadline: Deadline,
) -> Result<(), ServiceError> {
    if compact_availability_neutral(prepared, status, credential_scope, message) {
        return Ok(());
    }
    note_failed_classified(state, tracker, &prepared.route, status, wait, credential_scope, message, transient, deadline).await
}

pub(super) async fn note_failed_route(
    state: &AppState, tracker: &mut RequestTracker, route: &super::contract::Route, status: u16,
    wait: Option<Duration>, credential_scope: bool, message: Option<&str>, deadline: Deadline,
) -> Result<(), ServiceError> {
    note_failed_classified(state, tracker, route, status, wait, credential_scope, message, false, deadline).await
}

pub(super) async fn note_failed_classified(
    state: &AppState, tracker: &mut RequestTracker, route: &super::contract::Route, status: u16, wait: Option<Duration>,
    credential_scope: bool, message: Option<&str>, transient: bool, deadline: Deadline,
) -> Result<(), ServiceError> {
    let mut stop = state.stop.clone();
    let result = tokio::select! {
        _ = stop.wait() => Err(stopping_error()),
        result = deadline::timeout_at(deadline, async {
            if transient { state.host.route_transient_rate_limited(route, &route.model, wait).await; }
            else { state.host.route_failed_attempt(route, &route.model, status, wait, credential_scope, message).await; }
        }) => result.map_err(|_| total_timeout()),
    };
    if result.is_ok() { tracker.mark_failure_cooldown_recorded(&route.account_id); }
    result
}

fn compact_availability_neutral(
    prepared: &Prepared,
    status: u16,
    credential_scope: bool,
    message: Option<&str>,
) -> bool {
    (prepared.compact
        || (super::grok_errors::applies(&prepared.route)
            && super::grok_wire::compaction::triggered(&prepared.body)))
        && !matches!(status, 401 | 402 | 403 | 429)
        && !credential_scope
        && !message.is_some_and(|message| {
            super::diagnostics::is_cloudflare_challenge(message)
                || message.to_ascii_lowercase().contains("invalid_grant")
        })
}

pub(super) async fn inspect_status_error(
    state: &AppState,
    response: reqwest::Response,
    policy: &ExecutionPolicy,
    deadline: Deadline,
    model: &str,
    grok: bool,
    official: bool,
    request_bytes: Option<u64>,
) -> Result<
    (
        reqwest::Response,
        bool,
        Option<String>,
        Option<Duration>,
        bool,
        bool,
        bool,
        Option<OfficialFallbackFailure>,
        Option<String>,
        bool,
        Option<Value>,
    ),
    ServiceError,
> {
    let status = response.status();
    let version = response.version();
    let mut headers = response.headers().clone();
    let mut source = response.bytes_stream();
    let mut bytes = Vec::new();
    loop {
        let mut stop = state.stop.clone();
        let chunk = tokio::select! {
            _=stop.wait()=>return Err(stopping_error()),
            result=deadline::timeout_at(deadline.cap(tokio::time::Instant::now()+policy.idle_timeout),source.next())=>result.map_err(|_| ServiceError::new(status.as_u16(),"upstream_http_error","Upstream error response timed out"))?,
        };
        match chunk {
            Some(Ok(chunk)) => {
                if bytes.len().saturating_add(chunk.len()) > state.options.max_response_bytes {
                    return Err(ServiceError::new(
                        status.as_u16(),
                        "upstream_http_error",
                        "Upstream error response exceeds its size limit",
                    ));
                }
                bytes.extend_from_slice(&chunk);
            }
            Some(Err(error)) => {
                return Err(super::diagnostics::transport_failure(
                    status.as_u16(),
                    "upstream_http_error",
                    "Unable to read the upstream error response",
                    &error,
                ))
            }
            None => break,
        }
    }
    let mut value = serde_json::from_slice::<Value>(&bytes).ok();
    if let Some(request_bytes) = request_bytes {
        let oversized = match value.as_ref() {
            Some(value) => super::upstream_errors::payload_too_large(value),
            None => super::upstream_errors::payload_too_large(&Value::String(
                String::from_utf8_lossy(&bytes).into_owned(),
            )),
        };
        if oversized {
            return Err(super::connection_error::payload_too_large(request_bytes));
        }
    }
    let normalized_sharing_quota = official && value.as_mut()
        .is_some_and(super::official_fallback::normalize_sharing_quota_error);
    let (normalized_status, grok_wait) = if grok {
        super::grok_errors::classify(
            status.as_u16(),
            &value
                .clone()
                .unwrap_or_else(|| Value::String(String::from_utf8_lossy(&bytes).into_owned())),
        )
    } else {
        (if normalized_sharing_quota || value.as_ref().is_some_and(super::transient_rate_limit::applies) { 429 } else { status.as_u16() }, None)
    };
    let status = StatusCode::from_u16(normalized_status).unwrap_or(status);
    let (mut message, scope) = value
        .as_ref()
        .map(|value| super::diagnostics::upstream_error_metadata_status(status.as_u16(), value))
        .unwrap_or_default();
    let challenge = headers
        .get("cf-mitigated")
        .is_some_and(|v| v == "challenge")
        || super::diagnostics::is_cloudflare_challenge(&String::from_utf8_lossy(&bytes));
    if challenge {
        message = Some("cloudflare challenge".into());
    } else if value.is_none() {
        message = super::diagnostics::cloudflare_gateway_message(status, &headers).or(message);
    }
    let body_retry_after = value
        .as_ref()
        .and_then(super::events::retry_after_event)
        .max(grok_wait);
    let model_unavailable = match value.as_ref() {
        Some(value) => super::upstream_errors::model_unavailable(status.as_u16(), value, model),
        None => super::upstream_errors::model_unavailable(
            status.as_u16(),
            &Value::String(String::from_utf8_lossy(&bytes).into_owned()),
            model,
        ),
    };
    let capability_rejection = !challenge
        && value.as_ref().is_some_and(|value| {
            super::capabilities::pre_execution_rejection(status.as_u16(), value)
        });
    let code = value
        .as_ref()
        .and_then(super::quota_exhaustion::code)
        .map(str::to_owned)
        .or_else(|| value.as_ref().and_then(super::official_fallback::code))
        .or_else(|| {
            value
                .as_ref()
                .filter(|value| super::transient_rate_limit::applies(value))
                .map(|_| "turn_rate_limit_exceeded".to_owned())
        })
        .or_else(|| {
            value
                .as_ref()
                .filter(|value| super::overload::event(value))
                .map(|value| {
                    super::diagnostics::error_object(value)
                        .get("type")
                        .and_then(Value::as_str)
                        .filter(|kind| super::overload::capacity_code(kind))
                        .unwrap_or("model_at_capacity")
                        .to_owned()
                })
        });
    let execution_observed = value
        .as_ref()
        .is_some_and(super::bootstrap::http_execution_observed);
    let request_scoped = !challenge
        && value.as_ref().and_then(super::quota_exhaustion::code).is_none()
        && super::upstream_errors::request_fault(
            status.as_u16(),
            &value.clone().unwrap_or_else(|| Value::String(String::from_utf8_lossy(&bytes).into_owned())),
        );
    let failure = (!request_scoped || (capability_rejection && code.as_deref() == Some("subscription_sharing_unsupported_capability"))).then(|| OfficialFallbackFailure {
        trigger_stage: "upstream",
        status: status.as_u16(),
        code: if model_unavailable { "official_model_unavailable".into() } else { code.clone().unwrap_or_else(|| "upstream_http_error".into()) },
        message: message.clone(), retry_after: body_retry_after,
    }).filter(|failure| super::official_fallback::reason(failure).is_some());
    if let Some(value) = value.as_ref().filter(|_| normalized_sharing_quota) {
        bytes = value.to_string().into_bytes();
        headers.remove(header::CONTENT_LENGTH);
        headers.remove(header::CONTENT_ENCODING);
    }
    let mut rebuilt = axum::http::Response::new(bytes);
    *rebuilt.status_mut() = status;
    *rebuilt.version_mut() = version;
    *rebuilt.headers_mut() = headers;
    Ok((
        reqwest::Response::from(rebuilt),
        scope,
        message,
        body_retry_after,
        model_unavailable,
        request_scoped,
        capability_rejection,
        failure,
        code,
        execution_observed,
        value.filter(|_| !challenge),
    ))
}

async fn observe_official_failure_now(
    state: &AppState,
    route: &Route,
    failure: &OfficialFallbackFailure,
) -> Result<(), ServiceError> {
    let mut stop = state.stop.clone();
    tokio::select! {
        _ = stop.wait() => Err(stopping_error()),
        result = tokio::time::timeout(
            state.options.request_timeout,
            state.host.observe_official_failure(route, &route.model, failure),
        ) => result.map_err(|_| {
            ServiceError::new(
                504,
                "upstream_connect_timeout",
                "Upstream preparation exceeded the opening time limit",
            )
        }),
    }
}

async fn official_local(
    state: &AppState,
    prepared: &mut Prepared,
    _tracker: &mut RequestTracker,
    failure: OfficialFallbackFailure,
) -> Result<bool, ServiceError> {
    match mapping::retry_official_local(state, prepared, failure).await {
        Ok(selected) => Ok(selected),
        // A candidate that never reached its upstream is not a failed attempt.
        Err(error) if super::official_fallback::local_unavailable(&error) => Ok(false),
        Err(error) => Err(error),
    }
}

/// A published response.created carries control metadata, not execution proof.
/// Only a caller-maintained strict pre-business fence may invoke this recovery.
pub(super) async fn recover_before_output(
    state: &Arc<AppState>, prepared: &mut Prepared, tracker: &mut RequestTracker,
    event: &Value, status: u16, previous_wait: Option<Duration>,
    policy: &ExecutionPolicy, deadline: Deadline,
) -> Result<bool,ServiceError> {
    if !prepared.route.chatgpt_plan && prepared.raw_chat.is_none()
        && prepared.route.wire_api == WireApi::Responses && super::bootstrap::pre_execution(event)
    {
        let mut repaired =
            tracker.field_compat.rejected_for(prepared, &prepared.body, status, event);
        if !repaired
            && prepared.route.chatgpt
            && !super::grok_errors::applies(&prepared.route)
            && super::encrypted_reasoning::rejection(event).is_some()
        {
            // Upstream sees the post-sanitization wire body (including normalized item IDs).
            // Fall back to matching against that view when a late SSE/WS rejection names a normalized ID.
            let mut wire = prepared.body.clone();
            super::multi_agent_transport::sanitize_reasoning(prepared, &mut wire);
            super::codex_cpa_wire::sanitize_input_ids(&mut wire);
            tracker.field_compat.apply(&prepared.route, &mut wire);
            repaired = tracker.field_compat.rejected_for(prepared, &wire, status, event);
        }
        if repaired {
            tracker.field_compat.commit_reasoning(prepared);
            tracker.attempt_result(status, false, Some(tracker.field_compat.reason()));
            prepared.execution = prepared.execution.renew_open();
            return Ok(true);
        }
    }
    let exhausted = super::quota_exhaustion::code(event);
    let image_request = prepared.image_route_request.is_some();
    let image_admission_rejected = image_request && super::bootstrap::image_admission_status(event).is_some();
    let event_overload = !image_admission_rejected && super::overload::event(event);
    let model_capacity = image_admission_rejected || (exhausted.is_none()
        && !super::overload::excluded(event)
        && super::transient_rate_limit::applies(event));
    let recoverable_capacity = event_overload || model_capacity;
    let execution_observed = !super::bootstrap::pre_execution(event)
        || image_request && super::bootstrap::image_execution_observed(event);
    // An indeterminate failure can arrive as an SSE event over HTTP 200.
    // Do not use generic transport labels (or error text) as replay proof.
    if tracker.delivery.as_ref().is_some_and(|d| d.protected)
        && matches!(status, 408 | 500..=599)
        && exhausted.is_none() && !image_admission_rejected && !confirmed_admission_rejection(event)
    {
        return Ok(false);
    }
    if (prepared.route.chatgpt_plan && exhausted.is_none() && !recoverable_capacity)
        || (!recoverable_capacity && (prepared.raw_chat.is_some() || prepared.route.wire_api != WireApi::Responses))
        || execution_observed
        || super::upstream_errors::request_fault(status,event) {
        let reason = if prepared.route.chatgpt_plan && exhausted.is_none() && !recoverable_capacity {
            "chatgpt_plan_pre_output_disabled"
        } else if prepared.raw_chat.is_some() || prepared.route.wire_api != WireApi::Responses {
            "unsupported_structured_retry"
        } else if execution_observed {
            "execution_observed"
        } else {
            "request_fault"
        };
        tracing::info!(
            target: "codex_api",
            "[NativeAPI][recovery] request_id={} status={} early_exit_reason={}",
            tracker.diagnostic_request_id(),
            status,
            reason
        );
        return Ok(false);
    }
    let error=super::output_error::event_failure(event,status);
    let wait=previous_wait.max(super::events::retry_after_event(event)).max(error.retry_after);
    tracker.capture_upstream_error(status,event);
    tracker.attempt_result(status,false,Some(error.code));
    tracker.set_retry_after(wait);
    let (message,scope)=super::diagnostics::upstream_error_metadata_status(status,event);
    if tracker.delivery.as_ref().is_some_and(|d| d.protected)
        && respect_throttle(status, wait, exhausted.is_some(), model_capacity)
    {
        if !prepared.route.chatgpt_plan {
            note_failed(state, tracker, prepared, status, wait, scope,
                message.as_deref(), model_capacity, deadline).await?;
        }
        return Ok(false);
    }
    let overload = (policy.continuous_overload_retry || !error.transient_rate_limit)
        && event_overload;
    let mut failed_route = prepared.route.clone();
    failed_route.permit = None;
    let pending_official_failure =
        (prepared.route.chatgpt_plan && exhausted.is_none()).then(|| OfficialFallbackFailure {
            trigger_stage: "upstream",
            status,
            code: super::official_fallback::code(event).unwrap_or_else(|| error.code.to_owned()),
            message: message.clone(),
            retry_after: wait,
        });
    if let Some(failure) = pending_official_failure
        .as_ref()
        .filter(|failure| super::official_fallback::reason(failure).is_some())
    {
        tracker.release_route();
        if official_local(state, prepared, tracker, failure.clone()).await? {
            observe_official_failure_now(state, &failed_route, failure).await?;
            tracker.routed(&prepared.caller, &prepared.route, &prepared.request.model);
            tracker.routing_identity(&prepared.request);
            tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
            tracker.prepared_metadata(prepared);
            return Ok(true);
        }
    }
    // Do not impose the generic 60-second failure cooldown before the short
    // same-account capacity fallback has had a chance to reacquire its permit.
    if let Some(code) = exhausted {
        super::quota_exhaustion::record(state, tracker, &prepared.route, code, status, wait, deadline).await?;
    } else if !overload && !prepared.route.chatgpt_plan {
        note_failed(state, tracker,prepared,status,wait,scope,message.as_deref(),image_admission_rejected || error.transient_rate_limit,deadline).await?;
    }
    let used = if policy.continuous_overload_retry && overload {
        prepared.request.excluded_account_ids.len() + 1
    } else {
        tracker.upstream_account_ids().len().max(1)
    };
    if can_switch_account(prepared)
        && (model_capacity
            || ((!overload || tracker.overload.retries == 0)
                && (exhausted.is_some()
                    || policy.credential_retries == 0
                    || used < usize::from(policy.credential_retries))))
    {
        tracker.release_route();
        match alternate(state,prepared,deadline).await {
            Ok(()) => {
                if let Some(failure) = &pending_official_failure {
                    observe_official_failure_now(state, &failed_route, failure).await?;
                } else if overload && !compact_availability_neutral(prepared, 503, scope, message.as_deref()) {
                    note_failed_route(state, tracker,&failed_route,503,wait,scope,message.as_deref(),deadline).await?;
                }
                tracker.routed(&prepared.caller,&prepared.route,&prepared.request.model);
                tracker.routing_identity(&prepared.request);
                tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
                tracker.prepared_metadata(prepared);
                return Ok(true);
            }
            Err(error) if state.stop.stopped() || tokio::time::Instant::now() >= deadline => {
                tracing::info!(
                    target: "codex_api",
                    "[NativeAPI][recovery] request_id={} status={} early_exit_reason={}",
                    tracker.diagnostic_request_id(),
                    status,
                    if state.stop.stopped() { "service_stopping" } else { "deadline_expired" }
                );
                return Err(error);
            }
            Err(error) => {
                tracing::info!(target: "codex_api", "[NativeAPI][recovery] request_id={} result=alternate_unavailable code={} status={}", tracker.diagnostic_request_id(), error.code, error.status)
            }
        }
    } else {
        tracing::info!(target: "codex_api", "[NativeAPI][recovery] request_id={} result=blocked switch_allowed={} accounts_used={} credential_limit={}", tracker.diagnostic_request_id(), can_switch_account(prepared), used, policy.credential_retries);
    }
    if overload {
        if let Some(recovery) = super::overload::retry(state,prepared,tracker,wait,deadline,policy).await? {
            if recovery == super::overload::RetryRoute::Alternate {
                if let Some(failure) = &pending_official_failure {
                    observe_official_failure_now(state, &failed_route, failure).await?;
                }
            }
            return Ok(true);
        }
        if let Some(failure) = &pending_official_failure {
            observe_official_failure_now(state, &failed_route, failure).await?;
        } else if !compact_availability_neutral(prepared, 503, scope, message.as_deref()) {
            note_failed_route(state, tracker,&failed_route,503,wait,scope,message.as_deref(),deadline).await?;
        }
    } else {
        if let Some(failure) = &pending_official_failure {
            observe_official_failure_now(state, &failed_route, failure).await?;
        }
        let reason = if !policy.continuous_overload_retry && error.transient_rate_limit && event_overload {
            "transient_rate_limit_not_continuous"
        } else {
            "not_overload_event"
        };
        tracing::info!(
            target: "codex_api",
            "[NativeAPI][recovery] request_id={} status={} early_exit_reason={}",
            tracker.diagnostic_request_id(),
            status,
            reason
        );
    }
    Ok(false)
}

pub(super) fn remaining_credential_policy(
    prepared:&Prepared, tracker:&RequestTracker, policy:&ExecutionPolicy,
) -> ExecutionPolicy {
    let mut remaining=policy.clone();
    if policy.credential_retries!=0 && !tracker.overload.continuous() {
        let accounts = tracker.upstream_account_ids();
        let used = accounts.len().saturating_sub(usize::from(accounts.contains(&prepared.route.account_id)));
        remaining.credential_retries=usize::from(policy.credential_retries).saturating_sub(used).max(1).min(u16::MAX as usize) as u16;
    }
    remaining
}

/// Construct the allocation synchronously so this branch's large route
/// preparation futures are never embedded in the main retry state machine.
fn recover_unsent_connect<'a>(
    state: &'a Arc<AppState>,
    prepared: &'a mut Prepared,
    tracker: &'a mut RequestTracker,
    error: &'a ServiceError,
    deadline: Deadline,
    local_fallback_sources: &'a mut std::collections::HashSet<String>,
) -> impl std::future::Future<Output = Result<(), ServiceError>> + 'a {
    Box::pin(async move {
        // Release every route lease before waiting, including the Prepared
        // copy. A refreshed route must acquire its own lease.
        tracker.release_route();
        prepared.route.permit = None;
        let wait = tracker.network_recovery.connect_backoff();
        delay(state, wait, Duration::from_secs(5), deadline).await?;
        tracker.network_recovery.check()?;
        if prepared.route.chatgpt_plan
            && local_fallback_sources.insert(prepared.route.account_id.clone())
        {
            let failure = OfficialFallbackFailure {
                trigger_stage: "upstream",
                status: error.status,
                code: "upstream_connect_failed".into(),
                message: Some(error.message.clone()),
                retry_after: None,
            };
            if official_local(state, prepared, tracker, failure).await? {
                tracker.routed(&prepared.caller, &prepared.route, &prepared.request.model);
                tracker.routing_identity(&prepared.request);
                tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
                tracker.prepared_metadata(prepared);
                return Ok(());
            }
        }
        let mut replaced = false;
        if can_switch_account(prepared) {
            match alternate(state, prepared, deadline).await {
                Ok(()) => replaced = true,
                // Only an exhausted candidate set permits staying with this
                // owner. Never swallow ACL, stop or owner errors.
                Err(error) if error.code == "no_available_account" => {}
                Err(error) => return Err(error),
            }
        }
        if replaced {
            tracker.routed(&prepared.caller, &prepared.route, &prepared.request.model);
            tracker.routing_identity(&prepared.request);
            tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
            tracker.prepared_metadata(prepared);
        } else {
            renew_transport_after_failure(state, prepared, tracker, error).await?;
        }
        Ok(())
    })
}

async fn alternate(
    state: &AppState,
    prepared: &mut Prepared,
    deadline: Deadline,
) -> Result<(), ServiceError> {
    let mut stop = state.stop.clone();
    tokio::select! {
        _ = stop.wait() => Err(stopping_error()),
        result = deadline::timeout_at(deadline, mapping::retry_other_account(state, prepared)) => result.map_err(|_| total_timeout())?,
    }
}

/// reqwest's broad is_connect also includes failed proxy authentication and
/// certificate validation. Require typed transient IO/timeout evidence rather
/// than interpreting their human-readable messages as a recoverable outage.
pub(super) fn transient_unsent_connect(source: &reqwest::Error) -> bool {
    use std::error::Error;
    if !source.is_connect() || source.is_builder() {
        return false;
    }
    let mut transient = source.is_timeout();
    let mut current: Option<&(dyn Error + 'static)> = Some(source);
    for _ in 0..32 {
        let Some(error) = current else {
            break;
        };
        if error.downcast_ref::<rustls::Error>().is_some()
            || error.downcast_ref::<native_tls::Error>().is_some()
        {
            return false;
        }
        if let Some(io) = error.downcast_ref::<std::io::Error>() {
            transient |= matches!(
                io.kind(),
                std::io::ErrorKind::ConnectionRefused
                    | std::io::ErrorKind::ConnectionReset
                    | std::io::ErrorKind::ConnectionAborted
                    | std::io::ErrorKind::NotConnected
                    | std::io::ErrorKind::BrokenPipe
                    | std::io::ErrorKind::TimedOut
            );
            current = io
                .get_ref()
                .map(|inner| inner as &(dyn Error + 'static))
                .or_else(|| error.source());
        } else {
            current = error.source();
        }
    }
    transient
}

pub(super) async fn delay(
    state: &AppState,
    value: Duration,
    maximum: Duration,
    deadline: Deadline,
) -> Result<(), ServiceError> {
    let mut stop = state.stop.clone();
    tokio::select! {
        _ = stop.wait() => Err(stopping_error()),
        _ = deadline::sleep_until(deadline.cap(tokio::time::Instant::now() + value.min(maximum))) => {
            if tokio::time::Instant::now() >= deadline { Err(total_timeout()) } else { Ok(()) }
        },
    }
}

#[cfg(test)]
#[path = "cooldown_retry_tests.rs"]
mod cooldown_tests;

#[cfg(test)]
#[test]
fn provider_search_chat_adapter_roundtrips_client_tool_calls() {
    let mut body = serde_json::json!({
        "model":"gpt-6.3-astra",
        "input":[{"role":"user","content":"test search"}],
        "tools":[{"type":"tool_search","execution":"client"}]
    });
    let mut context = super::chatgpt_plan_tools::prepare(&mut body).unwrap();
    let chat = super::chat_upstream::responses_to_chat(&body).unwrap();
    let tool = &chat["tools"][0];
    assert_eq!(tool["type"], "function");
    let reply = serde_json::json!({"id":"chatcmpl-test", "choices":[{"index":0,"finish_reason":"tool_calls",
        "message":{"role":"assistant","tool_calls":[{"id":"call_test","type":"function",
        "function":{"name":tool["function"]["name"], "arguments":"{\"query\":\"weather\"}"}}]}}]});
    let response = super::chat_upstream::chat_to_response_with_context(
        &reply,
        "gpt-6.3-astra",
        &super::chat_upstream::ToolContext::from_responses(&body),
    )
    .unwrap();
    let restored = super::chatgpt_plan_tools::restore_event(&mut context, response).unwrap();
    let call = &restored[0]["output"][0];
    assert_eq!(call["type"], "tool_search_call");
    assert_eq!(call["execution"], "client");
    assert_eq!(call["arguments"]["query"], "weather");
}

#[cfg(test)]
#[test]
fn flash_responses_search_roundtrips_and_promotes_discovered_tools() {
    use serde_json::json;
    let mut body = json!({"tools":[
        {"type":"tool_search","execution":"client","description":"Find fruit"},
        {"type":"image_generation"}
    ],"tool_choice":{"type":"tool_search"}});
    let mut context = prepare_fallback_search(&mut body, true)
        .unwrap()
        .unwrap();
    let tool = &body["tools"][0];
    assert_eq!(tool["type"], "function");
    assert_eq!(tool["description"], "Find fruit");
    assert_eq!(body["tool_choice"]["name"], tool["name"]);
    assert_eq!(body["tools"][1]["type"], "image_generation");

    let reply = json!({"output":[{"type":"function_call","name":tool["name"],
        "id":"fc_test","call_id":"call_test","arguments":r#"{"query":"fruit"}"#}]});
    let restored = super::chatgpt_plan_tools::restore_event(&mut context, reply).unwrap();
    let call = &restored[0]["output"][0];
    assert_eq!(call["type"], "tool_search_call");
    assert_eq!(call["execution"], "client");
    assert_eq!(call["arguments"]["query"], "fruit");

    let mut next = json!({"input":[call,{"type":"tool_search_output","call_id":"call_test",
        "tools":[{"type":"function","name":"pick_fruit","defer_loading":true}]}]});
    prepare_fallback_search(&mut next, true)
        .unwrap()
        .unwrap();
    assert_eq!(next["input"][0]["type"], "function_call");
    assert_eq!(next["input"][1]["type"], "function_call_output");
    assert_eq!(next["input"][1]["call_id"], call["call_id"]);
    assert_eq!(next["tools"][0]["name"], "pick_fruit");
    assert!(next["tools"][0].get("defer_loading").is_none());
}

#[cfg(test)]
#[test]
fn responses_search_fallback_respects_route_and_execution() {
    for (allow, execution) in [(false, "client"), (true, "server")] {
        let mut body = serde_json::json!({"tools":[{"type":"tool_search","execution":execution}]});
        assert!(prepare_fallback_search(&mut body, allow).unwrap().is_none());
        assert_eq!(body["tools"], serde_json::json!([]));
    }
}
