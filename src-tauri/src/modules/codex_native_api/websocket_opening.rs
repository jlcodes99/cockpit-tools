//! Policy for retrying only the opening phase of a WebSocket turn.
use super::{
    deadline, dial, mapping, stopping_error, upstream_connection_lost, AppState, Deadline,
    ExecutionPolicy, Prepared, QuotaFailover, RequestTracker, ServiceError, Value,
};
use super::super::{overload, quota_exhaustion, retry, upstream_errors};

#[derive(Default)]
pub(super) struct OpeningRetries {
    pub(super) dial: dial::Budget,
    pub(super) refreshed: bool,
    pub(super) credentials: usize,
    pub(super) send: u8,
    pub(super) status: u8,
    pub(super) bootstrap: u8,
    pub(super) cooldown_round: bool,
    pub(super) last_upstream_failure: Option<ServiceError>,
}

/// A local quota gate can skip a candidate only before inference is sent and
/// only where the same identity and history fences permit account replay.
pub(super) async fn retry_local_quota_opening(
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
            Err(_) => return Err(retry::total_timeout()),
        }
    }
    if !mapping::local_quota_prepared_replay_is_safe(prepared) { return Ok(false); }
    tracker.release_route();
    let mut stop = state.stop.clone();
    let replacement = tokio::select! {
        _ = stop.wait() => return Err(stopping_error()),
        result = deadline::timeout_at(deadline, mapping::retry_local_quota_account(state, prepared)) =>
            result.map_err(|_| retry::total_timeout())?,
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
pub(super) enum OpeningFailure {
    Send,
    Status,
    Bootstrap,
    Fatal,
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn retry_opening_failure(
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
        return Err(retry::total_timeout());
    }
    let exhausted = if matches!(kind, OpeningFailure::Status) && !error.upstream_not_sent {
        error.response_error.as_ref().and_then(quota_exhaustion::code)
    } else {
        None
    };
    if let Some(code) = exhausted {
        quota_exhaustion::record(state, tracker, &prepared.route, code, error.status, wait.max(error.retry_after), deadline).await?;
    }
    if matches!(kind, OpeningFailure::Fatal) || upstream_connection_lost(error) {
        return Ok(false);
    }
    if prepared.continuation_recovered {
        return Ok(false);
    }
    if error.code == upstream_errors::REQUEST_SCOPED {
        return Ok(false);
    }
    let model_capacity = matches!(kind, OpeningFailure::Status)
        && exhausted.is_none()
        && error.transient_rate_limit
        && !error.response_error.as_ref().is_some_and(overload::excluded);
    let overload = (policy.continuous_overload_retry || !error.transient_rate_limit)
        && matches!(kind, OpeningFailure::Status) && overload::failure(error);
    let failed_route = overload.then(|| {
        let mut route = prepared.route.clone();
        route.permit = None;
        route
    });
    let model_unavailable = error.code == "upstream_model_unavailable"
        || upstream_errors::model_unavailable_message(
            error.status,
            &error.message,
            &prepared.route.model,
        );
    if matches!(kind, OpeningFailure::Status)
        && error.status == 401
        && exhausted.is_none()
        && !retries.refreshed
        && !model_unavailable
        && retry::can_refresh_credentials(prepared)
    {
        tracker.release_route();
        let mut stop = state.stop.clone();
        let refresh = tokio::select! {
            _ = stop.wait() => return Err(stopping_error()),
            result = deadline::timeout_at(deadline, mapping::refresh(state, prepared)) => result.map_err(|_| retry::total_timeout())?,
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
    if matches!(kind, OpeningFailure::Send) && dial::is_dial(error) {
        return Box::pin(dial::recover(state, prepared, tracker, policy, deadline, retries, error)).await;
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
    if let Some((delay, maximum)) = backoff {
        retry::delay(state, delay, maximum, deadline).await?;
        if error.transport_failure_kind().is_some() {
            retry::renew_transport_after_failure(state, prepared, tracker, error).await?;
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
            }) => result.map_err(|_| retry::total_timeout())?,
        }
        tracker.mark_failure_cooldown_recorded(&prepared.route.account_id);
    }
    // Authentication failures and throttling must never spend network retries.
    // A self-contained opening can move to another route; opaque continuation
    // requests have a hard preferred account and cannot cross owner boundaries.
    let quota_rejection = error.status == 429 && !error.upstream_not_sent;
    let within_budget = model_capacity || exhausted.is_some() || error.upstream_not_sent
        || retry::credential_limit_allows(policy, retries.credentials);
    let can_switch = retry::can_switch_account(prepared);
    if quota_rejection && (!within_budget || !can_switch) {
        tracker.quota_failover(if prepared.execution.selected_account().is_some() {
            QuotaFailover::SelectedAccount
        } else if !within_budget {
            QuotaFailover::RetryLimit
        } else if prepared.request.capability_fallback_from.is_some() {
            QuotaFailover::NotReplayable
        } else {
            QuotaFailover::HistoryUnavailable
        });
    }
    if (exhausted.is_some() || model_unavailable
        || matches!(
            error.status,
            401 | 402 | 403 | 408 | 429 | 500 | 502 | 503 | 504
        ))
        && within_budget && can_switch
    {
        tracker.release_route();
        let mut stop = state.stop.clone();
        let replacement = tokio::select! {
            _ = stop.wait() => return Err(stopping_error()),
            result = deadline::timeout_at(deadline, mapping::retry_other_account(state, prepared)) => result.map_err(|_| retry::total_timeout())?,
        };
        if quota_rejection {
            tracker.quota_failover(match &replacement {
                Ok(()) => QuotaFailover::Switched,
                Err(e) if matches!(e.code, "no_available_account" | "account_cooling"
                    | "quota_reserved" | "usage_limit_reached") => QuotaFailover::NoCandidate,
                Err(_) => QuotaFailover::SelectionFailed,
            });
        }
        match replacement {
            Ok(()) => {
                if let Some(route) = &failed_route {
                    retry::note_failed_route(state,tracker,route,503,wait,error.credential_scope,Some(&error.message),deadline).await?;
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
        if let Some(recovery) = overload::retry(state,prepared,tracker,wait.max(error.retry_after),deadline,policy).await? {
            if policy.continuous_overload_retry {
                retries.credentials = usize::from(recovery == overload::RetryRoute::Alternate);
            }
            if recovery == overload::RetryRoute::Alternate {
                retries.send = 0;
                retries.status = 0;
                retries.bootstrap = 0;
                retries.refreshed = false;
            }
            return Ok(true);
        }
        retry::note_failed_route(state,tracker,route,503,wait,error.credential_scope,Some(&error.message),deadline).await?;
        return Ok(false);
    }
    if !model_capacity && exhausted.is_none()
        && matches!(kind, OpeningFailure::Status) && !retries.cooldown_round {
        retries.cooldown_round = true;
        if retry::cooldown_round(state, prepared, tracker, policy, deadline, error.status)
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
