//! Local quota replay gates and reconstruction of a portable request.
use super::{
    finalize, image_generation_requested, image_input, inspect_mode, json_byte_len,
    route_skipping_local_rejections, target_account, AppState, Caller, HeaderMap, Prepared,
    RouteRequest, ServiceError, Value,
};
use super::super::{agent_communication, blocking, capabilities, contract, execution, identity, multi_agent_transport};

/// Check only the inputs to a new local-quota fallback. A validated rebuild
/// may preserve portable encrypted history, but no owner-scoped routing token.
pub(super) fn local_quota_references_are_clean(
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
                    && agent_communication::encrypted_message(value).is_some()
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
pub(in super::super) fn local_quota_replay_is_portable(headers: &HeaderMap, body: &Value) -> bool {
    let portable_input = match body.get("input") {
        Some(Value::String(_)) => true,
        Some(Value::Array(items)) => {
            // Incomplete tool calls may depend on prior upstream state even
            // when they carry no explicit opaque reference.
            identity::rebuild::replay_items(items)
                && identity::rebuild::paired_tools(items)
        }
        _ => false,
    };
    portable_input
        && identity::rebuild::replay_tools(body.get("tools"))
        && local_quota_references_are_clean(headers, body, false)
}

/// Match the branch `retry_other_account_inner` will actually execute. A
/// rebuild plan is not used for raw Chat or dedicated Images requests.
pub(in super::super) fn local_quota_prepared_replay_is_safe(prepared: &Prepared) -> bool {
    if prepared.execution.selected_account().is_some() || prepared.request.capability_fallback_from.is_some() {
        return false;
    }
    if let Some(plan) = prepared
        .rebuild_plan
        .as_ref()
        .filter(|_| prepared.raw_chat.is_none() && prepared.image_route_request.is_none())
    {
        return (prepared.route.wire_api == contract::WireApi::Responses
            || !capabilities::encrypted(&plan.body))
            && local_quota_references_are_clean(&plan.headers, &plan.body, true);
    }
    prepared.request.preferred_account_id.is_none()
        && local_quota_replay_is_portable(&prepared.source_headers, &prepared.source_body)
}

/// Validate a complete connection-local transcript using the same identity and
/// portability checks as other cross-account rebuilds.
pub(in super::super) async fn websocket_checkpoint_plan(
    state: &AppState,
    prepared: &Prepared,
    body: Value,
) -> Result<Option<identity::rebuild::Plan>, ServiceError> {
    let identity = state.identity.clone();
    let caller = prepared.caller.id.clone();
    let headers = prepared.source_headers.clone();
    let limit = state.options.max_body_bytes;
    let execution = prepared.execution.renew_open();
    execution
        .run(blocking::run_prepared(state, move || {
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
pub(super) fn prepare_rebuilt<'a>(
    state: &'a AppState,
    caller: &'a Caller,
    original_headers: &'a HeaderMap,
    original_body: &'a Value,
    mut plan: identity::rebuild::Plan,
    excluded: Vec<String>,
    capability_fallback_from: Option<String>,
    websocket: bool,
    compact: bool,
) -> futures_util::future::BoxFuture<'a, Result<Prepared, ServiceError>> {
    Box::pin(async move {
        let model = plan.body["model"].as_str().unwrap_or_default().to_owned();
        let (body, boundary_tools_prepared) = multi_agent_transport::ingress(
            state, caller, &plan.headers, plan.body, &model,
        ).await?;
        plan.body = body;
        let mut context = inspect_mode(state, caller, &plan.headers, &plan.body, true).await?;
        let identity = state.identity.clone();
        let headers = plan.headers.clone();
        let body = plan.body.clone();
        context = blocking::run_prepared(state, move || {
            identity.configure_rebuild(&mut context, &headers, &body, true)?;
            Ok::<_, ServiceError>(context)
        })
        .await?;
        context.start_rebuild_generation(&plan);
        let execution = execution::current_or_new(state).await?;
        let mut request = RouteRequest {
            model: plan.body["model"].as_str().unwrap_or_default().to_owned(),
            session_id: context.session_id.clone(),
            thread_id: context.thread_id.clone(),
            parent_thread_id: context.parent_thread_id.clone(),
            explicit_subagent: super::super::multi_agent_compat::is_parallel_subagent(&plan.headers),
            preferred_account_id: execution.selected_account().map(str::to_owned),
            soft_preferred_account_id: None,
            target_account_id: target_account(original_headers),
            force_refresh: false,
            image_generation_requested: image_generation_requested(&plan.body),
            image_input: image_input(&plan.body),
            excluded_account_ids: excluded,
            requires_permit: true,
            required_capabilities: capabilities::collect(
                &plan.body,
                capabilities::is_remote_compaction(original_body, compact),
            ),
            capability_fallback_from,
            auxiliary: websocket.then(|| "responses.websocket".to_owned()),
        };
        let allow_local_reselect = request.preferred_account_id.is_none()
            && request.target_account_id.is_none()
            && request.capability_fallback_from.is_none()
            && local_quota_references_are_clean(&plan.headers, &plan.body, true);
        let selected = route_skipping_local_rejections(state, caller, &mut request, allow_local_reselect, false).await?;
        if selected.wire_api != contract::WireApi::Responses
            && (compact || capabilities::encrypted(&plan.body))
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
