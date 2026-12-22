//! Capability replacement always rebuilds from the untouched logical request.
use super::*;
use crate::modules::codex_native_api::{capabilities, contract::WireApi, diagnostics::CapabilityFallbackTrace};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Reason {
    Preflight,
    Unsupported,
    AstraAudio,
}

impl Reason {
    fn label(self) -> &'static str {
        match self {
            Self::Preflight => "preflight",
            // The existing diagnostic schema records the specific modality in
            // capabilities, and only permits two reasons.
            Self::Unsupported | Self::AstraAudio => "upstream_unsupported",
        }
    }
}

pub(super) struct Selection<'a> {
    commit: Option<super::super::contract::RouteCommit<'a>>,
    pub context: RequestIdentity,
    pub route: Route,
    pub request: RouteRequest,
    pub headers: HeaderMap,
    pub body: Value,
    pub plan: Option<super::super::identity::rebuild::Plan>,
    pub trace: Option<CapabilityFallbackTrace>,
    pub enabled: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn select<'a>(
    state: &'a AppState,
    caller: &'a Caller,
    headers: &HeaderMap,
    body: Value,
    mut context: RequestIdentity,
    mut selected: Route,
    mut request: RouteRequest,
    pinned: bool,
    force: bool,
    reason: Reason,
) -> Result<Selection<'a>, ServiceError> {
    let decision = super::super::execution::within(
        state,
        state
            .host
            .capability_fallback_decision(caller, &selected, &request),
    )
    .await?;
    if !decision.enabled || (!force && decision.unsupported.is_empty()) {
        return Ok(Selection {
            commit: None,
            context,
            route: selected,
            request,
            headers: headers.clone(),
            body,
            plan: None,
            trace: None,
            enabled: decision.enabled,
        });
    }
    if pinned || request.target_account_id.is_some() {
        return Err(capabilities::failure("capability_fallback_pinned", "The required capability is unavailable on this pinned account; the original conversation was preserved"));
    }
    if request
        .required_capabilities
        .iter()
        .any(|id| id == "unknown_tool")
    {
        return Err(capabilities::failure(
            "capability_fallback_unknown_tool",
            "An unknown tool capability cannot be routed to a backup account",
        ));
    }
    if request.excluded_account_ids.len() > capabilities::MAX_REPLACEMENTS {
        return Err(capabilities::failure(
            "capability_fallback_exhausted",
            "The capability fallback attempt limit was reached",
        ));
    }
    let identity = state.identity.clone();
    let caller_id = caller.id.clone();
    let mut logical = body.clone();
    let incoming = headers.clone();
    let (mut context, plan) = super::super::blocking::run_prepared(state, move || {
        identity.normalize_capability_input(&mut context, &incoming, &mut logical)?;
        let plan = identity.configure_rebuild(&mut context, &incoming, &logical, true)?;
        let plan = match plan {
            Some(plan) => Some(plan),
            None => identity.preview_rebuild_with_checkpoint_parameters(&context, &incoming, &logical)?,
        }.ok_or_else(|| capabilities::failure("capability_fallback_history_unsafe", "Capability fallback requires complete verified history; the original conversation was preserved"))?;
        capabilities::validate_replay(&plan.headers, &plan.body)?;
        // The old incremental identity still owns its parent_response anchor.
        // Re-inspect the proven complete replay, just as prepare_rebuilt does;
        // never detach an owner merely by deleting that reference from context.
        let mut replay = plan.body.clone();
        let mut rebuilt = identity.inspect_for_rebuild(&caller_id, &plan.headers, &replay)?;
        identity.normalize_capability_input(&mut rebuilt, &plan.headers, &mut replay)?;
        identity.configure_rebuild(&mut rebuilt, &plan.headers, &replay, true)?
            .ok_or_else(|| capabilities::failure("capability_fallback_history_unsafe", "The complete capability replay could not be verified; existing history was preserved"))?;
        // Keep the original snapshot's CAS revision despite the second read.
        rebuilt.start_rebuild_generation(&plan);
        Ok::<_, ServiceError>((rebuilt, plan))
    }).await?;
    if state.options.max_body_bytes != usize::MAX && json_byte_len(&plan.body) > state.options.max_body_bytes {
        return Err(ServiceError::new(
            413,
            "capability_fallback_history_too_large",
            "Capability fallback history exceeds the request size limit",
        ));
    }
    request.required_capabilities = capabilities::collect(
        &plan.body,
        request.required_capabilities.iter().any(|v| v == "compact"),
    );
    request
        .capability_fallback_from
        .get_or_insert_with(|| selected.account_id.clone());
    if !request.excluded_account_ids.contains(&selected.account_id) {
        request
            .excluded_account_ids
            .push(selected.account_id.clone());
    }
    request.preferred_account_id = None;
    request.soft_preferred_account_id = None;
    request.force_refresh = false;
    // Release capacity before selecting the next account. No attempt was sent.
    selected.permit = None;
    let remaining = capabilities::MAX_REPLACEMENTS
        .saturating_add(1)
        .saturating_sub(request.excluded_account_ids.len());
    let mut accepted = None;
    let mut last_incompatible = None;
    for _ in 0..remaining {
        let candidate = if reason == Reason::AstraAudio {
            super::super::execution::within(
                state, state.host.route_audio_candidate(caller, request.clone()),
            ).await
        } else {
            route(state, caller, request.clone()).await.map(|route| (route, None))
        };
        let (mut target, commit) = match candidate {
            Ok(candidate) => candidate,
            Err(error) if error.status == 503 && last_incompatible.is_some() => break,
            Err(mut error) => {
                if error.code == "capability_fallback_no_compatible_account" && !decision.unsupported.is_empty() {
                    error.message = format!(
                        "The selected {:?} provider does not support {}. {}. Use a model that supports these capabilities or omit the unsupported features.",
                        selected.wire_api, decision.unsupported.join(", "), error.message
                    );
                    if selected.wire_api == WireApi::Chat && decision.unsupported.iter().any(|c| c == "web_search") {
                        let hint = crate::modules::i18n::translate(
                            &crate::modules::config::get_user_config().language,
                            "capabilityFallback.chatWebSearch", &[],
                        );
                        error.message.push(' ');
                        error.message.push_str(&hint);
                    }
                }
                return Err(error);
            }
        };
        if request.excluded_account_ids.contains(&target.account_id) {
            return Err(capabilities::failure(
                "capability_fallback_exhausted",
                "No untried capability fallback account is available",
            ));
        }
        // The original selected source remains the compatibility authority for
        // every candidate. A rejected candidate never becomes a history owner.
        let incompatible = if reason == Reason::AstraAudio
            && !super::super::request_compat::native_astra(&target)
        {
            Some(capabilities::failure(
                "capability_fallback_protocol_unsafe",
                "Audio replacement requires the same native Astra model",
            ))
        } else if target.wire_api != super::super::contract::WireApi::Responses {
            Some(capabilities::failure(
                "capability_fallback_protocol_unsafe",
                "Capability history fallback requires a Responses account",
            ))
        } else if !capabilities::encrypted_compatible(&selected, &target, &plan.body) {
            Some(capabilities::failure("capability_fallback_encryption_unsafe", "Encrypted history is incompatible with the fallback account; existing history was preserved"))
        } else {
            let confirmed = super::super::execution::within(
                state,
                state
                    .host
                    .capability_fallback_decision(caller, &target, &request),
            )
            .await?;
            if !confirmed.enabled {
                return Err(capabilities::failure(
                    "capability_fallback_unavailable",
                    "Capability fallback is no longer enabled",
                ));
            }
            (!confirmed.unsupported.is_empty()).then(|| {
                capabilities::failure(
                    "capability_fallback_unavailable",
                    "The selected backup does not support all required capabilities",
                )
            })
        };
        if let Some(error) = incompatible {
            request.excluded_account_ids.push(target.account_id.clone());
            target.permit = None;
            last_incompatible = Some(error);
            continue;
        }
        accepted = Some((target, commit));
        break;
    }
    let (target, commit) = accepted.ok_or_else(|| {
        last_incompatible.unwrap_or_else(|| {
            capabilities::failure(
                "capability_fallback_exhausted",
                "No compatible capability fallback account is available",
            )
        })
    })?;
    // Retain the full, validated evidence while changing only the upstream owner.
    context.start_rebuild_generation(&plan);
    let trace = CapabilityFallbackTrace {
        reason: reason.label().to_owned(),
        capabilities: request.required_capabilities.clone(),
        from_account_id: selected.account_id.clone(),
        from_model: selected.model.clone(),
        to_account_id: target.account_id.clone(),
        to_model: target.model.clone(),
    };
    Ok(Selection {
        commit,
        context,
        route: target,
        request,
        headers: plan.headers.clone(),
        body: plan.body.clone(),
        plan: Some(plan),
        trace: Some(trace),
        enabled: true,
    })
}

pub(crate) async fn retry(state: &AppState, prepared: &mut Prepared) -> Result<bool, ServiceError> {
    retry_for(state, prepared, Reason::Unsupported).await
}

pub(crate) async fn retry_audio(state: &AppState, prepared: &mut Prepared) -> Result<bool, ServiceError> {
    match retry_for(state, prepared, Reason::AstraAudio).await {
        // No safe replacement: pass back the genuine provider response.
        Err(error) if error.code.starts_with("capability_fallback_") => Ok(false),
        result => result,
    }
}

async fn retry_for(state: &AppState, prepared: &mut Prepared, reason: Reason) -> Result<bool, ServiceError> {
    if !prepared.capability_fallback_enabled {
        return Ok(false);
    }
    let execution = prepared.execution.renew_open();
    let switched = execution
        .clone()
        .run(super::super::execution::prepare(
            state,
            retry_inner(state, prepared, reason),
        ))
        .await?;
    if switched {
        prepared.execution = execution;
    }
    Ok(switched)
}

async fn retry_inner(state: &AppState, prepared: &mut Prepared, reason: Reason) -> Result<bool, ServiceError> {
    let body = prepared.replay_body().clone();
    let headers = prepared.replay_headers().clone();
    let context = inspect_mode(state, &prepared.caller, &headers, &body, true).await?;
    prepared.route.permit = None;
    let caller = prepared.caller.clone();
    let selection = match select(
        state,
        &caller,
        &headers,
        body,
        context,
        prepared.route.clone(),
        prepared.request.clone(),
        prepared.transport_pinned,
        true,
        reason,
    )
    .await
    {
        Ok(selection) => selection,
        // The caller still owns the original pre-execution rejection. Keep its
        // status, tool parameter and explanation if no replacement was found.
        Err(error) if error.code == "capability_fallback_no_compatible_account" => return Ok(false),
        Err(error) => return Err(error),
    };
    let Some(trace) = selection.trace else { return Ok(false) };
    let mut next = finalize(
        state,
        &prepared.caller,
        &selection.headers,
        selection.body,
        selection.context,
        selection.route,
        selection.request,
        None,
        prepared.compact,
        false,
        prepared.multi_agent_policy.options.tools_prepared,
    )
    .await?;
    if reason == Reason::AstraAudio
        && (!super::super::request_compat::native_astra(&next.route)
            || next.route.account_id != trace.to_account_id
            || !next.request.required_capabilities.iter().any(|id| id == "audio_input"))
    {
        return Ok(false);
    }
    if let Some(commit) = selection.commit {
        next.route.session_affinity = commit.await;
    }
    next.source_body = prepared.source_body.clone();
    next.source_headers = prepared.source_headers.clone();
    next.rebuild_plan = selection.plan;
    next.rebuild_applied = true;
    next.capability_fallback = Some(trace);
    *prepared = next;
    Ok(true)
}
