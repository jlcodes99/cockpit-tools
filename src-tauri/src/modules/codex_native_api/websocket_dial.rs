// Connection attempts share a clock only until an upstream handshake succeeds.
// A server response, including 401/429, starts a separate policy decision.
use super::super::{contract::{Route, TransportIdentity}, retry};
use super::{
    mapping, AppState, Deadline, ExecutionPolicy, OpeningRetries, Prepared, RequestTracker,
    ServiceError,
};
use std::{collections::HashSet, time::Duration};
use tokio::time::Instant;

// Compare the configured transport, never the account or a user-supplied
// diagnostic label. Keep this local to the request; proxy URLs can be secret.
#[derive(PartialEq, Eq, Hash)]
struct Path {
    proxy: Option<[u8; 32]>,
    origin: String,
}

impl Path {
    fn of(route: &Route) -> Self {
        let base = route
            .websocket_endpoint
            .as_ref()
            .map_or(&route.base_url, |e| &e.base_url);
        let origin = reqwest::Url::parse(base)
            .map(|url| url.origin().ascii_serialization())
            .unwrap_or_else(|_| base.clone());
        Self {
            proxy: route.transport_identity.as_ref().and_then(|id| id.proxy_binding)
                .or_else(|| route.proxy_url.as_deref().map(TransportIdentity::binding_id)),
            origin,
        }
    }
}

#[derive(Default)]
pub(super) struct Budget {
    window: Option<(Instant, Instant)>,
    attempts: usize,
    failed: HashSet<Path>,
    probed: bool,
    pub(super) switched: bool,
}

impl Budget {
    pub(super) fn begin(&mut self, policy: &ExecutionPolicy) -> Result<Duration, ServiceError> {
        let now = Instant::now();
        let (_, end) = *self
            .window
            .get_or_insert((now, now + policy.websocket_connect_budget));
        if now >= end {
            return Err(self.timeout());
        }
        self.attempts += 1;
        Ok(policy
            .websocket_connect_timeout
            .min(end.saturating_duration_since(now)))
    }

    fn timeout(&self) -> ServiceError {
        let elapsed = self
            .window
            .map_or(0, |(since, _)| since.elapsed().as_millis());
        ServiceError::new(504, "websocket_connect_timeout", format!(
            "WebSocket connection budget exhausted after {} attempts ({} ms including backoff). Check the upstream connection or proxy.",
            self.attempts, elapsed,
        ))
    }

    pub(super) fn finish(&mut self, tracker: &RequestTracker) {
        if !self.failed.is_empty() {
            tracker.clear_dial_activity();
        }
        *self = Self::default();
    }
}

pub(super) fn is_dial(error: &ServiceError) -> bool {
    matches!(
        error.code,
        "websocket_connect_timeout" | "websocket_connect_failed"
    )
}

pub(super) async fn recover(
    state: &AppState,
    prepared: &mut Prepared,
    tracker: &mut RequestTracker,
    policy: &ExecutionPolicy,
    deadline: Deadline,
    retries: &mut OpeningRetries,
    error: &ServiceError,
) -> Result<bool, ServiceError> {
    let Some((_, until)) = retries.dial.window else {
        return Ok(false);
    };
    if Instant::now() >= until {
        return Err(retries.dial.timeout());
    }
    tracker.dial_activity(false);
    retries.dial.switched = false;
    retries.dial.failed.insert(Path::of(&prepared.route));
    let result = tokio::time::timeout_at(
        until,
        Box::pin(async {
            let same_route = retries.send < policy.send_retries && !error.upstream_not_sent;
            let time_for_another =
                until.saturating_duration_since(Instant::now()) > policy.websocket_connect_timeout;
            // If a whole second dial would consume the remaining budget, give a
            // different exit a chance now. A single-account pool can still retry.
            if (!same_route || !time_for_another)
                && !retries.dial.probed
                && (error.upstream_not_sent
                    || retry::credential_limit_allows(policy, retries.credentials))
                && retry::can_switch_account(prepared)
            {
                retries.dial.probed = true;
                tracker.release_route();
                let replacement = mapping::retry_different_transport(state, prepared, |route| {
                    !retries.dial.failed.contains(&Path::of(route))
                })
                .await;
                match replacement {
                    Ok(true) => {
                        if !error.upstream_not_sent {
                            retries.credentials += 1;
                        }
                        retries.send = 0;
                        retries.status = 0;
                        retries.bootstrap = 0;
                        retries.refreshed = false;
                        retries.dial.probed = false;
                        retries.dial.switched = true;
                        tracker.routed(&prepared.caller, &prepared.route, &prepared.request.model);
                        tracker.routing_identity(&prepared.request);
                        tracker.track_rebuild(prepared.binding.rebuild_abort_handle());
                        tracker.prepared_metadata(prepared);
                        return Ok(true);
                    }
                    Err(e) if state.stop.stopped() || Instant::now() >= deadline => return Err(e),
                    Err(_) | Ok(false) => {}
                }
            }
            if !same_route {
                return Ok(false);
            }
            let delay = policy
                .retry_base_delay
                .saturating_mul(1u32 << u32::from(retries.send.min(8)));
            retries.send += 1;
            retry::delay(state, delay, policy.send_retry_max_delay, deadline).await?;
            retry::renew_transport_after_failure(state, prepared, tracker, error).await?;
            Ok(true)
        }),
    )
    .await;
    result.unwrap_or_else(|_| Err(retries.dial.timeout()))
}
