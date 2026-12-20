//! A request-local fence for repeated transport failures before response headers.
//! Successful streams retain their own idle limits and have no new total timer.
use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

use tokio::{sync::watch, time::Instant};

use super::connection_error::LARGE_REQUEST_BYTES;
use super::contract::{ExecutionPolicy, ServiceError};

pub(super) const CODE: &str = "network_recovery_exhausted";
pub(super) const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);
pub(super) const DEFAULT_MAX_FAILURES: u8 = 12;
pub(super) const MAX_UNSENT_CONNECT_FAILURES: u32 = 32;
const LARGE_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const LARGE_REQUEST_MAX_FAILURES: u32 = 2;

#[derive(Clone, Copy, Default)]
struct State {
    started: Option<Instant>,
    deadline: Option<Instant>,
    failures: u32,
    transport_failures: u32,
    unsent_connect_failures: u32,
    exhausted: bool,
    last_code: Option<&'static str>,
}

impl State {
    fn cap_large_request(&mut self, window: Duration) {
        if let (Some(started), Some(deadline)) = (self.started, self.deadline) {
            self.deadline = Some(deadline.min(started + window));
        }
        self.exhausted |= self.failures >= LARGE_REQUEST_MAX_FAILURES;
    }
}

#[derive(Clone)]
pub(super) struct Budget {
    state: watch::Sender<State>,
    request_bytes: Arc<AtomicU64>,
    large_window: Duration,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            state: watch::channel(State::default()).0,
            request_bytes: Arc::new(AtomicU64::new(0)),
            large_window: LARGE_REQUEST_TIMEOUT,
        }
    }
}

impl Budget {
    // Set once before routing. Preserve any shorter outer policy deadline
    // and the original two-failure fence. No new retry eligibility is granted.
    pub(super) fn set_large_window(&mut self, window: Duration) {
        self.large_window = window.clamp(LARGE_REQUEST_TIMEOUT, DEFAULT_TIMEOUT);
    }

    pub(super) fn observe_request_bytes(&self, bytes: u64) {
        let previous = self.request_bytes.fetch_max(bytes, Ordering::Relaxed);
        if previous < LARGE_REQUEST_BYTES && bytes >= LARGE_REQUEST_BYTES {
            // A replacement route can serialize a larger body. Shorten an
            // already-armed window from its original start.
            self.state.send_modify(|s| s.cap_large_request(self.large_window));
        }
    }

    pub(super) fn request_bytes(&self) -> u64 {
        self.request_bytes.load(Ordering::Relaxed)
    }

    pub(super) fn is_large_request(&self) -> bool {
        self.request_bytes() >= LARGE_REQUEST_BYTES
    }

    /// Actual HTTP headers end a continuous transport-failure episode. In
    /// particular, a later quota/auth/capacity reply must retain its own policy
    /// instead of inheriting an old network timer.
    pub(super) fn recovered(&self) {
        self.state.send_replace(State::default());
    }

    /// Count typed transport failures only. A quota/auth/server status does not
    /// arm the network timer or consume its failure count. Refreshing a route
    /// must never replace this request-local state.
    pub(super) fn observe(&self, error: &ServiceError, policy: &ExecutionPolicy) {
        self.observe_failure(error, policy, false);
    }

    /// The caller must prove both a transient connect failure and no earlier
    /// dispatched request. This is never permission to replay a sent request.
    /// It shares the original deadline. Large requests also share the failure
    /// cap with stream and unknown-send failures.
    pub(super) fn observe_unsent_connect(&self, error: &ServiceError, policy: &ExecutionPolicy) {
        self.observe_failure(error, policy, true);
    }

    fn observe_failure(&self, error: &ServiceError, policy: &ExecutionPolicy, unsent: bool) {
        if error.transport_failure_kind().is_none() {
            return;
        }
        self.state.send_modify(|state| {
            let timeout = if policy.network_recovery_timeout.is_zero() {
                DEFAULT_TIMEOUT
            } else {
                policy.network_recovery_timeout
            };
            let started = *state.started.get_or_insert_with(Instant::now);
            state.deadline.get_or_insert_with(|| started + timeout);
            state.failures = state.failures.saturating_add(1);
            state.last_code = Some(error.code);
            if unsent {
                state.unsent_connect_failures = state.unsent_connect_failures.saturating_add(1);
                state.exhausted |= state.unsent_connect_failures >= MAX_UNSENT_CONNECT_FAILURES;
            } else {
                state.transport_failures = state.transport_failures.saturating_add(1);
                state.exhausted |= state.transport_failures
                    >= u32::from(policy.network_recovery_max_failures.max(1));
            }
            if self.is_large_request() {
                state.cap_large_request(self.large_window);
            }
        });
    }

    pub(super) fn connect_backoff(&self) -> Duration {
        let failures = self.state.borrow().unsent_connect_failures;
        Duration::from_millis(500)
            .saturating_mul(1u32 << failures.saturating_sub(1).min(4))
            .min(Duration::from_secs(5))
    }

    pub(super) fn stop_reason(&self) -> super::diagnostics::ConnectionRecoveryStopReason {
        if self.state.borrow().exhausted {
            super::diagnostics::ConnectionRecoveryStopReason::FailureLimit
        } else {
            super::diagnostics::ConnectionRecoveryStopReason::RecoveryDeadline
        }
    }

    pub(super) fn check(&self) -> Result<(), ServiceError> {
        let state = *self.state.borrow();
        if state.exhausted || state.deadline.is_some_and(|at| Instant::now() >= at) {
            Err(self.error())
        } else {
            Ok(())
        }
    }

    /// The watcher is outside send_inner's mutable tracker borrow. It also
    /// bounds a stalled route refresh/backoff after the first network failure.
    /// Dropping it after headers succeed never cancels an active response body.
    pub(super) async fn wait(&self) {
        let mut changes = self.state.subscribe();
        loop {
            let state = *changes.borrow_and_update();
            if state.exhausted {
                return;
            }
            match state.deadline {
                Some(at) => tokio::select! {
                    _ = tokio::time::sleep_until(at) => {
                        // Headers can reset the episode in the same tick that
                        // this old timer becomes ready. Recheck the live state.
                        if self.check().is_err() { return; }
                    },
                    result = changes.changed() => if result.is_err() { return; },
                },
                None => {
                    if changes.changed().await.is_err() {
                        return;
                    }
                }
            }
        }
    }

    pub(super) fn error(&self) -> ServiceError {
        let state = *self.state.borrow();
        let request_bytes = self.request_bytes();
        let locale = crate::modules::config::get_user_config().language;
        let large_request = request_bytes >= LARGE_REQUEST_BYTES;
        let message = if large_request {
            let size = super::connection_error::format_request_size_mb(request_bytes);
            crate::modules::i18n::translate(
                &locale,
                "common.networkErrors.recoveryExhaustedLargeRequest",
                &[("size", &size)],
            )
        } else {
            crate::modules::i18n::translate(&locale, "common.networkErrors.recoveryExhausted", &[])
        };
        let mut details = serde_json::json!({
            "type": "server_error", "code": CODE,
            "transport_failures": state.failures, "last_error_code": state.last_code,
        });
        if large_request {
            details["request_bytes"] = serde_json::json!(request_bytes);
        }
        ServiceError::new(504, CODE, message).with_error_details(details)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_upload_window_preserves_shorter_policy_and_failure_limit() {
        for (outer, expected) in [(120, 60), (15, 15), (0, 60)] {
            let mut budget = Budget::default();
            budget.observe_request_bytes(LARGE_REQUEST_BYTES);
            budget.set_large_window(Duration::from_secs(60));
            let policy = ExecutionPolicy {
                network_recovery_timeout: Duration::from_secs(outer),
                ..Default::default()
            };
            let failure = ServiceError::new(504, "upstream_connect_timeout", "");
            budget.observe(&ServiceError::new(503, "upstream_http_error", ""), &policy);
            assert!(budget.state.borrow().started.is_none());
            budget.observe_unsent_connect(&failure, &policy);
            let state = *budget.state.borrow();
            assert_eq!(state.deadline, state.started.map(|at| at + Duration::from_secs(expected)));
            assert!(!state.exhausted);
            budget.observe(&failure, &policy);
            assert!(budget.state.borrow().exhausted);
            budget.recovered();
            assert!(budget.state.borrow().deadline.is_none());
            assert!(budget.check().is_ok());
        }
    }

    #[test]
    fn oversized_request_shares_the_retry_cap_across_failure_kinds() {
        let budget = Budget::default();
        let policy = ExecutionPolicy::default();
        let failure = ServiceError::new(504, "upstream_connect_timeout", "");

        budget.observe_unsent_connect(&failure, &policy);
        let start = budget.state.borrow().started.unwrap();
        budget.observe_request_bytes(LARGE_REQUEST_BYTES);
        assert_eq!(
            budget.state.borrow().deadline,
            Some(start + Duration::from_secs(30))
        );
        assert!(budget.check().is_ok());
        budget.observe(&failure, &policy);
        let error = budget.check().unwrap_err();
        assert_eq!(error.code, CODE);
        assert_eq!(error.response_error.unwrap()["transport_failures"], 2);
        assert!(!error.credential_scope);
    }

    #[test]
    fn oversized_connect_failures_respect_a_shorter_configured_deadline() {
        let budget = Budget::default();
        budget.observe_request_bytes(LARGE_REQUEST_BYTES);
        let policy = ExecutionPolicy {
            network_recovery_timeout: Duration::from_secs(10),
            ..Default::default()
        };
        let failure = ServiceError::new(504, "upstream_connect_timeout", "");

        budget.observe_unsent_connect(&failure, &policy);
        let state = *budget.state.borrow();
        assert_eq!(
            state.deadline,
            state.started.map(|at| at + Duration::from_secs(10))
        );
        assert!(budget.check().is_ok());
        budget.observe_unsent_connect(&failure, &policy);
        assert_eq!(budget.check().unwrap_err().code, CODE);
    }
}
