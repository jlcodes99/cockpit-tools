//! Bounded native stream recovery after control metadata.
//!
//! Stage 1 (`http::prefetch`) privately holds control frames up to `MAX_HOLD`
//! so sub-250ms disconnects retry without exposing an abandoned response ID.
//! Stage 2 (`Candidate` + `Fence`) handles disconnects after `MAX_HOLD` has
//! already flushed control frames to a Codex client, replaying the exact
//! frozen request at most twice on the same account before any business output.
use super::{
    contract::{ExecutionPolicy, Route, ServiceError, WireApi},
    deadline::{self, Deadline},
    events::{SseDecoder, SseFrame},
    http::HttpResponseStream,
    lifecycle::{stopping_error, RequestTracker},
    mapping::Prepared,
    server::AppState,
};
use serde_json::Value;
use std::sync::{Arc, Mutex};

pub(super) const MAX_REOPENS: u64 = 2;

/// Cap retained wire bodies for post-`MAX_HOLD` recovery so concurrent large
/// multimodal uploads do not pin unbounded memory until first token output.
pub(super) const MAX_CAPTURED_BODY_BYTES: usize = 32 * 1024 * 1024;

pub(super) struct Candidate {
    request: reqwest::Request,
    route: Route,
    captured: tokio::time::Instant,
    context: super::multi_agent_compat::Context,
    pub(super) raw_proof: Option<RawProof>,
}

/// Native namespace/plaintext restoration can hide partial raw frames behind
/// activity comments. Preserve proof from the original decoder before restore.
#[derive(Clone)]
pub(super) struct RawProof(Arc<Mutex<RawState>>);

struct RawState {
    allowed: bool,
    boundary: bool,
    events: usize,
    bytes: usize,
    transport_failed: bool,
}

impl RawProof {
    pub(super) fn new() -> Self {
        Self(Arc::new(Mutex::new(RawState {
            allowed: true,
            boundary: false,
            events: 0,
            bytes: 0,
            transport_failed: false,
        })))
    }

    pub(super) fn observe(&self, frames: &[SseFrame], decoder: &SseDecoder, bytes: usize) {
        let Ok(mut proof) = self.0.lock() else {
            return;
        };
        proof.bytes = proof.bytes.saturating_add(bytes);
        proof.boundary = decoder.at_frame_boundary();
        for frame in frames {
            proof.allowed &= control_frame(frame);
            proof.events += usize::from(frame.value.is_some());
        }
        proof.allowed &= proof.bytes < super::bootstrap::MAX_BYTES
            && proof.events < super::bootstrap::MAX_EVENTS;
    }

    pub(super) fn deny(&self) {
        if let Ok(mut proof) = self.0.lock() {
            proof.allowed = false;
        }
    }

    pub(super) fn transport_failure(&self, error: &ServiceError) {
        if let Ok(mut proof) = self.0.lock() {
            proof.transport_failed =
                error.code == "upstream_stream_error" && error.transport_failure_kind().is_some();
        }
    }

    pub(super) fn permits(&self, error: &ServiceError) -> bool {
        self.0.lock().is_ok_and(|proof| {
            proof.allowed
                && proof.boundary
                && proof.events > 0
                && (error.code != "upstream_stream_error" || proof.transport_failed)
        })
    }
}

/// The observed stream frames determine whether a Responses turn can reopen.
pub(super) fn replay_safe_after_metadata(prepared: &Prepared, effective: &Value) -> bool {
    prepared.route.wire_api == WireApi::Responses
        && !prepared.compact
        && prepared.raw_chat.is_none()
        && prepared.image_route_request.is_none()
        && !prepared.request.image_generation_requested
        && prepared.request.auxiliary.is_none()
        && effective.is_object()
}

fn post_publish_eligible(prepared: &Prepared, effective: &Value) -> bool {
    replay_safe_after_metadata(prepared, effective)
        && prepared.source_body["stream"] == true
        && effective["stream"] == true
        && super::output_error::is_codex_client(&prepared.source_headers)
}

impl Candidate {
    pub(super) fn capture(
        prepared: &Prepared,
        effective: &Value,
        request: &reqwest::Request,
    ) -> Option<Box<Self>> {
        if !post_publish_eligible(prepared, effective) {
            return None;
        }
        let bytes = request.body()?.as_bytes()?;
        if bytes.len() > MAX_CAPTURED_BODY_BYTES {
            return None;
        }
        let request = request.try_clone()?;
        let mut route = prepared.route.clone();
        // A frozen request must not retain a semaphore permit during refresh.
        route.permit = None;
        Some(Box::new(Self {
            request,
            route,
            captured: tokio::time::Instant::now(),
            context: prepared.multi_agent_context.clone(),
            raw_proof: None,
        }))
    }

    fn same_route(&self, route: &Route) -> bool {
        let old = &self.route;
        old.account_id == route.account_id
            && old.continuity_id() == route.continuity_id()
            && old.owner_id == route.owner_id
            && old.base_url == route.base_url
            && old.model == route.model
            && old.wire_api == route.wire_api
            && old.chatgpt == route.chatgpt
            && old.chatgpt_plan == route.chatgpt_plan
            && [
                "authorization",
                "x-api-key",
                "api-key",
                "chatgpt-account-id",
            ]
            .iter()
            .all(|name| old.headers.get(*name) == route.headers.get(*name))
            && old.proxy_url == route.proxy_url
            && old.proxy_route == route.proxy_route
            && old.official_authorization_revision == route.official_authorization_revision
            && old.official_registration_id == route.official_registration_id
            && old.official_fallback_registration_id == route.official_fallback_registration_id
            && old.official_fallback_authorization_revision
                == route.official_fallback_authorization_revision
            && old.authorization_scope_fingerprint == route.authorization_scope_fingerprint
            && old.installation_profile == route.installation_profile
            && old.default_service_tier == route.default_service_tier
    }

    /// Execute the exact immutable request once. Do not enter the generic send
    /// loop, compression fallback, schema fallback, or account retry machinery.
    pub(super) async fn reopen(
        mut self: Box<Self>,
        state: &Arc<AppState>,
        prepared: &mut Prepared,
        tracker: &mut RequestTracker,
        error: &ServiceError,
        policy: &ExecutionPolicy,
        total: Deadline,
        generation: u64,
    ) -> Result<(HttpResponseStream, Option<Box<Self>>), ServiceError> {
        if state.stop.stopped() {
            return Err(stopping_error());
        }
        let total = tracker.overload.deadline(total);
        if tokio::time::Instant::now() >= total {
            return Err(super::retry::total_timeout());
        }
        tracker.attempt_error(error);
        tracker.network_recovery.observe(error, policy);
        tracker.network_recovery.check()?;
        let recovery = tracker.network_recovery.clone();
        tracker.release_route();
        prepared.route.permit = None;
        let mut stop = state.stop.clone();
        tokio::select! {
            biased;
            _ = stop.wait() => Err(stopping_error()),
            _ = deadline::sleep_until(total) => Err(super::retry::total_timeout()),
            _ = recovery.wait() => Err(recovery.error()),
            result = async {
                let backoff = policy.retry_base_delay.min(policy.retry_max_delay)
                    .saturating_mul(1 << generation);
                super::retry::delay(state, backoff, policy.retry_max_delay.max(backoff), total).await?;
                prepared.execution = prepared.execution.renew_open();
                super::retry::renew_transport_after_failure(state, prepared, tracker, error).await?;
                if !self.same_route(&prepared.route) {
                    return Err(ServiceError::new(
                        409,
                        "transport_route_changed",
                        "Stream recovery cannot change the route or authorization of a frozen request",
                    ));
                }
                tracker.check_quota_before_send()?;
                let mut request = self.request.try_clone().expect("captured reusable request");
                if let Some(timeout) = request.timeout().copied() {
                    let remaining = timeout.saturating_sub(self.captured.elapsed());
                    if remaining.is_zero() {
                        return Err(super::retry::total_timeout());
                    }
                    *request.timeout_mut() = Some(remaining);
                }
                let opening = super::request_upload::Opening::new(
                    total.cap(prepared.execution.prepare_deadline()),
                    total,
                    policy.open_timeout,
                );
                let progress = super::request_upload::Opening::eligible(&request, true);
                let body_len = request
                    .body()
                    .and_then(reqwest::Body::as_bytes)
                    .map_or(0, <[u8]>::len);
                tracker.begin_attempt("http");
                tracker.upstream_request_bytes(body_len);
                tracker.upstream_headers(request.headers());
                tracker.quota_request_started();
                let keep_candidate = generation + 1 < MAX_REOPENS;
                let request = opening.track(request, true);
                let request = if keep_candidate { request } else { single_dispatch(request) };
                let response = opening
                    .run_if(progress, prepared.route.client.execute(request))
                    .await
                    .map_err(|_| {
                        if tokio::time::Instant::now() >= total {
                            super::retry::total_timeout()
                        } else {
                            super::connection_error::timeout_with_request_bytes(
                                &prepared.route,
                                tracker.max_request_bytes(),
                            )
                        }
                    })?
                    .map_err(|err| {
                        super::connection_error::request_with_request_bytes(
                            &prepared.route,
                            &err,
                            tracker.max_request_bytes(),
                        )
                    })?;
                let response = super::http_compression::decode_response(response)?;
                tracker.upstream_http_version(response.version());
                tracker.upstream_response_headers(response.headers());
                tracker.quota_headers(response.headers());
                let status = response.status();
                let headers = response.headers().clone();
                super::mapping::observe_headers(state, prepared, &headers).await?;
                // The raw decoder must certify each attempt independently.
                self.raw_proof = self.raw_proof.is_some().then(RawProof::new);
                let upstream = super::upstream::canonical_stream(
                    state,
                    response,
                    &prepared.route,
                    false,
                    prepared.grok_context.clone(),
                    prepared.plan_tools_context.clone(),
                    self.context.clone(),
                    &prepared.body,
                    super::anthropic_search_cache::scope(prepared),
                    policy.idle_timeout,
                    self.raw_proof.clone(),
                )
                .await?;
                if !status.is_success() {
                    let bytes =
                        super::http::read_bounded(state, upstream.bytes, tracker, policy, total)
                            .await?;
                    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
                    tracker.capture_upstream_error(status.as_u16(), &value);
                    return Err(super::output_error::event_failure(&value, status.as_u16())
                        .with_retry_after(super::events::retry_after_headers(&headers)));
                }
                if !upstream.is_sse {
                    return Err(ServiceError::new(
                        502,
                        "invalid_upstream_response",
                        "Stream recovery requires a Responses event stream",
                    ));
                }
                tracker.network_recovery.recovered();
                Ok((
                    HttpResponseStream {
                        status,
                        headers,
                        bytes: upstream.bytes,
                        is_sse: true,
                        canonical: None,
                    },
                    keep_candidate.then_some(self),
                ))
            } => result,
        }
    }
}

fn single_dispatch(mut request: reqwest::Request) -> reqwest::Request {
    let body = request.body_mut().take().expect("captured reusable body");
    *request.body_mut() = Some(reqwest::Body::wrap(body));
    request
}

#[derive(Default)]
pub(super) struct Fence {
    candidate: Option<Box<Candidate>>,
    events: usize,
    bytes: usize,
    published: bool,
}

impl Fence {
    pub(super) fn new(candidate: Option<Box<Candidate>>) -> Self {
        Self {
            candidate,
            ..Default::default()
        }
    }

    pub(super) fn observe(&mut self, frame: &SseFrame) {
        if self.candidate.is_none() {
            return;
        }
        self.bytes = self.bytes.saturating_add(frame.bytes.len());
        if self.bytes >= super::bootstrap::MAX_BYTES || !control_frame(frame) {
            self.candidate = None;
            return;
        }
        if frame.value.is_some() {
            self.events += 1;
            self.published = true;
            if self.events >= super::bootstrap::MAX_EVENTS {
                self.candidate = None;
            }
        }
    }

    pub(super) fn discard(&mut self) {
        self.candidate = None;
    }

    pub(super) fn take(
        &mut self,
        error: &ServiceError,
        decoder: &SseDecoder,
        generation: u64,
    ) -> Option<Box<Candidate>> {
        if recoverable_disconnect(error)
            && self.published
            && generation < MAX_REOPENS
            && decoder.at_frame_boundary()
            && self.candidate.as_ref().is_some_and(|candidate| {
                candidate
                    .raw_proof
                    .as_ref()
                    .is_none_or(|proof| proof.permits(error))
            })
        {
            self.candidate.take()
        } else {
            self.candidate = None;
            None
        }
    }
}

pub(super) fn recoverable_disconnect(error: &ServiceError) -> bool {
    matches!(
        error.code,
        "incomplete_upstream_stream" | "upstream_idle_timeout"
    ) || (error.code == "upstream_stream_error" && error.transport_failure_kind().is_some())
}

pub(super) fn control_frame(frame: &SseFrame) -> bool {
    if frame.identity_event.is_some() {
        return false;
    }
    let Some(value) = &frame.value else {
        return frame
            .bytes
            .split(|byte| *byte == b'\n')
            .all(|line| line.trim_ascii().is_empty() || line.trim_ascii_start().starts_with(b":"));
    };
    let Some(kind) = value["type"].as_str() else {
        return false;
    };
    if !matches!(
        kind,
        "response.created"
            | "response.queued"
            | "response.in_progress"
            | "keepalive"
            | "codex.rate_limits"
            | "codex.response.metadata"
            | "response.metadata"
            | "response.subscription_usage"
            | "responsesapi.timing"
    ) || !super::bootstrap::pre_execution(value)
    {
        return false;
    }
    let mut declared = false;
    for line in frame.bytes.split(|byte| *byte == b'\n') {
        if let Some(event) = line.trim_ascii().strip_prefix(b"event:") {
            if declared || event.trim_ascii() != kind.as_bytes() {
                return false;
            }
            declared = true;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_candidate_stays_off_the_inline_stream_state() {
        assert_eq!(
            std::mem::size_of::<Option<Box<Candidate>>>(),
            std::mem::size_of::<usize>()
        );
        assert!(
            std::mem::size_of::<Fence>() <= 64,
            "large recovery state must be heap-owned"
        );
    }

    #[test]
    fn raw_proof_requires_the_source_failure_and_the_entire_batch_boundary() {
        let created = "data: {\"type\":\"response.created\",\"response\":{\"output\":[]}}\n\n";
        let mut error = ServiceError::new(502, "upstream_stream_error", "synthetic disconnect");
        error.transport_failure = Some(super::super::contract::TransportFailureKind::Network);
        for (tail, allowed) in [
            ("", true),
            (
                "data: {\"type\":\"response.function_call_arguments.delta\",\"delta\":\"{",
                false,
            ),
            (
                "data: {\"type\":\"response.output_text.delta\",\"delta\":\"business\"}\n\n",
                false,
            ),
        ] {
            let bytes = format!("{created}{tail}");
            let mut decoder = SseDecoder::new(1024 * 1024);
            let frames = decoder.push_frames(bytes.as_bytes()).unwrap();
            let proof = RawProof::new();
            proof.observe(&frames, &decoder, bytes.len());
            assert!(
                !proof.permits(&error),
                "metadata alone never certifies a source failure"
            );
            proof.transport_failure(&error);
            assert_eq!(proof.permits(&error), allowed, "{tail}");
            proof.deny();
            assert!(!proof.permits(&error));
        }
    }

    #[tokio::test]
    async fn replay_body_cannot_be_cloned_by_the_http_client() {
        use axum::body::HttpBody;
        let request = reqwest::Client::new()
            .post("http://127.0.0.1/fixture")
            .body("exact synthetic body")
            .build()
            .unwrap();
        assert!(request.try_clone().is_some());
        let mut request = single_dispatch(request);
        assert!(request.try_clone().is_none());
        let body = request.body_mut().take().unwrap();
        assert_eq!(body.size_hint().exact(), Some(20));
        let bytes = axum::body::to_bytes(axum::body::Body::new(body), 1024)
            .await
            .unwrap();
        assert_eq!(&bytes[..], b"exact synthetic body");
    }

    #[test]
    fn only_complete_matching_control_frames_pass() {
        for ok in [
            "data: {\"type\":\"response.created\",\"response\":{\"output\":[]}}\n\n",
            "event: codex.rate_limits\ndata: {\"type\":\"codex.rate_limits\"}\n\n",
            "event: keepalive\ndata: {\"type\":\"keepalive\"}\n\n",
        ] {
            let mut decoder = SseDecoder::new(1024 * 1024);
            let frames = decoder.push_frames(ok.as_bytes()).unwrap();
            assert_eq!(frames.len(), 1);
            assert!(frames.iter().all(control_frame), "{ok}");
        }
        for bad in [
            "event: response.function_call_arguments.delta\ndata: {\"type\":\"response.created\",\"response\":{\"output\":[]}}\n\n",
            "event: response.output_item.added\n\n",
            "data: {\"type\":\"response.output_item.added\",\"item\":{\"type\":\"function_call\",\"arguments\":\"\"}}\n\n",
        ] {
            let mut decoder = SseDecoder::new(1024 * 1024);
            let frames = decoder.push_frames(bad.as_bytes()).unwrap();
            assert!(!frames.is_empty());
            assert!(frames.iter().any(|frame| !control_frame(frame)), "{bad}");
        }
        let event = b"event: response.function_call_arguments.delta\ndata: {\"type\":\"response.function_call_arguments.delta\",\"delta\":\"{\"}\n\n";
        for split in 1..event.len() {
            let mut decoder = SseDecoder::new(1024 * 1024);
            let frames = decoder.push_frames(&event[..split]).unwrap();
            assert!(
                !decoder.at_frame_boundary() || frames.iter().any(|frame| !control_frame(frame)),
                "split {split}"
            );
        }
    }
}
