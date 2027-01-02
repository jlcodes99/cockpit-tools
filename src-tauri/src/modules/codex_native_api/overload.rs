//! Bounded capacity and transient upstream recovery shared by all transports.
use std::time::Duration;

use serde_json::Value;

use super::{
    contract::{ExecutionPolicy, ServiceError},
    deadline::{self, Deadline},
    lifecycle::{stopping_error, RequestTracker},
    mapping::{self, Prepared},
    retry::{can_switch_account, credential_limit_allows},
    server::AppState,
};

#[path = "overload_diagnostics.rs"]
pub(super) mod diagnostics;

pub(super) const MAX_RETRIES: u8 = 3;
pub(super) const RECOVERY_WINDOW: Duration = Duration::from_secs(25);

pub(super) fn capacity_code(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "server_is_overloaded"
            | "server_overloaded"
            | "service_unavailable_error"
            | "flex_unavailable"
            | "queue_full"
            | "model_at_capacity"
            | "model_is_at_capacity"
            | "server_error"
            | "service_unavailable"
            | "temporarily_unavailable"
            | "bad_gateway"
            | "gateway_timeout"
            | "upstream_unavailable"
    )
}

pub(super) fn excluded(event: &Value) -> bool {
    let error = super::diagnostics::error_object(event);
    // Explicit quota/auth failures outrank a contradictory generic busy type.
    [error.get("code"), error.get("type"), event.get("code")]
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .any(|code| {
            matches!(
                code,
                "usage_limit_reached"
                    | "usage_limit_exceeded"
                    | "insufficient_quota"
                    | "quota_exceeded"
                    | "rate_limit_exceeded"
                    | "subscription_sharing_usage_limit_exceeded"
                    | "account_deactivated"
                    | "account_disabled"
                    | "account_suspended"
                    | "organization_deactivated"
                    | "invalid_api_key"
                    | "invalid_token"
            )
        })
}

pub(super) fn event(event: &Value) -> bool {
    if excluded(event) || super::upstream_errors::request_fault(503, event) {
        return false;
    }
    let error = super::diagnostics::error_object(event);
    [error.get("code"), error.get("type"), event.get("code")]
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .any(capacity_code)
        || error
            .get("message")
            .and_then(Value::as_str)
            .is_some_and(|message| {
                let message = message.to_ascii_lowercase();
                [
                    "model is at capacity",
                    "temporarily unavailable",
                    "service unavailable",
                    "bad gateway",
                    "gateway timeout",
                    "overloaded",
                ]
                .iter()
                .any(|phrase| message.contains(phrase))
            })
}

pub(super) fn failure(error: &ServiceError) -> bool {
    let capacity = capacity_code(error.code);
    error.response_error.as_ref().map_or(capacity, |value| {
        !excluded(value)
            && !super::upstream_errors::request_fault(503, value)
            && (capacity || event(value))
    })
}

#[derive(Default)]
pub(super) struct Budget {
    pub retries: u32,
    active: bool,
    pub started: Option<tokio::time::Instant>,
}

impl Budget {
    pub(super) fn recovered(&mut self) {
        self.active = false;
    }

    pub(super) fn continuous(&self) -> bool {
        self.active
    }

    pub(super) fn deadline(&self, deadline: Deadline) -> Deadline {
        if self.active {
            return deadline;
        }
        self.started
            .map_or(deadline, |start| deadline.min(start + RECOVERY_WINDOW))
    }
}

#[derive(PartialEq, Eq)]
pub(super) enum RetryRoute {
    Same,
    Alternate,
}

/// Retries before business output has been published.
pub(super) fn retry<'a>(
    state: &'a AppState,
    prepared: &'a mut Prepared,
    tracker: &'a mut RequestTracker,
    mut wait: Option<Duration>,
    deadline: Deadline,
    policy: &'a ExecutionPolicy,
) -> futures_util::future::BoxFuture<'a, Result<Option<RetryRoute>, ServiceError>> {
    Box::pin(async move {
        let continuous = policy.continuous_overload_retry;
        let mut maximum_wait = policy.retry_max_delay;
        let mut base = Duration::from_millis(300);
        if maximum_wait >= Duration::from_secs(1) {
            base = Duration::from_secs(1);
            maximum_wait = maximum_wait.max(Duration::from_secs(5));
        }
        if !continuous && tracker.overload.retries >= u32::from(MAX_RETRIES) {
            tracing::info!(
                target: "codex_api",
                "[NativeAPI][recovery] request_id={} category=overload early_exit_reason=overload_retry_budget_exhausted",
                tracker.diagnostic_request_id()
            );
            return Ok(None);
        }
        let start = *tracker
            .overload
            .started
            .get_or_insert_with(tokio::time::Instant::now);
        if continuous {
            tracker.overload.active = true;
        }
        let deadline = tracker.overload.deadline(deadline);
        if !continuous && (maximum_wait.is_zero() || wait.is_some_and(|hint| hint > maximum_wait)) {
            let reason = if maximum_wait.is_zero() {
                "retry_max_delay_zero"
            } else {
                "retry_after_exceeds_max_delay"
            };
            tracing::info!(
                target: "codex_api",
                "[NativeAPI][recovery] request_id={} category=overload early_exit_reason={}",
                tracker.diagnostic_request_id(),
                reason
            );
            return Ok(None);
        }
        if maximum_wait.is_zero() {
            maximum_wait = base;
        }
        tracker.release_route();
        prepared.route.permit = None;
        let mut stop = state.stop.clone();
        let mut backoff_step = tracker.overload.retries;
        let mut waited = Duration::ZERO;
        let result = tokio::select! {
            _ = stop.wait() => {
                tracing::info!(
                    target: "codex_api",
                    "[NativeAPI][recovery] request_id={} category=overload early_exit_reason=service_stopping",
                    tracker.diagnostic_request_id()
                );
                return Err(stopping_error());
            }
            result = deadline::timeout_at(deadline, async {
                loop {
                    let backoff = base.saturating_mul(1u32 << backoff_step.min(8));
                    let jitter = Duration::from_millis(u64::from(rand::random::<u8>()) % 151);
                    let delay = wait.unwrap_or_default().max((backoff + jitter).min(maximum_wait));
                    if deadline.instant().is_some_and(|end| delay >= end.saturating_duration_since(tokio::time::Instant::now())) {
                        tracing::info!(
                            target: "codex_api",
                            "[NativeAPI][recovery] request_id={} category=overload early_exit_reason=deadline_insufficient_for_backoff delay_ms={}",
                            tracker.diagnostic_request_id(),
                            delay.as_millis() as u64
                        );
                        return Ok(None);
                    }
                    tokio::time::sleep(delay).await;
                    waited = waited.saturating_add(delay);
                    if credential_limit_allows(policy, 0) && can_switch_account(prepared) {
                        prepared.request.excluded_account_ids.retain(|id| tracker.quota_exhausted_accounts.contains(id));
                        // Route preparation has a large future; keep it out of the timeout's poll frame.
                        match Box::pin(mapping::retry_other_account(state, prepared)).await {
                            Ok(()) => return Ok(Some(RetryRoute::Alternate)),
                            Err(error) => tracing::debug!(target: "codex_api",
                                "[NativeAPI][recovery] request_id={} result=alternate_unavailable code={} status={}",
                                tracker.diagnostic_request_id(), error.code, error.status),
                        }
                    }
                    let refreshed = deadline::timeout_at(
                        deadline.cap(tokio::time::Instant::now() + state.options.request_timeout),
                        Box::pin(mapping::refresh_transport(state, prepared)),
                    ).await;
                    match refreshed {
                        Ok(Ok(())) => return Ok(Some(RetryRoute::Same)),
                        Ok(Err(error))
                            if continuous
                                && matches!(
                                    error.code,
                                    "account_busy"
                                        | "account_cooling"
                                        | "chatgpt_plan_temporarily_unavailable"
                                ) =>
                        {
                            wait = error.retry_after;
                            backoff_step = backoff_step.saturating_add(1);
                        }
                        Ok(Err(error)) if continuous => {
                            tracing::info!(
                                target: "codex_api",
                                "[NativeAPI][recovery] request_id={} status={} early_exit_reason=refresh_transport_error code={}",
                                tracker.diagnostic_request_id(),
                                error.status,
                                error.code
                            );
                            return Err(error);
                        }
                        Ok(Err(error)) => {
                            tracing::info!(
                                target: "codex_api",
                                "[NativeAPI][recovery] request_id={} status={} early_exit_reason=refresh_transport_non_continuous_error code={}",
                                tracker.diagnostic_request_id(),
                                error.status,
                                error.code
                            );
                            return Ok(None);
                        }
                        Err(_) => {
                            tracing::info!(
                                target: "codex_api",
                                "[NativeAPI][recovery] request_id={} status=504 early_exit_reason=refresh_transport_timeout",
                                tracker.diagnostic_request_id()
                            );
                            return Ok(None);
                        }
                    }
                }
            }) => result,
        };
        match result {
            Ok(Ok(Some(route))) => {
                tracker.overload.retries = tracker.overload.retries.saturating_add(1);
                tracker.routed(&prepared.caller, &prepared.route, &prepared.request.model);
                tracker.routing_identity(&prepared.request);
                tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
                tracker.prepared_metadata(prepared);
                tracker.overload_retry(waited, start.elapsed());
                Ok(Some(route))
            }
            // Keep the original upstream error when local preparation cannot recover.
            _ if state.stop.stopped() => {
                tracing::info!(
                    target: "codex_api",
                    "[NativeAPI][recovery] request_id={} category=overload early_exit_reason=service_stopping",
                    tracker.diagnostic_request_id()
                );
                Err(stopping_error())
            }
            Ok(Err(error)) => Err(error),
            Err(_) => {
                tracing::info!(
                    target: "codex_api",
                    "[NativeAPI][recovery] request_id={} status=504 early_exit_reason=overload_deadline_expired",
                    tracker.diagnostic_request_id()
                );
                Ok(None)
            }
            Ok(Ok(None)) => Ok(None),
        }
    })
}
