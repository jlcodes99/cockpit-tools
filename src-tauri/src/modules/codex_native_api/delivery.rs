//! Responses/compact admission telemetry + listener-local, opt-in idempotency.
//! Only generated request IDs, enumerated phases, counters and timings are
//! emitted. No caller, prompt, URL, key, content digest or account is logged.
use super::{contract::ServiceError, diagnostics::DiagnosticContext};
use axum::http::HeaderMap;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::time::Instant;

const LIMIT: usize = 4096;
const REQUEUE_GUARD: Duration = Duration::from_secs(60);
const SENT_GUARD: Duration = Duration::from_secs(900);
type Key = [u8; 32];

/// On HTTP/1, immediately dropping a body still being uploaded can reset
/// the socket before a client receives its rejection. Never buffer, decode
/// or spool a duplicate. Cap time and bytes even for an unlimited listener.
pub(super) async fn discard_rejected_tail<E>(
    mut stream: impl futures_util::Stream<Item = Result<axum::body::Bytes, E>> + Unpin,
    mut stop: super::lifecycle::StopSignal,
) {
    use futures_util::StreamExt;
    let deadline = Instant::now() + Duration::from_secs(1);
    let mut left = 128usize * 1024 * 1024;
    while left > 0 && Instant::now() < deadline {
        tokio::select! {
            biased;
            _ = stop.wait() => break,
            _ = tokio::time::sleep_until(deadline) => break,
            next = stream.next() => match next {
                Some(Ok(chunk)) => left = left.saturating_sub(chunk.len()),
                _ => break,
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Entry {
    Running,
    Concluded { until: Instant, code: &'static str },
}
pub(super) struct Registry {
    map: Mutex<HashMap<Key, Entry>>,
    salt: [u8; 16],
}
impl Default for Registry {
    fn default() -> Self {
        Self {
            map: Mutex::new(HashMap::new()),
            salt: *uuid::Uuid::new_v4().as_bytes(),
        }
    }
}
pub(super) struct Claim {
    registry: Arc<Registry>,
    key: Key,
    // If the future unwinds, never treat a possibly sent request as retryable.
    sent: bool,
    recorded: bool,
}
impl Registry {
    pub(super) fn claim(
        self: &Arc<Self>,
        caller: &str,
        compact: bool,
        headers: &HeaderMap,
    ) -> Result<Option<Claim>, ServiceError> {
        let mut values = headers.get_all("idempotency-key").iter();
        let Some(raw) = values.next() else {
            return Ok(None);
        };
        if values.next().is_some()
            || raw.is_empty()
            || raw.as_bytes().len() > 256
            || raw.to_str().map_or(true, |v| v.trim().is_empty())
        {
            return Err(ServiceError::new(
                400,
                "invalid_idempotency_key",
                "Provide one nonempty Idempotency-Key (up to 256 bytes).",
            )
            .with_upstream_not_sent(true));
        }
        // Thread, turn, x-client-request-id and the body prefix are NOT request keys.
        let key: Key = Sha256::new()
            .chain_update(self.salt)
            .chain_update([u8::from(compact)])
            .chain_update((caller.len() as u64).to_le_bytes())
            .chain_update(caller.as_bytes())
            .chain_update(raw.as_bytes())
            .finalize()
            .into();
        let mut map = self.map.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        map.retain(|_, v| !matches!(v,Entry::Concluded{until,..} if *until<=now));
        if let Some(entry) = map.get(&key) {
            let code = match entry {
                Entry::Running => "request_in_progress",
                Entry::Concluded { code, .. } => *code,
            };
            // This copy is unsent. Never imply that the original was unsent.
            return Err(ServiceError::new(
                409,
                code,
                "Duplicate request blocked. Check the original outcome before proceeding.",
            )
            .with_upstream_not_sent(true));
        }
        if map.len() >= LIMIT {
            return Err(ServiceError::new(
                503,
                "request_key_capacity",
                "Local duplicate guard is at capacity. No request was sent.",
            )
            .with_upstream_not_sent(true));
        }
        map.insert(key, Entry::Running);
        Ok(Some(Claim {
            key,
            registry: self.clone(),
            sent: false,
            recorded: false,
        }))
    }
}
impl Claim {
    fn settle(&mut self, dispatched: bool, success: bool, code: Option<&str>, all_rejected: bool) {
        if self.recorded {
            return;
        }
        let mut map = self.registry.map.lock().unwrap_or_else(|e| e.into_inner());
        let terminal = if dispatched && !all_rejected {
            Some((
                SENT_GUARD,
                if success {
                    "request_already_completed"
                } else {
                    "request_outcome_unknown"
                },
            ))
        } else if !dispatched && code == Some("large_upload_queue_timeout") {
            Some((REQUEUE_GUARD, "local_queue_budget_spent"))
        } else {
            None
        };
        match terminal {
            Some((ttl, code)) => {
                map.insert(
                    self.key,
                    Entry::Concluded {
                        until: Instant::now() + ttl,
                        code,
                    },
                );
            }
            None => {
                map.remove(&self.key);
            }
        }
        self.recorded = true;
    }
}
impl Drop for Claim {
    fn drop(&mut self) {
        if !self.recorded {
            self.settle(self.sent, false, None, false);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Stage {
    Ingress,
    PrepareQueue,
    Reading,
    Routing,
    WireQueue,
    Opening,
    Headers,
    FirstEvent,
    Streaming,
    Rejecting,
}
pub(super) struct Delivery {
    pub(super) claim: Option<Claim>,
    pub(super) protected: bool,
    pub(super) execution_observed: bool,
    pub(super) compact: bool,
    stage: Stage,
    start: Instant,
    since: Instant,
    queue_ms: u64,
    wire_ms: u64,
    prefix_bytes: Option<u64>,
    announced_bytes: Option<u64>,
    decoded_bytes: Option<u64>,
    max_parallel: Option<usize>,
    depth: Option<usize>,
    limit: Option<usize>,
    threshold_mib: Option<u32>,
    first_attempt_ms: Option<u64>,
    last_headers_ms: Option<u64>,
    first_event_ms: Option<u64>,
    first_stream_ms: Option<u64>,
    last_http: Option<u16>,
    polled: Option<(u64, u64)>,
    throttles: u32,
    client_error: Option<(u16, &'static str)>,
}
impl Delivery {
    pub(super) fn new(compact: bool, announced_bytes: Option<u64>) -> Box<Self> {
        let now = Instant::now();
        Box::new(Self {
            claim: None,
            protected: compact,
            execution_observed: false,
            compact,
            stage: Stage::Ingress,
            start: now,
            since: now,
            queue_ms: 0,
            wire_ms: 0,
            prefix_bytes: None,
            announced_bytes,
            decoded_bytes: None,
            max_parallel: None,
            depth: None,
            limit: None,
            threshold_mib: None,
            first_attempt_ms: None,
            last_headers_ms: None,
            first_event_ms: None,
            first_stream_ms: None,
            last_http: None,
            polled: None,
            throttles: 0,
            client_error: None,
        })
    }
    fn accrue_wait(&mut self) {
        let elapsed = self.since.elapsed().as_millis() as u64;
        match self.stage {
            Stage::PrepareQueue => self.queue_ms += elapsed,
            Stage::WireQueue => self.wire_ms += elapsed,
            _ => {}
        }
        self.since = Instant::now();
    }
    pub(super) fn enter(&mut self, stage: Stage) {
        self.accrue_wait();
        self.stage = stage;
        let t = self.start.elapsed().as_millis() as u64;
        match stage {
            Stage::Opening => {
                if let Some(c) = &mut self.claim {
                    c.sent = true;
                }
                self.first_attempt_ms.get_or_insert(t);
                self.last_headers_ms = None;
                self.last_http = None;
                self.polled = None;
            }
            Stage::FirstEvent => {
                self.first_event_ms.get_or_insert(t);
            }
            Stage::Streaming => {
                self.first_stream_ms.get_or_insert(t);
            }
            _ => {}
        }
    }
    pub(super) fn admission(
        &mut self,
        prefix: u64,
        threshold: u32,
        maximum: usize,
        limit: usize,
        depth: usize,
    ) {
        self.enter(Stage::PrepareQueue);
        self.prefix_bytes = Some(prefix);
        self.threshold_mib = Some(threshold);
        self.max_parallel = Some(maximum);
        self.limit = Some(limit);
        self.depth = Some(depth);
        self.protected = true;
    }
    pub(super) fn body(&mut self, bytes: u64) {
        self.decoded_bytes = Some(bytes);
        self.enter(Stage::Routing);
    }
    pub(super) fn headers(&mut self, status: u16) {
        self.enter(Stage::Headers);
        self.last_headers_ms = Some(self.start.elapsed().as_millis() as u64);
        self.last_http = Some(status);
        self.throttles += u32::from(status == 429);
    }
    pub(super) fn progress(&mut self, counters: Option<(u64, u64)>) {
        self.polled = counters;
    }
    pub(super) fn client_error(&mut self, error: &ServiceError) {
        self.client_error = Some((error.status, error.code));
    }
    pub(super) fn cancelled(&mut self, stopping: bool) {
        self.client_error.get_or_insert(if stopping {
            (503, "service_stopping")
        } else {
            (499, "client_cancelled")
        });
    }
    pub(super) fn finish(
        mut self: Box<Self>,
        ctx: &DiagnosticContext,
        attempts: usize,
        status: u16,
        success: bool,
        code: Option<&str>,
    ) {
        // Finalization must not re-enter Opening and discard upload counters.
        self.accrue_wait();
        let success = success && self.client_error.is_none();
        let (client, reason) = self
            .client_error
            .map(|(s, c)| (s, Some(c)))
            .unwrap_or((status, code));
        let all_rejected = !success
            && !self.execution_observed
            && self.first_stream_ms.is_none()
            && attempts > 0
            // Identity or payload capture may be absent. Only an incomplete
            // attempt list, not missing personal data, rules out this proof.
            && ctx.attempts.len() == attempts
            && ctx
                .attempts
                .iter()
                .all(|a| matches!(a.status, Some(401 | 403 | 429)) && !a.success);
        if let Some(mut claim) = self.claim.take() {
            claim.settle(attempts > 0, success, reason, all_rejected);
        }
        let upstream_429 = self.throttles.max(
            ctx.attempts
                .iter()
                .filter(|a| a.status == Some(429))
                .count() as u32,
        );
        // Use bounded, structured attempt metadata only. A model rejection is
        // evidence for this attempt, never a permanent capability decision.
        let attempts_complete = ctx.attempts.len() == attempts;
        let model_rejections = ctx
            .attempts
            .iter()
            .filter(|a| {
                !a.success
                    && model_rejection(a.status.unwrap_or_default(), a.error_category.as_deref())
            })
            .count();
        let last_route = match ctx
            .attempts
            .last()
            .and_then(|a| a.authorization_route.as_deref())
        {
            Some("official") => "official",
            Some("local_gateway") => "local_gateway",
            _ => "unknown",
        };
        let same_upstream_model = ctx
            .attempts
            .first()
            .filter(|_| {
                attempts_complete
                    && attempts > 1
                    && ctx.attempts.iter().all(|a| !a.model_id.is_empty())
            })
            .map(|first| ctx.attempts.iter().all(|a| a.model_id == first.model_id));
        let result = classify(
            client,
            success,
            reason,
            attempts,
            self.last_http,
            ctx.connection_recovery.is_some(),
            self.stage,
        );
        tracing::info!(target:"codex_api",request_id=%ctx.request_id,compact=self.compact,
            phase=?self.stage, result, status=client, last_upstream_http=?self.last_http,
            attempts, upstream_429, recovered=success && attempts>1 && upstream_429>0,
            attempts_complete, model_rejections, last_route, same_upstream_model=?same_upstream_model,
            recovered_after_model_rejection=success && attempts>1 && model_rejections>0,
            queued_ms=self.queue_ms,wire_queue_ms=self.wire_ms,
            prefix_alloc_bytes=?self.prefix_bytes,announced_wire_bytes=?self.announced_bytes,
            decoded_bytes=?self.decoded_bytes,threshold_mib=?self.threshold_mib,
            configured_cap=?self.max_parallel,entry_limit=?self.limit,entry_waiters=?self.depth,
            dispatch_start_ms=?self.first_attempt_ms,headers_ms=?self.last_headers_ms,
            first_event_ms=?self.first_event_ms,stream_handoff_ms=?self.first_stream_ms,
            local_polled_total=?self.polled,elapsed_ms=self.start.elapsed().as_millis() as u64,
            "[NativeAPI][delivery_v1]");
    }
}
// Do not apply a free-text classifier to logs or infer availability from a
// bare 400/404. No upstream strings, model IDs or account IDs reach the trace.
fn model_rejection(status: u16, code: Option<&str>) -> bool {
    matches!(status, 400 | 404 | 422)
        && matches!(
            code,
            Some(
                "model_not_found"
                    | "model_not_supported"
                    | "model_not_found_error"
                    | "model_not_exist"
                    | "model_does_not_exist"
                    | "unknown_model"
                    | "upstream_model_unavailable"
                    | "official_model_unavailable"
            )
        )
}
fn classify(
    status: u16,
    success: bool,
    code: Option<&str>,
    attempts: usize,
    upstream: Option<u16>,
    dial: bool,
    stage: Stage,
) -> &'static str {
    if success {
        return "completed";
    }
    match code.unwrap_or("") {
        "large_upload_queue_timeout" => "queue_timeout",
        "large_upload_queue_full" => "queue_full",
        "large_upload_retry_busy" => "retry_queue_busy",
        "local_queue_budget_spent" => "queue_budget_spent",
        "request_in_progress" | "request_outcome_unknown" | "request_already_completed" => {
            "duplicate_blocked"
        }
        "service_stopping" => "service_stopping",
        "client_cancelled" | "client_disconnected" | "client_interrupted" => "client_cancelled",
        "quota_reserved" | "account_cooling" => "local_quota_or_cooldown",
        "account_busy" | "admission_timeout" | "account_queue_timeout" | "service_busy" => {
            "local_capacity"
        }
        "no_available_account" => "no_route",
        "usage_limit_reached"
        | "insufficient_quota"
        | "quota_exceeded"
        | "subscription_sharing_usage_limit_exceeded"
            if attempts > 0 && status == 429 =>
        {
            "upstream_quota"
        }
        "usage_limit_reached" if attempts == 0 => "local_quota",
        _ if attempts == 0
            && (model_rejection(status, code) || code == Some("model_not_allowed")) =>
        {
            "local_model_rejected"
        }
        _ if attempts > 0 && upstream == Some(status) && model_rejection(status, code) => {
            "upstream_model_rejected"
        }
        "request_body_timeout"
        | "invalid_compressed_body"
        | "request_too_large"
        | "invalid_json" => "ingress",
        _ if status == 499 && attempts > 0 && upstream == Some(499) => "upstream_499",
        _ if status == 499 => "client_cancelled",
        _ if attempts == 0 && dial => "dial_unsent",
        _ if attempts == 0 && matches!(stage, Stage::PrepareQueue | Stage::WireQueue) => {
            "admission_deadline"
        }
        _ if attempts == 0 => "local_unrouted",
        _ if upstream == Some(429) => "upstream_429",
        _ if matches!(upstream, Some(400..=599)) => "upstream_status",
        _ if stage == Stage::Streaming => "stream_interrupted",
        _ if upstream.is_none() => "open_outcome_unknown",
        _ => "response_incomplete",
    }
}
pub(super) fn no_automatic_retry(code: &str) -> bool {
    matches!(
        code,
        "large_upload_queue_timeout"
            | "large_upload_retry_busy"
            | "local_queue_budget_spent"
            | "request_in_progress"
            | "request_outcome_unknown"
            | "request_already_completed"
            | "request_key_capacity"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn rejection_drain_is_byte_bounded_time_bounded_and_interruptible() {
        use crate::modules::codex_native_api::lifecycle::StopSignal;
        use axum::body::Bytes;
        use futures_util::stream;
        let (tx, rx) = tokio::sync::watch::channel(false);
        let t = Instant::now();
        let mut count = 0;
        let chunk = Bytes::from(vec![0; 1024 * 1024]);
        let source = stream::iter((0..130).map(|_| {
            count += 1;
            Ok::<_, ()>(chunk.clone())
        }));
        discard_rejected_tail(source, StopSignal(rx.clone())).await;
        assert_eq!(count, 128);
        assert_eq!(t.elapsed(), Duration::ZERO);
        discard_rejected_tail(
            stream::pending::<Result<Bytes, ()>>(),
            StopSignal(rx.clone()),
        )
        .await;
        assert_eq!(t.elapsed(), Duration::from_secs(1));
        tx.send_replace(true);
        discard_rejected_tail(stream::pending::<Result<Bytes, ()>>(), StopSignal(rx)).await;
        assert_eq!(t.elapsed(), Duration::from_secs(1));
    }

    #[tokio::test(start_paused = true)]
    async fn final_trace_retains_upload_progress_and_only_uses_local_fields() {
        #[derive(Clone, Default)]
        struct Sink(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Sink {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let out = Sink::default();
        let writer = out.clone();
        let subscriber = tracing_subscriber::fmt()
            .without_time()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        let ctx = DiagnosticContext {
            request_id: uuid::Uuid::now_v7().to_string(),
            client_session_id: Some("privateSESSION".into()),
            client_chatgpt_account_id: Some("privateACCOUNT".into()),
            proxy_route: Some(serde_json::json!({"token":"privateSECRET","input":"privatePROMPT"})),
            ..Default::default()
        };
        let mut headers = HeaderMap::new();
        headers.insert("idempotency-key", "privateKEY".parse().unwrap());
        let mut d = Delivery::new(false, Some(22000000));
        d.claim = Arc::new(Registry::default())
            .claim("privateCALLER", false, &headers)
            .unwrap();
        d.admission(20971520, 20, 3, 1, 7);
        tokio::time::advance(Duration::from_millis(123)).await;
        d.body(22000000);
        d.enter(Stage::WireQueue);
        tokio::time::advance(Duration::from_millis(27)).await;
        d.enter(Stage::Opening);
        d.progress(Some((48000, 22000000)));
        tracing::subscriber::with_default(subscriber, || {
            d.finish(&ctx, 1, 504, false, Some("privateERROR"));
            let mut chain = ctx.clone();
            for (status, code) in [(429, "usage_limit_reached"), (400, "model_not_found")] {
                chain.attempts.push(
                    crate::modules::codex_native_api::diagnostics::DiagnosticAttempt {
                        status: Some(status),
                        error_category: Some(code.into()),
                        error_message: Some("privateERROR".into()),
                        model_id: "privateMODEL".into(),
                        account_id: format!("privateACCOUNT-{status}"),
                        authorization_route: Some("privateROUTE".into()),
                        ..Default::default()
                    },
                );
            }
            let mut rejected = Delivery::new(false, None);
            rejected.enter(Stage::Opening);
            rejected.headers(429);
            rejected.enter(Stage::Opening);
            rejected.headers(400);
            rejected.finish(&chain, 2, 400, false, Some("model_not_found"));
            chain.attempts.push(
                crate::modules::codex_native_api::diagnostics::DiagnosticAttempt {
                    success: true,
                    status: Some(200),
                    model_id: "privateMODEL".into(),
                    authorization_route: Some("local_gateway".into()),
                    ..Default::default()
                },
            );
            let mut recovered = Delivery::new(false, None);
            recovered.headers(200);
            recovered.finish(&chain, 3, 200, true, None);
        });
        let trace = String::from_utf8(out.0.lock().unwrap().clone()).unwrap();
        assert!(!trace.contains("private"));
        for field in [
            "[NativeAPI][delivery_v1]",
            ctx.request_id.as_str(),
            "queued_ms=123",
            "wire_queue_ms=27",
            "dispatch_start_ms=Some(150)",
            "open_outcome_unknown",
            "local_polled_total=Some((48000, 22000000))",
            "upstream_model_rejected",
            "attempts=2 upstream_429=1 recovered=false",
            "attempts=3 upstream_429=1 recovered=true",
            "attempts_complete=true model_rejections=1",
            "same_upstream_model=Some(true)",
            "recovered_after_model_rejection=true",
        ] {
            assert!(trace.contains(field), "missing field {field}");
        }
    }

    #[test]
    fn invalid_or_excess_keys_are_rejected_without_evicting_live_work() {
        let reg = Arc::new(Registry::default());
        let mut h = HeaderMap::new();
        h.insert("idempotency-key", "a".parse().unwrap());
        h.append("idempotency-key", "b".parse().unwrap());
        assert_eq!(reg.claim("c", false, &h).err().unwrap().status, 400);
        h.insert("idempotency-key", "k".repeat(257).parse().unwrap());
        assert_eq!(reg.claim("c", false, &h).err().unwrap().status, 400);
        let mut live = Vec::new();
        for i in 0..LIMIT {
            h.insert("idempotency-key", i.to_string().parse().unwrap());
            live.push(reg.claim("c", false, &h).unwrap().unwrap());
        }
        assert_eq!(reg.claim("c", false, &h).err().unwrap().status, 409);
        h.insert("idempotency-key", "new".parse().unwrap());
        assert_eq!(
            reg.claim("c", false, &h).err().unwrap().code,
            "request_key_capacity"
        );
        drop(live);
        assert!(reg.map.lock().unwrap().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn shared_queue_timeout_budget_is_keyed_bounded_and_not_thread_scoped() {
        let registry = Arc::new(Registry::default());
        let mut headers = HeaderMap::new();
        headers.insert("x-client-request-id", "one-thread".parse().unwrap());
        assert!(registry.claim("one", false, &headers).unwrap().is_none());
        headers.insert("idempotency-key", "one-task".parse().unwrap());
        let claim = || registry.claim("one", false, &headers);
        let mut key = claim().unwrap().unwrap();
        assert_eq!(claim().err().unwrap().code, "request_in_progress");
        drop(registry.claim("one", true, &headers).unwrap());
        drop(registry.claim("two", false, &headers).unwrap());
        let t = Instant::now();
        tokio::time::advance(Duration::from_secs(300)).await;
        key.settle(false, false, Some("large_upload_queue_timeout"), false);
        for _ in 0..2 {
            tokio::time::advance(Duration::from_secs(10)).await;
            let e = claim().err().unwrap();
            assert_eq!(e.code, "local_queue_budget_spent");
            assert!(no_automatic_retry(e.code));
        }
        assert_eq!(t.elapsed().as_secs(), 320);
        tokio::time::advance(Duration::from_secs(40)).await;
        let mut fresh = claim().unwrap().unwrap();
        fresh.sent = true;
        drop(fresh);
        assert_eq!(claim().err().unwrap().code, "request_outcome_unknown");
        tokio::time::advance(SENT_GUARD).await;
        let mut throttled = claim().unwrap().unwrap();
        throttled.settle(true, false, Some("usage_limit_reached"), true);
        assert!(claim().is_ok());
        drop(claim().unwrap());
        assert!(registry.map.lock().unwrap().is_empty());
    }
    #[test]
    fn distinguish_queue_dial_first_event_stream_cancel_stop_quota_and_remote_errors() {
        use Stage::*;
        let cases = [
            (
                404,
                "model_not_found",
                0,
                None,
                false,
                Routing,
                "local_model_rejected",
            ),
            (
                403,
                "model_not_allowed",
                0,
                None,
                false,
                Routing,
                "local_model_rejected",
            ),
            (
                400,
                "model_not_found",
                2,
                Some(400),
                false,
                Headers,
                "upstream_model_rejected",
            ),
            (
                422,
                "model_not_supported",
                1,
                Some(422),
                false,
                Headers,
                "upstream_model_rejected",
            ),
            (
                400,
                "invalid_value",
                1,
                Some(400),
                false,
                Headers,
                "upstream_status",
            ),
            (
                404,
                "upstream_http_error",
                1,
                Some(404),
                false,
                Headers,
                "upstream_status",
            ),
            (
                499,
                "upstream_http_error",
                1,
                Some(499),
                false,
                Headers,
                "upstream_499",
            ),
            (
                429,
                "insufficient_quota",
                1,
                Some(429),
                false,
                Headers,
                "upstream_quota",
            ),
            (
                502,
                "upstream_http_error",
                1,
                Some(502),
                false,
                Headers,
                "upstream_status",
            ),
            (
                503,
                "upstream_http_error",
                1,
                Some(503),
                false,
                Headers,
                "upstream_status",
            ),
            (
                504,
                "upstream_http_error",
                1,
                Some(504),
                false,
                Headers,
                "upstream_status",
            ),
            (
                504,
                "upstream_idle_timeout",
                1,
                Some(200),
                false,
                Headers,
                "response_incomplete",
            ),
            (
                504,
                "upstream_idle_timeout",
                1,
                Some(200),
                false,
                Streaming,
                "stream_interrupted",
            ),
            (
                429,
                "large_upload_queue_timeout",
                0,
                None,
                false,
                PrepareQueue,
                "queue_timeout",
            ),
            (
                503,
                "no_available_account",
                0,
                None,
                false,
                Routing,
                "no_route",
            ),
            (
                429,
                "account_cooling",
                0,
                None,
                false,
                Routing,
                "local_quota_or_cooldown",
            ),
            (
                429,
                "usage_limit_reached",
                1,
                Some(429),
                false,
                Headers,
                "upstream_quota",
            ),
            (
                429,
                "upstream_http_error",
                1,
                Some(429),
                false,
                Headers,
                "upstream_429",
            ),
            (
                504,
                "network_recovery_exhausted",
                0,
                None,
                true,
                Opening,
                "dial_unsent",
            ),
            (
                504,
                "upstream_connect_timeout",
                1,
                None,
                false,
                Opening,
                "open_outcome_unknown",
            ),
            (
                502,
                "upstream_stream_error",
                1,
                Some(200),
                false,
                Streaming,
                "stream_interrupted",
            ),
            (
                499,
                "client_cancelled",
                1,
                Some(200),
                false,
                Streaming,
                "client_cancelled",
            ),
            (
                503,
                "service_stopping",
                0,
                None,
                false,
                PrepareQueue,
                "service_stopping",
            ),
            (
                520,
                "upstream_http_error",
                1,
                Some(520),
                false,
                Headers,
                "upstream_status",
            ),
        ];
        for (s, c, n, u, d, p, want) in cases {
            assert_eq!(classify(s, false, Some(c), n, u, d, p), want);
        }
        for c in ["usage_limit_reached", "upstream_http_error", "account_busy"] {
            assert!(!no_automatic_retry(c));
        }
    }
}
