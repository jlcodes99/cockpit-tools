//! Connects host account selection to protocol identity isolation.
use axum::http::HeaderMap;
use serde_json::Value;

use super::{
    contract::{Caller, ImageRoute, ImageRouteRequest, Route, RouteRequest, ServiceError},
    identity::{Binding, RequestIdentity},
    server::{outbound_headers, AppState},
};

#[path = "mapping_capability.rs"]
mod capability;
pub(super) use capability::retry as retry_capability;
pub(super) use capability::retry_audio;
#[path = "mapping_official_fallback.rs"]
mod official_fallback;
pub(super) use official_fallback::retry as retry_official_local;
#[path = "mapping_continuation.rs"]
mod continuation;
pub(super) use continuation::recover as recover_previous;

#[derive(Clone)]
pub(super) struct Prepared {
    pub compaction_tools: Option<super::compaction_tools_cache::Injection>,
    pub reasoning_ceiling_proof: Option<crate::models::codex_local_access::CodexReasoningLevel>,
    pub execution: super::execution::Execution,
    pub route: Route,
    pub headers: HeaderMap,
    pub body: Value,
    pub binding: Binding,
    pub caller: Caller,
    pub request: RouteRequest,
    pub source_body: Value,
    pub source_headers: HeaderMap,
    pub image_route_request: Option<ImageRouteRequest>,
    pub compact: bool,
    pub grok_context: Option<super::grok_wire::Context>,
    pub plan_tools_context: Option<super::chatgpt_plan_tools::Context>,
    pub multi_agent_policy: super::contract::MultiAgentPolicy,
    pub multi_agent_context: super::multi_agent_compat::Context,
    pub raw_chat: Option<super::native_chat::RawChat>,
    pub rebuild_plan: Option<super::identity::rebuild::Plan>,
    pub rebuild_applied: bool,
    pub bridge_body: Option<Value>,
    pub capability_fallback_enabled: bool,
    pub capability_fallback: Option<super::diagnostics::CapabilityFallbackTrace>,
    pub transport_pinned: bool,
    pub continuation_recovered: bool,
    pub preflight_attempts: Vec<super::diagnostics::DiagnosticAttempt>,
}

impl Prepared {
    pub(super) fn replay_body(&self) -> &Value {
        self.rebuild_plan
            .as_ref()
            .filter(|_| self.rebuild_applied)
            .map_or(
                self.bridge_body.as_ref().unwrap_or(&self.source_body),
                |plan| &plan.body,
            )
    }
    fn replay_headers(&self) -> &HeaderMap {
        self.rebuild_plan
            .as_ref()
            .filter(|_| self.rebuild_applied)
            .map_or(&self.source_headers, |plan| &plan.headers)
    }
}

fn json_byte_len(value: &Value) -> usize {
    struct Counter(usize);
    impl std::io::Write for Counter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0 = self.0.saturating_add(buf.len());
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut counter = Counter(0);
    serde_json::to_writer(&mut counter, value).expect("count JSON bytes");
    counter.0
}

pub(super) async fn prepare(
    state: &AppState,
    caller: &Caller,
    incoming: &HeaderMap,
    body: Value,
    preferred: Option<&str>,
) -> Result<Prepared, ServiceError> {
    prepare_excluding(
        state,
        caller,
        incoming,
        body,
        preferred,
        None,
        None,
        false,
        false,
    )
    .await
}

pub(super) async fn prepare_websocket(
    state: &AppState,
    caller: &Caller,
    incoming: &HeaderMap,
    body: Value,
) -> Result<Prepared, ServiceError> {
    prepare_websocket_preferred(state, caller, incoming, body, None).await
}

pub(super) async fn prepare_websocket_preferred(
    state: &AppState,
    caller: &Caller,
    incoming: &HeaderMap,
    body: Value,
    preferred: Option<&str>,
) -> Result<Prepared, ServiceError> {
    // A WebSocket can outlive a key rotation. Revalidate its original credential,
    // not only the stored caller ID, before starting every new inference turn.
    if state.authorize(incoming).await?.id != caller.id {
        return Err(ServiceError::new(
            401,
            "invalid_api_key",
            "WebSocket credential is no longer valid",
        ));
    }
    prepare_excluding(
        state,
        caller,
        incoming,
        body,
        preferred,
        None,
        None,
        false,
        true,
    )
    .await
}

pub(super) async fn prepare_compact(
    state: &AppState,
    caller: &Caller,
    incoming: &HeaderMap,
    body: Value,
    preferred: Option<&str>,
) -> Result<Prepared, ServiceError> {
    prepare_excluding(
        state,
        caller,
        incoming,
        body,
        preferred,
        None,
        None,
        true,
        false,
    )
    .await
}

async fn prepare_excluding(
    state: &AppState,
    caller: &Caller,
    incoming: &HeaderMap,
    body: Value,
    preferred: Option<&str>,
    retry_exclusions: Option<Vec<String>>,
    capability_fallback_from: Option<String>,
    compact: bool,
    websocket: bool,
) -> Result<Prepared, ServiceError> {
    prepare_excluding_with_egresses(
        state,
        caller,
        incoming,
        body,
        preferred,
        retry_exclusions,
        capability_fallback_from,
        compact,
        websocket,
        &[],
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn prepare_excluding_with_egresses(
    state: &AppState,
    caller: &Caller,
    incoming: &HeaderMap,
    body: Value,
    preferred: Option<&str>,
    retry_exclusions: Option<Vec<String>>,
    capability_fallback_from: Option<String>,
    compact: bool,
    websocket: bool,
    skip_egresses: &[ProxyEgress],
) -> Result<Prepared, ServiceError> {
    let execution = super::execution::current_or_new(state).await?;
    execution
        .run(super::execution::prepare(
            state,
            async {
                let expanded = if !compact && preferred.is_none() && execution.policy.account_switch_rebuild {
                    expand_partial_history(state, caller, incoming, &body).await?
                } else { None };
                let original = expanded.as_ref().map(|_| body.clone());
                let mut prepared = prepare_excluding_inner(
                    state, caller, incoming, expanded.as_ref().map(|partial|partial.body.clone()).unwrap_or(body), preferred,
                    retry_exclusions, capability_fallback_from, compact, websocket,
                    expanded.as_ref().map(|partial| partial.account_id.as_str()),
                    skip_egresses,
                ).await?;
                if let Some(original) = original {
                    prepared.source_body = original;
                    if !prepared.rebuild_applied { prepared.bridge_body = expanded.map(|partial|partial.body); }
                }
                Ok(prepared)
            },
        ))
        .await
}

pub(super) async fn expand_partial_history(
    state: &AppState,
    caller: &Caller,
    headers: &HeaderMap,
    body: &Value,
) -> Result<Option<super::identity::PartialHistory>, ServiceError> {
    if body.get("previous_response_id").and_then(Value::as_str).is_none() { return Ok(None); }
    let identity = state.identity.clone();
    let caller = caller.id.clone();
    let headers = headers.clone();
    let body = body.clone();
    let limit = state.options.max_body_bytes;
    super::blocking::run_prepared(state, move || identity.expand_partial_history(&caller, &headers, &body, limit)).await
}

pub(super) fn choice_unavailable() -> ServiceError {
    let message = crate::modules::i18n::translate(
        &crate::modules::config::get_user_config().language,
        "common.codexUsage.choiceUnavailable",
        &[],
    );
    ServiceError::new(409, "thread_account_unavailable", message).with_upstream_not_sent(true)
}

fn choice_requires_history() -> ServiceError {
    let message = crate::modules::i18n::translate(
        &crate::modules::config::get_user_config().language,
        "common.codexUsage.choiceHistory",
        &[],
    );
    ServiceError::new(409, "thread_account_history_required", message).with_upstream_not_sent(true)
}

#[allow(clippy::too_many_arguments)]
async fn prepare_excluding_inner(
    state: &AppState,
    caller: &Caller,
    incoming: &HeaderMap,
    mut body: Value,
    preferred: Option<&str>,
    retry_exclusions: Option<Vec<String>>,
    capability_fallback_from: Option<String>,
    compact: bool,
    websocket: bool,
    partial_owner: Option<&str>,
    skip_egresses: &[ProxyEgress],
) -> Result<Prepared, ServiceError> {
    body = super::request_compat::ingress(body)?;
    apply_request_image_policy(incoming, &mut body);
    let model = body
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|model| !model.is_empty())
        .ok_or_else(|| ServiceError::new(400, "model_required", "A model is required"))?
        .to_string();
    let (prepared_body, boundary_tools_prepared) = super::multi_agent_transport::ingress(state, caller, incoming, body, &model).await?;
    body = prepared_body;
    let execution = super::execution::current_or_new(state).await?;
    let requested_rebuild = execution.policy.account_switch_rebuild;
    let mut context =
        inspect_mode(state, caller, incoming, &body, requested_rebuild || compact).await?;
    if let Some(owner) = partial_owner { context.prefer_partial_owner(owner)?; }
    // A preferred owner supplied by the partial-HTTP continuation path is a
    // transport constraint, not a replaceable affinity hint.
    // A standalone compact request needs a replay plan only when history
    // pins it to an account that may not serve the requested model.
    let enabled = requested_rebuild
        && preferred.is_none()
        && (!compact || context.state_account_id.is_some());
    let (context_next, rebuild_plan, body) = if enabled {
        let identity = state.identity.clone();
        let headers_copy = incoming.clone();
        let max_body_bytes = state.options.max_body_bytes;
        super::blocking::run_prepared(state, move || {
            let mut plan =
                identity.configure_rebuild(&mut context, &headers_copy, &body, enabled)?;
            if plan.is_none() {
                // Account selection must know a complete cached continuation
                // is available even before the selected HTTP transport applies
                // its defaults. The actual send is validated again after routing.
                plan = identity.preview_rebuild_with_checkpoint_parameters(
                    &context,
                    &headers_copy,
                    &body,
                )?;
            }
            let plan = plan.filter(|plan| {
                max_body_bytes == usize::MAX || json_byte_len(&plan.body) <= max_body_bytes
            });
            if !compact && plan.is_none() {
                identity.protect_unrebuildable(&mut context)?;
            }
            Ok::<_, ServiceError>((context, plan, body))
        })
        .await?
    } else {
        (context, None, body)
    };
    let mut context = context_next;
    let choice = super::identity::thread_choice::resolve(state, caller, context.thread_choice.take()).await?;
    let selected_account = execution.bind_thread_choice(choice);
    if preferred.is_some_and(|account| {
        context
            .state_account_id
            .as_deref()
            .is_some_and(|owner| owner != account)
    }) {
        return Err(ServiceError::new(
            409,
            "continuation_owner_mismatch",
            "The continuation belongs to a different account; reconnect with full input",
        ));
    }
    // A new cooldown round can also have an empty exclusion list, but it has
    // already sent an upstream request. Never treat it as first selection.
    let initial_selection = retry_exclusions.is_none() && partial_owner.is_none();
    let excluded_account_ids = retry_exclusions.unwrap_or_default();
    // A selection only chooses the destination. It never transfers the
    // original owner's opaque continuation or an interrupted tool turn.
    if let Some(account) = selected_account {
        if preferred.is_some_and(|owner| owner != account)
            || partial_owner.is_some_and(|owner| owner != account)
        {
            return Err(choice_requires_history());
        }
        if context.state_account_id.as_deref().is_some_and(|owner| owner != account) {
            if let Some(plan) = rebuild_plan {
                return prepare_rebuilt(
                    state, caller, incoming, &body, plan, excluded_account_ids,
                    capability_fallback_from, websocket, compact,
                ).await;
            }
            if !context.replay_without_owner()
                || !body["input"].as_array().is_some_and(|items| {
                    !items.is_empty() && super::responses_custom_results::replayable(items)
                })
            {
                return Err(choice_requires_history());
            }
        }
    }
    let mut request = RouteRequest {
        model,
        session_id: context.session_id.clone(),
        thread_id: context.thread_id.clone(),
        parent_thread_id: context.parent_thread_id.clone(),
        preferred_account_id: selected_account.map(str::to_owned)
            .or_else(|| context.state_account_id.clone())
            .or_else(|| preferred.map(str::to_string)),
        soft_preferred_account_id: None,
        target_account_id: target_account(incoming),
        force_refresh: false,
        image_generation_requested: image_generation_requested(&body),
        image_input: image_input(&body),
        excluded_account_ids,
        requires_permit: true,
        required_capabilities: super::capabilities::collect(&body, compact),
        capability_fallback_from,
        auxiliary: websocket.then(|| "responses.websocket".to_owned()),
    };
    let allow_local_reselect = !compact
        && preferred.is_none()
        && request.preferred_account_id.is_none()
        && request.target_account_id.is_none()
        && request.capability_fallback_from.is_none()
        && local_quota_replay_is_portable(incoming, &body);
    let selected = if selected_account.is_none() && !compact && rebuild_plan.is_some() && request.preferred_account_id.is_some() {
        super::execution::within(state, state.host.route_for_rebuild(caller, request.clone())).await
    } else {
        route_skipping_local_rejections_and_egresses(state, caller, &mut request, allow_local_reselect, initial_selection, skip_egresses).await
    };
    let selected = match selected {
        Ok(selected) => selected,
        Err(error) if selected_account.is_some() => return Err(error),
        Err(error)
            if (error.account_binding_unavailable()
                || (!compact && matches!(
                    error.code,
                    "account_cooling" | "account_binding_unavailable" | "no_available_account"
                )))
                && rebuild_plan.is_some()
                && request.preferred_account_id.is_some() =>
        {
            let mut excluded = request.excluded_account_ids.clone();
            excluded.push(request.preferred_account_id.clone().unwrap());
            return prepare_rebuilt(
                state,
                caller,
                incoming,
                &body,
                rebuild_plan.unwrap(),
                excluded,
                request.capability_fallback_from.clone(),
                websocket,
                compact,
            )
            .await;
        }
        Err(error)
            if !websocket
                && error.account_binding_unavailable()
                && rebuild_plan.is_none()
                && preferred.is_none()
                && request.preferred_account_id.is_some()
                && context.state_account_id.as_deref()
                    == request.preferred_account_id.as_deref()
                && context.replay_without_owner()
                && body
                    .get("input")
                    .and_then(Value::as_array)
                    .is_some_and(|items| {
                        !items.is_empty()
                            && super::responses_custom_results::replayable(items)
                    }) =>
        {
            // The durable binding is advisory when the complete conversation is
            // already inline: replayable encrypted content, detached turn and
            // parent anchors carry no owner transfer. Re-route without the pin
            // so a model served by another account cannot strand the thread
            // with 409 account_binding_unavailable; the selected account
            // republishes affinity and accepted history on success.
            request.preferred_account_id = None;
            route_skipping_local_rejections(state, caller, &mut request, allow_local_reselect, false).await?
        }
        Err(error)
            if !compact
                && error.code == "quota_reserved"
                && error.upstream_not_sent
                && error.local_rejected_account_id.is_some()
                && rebuild_plan.as_ref().is_some_and(|plan| {
                    local_quota_references_are_clean(&plan.headers, &plan.body, true)
                })
                && !allow_local_reselect
                && preferred.is_none()
                && request.target_account_id.is_none()
                && request.capability_fallback_from.is_none() =>
        {
            let mut excluded = request.excluded_account_ids.clone();
            for account in [
                request.preferred_account_id.as_ref(),
                error.local_rejected_account_id.as_ref(),
            ]
            .into_iter()
            .flatten()
            {
                if !excluded.contains(account) {
                    excluded.push(account.clone());
                }
            }
            let rejected_account = error.local_rejected_account_id.as_deref().unwrap_or_default();
            let transport = if websocket { "websocket" } else { "http" };
            let excluded_count = excluded.len();
            let replacement = prepare_rebuilt(
                state,
                caller,
                incoming,
                &body,
                rebuild_plan.unwrap(),
                excluded,
                request.capability_fallback_from.clone(),
                websocket,
                false,
            )
            .await;
            return match replacement {
                Ok(next) => {
                    tracing::info!(
                        target: "codex_api",
                        transport,
                        reason = error.code,
                        from_account_tag = %routing_log_tag(rejected_account),
                        had_preference = request.preferred_account_id.is_some(),
                        to_account_tag = %routing_log_tag(&next.route.account_id),
                        excluded_count,
                        "[NativeAPI][mapping] quota_reserved_rebuilt=succeeded"
                    );
                    Ok(next)
                }
                Err(replacement_error)
                    if matches!(replacement_error.code, "no_available_account" | "quota_reserved") =>
                {
                    tracing::info!(
                        target: "codex_api",
                        transport,
                        reason = error.code,
                        from_account_tag = %routing_log_tag(rejected_account),
                        had_preference = request.preferred_account_id.is_some(),
                        replacement_code = replacement_error.code,
                        replacement_status = replacement_error.status,
                        excluded_count,
                        "[NativeAPI][mapping] quota_reserved_rebuilt=fallback_original"
                    );
                    Err(error)
                }
                Err(replacement_error) => {
                    tracing::warn!(
                        target: "codex_api",
                        transport,
                        reason = error.code,
                        from_account_tag = %routing_log_tag(rejected_account),
                        had_preference = request.preferred_account_id.is_some(),
                        replacement_code = replacement_error.code,
                        replacement_status = replacement_error.status,
                        excluded_count,
                        "[NativeAPI][mapping] quota_reserved_rebuilt=failed"
                    );
                    Err(replacement_error)
                }
            };
        }
        Err(error)
            if !websocket
                && !compact
                && body["previous_response_id"].is_string()
                && context.state_account_id.is_some()
                && error.status == 409
                && matches!(error.code, "account_binding_unavailable" | "account_not_allowed")
                && super::output_error::is_codex_client(incoming) =>
        {
            return Err(ServiceError::new(
                400,
                error.code,
                "This conversation is bound to its original account. Restore access to that account and retry, or start a new conversation.",
            )
            .with_error_details(serde_json::json!({"retryable": false})));
        }
        Err(error)
            if websocket
                && requested_rebuild
                && rebuild_plan.is_none()
                && partial_owner.is_none()
                && request.target_account_id.is_none()
                && request.capability_fallback_from.is_none()
                && error
                    .owner_quota
                    .as_ref()
                    .is_some_and(|quota| quota.backup_available)
                && body["previous_response_id"]
                    .as_str()
                    .is_some_and(|id| !id.trim().is_empty())
                && body["generate"] != false
                && body["background"] != true
                && body["conversation"].is_null()
                && body["conversation_id"].is_null()
                && !incoming.contains_key("conversation_id")
                && super::output_error::is_codex_client(incoming) =>
        {
            // Codex can resend complete input when the response anchor is unavailable.
            // Retain owner-quota evidence so an open socket can try its validated
            // checkpoint before asking the client to resend.
            let message = crate::modules::i18n::translate(
                &crate::modules::config::get_user_config().language,
                "common.codexUsage.ownerQuotaResendInput",
                &[],
            );
            let mut retry = ServiceError::new(
                400,
                "previous_response_not_found",
                message,
            )
            .with_upstream_not_sent(true);
            retry.owner_quota = error.owner_quota;
            return Err(retry);
        }
        Err(error) => return Err(error),
    };
    // DeepSeek's Responses API is stateless. Reuse the verified HTTP checkpoint
    // for an explicit continuation while leaving complete inputs on their usual path.
    let official_deepseek_continuation = body["previous_response_id"]
        .as_str()
        .is_some_and(|id| !id.trim().is_empty())
        && crate::modules::codex_account::is_official_deepseek_base_url(&selected.base_url);
    // Chat upstreams are stateless and bridged to HTTP even for WebSocket clients.
    // Expand validated durable checkpoints for both HTTP and reconnecting WebSocket turns.
    let chat_continuation = selected.wire_api == super::contract::WireApi::Chat
        && body["previous_response_id"]
            .as_str()
            .is_some_and(|id| !id.trim().is_empty());
    if !compact
        && (chat_continuation
            || ((!websocket || selected.chatgpt_plan)
                && ((selected.chatgpt && !selected.headers.contains_key("x-xai-token-auth"))
                    || selected.chatgpt_plan
                    || super::grok_errors::applies(&selected)
                    || official_deepseek_continuation)
                && selected.wire_api == super::contract::WireApi::Responses
                && (body
                    .get("previous_response_id")
                    .is_some_and(Value::is_string)
                    || body.get("input").is_some_and(Value::is_string))))
    {
        let identity = state.identity.clone();
        let original_body = body;
        let original_headers = incoming.clone();
        let source_body = original_body.clone();
        let source_headers = original_headers.clone();
        let max_body_bytes = state.options.max_body_bytes;
        let expanded_previous = original_body
            .get("previous_response_id")
            .is_some_and(Value::is_string);
        let (context, normalized_body, plan) = super::blocking::run_prepared(state, move || {
            let mut normalized = original_body.clone();
            identity.normalize_http_input(&mut context, &original_headers, &mut normalized)?;
            let plan = if expanded_previous {
                Some(identity.expand_http_previous(&mut context, &original_headers, &normalized, &original_body)?)
            } else {
                identity.configure_rebuild(&mut context, &original_headers, &normalized, enabled)?
            };
            if max_body_bytes != usize::MAX && json_byte_len(plan.as_ref().map_or(&normalized, |plan| &plan.body)) > max_body_bytes {
                return Err(ServiceError::new(413, "continuation_history_too_large",
                    "Expanded conversation exceeds the request size limit; existing history was preserved"));
            }
            Ok::<_, ServiceError>((context, normalized, plan))
        }).await?;
        let headers = plan.as_ref().map_or(incoming, |plan| &plan.headers);
        let body = plan
            .as_ref()
            .map_or(normalized_body, |plan| plan.body.clone());
        let mut prepared = finalize(
            state,
            caller,
            headers,
            body,
            context,
            selected,
            request,
            None,
            false,
            preferred.is_some(),
            boundary_tools_prepared,
        )
        .await?;
        prepared.source_body = source_body;
        prepared.source_headers = source_headers;
        if prepared.rebuild_plan.is_none() {
            prepared.rebuild_plan = plan;
        }
        prepared.rebuild_applied |= expanded_previous;
        return Ok(prepared);
    }
    let mut prepared = finalize(
        state,
        caller,
        incoming,
        body,
        context,
        selected,
        request,
        None,
        compact,
        preferred.is_some(),
        boundary_tools_prepared,
    )
    .await?;
    if !compact
        && (prepared.route.wire_api == super::contract::WireApi::Responses
            || rebuild_plan
                .as_ref()
                .is_some_and(|plan| !super::capabilities::encrypted(&plan.body)))
        && prepared.rebuild_plan.is_none()
    {
        prepared.rebuild_plan = rebuild_plan;
    }
    Ok(prepared)
}

pub(super) fn apply_request_image_policy(headers: &HeaderMap, body: &mut Value) {
    let mode = headers
        .get("x-agtools-disable-image-generation")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let all = matches!(mode.as_str(), "true" | "all" | "disabled");
    if !all
        && !matches!(mode.as_str(), "chat" | "images_only" | "images-only")
        && !headers.contains_key("x-openai-internal-codex-responses-lite")
    {
        return;
    }
    fn disabled(tool: &Value, all: bool) -> bool {
        tool["type"] == "image_generation"
            || (all
                && (tool.pointer("/function/name").and_then(Value::as_str) == Some("image_gen")
                    || tool["name"] == "image_gen"))
    }
    fn strip(body: &mut Value, all: bool) {
        if let Some(tools) = body.get_mut("tools").and_then(Value::as_array_mut) {
            tools.retain(|tool| !disabled(tool, all));
        }
        if body
            .get("tool_choice")
            .is_some_and(|tool| disabled(tool, all))
        {
            body.as_object_mut().map(|body| body.remove("tool_choice"));
        }
        if let Some(input) = body.get_mut("input").and_then(Value::as_array_mut) {
            for item in input
                .iter_mut()
                .filter(|item| item["type"] == "additional_tools")
            {
                strip(item, all);
            }
            input.retain(|item| {
                item["type"] != "additional_tools"
                    || item["tools"]
                        .as_array()
                        .is_none_or(|tools| !tools.is_empty())
            });
        }
    }
    strip(body, all);
}

pub(super) async fn prepare_selected(
    state: &AppState,
    caller: &Caller,
    incoming: &HeaderMap,
    body: Value,
    selected: ImageRoute,
    image_request: ImageRouteRequest,
) -> Result<Prepared, ServiceError> {
    let execution = super::execution::current_or_new(state).await?;
    execution
        .run(super::execution::prepare(
            state,
            prepare_selected_inner(state, caller, incoming, body, selected, image_request),
        ))
        .await
}

async fn prepare_selected_inner(
    state: &AppState,
    caller: &Caller,
    incoming: &HeaderMap,
    mut body: Value,
    selected: ImageRoute,
    image_request: ImageRouteRequest,
) -> Result<Prepared, ServiceError> {
    let mut context = inspect_mode(state, caller, incoming, &body, true).await?;
    if selected.route.chatgpt
        && !selected.route.headers.contains_key("x-xai-token-auth")
        && body.get("previous_response_id").is_some_and(Value::is_string)
    {
        // Forced image tools use the same OAuth HTTP transport. It cannot
        // resolve native response anchors without the complete local history.
        let identity = state.identity.clone();
        let headers = incoming.clone();
        (context, body) = super::blocking::run_prepared(state, move || {
            let plan = identity.expand_http_previous(&mut context, &headers, &body, &body)?;
            Ok::<_, ServiceError>((context, plan.body))
        }).await?;
    }
    if context
        .state_account_id
        .as_deref()
        .is_some_and(|id| id != selected.route.continuity_id())
    {
        return Err(ServiceError::new(
            409,
            "continuation_owner_mismatch",
            "The image continuation belongs to a different account",
        ));
    }
    let model = body["model"]
        .as_str()
        .ok_or_else(|| ServiceError::new(400, "model_required", "A model is required"))?
        .to_owned();
    let request = RouteRequest {
        model,
        session_id: context.session_id.clone(),
        thread_id: context.thread_id.clone(),
        parent_thread_id: context.parent_thread_id.clone(),
        preferred_account_id: context.state_account_id.clone(),
        soft_preferred_account_id: None,
        target_account_id: target_account(incoming),
        force_refresh: false,
        image_generation_requested: true,
        image_input: image_input(&body),
        excluded_account_ids: Vec::new(),
        requires_permit: true,
        required_capabilities: super::capabilities::collect(&body, false),
        capability_fallback_from: None,
        auxiliary: None,
    };
    // Image routing has already resolved and authorized the concrete tool model.
    // Apply it for OAuth Responses too, including every reselected retry route.
    if let Some(tools) = body.get_mut("tools").and_then(Value::as_array_mut) {
        for tool in tools {
            if tool.get("type").and_then(Value::as_str) == Some("image_generation") {
                tool["model"] = Value::String(selected.image_model.clone());
            }
        }
    }
    finalize(
        state,
        caller,
        incoming,
        body,
        context,
        selected.route,
        request,
        Some(image_request),
        false,
        true,
        false,
    )
    .await
}

async fn finalize(
    state: &AppState,
    caller: &Caller,
    incoming: &HeaderMap,
    mut body: Value,
    mut context: RequestIdentity,
    mut selected: Route,
    mut request: RouteRequest,
    image_route_request: Option<ImageRouteRequest>,
    compact: bool,
    transport_pinned: bool,
    boundary_tools_prepared: bool,
) -> Result<Prepared, ServiceError> {
    let execution = super::execution::current_or_new(state).await?;
    if execution.selected_account().is_some_and(|id| id != selected.account_id) {
        return Err(choice_unavailable());
    }
    let transport_pinned = transport_pinned || execution.selected_account().is_some();
    if request.excluded_account_ids.contains(&selected.account_id) {
        return Err(ServiceError::new(
            503,
            "no_available_account",
            "No untried account is available",
        ));
    }
    let logical_source = body.clone();
    let logical_headers = incoming.clone();
    let mut official_plan = None;
    if !selected.chatgpt_plan && selected.official_fallback_registration_id.is_some()
        && !official_fallback::same_owner(state, &context, &selected).await? {
        let (rebuilt, plan) = official_fallback::replay(state, caller, incoming, &body, context.clone(), None)
            .await?.ok_or_else(|| official_fallback::HistoryRecovery::Missing.error())?;
        context = rebuilt;
        body = plan.body.clone();
        request.preferred_account_id = None;
        request.soft_preferred_account_id = None;
        official_plan = Some(plan);
    }
    let mut force_capability_fallback = false;
    let preflight_attempts = Vec::new();
    if selected.chatgpt_plan && image_route_request.is_none()
        && request.auxiliary.as_deref().is_none_or(|operation| operation == "responses.websocket") {
        let mut official_body = body.clone();
        super::chatgpt_plan_wire::adapt_service_tier(&mut official_body);
        if let Err(error) = super::chatgpt_plan_wire::validate_before_transport(&official_body, compact, request.auxiliary.as_deref() == Some("responses.websocket")) {
            if error.code == "subscription_sharing_unsupported_capability" {
                let failure = super::contract::OfficialFallbackFailure {
                    trigger_stage: "preflight",
                    status: error.status, code: error.code.into(), message: Some(error.message.clone()), retry_after: error.retry_after,
                };
                match official_fallback::select(state, caller, incoming, &body,
                    context.clone(), &mut selected, request.clone(), None, failure.clone()).await {
                    Ok(Some(fallback)) => {
                        body = fallback.plan.body.clone();
                        context = fallback.context;
                        selected = fallback.route;
                        request = fallback.request;
                        official_plan = Some(fallback.plan);
                    }
                    Err(error) if super::official_fallback::local_unavailable(&error) => {
                        // Keep the original logical request and owner fence. The
                        // scoped selector may try another account. Neither this
                        // local candidate nor the official validation sent a
                        // request, so they are not failed upstream attempts.
                        force_capability_fallback = true;
                    }
                    Err(error) => return Err(error),
                    Ok(None) => {}
                }
            }
        }
    }
    let incoming = official_plan.as_ref().map_or(incoming, |plan| &plan.headers);
    let official_candidate = selected.chatgpt_plan || selected.official_fallback_registration_id.is_some();
    let selection = capability::select(
        state,
        caller,
        incoming,
        body,
        context,
        selected,
        request,
        transport_pinned || image_route_request.is_some(),
        force_capability_fallback,
        capability::Reason::Preflight,
    )
    .await.map_err(|error| {
        match (official_candidate, error.code) {
            (true, "capability_fallback_history_unsafe") => official_fallback::HistoryRecovery::Unverified.error(),
            (true, "capability_fallback_encryption_unsafe") => official_fallback::HistoryRecovery::Encrypted.error(),
            _ => error,
        }
    })?;
    let mut context = selection.context;
    let selected = selection.route;
    if let Some(prediction) = &context.prediction {
        prediction.check(state, &selected).await?;
    }
    let mapping_enabled = context.restrict_session_mapping(selected.uses_codex_session_mapping());
    let request = selection.request;
    let mut body = selection.body;
    let incoming = &selection.headers;
    let mut multi_agent_policy = super::execution::within(
        state,
        state.host.multi_agent_policy(caller, Some(&selected), &request.model),
    ).await?;
    multi_agent_policy.options.tools_prepared = boundary_tools_prepared;
    if selected.chatgpt_plan {
        super::chatgpt_plan_wire::adapt_service_tier(&mut body);
        super::chatgpt_plan_wire::validate_before_transport(
            &body,
            compact,
            request.auxiliary.as_deref() == Some("responses.websocket"),
        )?;
    }
    let source_body = logical_source;
    if compact || image_route_request.is_some() {
        // These Responses operations still carry the caller's complete history.
        // They do not create a generated-history checkpoint, but validated
        // portable blobs must survive identity rewriting unchanged.
        context.disable_checkpoints();
    }
    body["model"] = Value::String(selected.model.clone());
    apply_grok_thinking(&selected, &source_body, &mut body, false)?;
    body = super::execution::within(
        state,
        state.host.prepare_body(
            caller,
            &selected,
            incoming,
            body,
            image_route_request.is_some(),
            compact,
        ),
    )
    .await?;
    let source_headers = logical_headers;
    let mut headers = outbound_headers(incoming);
    if !mapping_enabled {
        for (name, marker) in super::websocket::ROUTING_HEADERS {
            if incoming.contains_key(marker) {
                headers.remove(name);
            }
        }
    }
    headers.extend(selected.headers.clone());
    super::server::forward_remote_scope_headers(incoming,&selected,&mut headers);
    if mapping_enabled
        && context.generated_session
        && selected.wire_api == super::contract::WireApi::Responses
        && !compact
        && image_route_request.is_none()
        && request.auxiliary.is_none()
        && source_body.get("store").and_then(Value::as_bool) == Some(false)
        && body["prompt_cache_key"].is_string()
        && local_quota_replay_is_portable(incoming, &source_body)
    {
        context.use_prompt_cache_session(&headers, &body)?;
    }
    let identity = state.identity.clone();
    let account_id = selected.continuity_id().to_owned();
    let owner_id = selected.owner_id.clone();
    let tool_scope = if !compact && !context.generated_session && image_route_request.is_none() {
        super::compaction_tools_cache::eligible_scope(caller, &selected, &request, &body)
    } else { None };
    let summary = tool_scope.is_some() && super::identity::is_summary_request(&source_headers, &source_body)?;
    let tools_cache = state.compaction_tools.clone();
    let max_bytes = state.options.max_body_bytes;
    let (mut body, headers, binding, compaction_tools) = super::blocking::run_prepared(state, move || {
        let binding =
            identity.rewrite(&context, &account_id, &owner_id, &mut headers, &mut body)?;
        let tools = tool_scope.and_then(|key| tools_cache.prepare(key, summary, &body, max_bytes));
        Ok::<_, ServiceError>((body, headers, binding, tools))
    })
    .await?;
    let mut headers = headers;
    super::account_installation::apply(&selected, &mut headers, &mut body)?;
    if selected.headers.contains_key("x-xai-token-auth")
        && !headers.contains_key("x-grok-conv-id")
    {
        if let Some(session) = headers
            .get("session-id")
            .or_else(|| headers.get("session_id"))
            .cloned()
        {
            headers.insert("x-grok-conv-id", session);
        }
    }
    body["model"] = Value::String(selected.model.clone());
    if selected.chatgpt_plan {
        super::chatgpt_plan_wire::adapt_service_tier(&mut body);
    } else {
        apply_route_service_tier(&mut body, &source_headers, selected.default_service_tier.as_ref());
    }
    Ok(Prepared {
        compaction_tools,
        reasoning_ceiling_proof: None,
        execution,
        route: selected,
        headers,
        body,
        binding,
        caller: caller.clone(),
        request,
        source_body,
        source_headers,
        image_route_request,
        compact,
        grok_context: None,
        plan_tools_context: None,
        multi_agent_policy,
        multi_agent_context: Default::default(),
        raw_chat: None,
        rebuild_applied: selection.plan.is_some() || official_plan.is_some(),
        rebuild_plan: selection.plan.or(official_plan),
        bridge_body: None,
        capability_fallback_enabled: selection.enabled,
        capability_fallback: selection.trace,
        transport_pinned,
        continuation_recovered: false,
        preflight_attempts,
    })
}

async fn route(
    state: &AppState,
    caller: &Caller,
    request: RouteRequest,
) -> Result<Route, ServiceError> {
    let result = super::execution::route(state, caller, request).await;
    if super::execution::has_thread_choice() {
        if let Err(error) = &result {
            if error.account_binding_unavailable() || matches!(error.code, "no_available_account" | "service_member_paused") {
                return Err(choice_unavailable());
            }
        }
    }
    result
}

fn routing_log_tag(account: &str) -> String {
    super::compat_http::cache_digest(["routing-log", account])[..12].to_owned()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ProxyEgress {
    Proxy {
        url: Option<String>,
        name: Option<String>,
    },
    Direct {
        origin: String,
    },
}

impl ProxyEgress {
    pub(super) fn from_route(route: &Route) -> Self {
        let url = route
            .proxy_url
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(normalize_proxy_url);
        let proxy_route = route.proxy_route.as_ref();
        let kind = proxy_route
            .and_then(|value| value.get("kind"))
            .and_then(Value::as_str)
            .map(str::trim);
        let name = proxy_route
            .filter(|_| kind == Some("proxy"))
            .and_then(|value| value.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        if url.is_some() || kind == Some("proxy") {
            return Self::Proxy { url, name };
        }
        let base_url = route
            .websocket_endpoint
            .as_ref()
            .map_or(route.base_url.as_str(), |endpoint| endpoint.base_url.as_str());
        Self::Direct {
            origin: normalize_origin(base_url),
        }
    }

    pub(super) fn matches(&self, route: &Route) -> bool {
        let other = Self::from_route(route);
        match (self, &other) {
            (
                Self::Proxy {
                    url: a_url,
                    name: a_name,
                },
                Self::Proxy {
                    url: b_url,
                    name: b_name,
                },
            ) => match (a_url, b_url) {
                (Some(a), Some(b)) if a == b => match (a_name, b_name) {
                    (Some(an), Some(bn)) => an == bn,
                    _ => true,
                },
                (Some(_), Some(_)) => false,
                _ => matches!((a_name, b_name), (Some(an), Some(bn)) if an == bn),
            },
            (Self::Direct { origin: a }, Self::Direct { origin: b }) => a == b,
            _ => false,
        }
    }
}

fn normalize_proxy_url(raw: &str) -> String {
    let Ok(url) = url::Url::parse(raw) else {
        return raw.to_owned();
    };
    let scheme = url.scheme().to_ascii_lowercase();
    let Some(host) = url.host_str() else {
        return raw.to_owned();
    };
    let host = host.to_ascii_lowercase();
    let userinfo = if !url.username().is_empty() || url.password().is_some() {
        match url.password() {
            Some(pass) => format!("{}:{}@", url.username(), pass),
            None => format!("{}@", url.username()),
        }
    } else {
        String::new()
    };
    match url.port_or_known_default() {
        Some(port) => format!("{scheme}://{userinfo}{host}:{port}"),
        None => format!("{scheme}://{userinfo}{host}"),
    }
}

fn normalize_origin(raw: &str) -> String {
    let Ok(url) = url::Url::parse(raw) else {
        return raw.trim().trim_end_matches('/').to_ascii_lowercase();
    };
    let scheme = url.scheme().to_ascii_lowercase();
    let Some(host) = url.host_str() else {
        return raw.trim().trim_end_matches('/').to_ascii_lowercase();
    };
    let host = host.to_ascii_lowercase();
    match url.port_or_known_default() {
        Some(port) => format!("{scheme}://{host}:{port}"),
        None => format!("{scheme}://{host}"),
    }
}

/// Exclude only a locally rejected, unsent candidate. Scope and authorization
/// are re-evaluated by the host for every selection, and each identity is tried
/// at most once within the same opening deadline.
#[cfg_attr(not(test), allow(dead_code))]
async fn route_skipping_local_rejections(
    state: &AppState,
    caller: &Caller,
    request: &mut RouteRequest,
    allow_reselect: bool,
    initial_selection: bool,
) -> Result<Route, ServiceError> {
    route_skipping_local_rejections_and_egresses(
        state,
        caller,
        request,
        allow_reselect,
        initial_selection,
        &[],
    )
    .await
}

async fn route_skipping_local_rejections_and_egresses(
    state: &AppState,
    caller: &Caller,
    request: &mut RouteRequest,
    allow_reselect: bool,
    initial_selection: bool,
    skip_egresses: &[ProxyEgress],
) -> Result<Route, ServiceError> {
    let mut first_local_error: Option<ServiceError> = None;
    loop {
        match route(state, caller, request.clone()).await {
            Ok(selected) => {
                if skip_egresses.iter().any(|failed| failed.matches(&selected)) {
                    let account_id = selected.account_id.clone();
                    drop(selected);
                    if account_id.is_empty() || request.excluded_account_ids.contains(&account_id) {
                        return Err(first_local_error.unwrap_or_else(|| {
                            ServiceError::new(
                                503,
                                "no_available_account",
                                "No alternate proxy egress is available",
                            )
                        }));
                    }
                    tracing::info!(
                        target: "codex_api",
                        reason = "shared_proxy_egress_failed",
                        from_account_tag = %routing_log_tag(&account_id),
                        excluded_count = request.excluded_account_ids.len() + 1,
                        "[NativeAPI][mapping] dial_egress_reselect=skipped"
                    );
                    request.excluded_account_ids.push(account_id);
                    continue;
                }
                if let Some(first_error) = &first_local_error {
                    tracing::info!(
                        target: "codex_api",
                        reason = first_error.code,
                        from_account_tag = %routing_log_tag(first_error.local_rejected_account_id.as_deref().unwrap_or_default()),
                        to_account_tag = %routing_log_tag(&selected.account_id),
                        excluded_count = request.excluded_account_ids.len(),
                        "[NativeAPI][mapping] local_rejection_reselect=succeeded"
                    );
                }
                return Ok(selected);
            }
            Err(error)
                if allow_reselect
                    && error.upstream_not_sent
                    && (matches!(
                        error.code,
                        "quota_reserved" | "official_fallback_authorization_changed"
                    ) || (initial_selection && error.oauth_preparation_failed())) =>
            {
                let Some(account_id) = error.local_rejected_account_id.as_ref() else {
                    return Err(error);
                };
                if account_id.is_empty() || request.excluded_account_ids.contains(account_id) {
                    return Err(first_local_error.unwrap_or(error));
                }
                let excluded_count = request.excluded_account_ids.len() + 1;
                tracing::info!(
                    target: "codex_api",
                    reason = error.code,
                    status = error.status,
                    from_account_tag = %routing_log_tag(account_id),
                    initial_selection,
                    excluded_count,
                    "[NativeAPI][mapping] local_rejection_reselect=skipped"
                );
                request.excluded_account_ids.push(account_id.clone());
                if first_local_error.is_none() {
                    first_local_error = Some(error);
                }
            }
            Err(error) if error.code == "no_available_account" => {
                return Err(first_local_error.unwrap_or(error));
            }
            Err(error) => return Err(error),
        }
    }
}

/// Check only the inputs to a new local-quota fallback. A validated rebuild
/// may preserve portable encrypted history, but no owner-scoped routing token.
fn local_quota_references_are_clean(
    headers: &HeaderMap,
    body: &Value,
    allow_portable_opaque: bool,
) -> bool {
    #[derive(Clone, Copy)]
    enum Scope {
        Body,
        Input,
        InputItem,
        Tools,
        Tool,
        Other,
    }

    fn account_bound(value: &Value, allow_portable_opaque: bool, scope: Scope) -> bool {
        match value {
            Value::Object(fields) => {
                if !allow_portable_opaque
                    && super::agent_communication::encrypted_message(value).is_some()
                {
                    return true;
                }
                let kind = fields.get("type").and_then(Value::as_str);
                let function_definition = matches!(scope, Scope::Tool)
                    && fields.get("name").is_some_and(Value::is_string)
                    && (matches!(kind, Some("function" | "custom"))
                        || (kind.is_none()
                            && (fields.contains_key("parameters")
                                || fields.contains_key("input_schema"))));
                fields.iter().any(|(key, value)| {
                    // These fields describe future arguments in a tool
                    // definition. Continue scanning actual call arguments.
                    if function_definition
                        && matches!(key.as_str(), "parameters" | "input_schema" | "schema")
                    {
                        return false;
                    }
                    let child_scope = match scope {
                        Scope::Body if key == "tools" => Scope::Tools,
                        Scope::Body if key == "input" => Scope::Input,
                        Scope::InputItem
                            if key == "tools"
                                && matches!(
                                    kind,
                                    Some("additional_tools" | "tool_search_output")
                                ) =>
                        {
                            Scope::Tools
                        }
                        Scope::Tool if key == "tools" && kind == Some("namespace") => Scope::Tools,
                        Scope::Tool if key == "function" && kind == Some("function") => Scope::Tool,
                        _ => Scope::Other,
                    };
                    ((!value.is_null())
                        && (key.eq_ignore_ascii_case("x-codex-turn-state")
                            || key.eq_ignore_ascii_case("previous_response_id")
                            || key.eq_ignore_ascii_case("parent_response_id")
                            || key.eq_ignore_ascii_case("conversation_id")
                            || (!allow_portable_opaque
                                && (key == "encrypted_content"
                                    || key == "signature"
                                    || (key == "encrypted_function_args"
                                        && value
                                            .as_array()
                                            .is_none_or(|items| !items.is_empty()))))))
                        || account_bound(value, allow_portable_opaque, child_scope)
                })
            }
            Value::Array(items) => {
                let child_scope = match scope {
                    Scope::Input => Scope::InputItem,
                    Scope::Tools => Scope::Tool,
                    _ => Scope::Other,
                };
                items
                    .iter()
                    .any(|item| account_bound(item, allow_portable_opaque, child_scope))
            }
            _ => false,
        }
    }
    // Identity inspection accepts this JSON in either location. Looking only
    // at the outer string would miss an upstream-owned routing token inside it.
    fn metadata_is_safe(raw: &str, allow_portable_opaque: bool) -> bool {
        serde_json::from_str::<Value>(raw)
            .ok()
            .is_some_and(|value| {
                value.is_object() && !account_bound(&value, allow_portable_opaque, Scope::Other)
            })
    }
    let header_metadata_portable = headers
        .get_all("x-codex-turn-metadata")
        .iter()
        .all(|value| {
            value
                .to_str()
                .ok()
                .is_some_and(|raw| metadata_is_safe(raw, allow_portable_opaque))
        });
    let body_metadata_portable = body
        .pointer("/client_metadata/x-codex-turn-metadata")
        .is_none_or(|value| {
            value
                .as_str()
                .is_some_and(|raw| metadata_is_safe(raw, allow_portable_opaque))
        });
    body.get("conversation").is_none_or(Value::is_null)
        && body.get("conversation_id").is_none_or(Value::is_null)
        && !headers.contains_key("x-codex-turn-state")
        && !headers.contains_key("conversation_id")
        && header_metadata_portable
        && body_metadata_portable
        && !account_bound(body, allow_portable_opaque, Scope::Body)
}

/// A local pre-dispatch rejection permits ordinary reselection only for input
/// that carries no upstream-owned references. A validated rebuild plan is the
/// separate path for continuations and encrypted history.
pub(super) fn local_quota_replay_is_portable(headers: &HeaderMap, body: &Value) -> bool {
    let portable_input = match body.get("input") {
        Some(Value::String(_)) => true,
        Some(Value::Array(items)) => {
            // Incomplete tool calls may depend on prior upstream state even
            // when they carry no explicit opaque reference.
            super::identity::rebuild::replay_items(items)
                && super::identity::rebuild::paired_tools(items)
        }
        _ => false,
    };
    portable_input
        && super::identity::rebuild::replay_tools(body.get("tools"))
        && local_quota_references_are_clean(headers, body, false)
}

/// Match the branch `retry_other_account_inner` will actually execute. A
/// rebuild plan is not used for raw Chat or dedicated Images requests.
pub(super) fn local_quota_prepared_replay_is_safe(prepared: &Prepared) -> bool {
    if prepared.execution.selected_account().is_some() || prepared.request.capability_fallback_from.is_some() {
        return false;
    }
    if let Some(plan) = prepared
        .rebuild_plan
        .as_ref()
        .filter(|_| prepared.raw_chat.is_none() && prepared.image_route_request.is_none())
    {
        return (prepared.route.wire_api == super::contract::WireApi::Responses
            || !super::capabilities::encrypted(&plan.body))
            && local_quota_references_are_clean(&plan.headers, &plan.body, true);
    }
    prepared.request.preferred_account_id.is_none()
        && local_quota_replay_is_portable(&prepared.source_headers, &prepared.source_body)
}

/// Validate a complete connection-local transcript using the same identity and
/// portability checks as other cross-account rebuilds.
pub(super) async fn websocket_checkpoint_plan(
    state: &AppState,
    prepared: &Prepared,
    body: Value,
) -> Result<Option<super::identity::rebuild::Plan>, ServiceError> {
    let identity = state.identity.clone();
    let caller = prepared.caller.id.clone();
    let headers = prepared.source_headers.clone();
    let limit = state.options.max_body_bytes;
    let execution = prepared.execution.renew_open();
    execution
        .run(super::blocking::run_prepared(state, move || {
            if limit != usize::MAX && json_byte_len(&body) > limit {
                return Ok(None);
            }
            let mut context = identity.inspect_for_forwarding(&caller, &headers, &body, true)?;
            let plan = identity.configure_rebuild(&mut context, &headers, &body, true)?;
            Ok(plan.filter(|plan| {
                local_quota_references_are_clean(&plan.headers, &plan.body, true)
                    && (limit == usize::MAX || json_byte_len(&plan.body) <= limit)
            }))
        }))
        .await
}

// A rebuild can run inside a cooldown retry. Allocate its transport and
// history future here so nested preparation does not put a copy of each
// branch on the HTTP worker stack.
fn prepare_rebuilt<'a>(
    state: &'a AppState,
    caller: &'a Caller,
    original_headers: &'a HeaderMap,
    original_body: &'a Value,
    plan: super::identity::rebuild::Plan,
    excluded: Vec<String>,
    capability_fallback_from: Option<String>,
    websocket: bool,
    compact: bool,
) -> futures_util::future::BoxFuture<'a, Result<Prepared, ServiceError>> {
    prepare_rebuilt_with_egresses(
        state,
        caller,
        original_headers,
        original_body,
        plan,
        excluded,
        capability_fallback_from,
        websocket,
        compact,
        &[],
    )
}

#[allow(clippy::too_many_arguments)]
fn prepare_rebuilt_with_egresses<'a>(
    state: &'a AppState,
    caller: &'a Caller,
    original_headers: &'a HeaderMap,
    original_body: &'a Value,
    mut plan: super::identity::rebuild::Plan,
    excluded: Vec<String>,
    capability_fallback_from: Option<String>,
    websocket: bool,
    compact: bool,
    skip_egresses: &'a [ProxyEgress],
) -> futures_util::future::BoxFuture<'a, Result<Prepared, ServiceError>> {
    Box::pin(async move {
        let model = plan.body["model"].as_str().unwrap_or_default().to_owned();
        let (body, boundary_tools_prepared) = super::multi_agent_transport::ingress(
            state, caller, &plan.headers, plan.body, &model,
        ).await?;
        plan.body = body;
        let mut context = inspect_mode(state, caller, &plan.headers, &plan.body, true).await?;
        let identity = state.identity.clone();
        let headers = plan.headers.clone();
        let body = plan.body.clone();
        context = super::blocking::run_prepared(state, move || {
            identity.configure_rebuild(&mut context, &headers, &body, true)?;
            Ok::<_, ServiceError>(context)
        })
        .await?;
        context.start_rebuild_generation(&plan);
        let execution = super::execution::current_or_new(state).await?;
        let mut request = RouteRequest {
            model: plan.body["model"].as_str().unwrap_or_default().to_owned(),
            session_id: context.session_id.clone(),
            thread_id: context.thread_id.clone(),
            parent_thread_id: context.parent_thread_id.clone(),
            preferred_account_id: execution.selected_account().map(str::to_owned),
            soft_preferred_account_id: None,
            target_account_id: target_account(original_headers),
            force_refresh: false,
            image_generation_requested: image_generation_requested(&plan.body),
            image_input: image_input(&plan.body),
            excluded_account_ids: excluded,
            requires_permit: true,
            required_capabilities: super::capabilities::collect(&plan.body, compact),
            capability_fallback_from,
            auxiliary: websocket.then(|| "responses.websocket".to_owned()),
        };
        let allow_local_reselect = request.preferred_account_id.is_none()
            && request.target_account_id.is_none()
            && request.capability_fallback_from.is_none()
            && local_quota_references_are_clean(&plan.headers, &plan.body, true);
        let selected = route_skipping_local_rejections_and_egresses(state, caller, &mut request, allow_local_reselect, false, skip_egresses).await?;
        if selected.wire_api != super::contract::WireApi::Responses
            && (compact || super::capabilities::encrypted(&plan.body))
        {
            return Err(ServiceError::new(
                503,
                "rebuild_protocol_unavailable",
                "Context rebuilding requires a Responses account",
            ));
        }
        let mut next = finalize(
            state,
            caller,
            &plan.headers,
            plan.body.clone(),
            context,
            selected,
            request,
            None,
            compact,
            false,
            boundary_tools_prepared,
        )
        .await?;
        if !compact {
            next.source_headers = original_headers.clone();
            next.source_body = original_body.clone();
            next.rebuild_plan = Some(plan);
        }
        next.rebuild_applied = true;
        Ok(next)
    })
}

fn target_account(headers: &HeaderMap) -> Option<String> {
    headers
        .get("x-cockpit-target-account-id")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

pub(super) async fn observe_headers(
    state: &AppState,
    prepared: &Prepared,
    headers: &HeaderMap,
) -> Result<(), ServiceError> {
    let identity = state.identity.clone();
    let binding = prepared.binding.clone();
    let headers = headers.clone();
    super::blocking::run_tracked(state, move || identity.observe_headers(&binding, &headers)).await
}

pub(super) async fn observe_event(
    state: &AppState,
    prepared: &Prepared,
    event: &Value,
) -> Result<(), ServiceError> {
    prepared.binding.note_partial_content(event);
    let kind = event.get("type").and_then(Value::as_str);
    let reusable = matches!(
        kind,
        Some(
            "response.created"
                | "response.metadata"
                | "response.output_item.done"
                | "response.completed"
                | "response.done"
                | "response.incomplete"
                | "response.failed"
                | "response.error"
                | "response"
                | "error"
        )
    ) || super::events::response_terminal_kind(event).is_some()
        || event.get("output").is_some()
        || (kind.is_none() && event.get("id").is_some());
    if !reusable {
        return Ok(());
    }
    let identity = state.identity.clone();
    let binding = prepared.binding.clone();
    let owned_event = event.clone();
    let replay = (event["type"] == "response.incomplete")
        .then(|| prepared.rebuild_plan.as_ref().map(|plan| plan.body.clone())).flatten();
    let signature_scope = (prepared.route.wire_api == super::contract::WireApi::Chat
        && (matches!(kind, Some("response.completed" | "response.done")) || event["output"].is_array()))
        .then(|| super::anthropic_search_cache::scope(prepared))
        .flatten();
    super::blocking::run_tracked(state, move || {
        identity.observe_event_with_partial_history(&binding, &owned_event, replay.as_ref())?;
        if let Some(scope) = signature_scope {
            identity.remember_chat_tool_signatures(&scope, &owned_event)?;
        }
        Ok(())
    }).await?;
    state.reasoning_proofs.remember(prepared, event);
    Ok(())
}

async fn inspect_mode(
    state: &AppState,
    caller: &Caller,
    headers: &HeaderMap,
    body: &Value,
    allow_portable_input: bool,
) -> Result<RequestIdentity, ServiceError> {
    let identity = state.identity.clone();
    let caller_id = caller.id.clone();
    let headers = headers.clone();
    let body = body.clone();
    super::blocking::run_prepared(state, move || {
        identity.inspect_for_forwarding(&caller_id, &headers, &body, allow_portable_input)
    })
    .await
}

/// Refresh a 401 on the same account and owner before any output.
pub(super) async fn refresh(state: &AppState, prepared: &mut Prepared) -> Result<(), ServiceError> {
    refresh_route(state, prepared, true).await
}

/// Rebuild a retired transport only inside an existing retry budget. This
/// retains the account/owner fence and performs no forced credential refresh.
pub(super) async fn refresh_transport(state: &AppState, prepared: &mut Prepared) -> Result<(), ServiceError> {
    refresh_route(state, prepared, false).await
}

/// A known connection-local parent may still be running/incomplete. Validate
/// all other opaque input and reauthorize the pinned route without treating
/// this control message as a new full response.create or a portable transcript.
pub(super) async fn prepare_control(
    state: &AppState, caller: &Caller, incoming: &HeaderMap,
    parent: &Prepared, body: Value,
) -> Result<Prepared, ServiceError> {
    if state.authorize(incoming).await?.id != caller.id {
        return Err(ServiceError::new(401, "invalid_api_key", "WebSocket credential is no longer valid"));
    }
    let mut next = parent.clone();
    super::execution::within(state, state.host.validate_websocket_control(caller, &next.route, &next.request)).await?;
    if next.route.permit.is_none() {
        next.execution = super::execution::current_or_new(state).await?;
        refresh_transport(state, &mut next).await?;
        if super::websocket::websocket_transport_changed(&parent.route, &next.route) {
            return Err(ServiceError::new(409, "transport_route_changed", "Steering cannot change the active upstream connection"));
        }
    }
    if !super::execution::within(state, state.host.responses_websocket_passthrough(caller, &next.route)).await? {
        return Err(ServiceError::new(409, "steer_transport_unavailable", "Steering requires an enabled upstream WebSocket"));
    }
    let mut inspected = body.clone();
    inspected.as_object_mut().unwrap().remove("previous_response_id");
    let mut context = inspect_mode(state, caller, incoming, &inspected, false).await?;
    context.restrict_session_mapping(next.route.uses_codex_session_mapping());
    let mut wire = super::execution::within(state, state.host.prepare_body(caller, &next.route, incoming, body.clone(), false, false)).await?;
    let fields = wire.as_object().unwrap().keys().cloned().collect::<std::collections::HashSet<_>>();
    let identity = state.identity.clone();
    let account = next.route.continuity_id().to_owned();
    let owner = next.route.owner_id.clone();
    let mut headers = next.headers.clone();
    let (mut wire, binding) = super::blocking::run_prepared(state, move || {
        let binding = identity.rewrite(&context, &account, &owner, &mut headers, &mut wire)?;
        wire.as_object_mut().unwrap().retain(|key, _| fields.contains(key));
        Ok((wire, binding.steering_scope()))
    }).await?;
    let prior_context = next.multi_agent_context.clone();
    super::multi_agent_transport::prepare(&mut next, &mut wire)?;
    let endpoint = next.route.websocket_endpoint.as_ref().map_or(next.route.base_url.as_str(), |endpoint| endpoint.base_url.as_str());
    super::codex_wire::normalize_steering(&mut wire, next.route.chatgpt, endpoint);
    next.reasoning_ceiling_proof = super::reasoning_policy::check_dispatch_with_parent(
        state, caller, &next.route, &body, &wire, super::contract::WireApi::Responses,
        parent.reasoning_ceiling_proof,
    ).await?;
    next.multi_agent_context.inherit_plaintext(&prior_context);
    next.multi_agent_context.optimized_namespace |= prior_context.optimized_namespace;
    next.body = wire;
    next.source_body = body;
    next.bridge_body = None;
    next.rebuild_plan = None;
    next.rebuild_applied = false;
    next.binding = binding;
    Ok(next)
}

async fn refresh_route(state: &AppState, prepared: &mut Prepared, force_refresh: bool) -> Result<(), ServiceError> {
    let execution = prepared.execution.renew_open();
    execution
        .clone()
        .run(super::execution::prepare(
            state,
            refresh_inner(state, prepared, force_refresh),
        ))
        .await?;
    prepared.execution = execution;
    Ok(())
}

async fn refresh_inner(state: &AppState, prepared: &mut Prepared, force_refresh: bool) -> Result<(), ServiceError> {
    prepared.route.permit = None;
    let mut request = prepared.request.clone();
    request.force_refresh = force_refresh;
    request.preferred_account_id = Some(prepared.route.continuity_id().to_owned());
    let selected = if let Some(mut image_request) = prepared.image_route_request.clone() {
        image_request.force_refresh = force_refresh;
        image_request.preferred_account_id = Some(prepared.route.continuity_id().to_owned());
        super::execution::within(
            state,
            state.host.image_route(&prepared.caller, image_request),
        )
        .await?
        .route
    } else {
        super::execution::within(
            state,
            state.host.refresh_route(&prepared.caller, &prepared.route, request),
        ).await?
    };
    if selected.account_id != prepared.route.account_id
        || selected.continuity_id() != prepared.route.continuity_id()
        || selected.official_registration_id != prepared.route.official_registration_id
        || selected.official_fallback_registration_id != prepared.route.official_fallback_registration_id
        || selected.official_fallback_authorization_revision != prepared.route.official_fallback_authorization_revision
        || (prepared.route.official_fallback_registration_id.is_some()
            && selected.authorization_scope_fingerprint != prepared.route.authorization_scope_fingerprint)
        || selected.owner_id != prepared.route.owner_id
    {
        return Err(ServiceError::new(
            409,
            "refresh_owner_changed",
            "Credential refresh cannot change the account or owner of an active request",
        ));
    }
    if !force_refresh && (selected.base_url != prepared.route.base_url
        || selected.model != prepared.route.model
        || selected.wire_api != prepared.route.wire_api
        || selected.chatgpt != prepared.route.chatgpt
        || selected.chatgpt_plan != prepared.route.chatgpt_plan)
    {
        return Err(ServiceError::new(409, "transport_route_changed",
            "Transport recovery cannot change the upstream endpoint, model or protocol"));
    }
    let mut multi_agent_policy = super::execution::within(
        state,
        state.host.multi_agent_policy(
            &prepared.caller, Some(&selected), &prepared.request.model,
        ),
    ).await?;
    multi_agent_policy.options.tools_prepared = prepared.multi_agent_policy.options.tools_prepared;
    prepared.multi_agent_policy = multi_agent_policy;
    for name in prepared.route.headers.keys() {
        prepared.headers.remove(name);
    }
    prepared.headers.extend(selected.headers.clone());
    prepared.route = selected;
    Ok(())
}

pub(super) async fn rewrite_body(
    state: &AppState,
    prepared: &Prepared,
    body: Value,
) -> Result<Value, ServiceError> {
    let execution = prepared.execution.clone();
    execution
        .run(super::execution::prepare(
            state,
            rewrite_body_inner(state, prepared, body),
        ))
        .await
}

async fn rewrite_body_inner(
    state: &AppState,
    prepared: &Prepared,
    body: Value,
) -> Result<Value, ServiceError> {
    let mut context = inspect_mode(
        state,
        &prepared.caller,
        prepared.replay_headers(),
        &body,
        !prepared.compact
            && prepared.raw_chat.is_none()
            && prepared.route.wire_api == super::contract::WireApi::Responses
            && prepared.execution.policy.account_switch_rebuild,
    )
    .await?;
    context.retain_binding_generation(&prepared.binding);
    Ok(rewrite_with_context(state, prepared, context, body).await?.0)
}

async fn rewrite_with_context(
    state: &AppState,
    prepared: &Prepared,
    mut context: RequestIdentity,
    mut body: Value,
) -> Result<(Value, HeaderMap, Binding), ServiceError> {
    let mapping_enabled = context.restrict_session_mapping(prepared.route.uses_codex_session_mapping());
    body["model"] = Value::String(prepared.route.model.clone());
    apply_grok_thinking(
        &prepared.route,
        &prepared.source_body,
        &mut body,
        prepared.raw_chat.is_some(),
    )?;
    body = super::execution::within(
        state,
        state.host.prepare_body(
            &prepared.caller,
            &prepared.route,
            prepared.replay_headers(),
            body,
            prepared.image_route_request.is_some(),
            prepared.compact,
        ),
    )
    .await?;
    let store = state.identity.clone();
    let account = prepared.route.continuity_id().to_owned();
    let owner = prepared.route.owner_id.clone();
    // Rewriting already-mapped headers maps Session-Id a second time. Build
    // the same logical header projection as finalize, keeping fresh route
    // credentials and the caller's deliberate session/cache alias intact.
    let incoming = prepared.replay_headers();
    let mut headers = outbound_headers(incoming);
    if !mapping_enabled {
        for (name, marker) in super::websocket::ROUTING_HEADERS {
            if incoming.contains_key(marker) { headers.remove(name); }
        }
    }
    headers.extend(prepared.route.headers.clone());
    super::server::forward_remote_scope_headers(incoming, &prepared.route, &mut headers);
    let (mut body, mut headers, binding) = super::blocking::run_prepared(state, move || {
        let binding = store.rewrite(&context, &account, &owner, &mut headers, &mut body)?;
        Ok((body, headers, binding))
    })
    .await?;
    super::account_installation::apply(&prepared.route, &mut headers, &mut body)?;
    body["model"] = Value::String(prepared.route.model.clone());
    if prepared.route.chatgpt_plan {
        super::chatgpt_plan_wire::adapt_service_tier(&mut body);
    } else {
        apply_route_service_tier(&mut body, &prepared.source_headers, prepared.route.default_service_tier.as_ref());
    }
    Ok((body, headers, binding))
}

fn apply_route_service_tier(body: &mut Value, incoming: &HeaderMap, policy: Option<&super::contract::RouteServiceTier>) {
    use crate::modules::codex_speed::{CLIENT_SERVICE_TIER_HEADER, CLIENT_SERVICE_TIER_VALUE};
    use super::contract::RouteServiceTier;

    // Managed Desktop profiles send the client marker even in builds where
    // the composer omits an accelerated tier. Honor the explicit API Service
    // preference for an omitted field, and keep the marker for instance defaults.
    let client_controls_tier = incoming.get(CLIENT_SERVICE_TIER_HEADER)
        .is_some_and(|value| value == CLIENT_SERVICE_TIER_VALUE);
    match policy {
        Some(RouteServiceTier::MemberOverride(speed)) => {
            body["service_tier"] = Value::String(speed.service_tier().unwrap_or("default").into());
        }
        Some(RouteServiceTier::ApiServiceDefault(tier)) if body.get("service_tier").is_none() => {
            body["service_tier"] = Value::String(tier.clone());
        }
        Some(RouteServiceTier::Default(tier)) if !client_controls_tier && body.get("service_tier").is_none() => {
            body["service_tier"] = Value::String(tier.clone());
        }
        _ => {}
    }
}

#[cfg(test)]
mod route_service_tier_tests {
    use super::*;
    use crate::models::codex::CodexAppSpeed;
    use crate::modules::codex_speed::{CLIENT_SERVICE_TIER_HEADER, CLIENT_SERVICE_TIER_VALUE};
    use axum::http::HeaderValue;
    use serde_json::json;
    use super::super::contract::RouteServiceTier;

    fn managed_desktop_headers() -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(CLIENT_SERVICE_TIER_HEADER, HeaderValue::from_static(CLIENT_SERVICE_TIER_VALUE));
        headers
    }

    #[test]
    fn api_service_speed_fills_missing_desktop_tier() {
        for tier in ["priority", "ultrafast"] {
            let mut body = json!({"model": "gpt-6.2-sol"});
            apply_route_service_tier(
                &mut body,
                &managed_desktop_headers(),
                Some(&RouteServiceTier::ApiServiceDefault(tier.into())),
            );
            assert_eq!(body["service_tier"], tier);
        }
    }

    #[test]
    fn api_service_speed_preserves_explicit_request_tiers() {
        for requested in ["default", "priority", "ultrafast"] {
            let mut body = json!({"model": "gpt-6.2-sol", "service_tier": requested});
            apply_route_service_tier(
                &mut body,
                &managed_desktop_headers(),
                Some(&RouteServiceTier::ApiServiceDefault("ultrafast".into())),
            );
            assert_eq!(body["service_tier"], requested);
        }
    }

    #[test]
    fn managed_instance_defaults_and_pool_overrides_keep_their_precedence() {
        let headers = managed_desktop_headers();
        let mut body = json!({"model": "gpt-6.2-sol"});
        apply_route_service_tier(&mut body, &headers, None);
        assert!(body.get("service_tier").is_none());
        apply_route_service_tier(
            &mut body,
            &headers,
            Some(&RouteServiceTier::Default("ultrafast".into())),
        );
        assert!(body.get("service_tier").is_none());
        body["service_tier"] = json!("ultrafast");
        apply_route_service_tier(
            &mut body,
            &headers,
            Some(&RouteServiceTier::MemberOverride(CodexAppSpeed::Standard)),
        );
        assert_eq!(body["service_tier"], "default");
    }
}

fn apply_grok_thinking(
    route: &Route,
    source: &Value,
    body: &mut Value,
    chat: bool,
) -> Result<(), ServiceError> {
    if super::grok_errors::applies(route) {
        if let Some(model) = source.get("model").and_then(Value::as_str) {
            super::grok_thinking::apply(body, model, chat)?;
        }
    } else if let Some(model) = source.get("model").and_then(Value::as_str) {
        let selected = route.model.rsplit('/').next().unwrap_or(&route.model);
        let known_gpt = selected.starts_with("gpt-") || selected.starts_with("codex");
        // API-key Chat/Responses providers use OpenAI thinking semantics for
        // their user-defined names too. A Grok-looking ordinary route is not
        // proof of xAI capability; only the OAuth marker or official Responses
        // endpoint verified above may rewrite it.
        let grok_name = |name: &str| {
            super::gpt_thinking::model_name(name)
                .split('/')
                .any(|part| {
                    part.eq_ignore_ascii_case("grok")
                        || part.to_ascii_lowercase().starts_with("grok-")
                })
        };
        let compatible = !route.chatgpt && !grok_name(&route.model) && !grok_name(model);
        if !known_gpt && !compatible {
            return Ok(());
        }
        let levels = known_gpt
            .then(|| crate::modules::codex_protocol::known_codex_model_template(&route.model))
            .flatten()
            .map(|template| {
                template["supported_reasoning_levels"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|value| value.as_str().or_else(|| value["effort"].as_str()))
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            });
        super::gpt_thinking::apply(body, model, chat, levels.as_deref())?;
    }
    Ok(())
}

/// Retry only a self-contained input before any downstream output; opaque
/// continuation state is account-owned and is never replayed on another owner.
pub(super) async fn retry_other_account(
    state: &AppState,
    prepared: &mut Prepared,
) -> Result<(), ServiceError> {
    retry_other_account_excluding_egress(state, prepared, &[]).await
}

/// Like `retry_other_account`, but skips candidates sharing a proxy egress
/// that already failed to establish a WebSocket connection during this turn.
pub(super) async fn retry_other_account_excluding_egress(
    state: &AppState,
    prepared: &mut Prepared,
    skip_egresses: &[ProxyEgress],
) -> Result<(), ServiceError> {
    let execution = prepared.execution.renew_open();
    execution
        .clone()
        .run(super::execution::prepare(
            state,
            retry_other_account_inner(state, prepared, skip_egresses),
        ))
        .await?;
    prepared.execution = execution;
    Ok(())
}

/// The local quota gate has not sent a request. Keep the current opening budget
/// rather than granting a new attempt budget to each locally rejected account.
pub(super) async fn retry_local_quota_account(
    state: &AppState,
    prepared: &mut Prepared,
) -> Result<(), ServiceError> {
    let execution = prepared.execution.clone();
    execution
        .run(super::execution::prepare(
            state,
            retry_other_account_inner(state, prepared, &[]),
        ))
        .await
}

async fn retry_other_account_inner(
    state: &AppState,
    prepared: &mut Prepared,
    skip_egresses: &[ProxyEgress],
) -> Result<(), ServiceError> {
    if prepared.execution.selected_account().is_some() {
        return Err(choice_unavailable());
    }
    if let Some(plan) = prepared
        .rebuild_plan
        .clone()
        .filter(|_| prepared.raw_chat.is_none() && prepared.image_route_request.is_none())
    {
        let mut excluded = prepared.request.excluded_account_ids.clone();
        if !excluded.contains(&prepared.route.account_id) {
            excluded.push(prepared.route.account_id.clone());
        }
        prepared.route.permit = None;
        let mut next = prepare_rebuilt_with_egresses(
            state,
            &prepared.caller,
            &prepared.source_headers,
            &prepared.source_body,
            plan,
            excluded,
            prepared.request.capability_fallback_from.clone(),
            prepared.request.auxiliary.as_deref() == Some("responses.websocket"),
            false,
            skip_egresses,
        )
        .await?;
        inherit_capability_trace(prepared, &mut next);
        *prepared = next;
        return Ok(());
    }
    if prepared.request.preferred_account_id.is_some() {
        return Err(ServiceError::new(
            409,
            "continuation_owner_unavailable",
            "The continuation owner is unavailable; resend full input in a new conversation",
        ));
    }
    prepared.route.permit = None;
    let mut excluded = prepared.request.excluded_account_ids.clone();
    if !excluded.contains(&prepared.route.account_id) {
        excluded.push(prepared.route.account_id.clone());
    }
    let mut next = if let Some(mut image_request) = prepared.image_route_request.clone() {
        image_request.preferred_account_id = None;
        image_request.excluded_account_ids = excluded;
        let selected = loop {
            let selected = super::execution::within(
                state,
                state.host.image_route(&prepared.caller, image_request.clone()),
            ).await?;
            if image_request.excluded_account_ids.contains(&selected.route.account_id) {
                return Err(ServiceError::new(
                    503, "image_source_unavailable", "No alternate image source is available",
                ));
            }
            if selected.route.chatgpt == prepared.route.chatgpt {
                break selected;
            }
            // The Responses retry cannot dispatch an independent Images API call.
            image_request.excluded_account_ids.push(selected.route.account_id.clone());
        };
        let excluded = image_request.excluded_account_ids.clone();
        let mut next = prepare_selected(
            state,
            &prepared.caller,
            &prepared.source_headers,
            prepared.source_body.clone(),
            selected,
            image_request,
        )
        .await?;
        next.request.excluded_account_ids = excluded;
        next
    } else {
        prepare_excluding_with_egresses(
            state,
            &prepared.caller,
            &prepared.source_headers,
            prepared.source_body.clone(),
            None,
            Some(excluded),
            prepared.request.capability_fallback_from.clone(),
            prepared.compact,
            prepared.request.auxiliary.as_deref() == Some("responses.websocket"),
            skip_egresses,
        )
        .await?
    };
    inherit_capability_trace(prepared, &mut next);
    next.raw_chat = prepared.raw_chat.clone();
    *prepared = next;
    Ok(())
}

pub(super) async fn retry_cooldown_round(
    state: &AppState,
    prepared: &mut Prepared,
    excluded: Vec<String>,
) -> Result<(), ServiceError> {
    let execution = prepared.execution.renew_open();
    execution
        .clone()
        .run(super::execution::prepare(
            state,
            retry_cooldown_round_inner(state, prepared, excluded),
        ))
        .await?;
    prepared.execution = execution;
    Ok(())
}

async fn retry_cooldown_round_inner(
    state: &AppState,
    prepared: &mut Prepared,
    excluded: Vec<String>,
) -> Result<(), ServiceError> {
    if prepared.request.capability_fallback_from.is_some() {
        return Err(ServiceError::new(
            503,
            "capability_fallback_exhausted",
            "Capability fallback cannot restart an unrestricted credential round",
        ));
    }
    let pinned = prepared.request.preferred_account_id.clone();
    if prepared.rebuild_plan.is_some() && pinned.is_none() {
        prepared.route.permit = None;
        *prepared = prepare_rebuilt(
            state,
            &prepared.caller,
            &prepared.source_headers,
            &prepared.source_body,
            prepared.rebuild_plan.clone().unwrap(),
            excluded,
            prepared.request.capability_fallback_from.clone(),
            prepared.request.auxiliary.as_deref() == Some("responses.websocket"),
            false,
        )
        .await?;
        return Ok(());
    }
    prepared.route.permit = None;
    let mut next = if let Some(mut image_request) = prepared.image_route_request.clone() {
        image_request.excluded_account_ids = excluded;
        image_request.preferred_account_id = pinned.clone();
        let selected = super::execution::within(
            state,
            state
                .host
                .image_route(&prepared.caller, image_request.clone()),
        )
        .await?;
        if selected.route.chatgpt != prepared.route.chatgpt {
            return Err(ServiceError::new(
                503,
                "image_source_unavailable",
                "Retry cannot change the image wire protocol",
            ));
        }
        prepare_selected(
            state,
            &prepared.caller,
            &prepared.source_headers,
            prepared.source_body.clone(),
            selected,
            image_request,
        )
        .await?
    } else {
        prepare_excluding(
            state,
            &prepared.caller,
            &prepared.source_headers,
            prepared.source_body.clone(),
            pinned.as_deref(),
            Some(excluded),
            prepared.request.capability_fallback_from.clone(),
            prepared.compact,
            prepared.request.auxiliary.as_deref() == Some("responses.websocket"),
        )
        .await?
    };
    if pinned.is_some()
        && (next.route.account_id != prepared.route.account_id
            || next.route.continuity_id() != prepared.route.continuity_id()
            || next.route.owner_id != prepared.route.owner_id)
    {
        return Err(ServiceError::new(
            409,
            "continuation_owner_mismatch",
            "Retry cannot change the continuation owner",
        ));
    }
    inherit_capability_trace(prepared, &mut next);
    next.raw_chat = prepared.raw_chat.clone();
    *prepared = next;
    Ok(())
}

pub(super) fn image_input(body: &Value) -> bool {
    fn content(value: &Value) -> bool {
        match value {
            Value::Array(items) => items.iter().any(content),
            Value::Object(item) => {
                let image = item
                    .get("type")
                    .and_then(Value::as_str)
                    .is_some_and(|kind| {
                        matches!(
                            kind.trim().to_ascii_lowercase().as_str(),
                            "input_image" | "image_url" | "image"
                        )
                    });
                image
                    || ["content", "parts", "input", "messages", "response"]
                        .iter()
                        .any(|key| item.get(*key).is_some_and(content))
            }
            _ => false,
        }
    }
    // Inspect content blocks only; tool declarations may use these names without images.
    ["input", "messages", "response"]
        .iter()
        .any(|key| body.get(*key).is_some_and(content))
}

pub(super) fn image_generation_requested(body: &Value) -> bool {
    let contains_image_tool = |tools: Option<&Value>| {
        tools.and_then(Value::as_array).is_some_and(|tools| {
            tools
                .iter()
                .any(|tool| tool.get("type").and_then(Value::as_str) == Some("image_generation"))
        })
    };
    contains_image_tool(body.get("tools"))
        || body
            .get("input")
            .and_then(Value::as_array)
            .is_some_and(|items| {
                items.iter().any(|item| {
                    item.get("type").and_then(Value::as_str) == Some("additional_tools")
                        && contains_image_tool(item.get("tools"))
                })
            })
}

fn inherit_capability_trace(previous: &Prepared, next: &mut Prepared) {
    if next.capability_fallback.is_none() && next.request.capability_fallback_from.is_some() {
        next.capability_fallback = previous.capability_fallback.clone().map(|mut trace| {
            trace.to_account_id = next.route.account_id.clone();
            trace.to_model = next.route.model.clone();
            trace
        });
    }
}

#[cfg(test)]
mod managed_speed_tests {
    use super::*;
    use crate::modules::codex_native_api::contract::RouteServiceTier;
    use crate::modules::codex_speed::{CLIENT_SERVICE_TIER_HEADER, CLIENT_SERVICE_TIER_VALUE};
    use serde_json::json;

    #[test]
    fn desktop_standard_omits_tier_and_explicit_acceleration_survives() {
        let mut managed = HeaderMap::new();
        managed.insert(CLIENT_SERVICE_TIER_HEADER, CLIENT_SERVICE_TIER_VALUE.parse().unwrap());
        let policy = RouteServiceTier::Default("ultrafast".into());
        let mut standard = json!({});
        apply_route_service_tier(&mut standard, &managed, Some(&policy));
        assert!(standard.get("service_tier").is_none());
        for tier in ["priority", "ultrafast", "default"] {
            let mut request = json!({"service_tier":tier});
            apply_route_service_tier(&mut request, &managed, Some(&policy));
            assert_eq!(request["service_tier"], tier);
        }
        let mut external = json!({});
        apply_route_service_tier(&mut external, &HeaderMap::new(), Some(&policy));
        assert_eq!(external["service_tier"], "ultrafast");
        let member = RouteServiceTier::MemberOverride(crate::models::codex::CodexAppSpeed::Standard);
        apply_route_service_tier(&mut external, &managed, Some(&member));
        assert_eq!(external["service_tier"], "default");
    }
}

#[cfg(test)]
mod quota_reserved_logging_tests {
    use super::*;
    use crate::modules::codex_native_api::contract::{
        ExecutionPolicy, Host, RequestReport, WireApi,
    };
    use futures_util::future::BoxFuture;
    use serde_json::json;
    use std::sync::{Arc, Mutex};
    use tracing::instrument::WithSubscriber;
    use tracing_subscriber::layer::SubscriberExt;

    #[derive(Clone, Default)]
    struct LogSink(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for LogSink {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn codex_api_info_subscriber() -> (impl tracing::Subscriber + Send + Sync, LogSink) {
        let sink = LogSink::default();
        let writer = sink.clone();
        let fmt_layer = tracing_subscriber::fmt::layer()
            .without_time()
            .with_ansi(false)
            .with_target(true)
            .with_level(true)
            .with_writer(move || writer.clone());
        let subscriber = tracing_subscriber::registry()
            .with(tracing_subscriber::filter::LevelFilter::INFO)
            .with(tracing_subscriber::Layer::with_filter(
                fmt_layer,
                tracing_subscriber::filter::filter_fn(|meta| meta.target() == "codex_api"),
            ));
        (subscriber, sink)
    }

    fn capture_text(sink: &LogSink) -> String {
        String::from_utf8(sink.0.lock().unwrap().clone()).unwrap()
    }

    fn make_route(account: &str, model: String) -> Route {
        Route {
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
            account_id: account.into(),
            owner_id: format!("owner-{account}"),
            base_url: "http://127.0.0.1:1/v1".into(),
            model,
            headers: HeaderMap::new(),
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
        }
    }

    #[derive(Clone, Copy)]
    enum FirstOutcome {
        AllowA,
        QuotaReservedA,
        AuthChangedA,
        UnauthorizedA,
        Upstream500A,
    }

    #[derive(Clone, Copy)]
    enum FallbackOutcome {
        AllowB,
        NoAvailable,
        ServiceUnavailable,
    }

    struct FixtureHost {
        first: Mutex<FirstOutcome>,
        fallback: Mutex<FallbackOutcome>,
        calls: Mutex<Vec<RouteRequest>>,
    }

    impl Default for FixtureHost {
        fn default() -> Self {
            Self {
                first: Mutex::new(FirstOutcome::AllowA),
                fallback: Mutex::new(FallbackOutcome::AllowB),
                calls: Mutex::new(Vec::new()),
            }
        }
    }

    impl Host for FixtureHost {
        fn authorize<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>> {
            Box::pin(async move {
                Ok(Caller {
                    id: "secret-caller-id".into(),
                    label: "fixture".into(),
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

        fn route<'a>(
            &'a self,
            _: &'a Caller,
            request: RouteRequest,
        ) -> BoxFuture<'a, Result<Route, ServiceError>> {
            Box::pin(async move {
                self.calls.lock().unwrap().push(request.clone());
                if !request.excluded_account_ids.iter().any(|id| id == "acct-a") {
                    return match *self.first.lock().unwrap() {
                        FirstOutcome::AllowA => Ok(make_route("acct-a", request.model)),
                        FirstOutcome::QuotaReservedA => Err(ServiceError::new(
                            429,
                            "quota_reserved",
                            "secret-token-SHOULD_NOT_LOG",
                        )
                        .with_upstream_not_sent(true)
                        .with_local_rejected_account("acct-a")),
                        FirstOutcome::AuthChangedA => Err(ServiceError::new(
                            409,
                            "official_fallback_authorization_changed",
                            "secret-auth-SHOULD_NOT_LOG",
                        )
                        .with_upstream_not_sent(true)
                        .with_local_rejected_account("acct-a")),
                        FirstOutcome::UnauthorizedA => Err(ServiceError::new(
                            401,
                            "unauthorized",
                            "secret-unauth-SHOULD_NOT_LOG",
                        )
                        .with_upstream_not_sent(true)
                        .with_local_rejected_account("acct-a")),
                        FirstOutcome::Upstream500A => Err(ServiceError::new(
                            500,
                            "upstream_error",
                            "secret-500-SHOULD_NOT_LOG",
                        )),
                    };
                }
                match *self.fallback.lock().unwrap() {
                    FallbackOutcome::AllowB => Ok(make_route("acct-b", request.model)),
                    FallbackOutcome::NoAvailable => Err(ServiceError::new(
                        503,
                        "no_available_account",
                        "secret-none-SHOULD_NOT_LOG",
                    )),
                    FallbackOutcome::ServiceUnavailable => Err(ServiceError::new(
                        503,
                        "service_unavailable",
                        "secret-fail-SHOULD_NOT_LOG",
                    )),
                }
            })
        }

        fn models<'a>(&'a self, _: &'a Caller) -> BoxFuture<'a, Result<Value, ServiceError>> {
            Box::pin(async { Ok(json!({"data": []})) })
        }

        fn record(&self, _: RequestReport) -> BoxFuture<'_, ()> {
            Box::pin(async {})
        }
    }

    fn caller() -> Caller {
        Caller {
            id: "secret-caller-id".into(),
            label: "fixture".into(),
        }
    }

    fn session_headers(session: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("session_id", session.parse().unwrap());
        headers.insert("x-codex-thread-id", session.parse().unwrap());
        headers.insert("authorization", "Bearer secret-api-key-123".parse().unwrap());
        headers
    }

    async fn seed_completed_turn(
        state: &AppState,
        session: &str,
        response_id: &str,
        user_content: Value,
    ) {
        let headers = session_headers(session);
        let body = json!({
            "model": "gpt-6.3-astra",
            "input": [{"type": "message", "role": "user", "content": user_content}],
            "stream": false
        });
        let first = prepare(state, &caller(), &headers, body, None)
            .await
            .unwrap();
        assert_eq!(first.route.account_id, "acct-a");
        observe_event(
            state,
            &first,
            &json!({
                "type": "response.completed",
                "response": {
                    "id": response_id,
                    "status": "completed",
                    "output": [{"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": "ok"}]}]
                }
            }),
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn quota_reserved_rebuilt_logs_outcomes_without_secrets_and_guards_unsafe_paths() {
        let dir = tempfile::tempdir().unwrap();
        let host = Arc::new(FixtureHost::default());
        let (state, _stop) =
            AppState::test_state(host.clone(), dir.path().join("identity.sqlite")).await;

        // 1. Safe rebuild succeeds on WebSocket and emits structured codex_api INFO log.
        seed_completed_turn(
            &state,
            "secret-session-ok",
            "resp_ok",
            json!([{"type": "input_text", "text": "secret-chat-prompt"}]),
        )
        .await;
        *host.first.lock().unwrap() = FirstOutcome::QuotaReservedA;
        *host.fallback.lock().unwrap() = FallbackOutcome::AllowB;
        let (sub, sink) = codex_api_info_subscriber();
        let followup = json!({
            "model": "gpt-6.3-astra",
            "previous_response_id": "resp_ok",
            "input": [{"type": "message", "role": "user", "content": [{"type": "input_text", "text": "secret-followup"}]}],
            "stream": false
        });
        let headers = session_headers("secret-session-ok");
        let switched = prepare_excluding(&state, &caller(), &headers, followup.clone(), None, None, None, false, true)
            .with_subscriber(sub)
            .await
            .unwrap();
        assert_eq!(switched.route.account_id, "acct-b");
        assert!(switched.rebuild_applied);
        let log = capture_text(&sink);
        for expected in [
            "codex_api",
            "[NativeAPI][mapping] quota_reserved_rebuilt=succeeded",
            "transport=\"websocket\"",
            "reason=\"quota_reserved\"",
            &format!("from_account_tag={}", super::routing_log_tag("acct-a")),
            &format!("to_account_tag={}", super::routing_log_tag("acct-b")),
            "excluded_count=1",
        ] {
            assert!(log.contains(expected), "missing `{expected}` in log:\n{log}");
        }
        for forbidden in [
            "acct-a", "acct-b", "SHOULD_NOT_LOG",
            "secret-api-key-123",
            "secret-session-ok",
            "secret-chat-prompt",
            "secret-followup",
            "secret-caller-id",
        ] {
            assert!(!log.contains(forbidden), "leaked `{forbidden}` in log:\n{log}");
        }

        // 2. Fallback candidate exhausted returns original quota_reserved and logs fallback_original.
        *host.first.lock().unwrap() = FirstOutcome::AllowA;
        seed_completed_turn(
            &state,
            "secret-session-fallback",
            "resp_fallback",
            json!([{"type": "input_text", "text": "hello"}]),
        )
        .await;
        *host.first.lock().unwrap() = FirstOutcome::QuotaReservedA;
        *host.fallback.lock().unwrap() = FallbackOutcome::NoAvailable;
        let (sub, sink) = codex_api_info_subscriber();
        let headers = session_headers("secret-session-fallback");
        let body = json!({
            "model": "gpt-6.3-astra",
            "previous_response_id": "resp_fallback",
            "input": [{"type": "message", "role": "user", "content": [{"type": "input_text", "text": "next"}]}],
            "stream": false
        });
        let Err(err) = prepare_excluding(&state, &caller(), &headers, body, None, None, None, false, false)
            .with_subscriber(sub)
            .await
        else {
            panic!("expected original quota_reserved error");
        };
        assert_eq!(err.code, "quota_reserved");
        let log = capture_text(&sink);
        for expected in [
            "[NativeAPI][mapping] quota_reserved_rebuilt=fallback_original",
            "transport=\"http\"",
            &format!("from_account_tag={}", super::routing_log_tag("acct-a")),
            "replacement_code=\"no_available_account\"",
        ] {
            assert!(log.contains(expected), "missing `{expected}` in log:\n{log}");
        }
        assert!(!log.contains("SHOULD_NOT_LOG"), "leaked error message:\n{log}");

        // 3. Other rebuild error propagates and logs WARN failed without leaking error text.
        *host.first.lock().unwrap() = FirstOutcome::AllowA;
        seed_completed_turn(
            &state,
            "secret-session-fail",
            "resp_fail",
            json!([{"type": "input_text", "text": "hello"}]),
        )
        .await;
        *host.first.lock().unwrap() = FirstOutcome::QuotaReservedA;
        *host.fallback.lock().unwrap() = FallbackOutcome::ServiceUnavailable;
        let (sub, sink) = codex_api_info_subscriber();
        let headers = session_headers("secret-session-fail");
        let body = json!({
            "model": "gpt-6.3-astra",
            "previous_response_id": "resp_fail",
            "input": [{"type": "message", "role": "user", "content": [{"type": "input_text", "text": "next"}]}],
            "stream": false
        });
        let Err(err) = prepare_excluding(&state, &caller(), &headers, body, None, None, None, false, false)
            .with_subscriber(sub)
            .await
        else {
            panic!("expected replacement service_unavailable error");
        };
        assert_eq!(err.code, "service_unavailable");
        let log = capture_text(&sink);
        for expected in [
            "WARN",
            "[NativeAPI][mapping] quota_reserved_rebuilt=failed",
            "replacement_code=\"service_unavailable\"",
            "replacement_status=503",
        ] {
            assert!(log.contains(expected), "missing `{expected}` in log:\n{log}");
        }
        assert!(!log.contains("SHOULD_NOT_LOG"), "leaked error message:\n{log}");

        // 4. Unsafe rebuild (account-bound file_id) must NOT switch accounts or log rebuilt.
        *host.first.lock().unwrap() = FirstOutcome::AllowA;
        seed_completed_turn(
            &state,
            "secret-session-unsafe",
            "resp_unsafe",
            json!([{"type": "input_file", "file_id": "file_private_123"}]),
        )
        .await;
        *host.first.lock().unwrap() = FirstOutcome::QuotaReservedA;
        *host.fallback.lock().unwrap() = FallbackOutcome::AllowB;
        let calls_before = host.calls.lock().unwrap().len();
        let (sub, sink) = codex_api_info_subscriber();
        let headers = session_headers("secret-session-unsafe");
        let body = json!({
            "model": "gpt-6.3-astra",
            "previous_response_id": "resp_unsafe",
            "input": [{"type": "message", "role": "user", "content": [{"type": "input_text", "text": "next"}]}],
            "stream": false
        });
        let Err(err) = prepare_excluding(&state, &caller(), &headers, body, None, None, None, false, true)
            .with_subscriber(sub)
            .await
        else {
            panic!("expected unsafe rebuild to keep original quota_reserved error");
        };
        assert_eq!(err.code, "quota_reserved");
        assert_eq!(host.calls.lock().unwrap().len(), calls_before + 1);
        assert!(!capture_text(&sink).contains("quota_reserved_rebuilt="));

        // 5. Non-quota_reserved error on safe history must NOT trigger rebuilt switch.
        *host.first.lock().unwrap() = FirstOutcome::UnauthorizedA;
        let calls_before = host.calls.lock().unwrap().len();
        let (sub, sink) = codex_api_info_subscriber();
        let headers = session_headers("secret-session-ok");
        let Err(err) = prepare_excluding(&state, &caller(), &headers, followup, None, None, None, false, true)
            .with_subscriber(sub)
            .await
        else {
            panic!("expected unauthorized error to propagate unchanged");
        };
        assert_eq!(err.code, "unauthorized");
        assert_eq!(host.calls.lock().unwrap().len(), calls_before + 1);
        assert!(!capture_text(&sink).contains("quota_reserved_rebuilt="));
    }

    #[tokio::test]
    async fn route_skipping_local_rejections_logs_skips_and_preserves_other_errors() {
        let dir = tempfile::tempdir().unwrap();
        let host = Arc::new(FixtureHost::default());
        let (state, _stop) =
            AppState::test_state(host.clone(), dir.path().join("identity.sqlite")).await;
        let make_req = || RouteRequest {
            model: "gpt-6.3-astra".into(),
            session_id: Some("secret-session".into()),
            thread_id: Some("secret-thread".into()),
            parent_thread_id: None,
            preferred_account_id: None,
            soft_preferred_account_id: None,
            target_account_id: None,
            force_refresh: false,
            image_generation_requested: false,
            image_input: false,
            excluded_account_ids: vec![],
            requires_permit: true,
            auxiliary: Some("responses.websocket".into()),
            required_capabilities: vec![],
            capability_fallback_from: None,
        };

        for (outcome, reason) in [
            (FirstOutcome::QuotaReservedA, "quota_reserved"),
            (FirstOutcome::AuthChangedA, "official_fallback_authorization_changed"),
        ] {
            *host.first.lock().unwrap() = outcome;
            *host.fallback.lock().unwrap() = FallbackOutcome::AllowB;
            let (sub, sink) = codex_api_info_subscriber();
            let mut req = make_req();
            let selected = route_skipping_local_rejections(&state, &caller(), &mut req, true, true)
                .with_subscriber(sub)
                .await
                .unwrap();
            assert_eq!(selected.account_id, "acct-b");
            let log = capture_text(&sink);
            for expected in [
                "codex_api",
                "[NativeAPI][mapping] local_rejection_reselect=skipped",
                "[NativeAPI][mapping] local_rejection_reselect=succeeded",
                &format!("reason=\"{reason}\""),
                &format!("from_account_tag={}", super::routing_log_tag("acct-a")),
                &format!("to_account_tag={}", super::routing_log_tag("acct-b")),
            ] {
                assert!(log.contains(expected), "missing `{expected}` in log:\n{log}");
            }
            for forbidden in ["acct-a", "acct-b", "SHOULD_NOT_LOG", "secret-session", "secret-thread", "secret-caller-id"] {
                assert!(!log.contains(forbidden), "leaked `{forbidden}` in log:\n{log}");
            }
        }

        // Non-local failure returns unchanged with no reselect log.
        *host.first.lock().unwrap() = FirstOutcome::Upstream500A;
        let (sub, sink) = codex_api_info_subscriber();
        let mut req = make_req();
        let Err(err) = route_skipping_local_rejections(&state, &caller(), &mut req, true, true)
            .with_subscriber(sub)
            .await
        else {
            panic!("expected upstream_error unchanged");
        };
        assert_eq!(err.code, "upstream_error");
        assert!(capture_text(&sink).is_empty());
    }
}
