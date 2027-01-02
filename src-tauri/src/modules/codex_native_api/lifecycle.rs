use std::{
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use tokio::sync::{oneshot, watch, Notify, OwnedSemaphorePermit};

use super::{
    contract::{Caller, Host, RequestReport, Route, ServiceError},
    diagnostics::{DiagnosticAttempt, DiagnosticContext, DiagnosticPayload},
};

#[derive(Clone)]
pub(super) struct StopSignal(pub watch::Receiver<bool>);

impl StopSignal {
    pub(super) fn stopped(&self) -> bool {
        *self.0.borrow()
    }

    pub(super) async fn wait(&mut self) {
        while !*self.0.borrow() {
            if self.0.changed().await.is_err() {
                return;
            }
        }
    }
}

pub(super) struct Activity {
    pub request_sizes: super::request_metrics::SizeBuckets,
    pub count: AtomicUsize,
    pub tasks: AtomicUsize,
    pub accepting: AtomicBool,
    pub changed: Notify,
}

impl Default for Activity {
    fn default() -> Self {
        Self {
            request_sizes: Default::default(),
            count: AtomicUsize::new(0),
            tasks: AtomicUsize::new(0),
            accepting: AtomicBool::new(true),
            changed: Notify::new(),
        }
    }
}

/// Tracks work whose blocking worker may outlive its cancelled async waiter.
/// A service must keep the handoff fence until that actual worker has stopped.
pub(super) struct BlockingWorkGuard(Arc<Activity>);

impl BlockingWorkGuard {
    pub(super) fn new(activity: Arc<Activity>) -> Self {
        activity.tasks.fetch_add(1, Ordering::SeqCst);
        Self(activity)
    }
}

impl Drop for BlockingWorkGuard {
    fn drop(&mut self) {
        self.0.tasks.fetch_sub(1, Ordering::SeqCst);
        self.0.changed.notify_waiters();
    }
}

pub(super) struct RequestTracker {
    desktop_client: bool,
    switch_activity: Option<super::acp_activity::Activity>,
    peer_ip: Option<std::net::IpAddr>,
    pub overload: super::overload::Budget,
    pub network_recovery: super::network_recovery::Budget,
    pub(super) large_upload: Option<Box<super::large_upload::Upload>>,
    pub(super) delivery: Option<Box<super::delivery::Delivery>>,
    pub(super) stream_bootstrap_retries: u8,
    pub(super) stream_metadata_retry: bool,
    pub(super) stream_recovery: Option<Box<super::stream_recovery::Candidate>>,
    stream_recovery_captured: bool,
    pub(super) quota_exhausted_accounts: std::collections::HashSet<String>,
    quota_exhausted_attempt: Option<usize>,
    pub field_compat: super::request_compat::Budget,
    pub(super) upstream_header_status: Option<u16>,
    pub(super) opencode_go_session: Option<axum::http::HeaderValue>,
    request_size: Option<super::diagnostics::RequestSize>,
    pending_overload_retry: Option<super::diagnostics::OverloadRetry>,
    overload_response_seen: bool,
    overload_attempt_number: usize,
    overload_seen: bool,
    earlier_attempt_accounts: std::collections::HashSet<String>,
    activity: Arc<Activity>,
    host: Arc<dyn Host>,
    stop: StopSignal,
    started: Instant,
    // Responses diagnostics begin after ingress. Request deadlines still use started.
    response_started: Instant,
    busy: bool,
    report: Option<RequestReport>,
    pending_dispatch: Option<Box<PendingDispatch>>,
    dispatch_count: usize,
    dispatch_open: bool,
    dispatch_checkpoint: Option<Box<DispatchCheckpoint>>,
    installation_profile: Option<crate::modules::codex_api_identity::InstallationProfile>,
    transport_identity: Option<String>,
    diagnostics: Option<DiagnosticContext>,
    capture_payloads: bool,
    operation: &'static str,
    downstream: Option<oneshot::Receiver<DownstreamOutcome>>,
    global_permit: Option<OwnedSemaphorePermit>,
    capacity: Option<Arc<tokio::sync::Semaphore>>,
    route_permit: Option<Arc<dyn Send + Sync>>,
    caller_permit: Option<Arc<dyn Send + Sync>>,
    rebuild_abort: Option<Arc<AtomicBool>>,
    quota_account: Option<String>,
    quota_started: Instant,
}

/// A selected candidate is not an upstream attempt until its transport starts.
/// Keep its identity separate from the last real response while preparing it.
struct PendingDispatch {
    report: RequestReport,
    attempt: DiagnosticAttempt,
    transport_identity: Option<String>,
    quota_account: Option<String>,
    proxy_route: Option<serde_json::Value>,
}

/// Only lightweight diagnostic positions are saved: request payload buffers
/// must not be copied whenever a candidate starts connecting.
struct DispatchCheckpoint {
    report: Option<RequestReport>,
    installation_profile: Option<crate::modules::codex_api_identity::InstallationProfile>,
    transport_identity: Option<String>,
    quota_account: Option<String>,
    quota_started: Instant,
    diagnostics: Option<DiagnosticCheckpoint>,
    retry: Option<Box<PendingDispatch>>,
}

struct DiagnosticCheckpoint {
    attempts: usize,
    payloads: usize,
    proxy_route: Option<serde_json::Value>,
    upstream_request_scoped: bool,
    failure_phase: Option<String>,
    first_response_ms: Option<u64>,
    first_upstream_response_ms: Option<u64>,
    truncated: bool,
}

const DOWNSTREAM_OUTCOME_TIMEOUT: Duration = Duration::from_secs(3600);

enum DownstreamOutcome {
    Success,
    Failed {
        status: u16,
        code: String,
        message: String,
        retry_after: Option<Duration>,
    },
    Cancelled,
}

/// Records the final adapter outcome after upstream inference has completed.
/// This does not retain a request/account permit or block dispatch returning.
pub(super) struct DownstreamOutcomeGuard {
    sender: Option<oneshot::Sender<DownstreamOutcome>>,
}

impl DownstreamOutcomeGuard {
    pub(super) fn success(&mut self) {
        self.settle(DownstreamOutcome::Success);
    }

    pub(super) fn fail(&mut self, error: &ServiceError) {
        self.settle(DownstreamOutcome::Failed {
            status: error.status,
            code: error.code.to_owned(),
            message: super::diagnostics::sanitize_error_text(&error.message),
            retry_after: error.retry_after,
        });
    }

    fn settle(&mut self, outcome: DownstreamOutcome) {
        if let Some(sender) = self.sender.take() {
            let _ = sender.send(outcome);
        }
    }
}

impl Drop for DownstreamOutcomeGuard {
    fn drop(&mut self) {
        self.settle(DownstreamOutcome::Cancelled);
    }
}

impl RequestTracker {
    pub(super) fn new(
        activity: Arc<Activity>,
        host: Arc<dyn Host>,
        stop: StopSignal,
        permit: impl Into<Option<OwnedSemaphorePermit>>,
    ) -> Self {
        let permit = permit.into();
        let capacity = permit.as_ref().map(|permit| permit.semaphore().clone());
        activity.count.fetch_add(1, Ordering::SeqCst);
        activity.tasks.fetch_add(1, Ordering::SeqCst);
        let started = Instant::now();
        Self {
            activity,
            host,
            stop,
            started,
            response_started: started,
            desktop_client: false,
            switch_activity: None,
            peer_ip: None,
            busy: true,
            report: None,
            pending_dispatch: None,
            dispatch_count: 0,
            dispatch_open: false,
            dispatch_checkpoint: None,
            installation_profile: None,
            transport_identity: None,
            diagnostics: None,
            capture_payloads: false,
            overload: Default::default(),
            network_recovery: Default::default(),
            large_upload: None,
            delivery: None,
            stream_bootstrap_retries: 0,
            stream_metadata_retry: false,
            stream_recovery: None,
            stream_recovery_captured: false,
            quota_exhausted_accounts: Default::default(),
            quota_exhausted_attempt: None,
            field_compat: Default::default(),
            upstream_header_status: None,
            opencode_go_session: None,
            request_size: None,
            pending_overload_retry: None,
            overload_response_seen: false,
            overload_attempt_number: 0,
            overload_seen: false,
            earlier_attempt_accounts: Default::default(),
            operation: "text",
            downstream: None,
            global_permit: permit,
            capacity,
            route_permit: None,
            caller_permit: None,
            rebuild_abort: None,
            quota_account: None,
            quota_started: Instant::now(),
        }
    }

    /// Only the first guard for a turn owns its outcome; additional requests
    /// for a guard are harmless and cannot replace a still-pending result.
    pub(super) fn defer_downstream(&mut self) -> DownstreamOutcomeGuard {
        if self.downstream.is_some() {
            return DownstreamOutcomeGuard { sender: None };
        }
        let (sender, receiver) = oneshot::channel();
        self.downstream = Some(receiver);
        DownstreamOutcomeGuard {
            sender: Some(sender),
        }
    }

    pub(super) fn context(
        &mut self,
        method: &str,
        endpoint: &str,
        headers: &axum::http::HeaderMap,
        capture_payloads: bool,
    ) {
        self.dispatch_count = 0;
        self.dispatch_open = false;
        self.dispatch_checkpoint = None;
        self.pending_dispatch = None;
        self.quota_account = None;
        self.transport_identity = None;
        self.capture_payloads = capture_payloads;
        self.overload = Default::default();
        self.network_recovery = Default::default();
        self.stream_bootstrap_retries = 0;
        self.stream_metadata_retry = false;
        self.stream_recovery = None;
        self.stream_recovery_captured = false;
        self.quota_exhausted_accounts.clear();
        self.quota_exhausted_attempt = None;
        self.field_compat = Default::default();
        self.upstream_header_status = None;
        self.opencode_go_session = None;
        self.request_size = None;
        self.pending_overload_retry = None;
        self.overload_response_seen = false;
        self.overload_attempt_number = 0;
        self.overload_seen = false;
        self.earlier_attempt_accounts.clear();
        let identity = super::diagnostics::capture_header_identity(headers);
        self.diagnostics = Some(DiagnosticContext {
            request_id: uuid::Uuid::now_v7().to_string(),
            endpoint: endpoint.to_string(),
            method: method.to_string(),
            client_identity_captured: identity.captured,
            client_session_id: identity.session,
            client_thread_id: identity.thread,
            client_identity_metadata_captured: identity.metadata_captured,
            client_installation_id: identity.installation,
            client_chatgpt_account_id: identity.account,
            truncated: !identity.captured || !identity.metadata_captured,
            started_at_ms: chrono::Utc::now().timestamp_millis(),
            client_instance_id: [
                "x-cockpit-instance-id",
                "x-codex-instance-id",
                "x-client-instance-id",
            ]
            .iter()
            .find_map(|name| {
                headers
                    .get(*name)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_string)
            }),
            ..Default::default()
        });
    }

    pub(super) fn payload_json(
        &mut self,
        stage: &str,
        transport: &str,
        headers: &axum::http::HeaderMap,
        body: &serde_json::Value,
    ) {
        if self.capture_payloads {
            self.payload(stage, transport, headers, &body.to_string());
        }
    }

    pub(super) fn payload(
        &mut self,
        stage: &str,
        transport: &str,
        headers: &axum::http::HeaderMap,
        body: &str,
    ) {
        self.payload_with(stage, transport, headers, || body);
    }

    pub(super) fn payload_with<S: AsRef<str>>(
        &mut self,
        stage: &str,
        transport: &str,
        headers: &axum::http::HeaderMap,
        body: impl FnOnce() -> S,
    ) {
        if !self.capture_payloads {
            return;
        }
        let Some(context) = &mut self.diagnostics else {
            return;
        };
        if context.payloads.len() >= 16 {
            context.truncated = true;
            return;
        }
        let body = body();
        let body = body.as_ref();
        let limit = 256 * 1024;
        let mut end = body.len().min(limit);
        while !body.is_char_boundary(end) {
            end -= 1;
        }
        context.payloads.push(DiagnosticPayload {
            stage: stage.into(),
            transport: transport.into(),
            attempt_sequence: context.attempts.last().map(|v| v.sequence),
            content_type: headers
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("application/json")
                .into(),
            headers: headers
                .iter()
                .filter(|(key, _)| key.as_str() != super::acp_local_history::PROFILE_HEADER)
                .filter(|(key, _)| !matches!(key.as_str(), "idempotency-key" | "authorization"
                    | "proxy-authorization" | "cookie" | "set-cookie" | "x-api-key" | "x-goog-api-key"))
                .filter_map(|(k, v)| v.to_str().ok().map(|v| (k.to_string(), v.to_string())))
                .collect(),
            body: if end < body.len() {
                "\"[omitted: diagnostic limit exceeded]\"".into()
            } else {
                body.into()
            },
            truncated: end < body.len(),
            original_bytes: body.len() as u64,
        });
    }

    pub(super) fn set_peer(&mut self, peer_ip: Option<std::net::IpAddr>) {
        self.peer_ip = peer_ip;
    }

    pub(super) fn peer_ip(&self) -> Option<std::net::IpAddr> {
        self.peer_ip
    }

    pub(super) fn desktop_switches(&mut self, profile: Option<&super::acp_local_history::LocalProfile>) {
        self.desktop_client = profile.is_some();
        self.switch_activity = profile.and_then(|p| p.switch_activity());
    }

    pub(super) fn authorized(&mut self, caller: &Caller, model: &str) {
        if let Some(report) = self
            .report
            .as_mut()
            .filter(|report| report.account_id.is_empty())
        {
            report.requested_model = model.into();
            report.upstream_model = model.into();
        }
        if self.report.is_none() {
            self.report = Some(RequestReport {
                peer_ip: self.peer_ip,
                transient_rate_limit: false,
                official_access_fingerprint: None,
                official_authorization_revision: None,
                official_registration_id: None,
                official_fallback_registration_id: None,
                official_fallback_authorization_revision: None,
                official_authorization_error: None,
                operation: self.operation,
                diagnostics: None,
                caller: caller.clone(),
                account_id: String::new(),
                requested_model: model.into(),
                upstream_model: model.into(),
                status: 499,
                success: false,
                elapsed: Duration::ZERO,
                usage: None,
                input_text_characters: None,
                error: Some("client_cancelled".into()),
                error_message: None,
                credential_scope: false,
                retry_after: None,
                requested_service_tier: None,
                response_service_tier: None,
                reasoning_effort: None,
                client_sent_top_p: self.request_size.as_ref().is_some_and(|size| size.client_sent_top_p),
                observed_top_p: None,
                top_p_drift_warning: false,
            });
        }
    }

    pub(super) async fn admit(&mut self, caller: &Caller) -> Result<(), ServiceError> {
        if self.caller_permit.is_none() {
            self.caller_permit = tokio::time::timeout(std::time::Duration::from_secs(5), self.host.caller_permit(caller))
                .await.map_err(|_| ServiceError::new(504, "admission_timeout", "API key admission timed out"))??;
        }
        Ok(())
    }

    pub(super) fn deadline(&self, timeout: Duration) -> super::deadline::Deadline {
        if timeout.is_zero() {
            super::deadline::Deadline::NONE
        } else {
            (tokio::time::Instant::now() + timeout.saturating_sub(self.started.elapsed())).into()
        }
    }

    /// Called only immediately before dispatching a real upstream operation.
    /// Candidate selection, credential reads and local handshakes are not sends.
    pub(super) fn begin_attempt(&mut self, transport: &str) {
        if self.dispatch_open {
            return;
        }
        if let Some(d) = &mut self.delivery { d.enter(super::delivery::Stage::Opening); }
        self.stream_recovery = None;
        // Keep diagnostics bounded even when the opt-in recovery keeps running.
        if let Some(context) = &mut self.diagnostics {
            if self.overload.continuous() && context.attempts.len() >= 32 {
                let removed = context.attempts.remove(0);
                self.earlier_attempt_accounts.insert(removed.account_id);
                context.truncated = true;
            }
        }
        let mut checkpoint = Box::new(DispatchCheckpoint {
            report: self.report.clone(),
            installation_profile: self.installation_profile.clone(),
            transport_identity: self.transport_identity.clone(),
            quota_account: self.quota_account.clone(),
            quota_started: self.quota_started,
            diagnostics: self.diagnostics.as_ref().map(|context| DiagnosticCheckpoint {
                attempts: context.attempts.len(),
                payloads: context.payloads.len(),
                proxy_route: context.proxy_route.clone(),
                upstream_request_scoped: context.upstream_request_scoped,
                failure_phase: context.failure_phase.clone(),
                first_response_ms: context.first_response_ms,
                first_upstream_response_ms: context.first_upstream_response_ms,
                truncated: context.truncated,
            }),
            retry: None,
        });
        let pending = self.pending_dispatch.take();
        let next = pending.as_ref().map(|pending| pending.attempt.clone());
        if let Some(pending) = pending {
            self.transport_identity = pending.transport_identity;
            self.quota_account = pending.quota_account;
            self.installation_profile = pending.attempt.account_identity;
            self.report = Some(pending.report);
            if let Some(context) = &mut self.diagnostics {
                context.proxy_route = pending.proxy_route;
            }
        }
        self.quota_started = Instant::now();
        self.overload_response_seen = false;
        self.dispatch_count += 1;
        self.dispatch_open = true;
        self.capture_request_fault(false);
        if let Some(report) = &mut self.report {
            report.credential_scope = false;
            report.error_message = None;
            report.official_authorization_error = None;
            report.observed_top_p = None;
            report.top_p_drift_warning = false;
            let client_sent_top_p = self.request_size.as_ref().is_some_and(|size| size.client_sent_top_p)
                || report.client_sent_top_p;
            report.client_sent_top_p = client_sent_top_p;
            let previous = self.diagnostics.as_ref().and_then(|context| context.attempts.last());
            let mut attempt = next.unwrap_or_else(|| DiagnosticAttempt {
                session_affinity: previous.and_then(|attempt| attempt.session_affinity),
                authorization_route: previous.and_then(|attempt| attempt.authorization_route.clone()),
                authorization_fallback: previous.and_then(|attempt| attempt.authorization_fallback.clone()),
                service_tier_adaptation: previous.and_then(|attempt| attempt.service_tier_adaptation.clone()),
                account_identity: self.installation_profile.clone(),
                account_id: report.account_id.clone(),
                model_id: report.upstream_model.clone(),
                ..Default::default()
            });
            attempt.client_reasoning = self.request_size.as_ref().and_then(|size| size.client_reasoning);
            attempt.request_size = self.request_size.clone();
            attempt.client_sent_top_p = client_sent_top_p || attempt.client_sent_top_p;
            attempt.observed_top_p = None;
            attempt.top_p_drift_warning = false;
            if let Some(trace) = self.pending_overload_retry.take() { attempt.overload_retry = Some(trace); }
            checkpoint.retry = Some(Box::new(PendingDispatch {
                report: report.clone(),
                attempt: attempt.clone(),
                transport_identity: self.transport_identity.clone(),
                quota_account: self.quota_account.clone(),
                proxy_route: self.diagnostics.as_ref().and_then(|context| context.proxy_route.clone()),
            }));
            if let Some(context) = &mut self.diagnostics {
                attempt.sequence = self.dispatch_count.min(u32::MAX as usize) as u32;
                attempt.transport = transport.to_owned();
                attempt.started_at_ms = chrono::Utc::now().timestamp_millis();
                context.attempts.push(attempt);
            }
        }
        self.dispatch_checkpoint = Some(checkpoint);
        // A -> B -> B is a retry of B. The end-of-turn notice still needs
        // the first failed source, but the live phase follows the last attempt.
        let previous = self.diagnostics.as_ref().and_then(|context| {
            let (current, prior) = context.attempts.split_last()?;
            prior.last().filter(|attempt| {
                context.endpoint.ends_with("/responses") && !attempt.success
                    && !attempt.account_id.is_empty() && attempt.account_id != current.account_id
            })
        });
        if let (Some(activity), Some(first)) = (&self.switch_activity, previous) {
            use super::acp_activity::Phase;
            activity.show_switch(match first.status {
                _ if self.quota_exhausted_accounts.contains(&first.account_id)
                    || first.confirmed_quota_cooldown_recorded => Phase::Quota,
                Some(429) => Phase::Quota,
                Some(401 | 403) => Phase::Auth,
                _ => Phase::Switching,
            });
        }
    }

    pub(super) fn dial_activity(&self, changed_route: bool) {
        if let Some(activity) = &self.switch_activity {
            use super::acp_activity::Phase;
            activity.show(if changed_route { Phase::SwitchingExit } else { Phase::Reconnecting });
        }
    }

    pub(super) fn clear_dial_activity(&self) {
        if let Some(activity) = &self.switch_activity { activity.clear(); }
    }

    pub(super) fn has_upstream_attempt(&self) -> bool {
        self.dispatch_count > 0
    }

    pub(super) fn mark_quota_exhausted(&mut self, account: &str) -> bool {
        if self.quota_exhausted_attempt == Some(self.dispatch_count) {
            return false;
        }
        self.quota_exhausted_attempt = Some(self.dispatch_count);
        self.quota_exhausted_accounts.insert(account.to_owned());
        true
    }

    pub(super) fn mark_failure_cooldown_recorded(&mut self, account: &str) {
        if let Some(attempt) = self.diagnostics.as_mut().and_then(|context| context.attempts.last_mut()) {
            if attempt.account_id == account {
                attempt.failure_cooldown_recorded = true;
            }
        }
    }

    pub(super) fn mark_confirmed_quota_cooldown_recorded(&mut self, account: &str) {
        if let Some(attempt) = self.diagnostics.as_mut().and_then(|context| context.attempts.last_mut()) {
            if attempt.account_id == account {
                attempt.confirmed_quota_cooldown_recorded = true;
            }
        }
    }

    pub(super) fn upstream_attempt_count(&self) -> usize {
        self.dispatch_count
    }

    /// Only the first actual dispatch can arm this one-shot body recovery.
    /// Generic rollback leaves the latch in place. A confirmed initial
    /// connection failure can restore its unused eligibility.
    pub(super) fn capture_stream_recovery(
        &mut self,
        prepared: &super::mapping::Prepared,
        body: &serde_json::Value,
        request: &reqwest::Request,
    ) {
        if self.stream_recovery_captured {
            return;
        }
        self.stream_recovery_captured = true;
        if self.dispatch_count == 1 {
            self.stream_recovery = super::stream_recovery::Candidate::capture(
                prepared, body, request, super::diagnostics::ReasoningSnapshot::capture(body),
            );
        }
    }

    pub(super) fn upstream_account_ids(&self) -> std::collections::HashSet<String> {
        self.diagnostics.as_ref().map(|context| context.attempts.iter()
            .map(|attempt| attempt.account_id.clone()).chain(self.earlier_attempt_accounts.iter().cloned()).collect()).unwrap_or_default()
    }

    // A re-route or token refresh alone is not a switch. Only display the
    // first failed source and final actual destination, once per request.
    fn switched_from(&self) -> Option<&DiagnosticAttempt> {
        let context = self.diagnostics.as_ref()?;
        if !context.endpoint.ends_with("/responses") { return None; }
        let (last, prior) = context.attempts.split_last()?;
        prior.iter().find(|a| !a.success && !a.account_id.is_empty()
            && a.account_id != last.account_id)
    }

    pub(super) async fn switch_notice(&self) -> Option<String> {
        if self.desktop_client { return None; }
        let report = self.report.as_ref()?;
        let first = self.switched_from()?;
        let last = self.diagnostics.as_ref()?.attempts.last()?;
        let reason = if self.quota_exhausted_accounts.contains(&first.account_id)
            || first.confirmed_quota_cooldown_recorded {
            "switchNotice.exhausted"
        } else {
            match first.status {
                Some(429) => "switchNotice.limit",
                Some(401 | 403) => "switchNotice.auth",
                Some(404) if first.error_category.as_deref().is_some_and(|e|e.contains("model")) => "switchNotice.model",
                _ => "switchNotice.unavailable",
            }
        };
        let text = crate::modules::i18n::translate(&crate::modules::config::get_user_config().language,reason,&[]);
        self.host.switch_notice(&report.caller, &first.account_id, &last.account_id, &last.model_id, text).await
    }

    /// Use only when transport evidence proves no HTTP request reached upstream
    /// (e.g. reqwest's is_connect). A timeout/read failure is not such evidence.
    pub(super) fn discard_unsent_attempt(&mut self) -> bool {
        self.rollback_dispatch_checkpoint()
    }

    /// Retain only non-inference metadata while preserving the original rollback.
    pub(super) fn discard_unsent_attempt_with_diagnostic(
        &mut self,
        failure: super::diagnostics::ConnectFailureMetadata,
    ) -> bool {
        if !failure.is_connect && !failure.is_builder {
            return false;
        }
        let finished_at_ms = chrono::Utc::now().timestamp_millis();
        let started_at_ms = self.diagnostics.as_ref()
            .and_then(|context| context.attempts.last())
            .map_or(finished_at_ms, |attempt| attempt.started_at_ms);
        let latency_ms = self.quota_started.elapsed().as_millis().min(u64::MAX as u128) as u64;
        if !self.rollback_dispatch_checkpoint() {
            return false;
        }
        if failure.is_connect && !failure.is_builder
            && self.dispatch_count == 0 && self.earlier_attempt_accounts.is_empty()
        {
            // begin_attempt clears the old candidate. A proven initial connect
            // failure has not consumed the first real send's one-shot recovery.
            // Never re-arm after any prior send, including truncated history.
            self.stream_recovery = None;
            self.stream_recovery_captured = false;
        }
        if let Some(context) = self.diagnostics.as_mut() {
            let recovery = context.connection_recovery.get_or_insert_with(Default::default);
            // A new proven-unsent failure starts a later connection episode.
            recovery.stop_reason = None;
            recovery.finished_at_ms = None;
            recovery.total_attempts = recovery.total_attempts.saturating_add(1);
            if recovery.attempts.len() < super::diagnostics::MAX_UNSENT_CONNECTION_ATTEMPTS {
                recovery.attempts.push(super::diagnostics::UnsentConnectionAttempt {
                    sequence: recovery.total_attempts,
                    started_at_ms,
                    finished_at_ms: finished_at_ms.max(started_at_ms),
                    latency_ms,
                    failure,
                });
            }
            recovery.dropped_attempts = recovery.total_attempts.saturating_sub(recovery.attempts.len() as u32);
        }
        true
    }

    pub(super) fn finish_connection_recovery(
        &mut self,
        reason: super::diagnostics::ConnectionRecoveryStopReason,
    ) {
        if let Some(recovery) = self.diagnostics.as_mut()
            .and_then(|context| context.connection_recovery.as_mut())
        {
            // Explicit policy outcomes take precedence over completion defaults.
            if recovery.stop_reason.is_none() {
                recovery.stop_reason = Some(reason);
                recovery.finished_at_ms = Some(chrono::Utc::now().timestamp_millis());
            }
        }
    }

    /// The WebSocket upgrade succeeded, but the inference create frame was not
    /// sent. Keep that distinction in tracing while rolling back inference
    /// accounting so a replacement candidate receives its own dispatch record.
    pub(super) fn discard_unstarted_websocket_attempt(&mut self) -> bool {
        let rolled_back = self.rollback_dispatch_checkpoint();
        if rolled_back {
            tracing::info!(target: "codex_api",
                "[NativeAPI][websocket] request_id={} transport_connected=true inference_not_sent=true",
                self.diagnostic_request_id());
        }
        rolled_back
    }

    fn rollback_dispatch_checkpoint(&mut self) -> bool {
        if !self.dispatch_open {
            return false;
        }
        let Some(checkpoint) = self.dispatch_checkpoint.take() else {
            return false;
        };
        self.dispatch_open = false;
        self.dispatch_count = self.dispatch_count.saturating_sub(1);
        self.report = checkpoint.report;
        self.installation_profile = checkpoint.installation_profile;
        self.transport_identity = checkpoint.transport_identity;
        self.quota_account = checkpoint.quota_account;
        self.quota_started = checkpoint.quota_started;
        // The same candidate can be tried again without another routed call.
        self.pending_dispatch = checkpoint.retry;
        if let (Some(context), Some(before)) = (&mut self.diagnostics, checkpoint.diagnostics) {
            context.attempts.truncate(before.attempts);
            context.payloads.truncate(before.payloads);
            context.proxy_route = before.proxy_route;
            context.upstream_request_scoped = before.upstream_request_scoped;
            context.failure_phase = before.failure_phase;
            context.first_response_ms = before.first_response_ms;
            context.first_upstream_response_ms = before.first_upstream_response_ms;
            context.truncated = before.truncated;
        }
        true
    }

    pub(super) fn upstream_headers(&mut self, headers: &axum::http::HeaderMap) {
        self.upstream_identity(super::diagnostics::capture_header_identity(headers));
    }

    pub(super) fn upstream_response_headers(&mut self, headers: &axum::http::HeaderMap) {
        let request_id = ["x-request-id", "x-openai-request-id", "openai-request-id"]
            .iter().filter_map(|name| headers.get(*name).and_then(|value| value.to_str().ok()))
            .find(|value| !value.is_empty() && value.len() <= 256
                && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.')))
            .map(str::to_owned);
        if let Some(attempt) = self.diagnostics.as_mut().and_then(|context| context.attempts.last_mut()) {
            attempt.upstream_request_id = request_id;
        }
    }

    pub(super) fn authorization_fallback_unavailable(
        &mut self,
        _account_id: &str,
        _model: &str,
        _failure: &super::contract::OfficialFallbackFailure,
        _error: &ServiceError,
    ) {
        // The candidate was never sent. Its preparation error is returned to
        // the caller, but must not impersonate a failed upstream execution.
    }

    pub(super) fn quota_headers(&self, headers: &axum::http::HeaderMap) {
        if let (Some(account_id), Some(snapshot)) = (&self.quota_account,
            super::rate_limits::QuotaSnapshot::from_headers(headers)) {
            if let Some(report) = &self.report {
                self.host.observe_rate_limits(account_id, snapshot, &report.upstream_model, self.quota_started);
            }
        }
    }

    fn quota_candidate(&self) -> Option<(&str, &RequestReport)> {
        // Routing stages a candidate without recording a send. Fence that exact
        // candidate, including an official route whose quota account is None.
        match &self.pending_dispatch {
            Some(candidate) => Some((candidate.quota_account.as_deref()?, &candidate.report)),
            None => Some((self.quota_account.as_deref()?, self.report.as_ref()?)),
        }
    }

    pub(super) fn check_quota_before_send(&self) -> Result<(), ServiceError> {
        if let Some((account_id, report)) = self.quota_candidate() {
            self.host.check_quota_before_send(account_id, &report.caller, &report.upstream_model)
                .map_err(|error| error.with_upstream_not_sent(true))?;
        }
        Ok(())
    }

    pub(super) fn quota_failover(&mut self, decision: super::diagnostics::QuotaFailover) {
        if let Some(attempt) = self.diagnostics.as_mut().and_then(|context| context.attempts.last_mut()) {
            attempt.quota_failover = Some(decision);
        }
    }

    pub(super) fn request_quota_refresh(&self) {
        if let Some((account, _)) = self.quota_candidate() { self.host.request_quota_refresh(account); }
    }

    /// Mark only when a business request is actually about to be sent. A
    /// successful quota check or a WebSocket upgrade does not spend quota.
    pub(super) fn quota_request_started(&self) {
        if let Some((account_id, _)) = self.quota_candidate() {
            self.host.quota_request_started(account_id);
        }
    }

    pub(super) fn quota_event(&self, event: &serde_json::Value) {
        if let (Some(account_id), Some(snapshot)) = (&self.quota_account,
            super::rate_limits::QuotaSnapshot::from_event(event)) {
            if let Some(report) = &self.report {
                self.host.observe_rate_limits(account_id, snapshot, &report.upstream_model, self.quota_started);
            }
        }
    }

    pub(super) fn upstream_identity(&mut self, identity: super::diagnostics::HeaderIdentity) {
        let Some(context) = &mut self.diagnostics else {
            return;
        };
        if !identity.captured || !identity.metadata_captured {
            context.truncated = true;
        }
        if let Some(attempt) = context
            .attempts
            .last_mut()
            .filter(|attempt| attempt.status.is_none())
        {
            attempt.upstream_identity_captured = identity.captured;
            attempt.upstream_session_id = identity.session;
            attempt.upstream_thread_id = identity.thread;
            attempt.upstream_identity_metadata_captured = identity.metadata_captured;
            attempt.upstream_installation_id = identity.installation;
            attempt.upstream_chatgpt_account_id = identity.account;
        }
    }

    pub(super) fn capability_fallback(
        &mut self,
        trace: Option<super::diagnostics::CapabilityFallbackTrace>,
    ) {
        if let Some(attempt) = self
            .diagnostics
            .as_mut()
            .and_then(|v| v.attempts.last_mut())
        {
            if attempt.status.is_none() {
                attempt.capability_fallback = trace;
            }
        }
    }

    pub(super) fn start_response_clock(&mut self) {
        self.response_started = Instant::now();
    }

    pub(super) fn measure_initial_local_prepare(&mut self, elapsed: Duration) {
        if let Some(context) = &mut self.diagnostics {
            context.initial_local_prepare_ms = Some(elapsed.as_millis() as u64);
        }
    }

    pub(super) fn first_response_event(&mut self, event: &serde_json::Value) {
        if let Some(delivery) = self.delivery.as_mut().filter(|d| !d.execution_observed) {
            // A collected stream has no downstream Streaming stage. Remember
            // earlier output even if the terminal frame only contains a 429.
            delivery.execution_observed = !super::bootstrap::pre_execution(event)
                && !super::bootstrap::handshake(event);
        }
        let is_response = match event["type"].as_str().unwrap_or_default() {
            "" => super::events::response_terminal_kind(event).is_some(),
            "keepalive" | "codex.rate_limits" => false,
            _ => true,
        };
        if is_response {
            self.first_response();
        }
    }

    pub(super) fn first_response(&mut self) {
        self.first_response_at(Instant::now());
    }

    pub(super) fn first_response_at(&mut self, received: Instant) {
        if let Some(activity) = &self.switch_activity { activity.clear(); }
        if let Some(context) = &mut self.diagnostics {
            if !self.overload_response_seen {
                if let Some(trace) = context.attempts.last_mut().and_then(|attempt| attempt.overload_retry.as_mut()) {
                    if let Some(start) = self.overload.started {
                        trace.recovery_ms = start.elapsed().as_millis() as u64;
                    }
                }
                self.overload_response_seen = true;
            }
            if context.first_response_ms.is_none() {
                if let Some(d) = &mut self.delivery { d.enter(super::delivery::Stage::FirstEvent); }
                context.first_response_ms =
                    Some(received.saturating_duration_since(self.response_started).as_millis() as u64);
                if self.dispatch_open {
                    // The quota clock starts at every dispatch, before proxy I/O.
                    context.first_upstream_response_ms =
                        Some(received.saturating_duration_since(self.quota_started).as_millis() as u64);
                }
            }
        }
    }

    pub(super) fn diagnostic_request_id(&self) -> &str {
        self.diagnostics.as_ref().map_or("", |context| context.request_id.as_str())
    }

    pub(super) fn request_size(&mut self, size: super::diagnostics::RequestSize) {
        self.network_recovery.observe_request_bytes(size.total_bytes);
        self.request_size = Some(size);
    }

    pub(super) fn upstream_reasoning(&mut self, snapshot: super::diagnostics::ReasoningSnapshot) {
        if let Some(attempt) = self.diagnostics.as_mut().and_then(|ctx| ctx.attempts.last_mut()) {
            if attempt.client_reasoning.is_some() {
                attempt.upstream_reasoning = Some(snapshot);
            }
        }
    }

    pub(super) fn upstream_request_bytes(&mut self, bytes: usize) {
        self.network_recovery.observe_request_bytes(bytes as u64);
        if let Some(attempt) = self.diagnostics.as_mut().and_then(|context| context.attempts.last_mut()) {
            attempt.upstream_request_bytes = Some(bytes as u64);
        }
    }

    pub(super) fn max_request_bytes(&self) -> u64 {
        self.network_recovery.request_bytes()
    }

    pub(super) fn responses_history_rejection(
        &mut self,
        prepared: &super::mapping::Prepared,
        sent: &serde_json::Value,
        compact: bool,
    ) {
        use super::request_metrics::{ResponsesHistoryRejection, ResponsesHistoryShape};
        let Some(context) = &mut self.diagnostics else { return };
        let Some(attempt) = context.attempts.last_mut() else { return };
        let rejection = ResponsesHistoryRejection {
            client: ResponsesHistoryShape::from_body(&prepared.source_body),
            upstream: ResponsesHistoryShape::from_body(sent),
            compaction_request: compact,
            rebuilt_history: prepared.rebuild_applied,
            recovered_continuation: prepared.continuation_recovered,
        };
        tracing::warn!(target: "codex_api", request_id=%context.request_id,
            upstream_request_id=?attempt.upstream_request_id, attempt=attempt.sequence,
            request_bytes=?attempt.request_size.as_ref().map(|size| size.total_bytes),
            upstream_request_bytes=?attempt.upstream_request_bytes,
            history=?rejection, "[NativeAPI][responses_bad_request]");
        attempt.responses_history_rejection = Some(rejection);
    }

    pub(super) fn image_request_models(
        &mut self,
        models: crate::models::codex_local_access::CodexLocalAccessImageRequestDiagnostic,
    ) {
        if let Some(attempt) = self.diagnostics.as_mut().and_then(|context| context.attempts.last_mut()) {
            attempt.image_request = Some(models);
        }
    }

    pub(super) fn image_upstream_status(&mut self, status: u16) {
        if let Some(image) = self.diagnostics.as_mut()
            .and_then(|context| context.attempts.last_mut())
            .and_then(|attempt| attempt.image_request.as_mut())
        {
            image.upstream_status = Some(status);
        }
    }

    pub(super) fn overload_retry(&mut self, wait: Duration, elapsed: Duration) {
        self.pending_overload_retry = Some(super::diagnostics::OverloadRetry {
            retry: self.overload.retries, wait_ms: wait.as_millis() as u64,
            recovery_ms: elapsed.as_millis() as u64,
        });
    }

    pub(super) fn attempt_result(&mut self, status: u16, success: bool, error: Option<&str>) {
        if !self.dispatch_open {
            return;
        }
        self.dispatch_open = false;
        self.dispatch_checkpoint = None;
        if let Some(report) = &mut self.report {
            report.status = status;
            report.success = success;
            report.error = error.map(str::to_string);
        }
        if let Some(context) = &mut self.diagnostics {
            if let Some(attempt) = context.attempts.last_mut().filter(|v| v.status.is_none()) {
                attempt.status = Some(status);
                attempt.success = success;
                attempt.latency_ms = chrono::Utc::now()
                    .timestamp_millis()
                    .saturating_sub(attempt.started_at_ms)
                    .max(0) as u64;
                attempt.error_category = error.map(str::to_string);
                attempt.failure_phase = (!success).then(|| "upstream".to_owned());
            }
        }
    }

    pub(super) fn observe_overload(&mut self) {
        if self.dispatch_count == 0 || self.overload_attempt_number == self.dispatch_count {
            return;
        }
        if let Some(context) = &self.diagnostics {
            if let Some(attempt) = context.attempts.last() {
                self.host.overload_attempt(&context.request_id, attempt);
                self.overload_attempt_number = self.dispatch_count;
                self.overload_seen = true;
            }
        }
    }

    fn finish_overload(&mut self, status: u16, success: bool) {
        self.overload.recovered();
        if self.overload_seen {
            self.overload_seen = false;
            let outcome = if success { "recovered" } else if status == 499 { "cancelled" } else { "failed" };
            self.host.overload_outcome(self.diagnostic_request_id(), outcome,
                self.report.as_ref().map(|report| report.account_id.as_str()));
        }
    }

    pub(super) fn attempt_error(&mut self, error: &ServiceError) {
        if !error.upstream_not_sent && super::overload::failure(error) {
            self.observe_overload();
        }
        if !self.dispatch_open {
            return;
        }
        let open_attempt = self.diagnostics.as_ref().and_then(|context| context.attempts.last())
            .is_some_and(|attempt| attempt.status.is_none());
        self.capture_transient_rate_limit(error.transient_rate_limit);
        if let Some(details) = error.response_error.as_ref() {
            self.capture_official_authorization_error(error.status, details);
        }
        let transport_failure = error.transport_failure_kind();
        let retired = self.transport_identity.as_deref().and_then(|identity| {
            match transport_failure {
                Some(super::contract::TransportFailureKind::TlsDecryptHttp2) => Some(self.host.invalidate_http2_transport(identity)),
                Some(super::contract::TransportFailureKind::TlsDecrypt | super::contract::TransportFailureKind::Network) => Some(self.host.invalidate_transport(identity)),
                None => None,
            }
        });
        self.capture_request_fault(error.code == super::upstream_errors::REQUEST_SCOPED);
        self.capture_response_error(Some(&error.message), error.credential_scope);
        self.attempt_result(error.status, false, Some(error.code));
        if let Some(context) = &mut self.diagnostics {
            let mut phase = super::diagnostics::failure_phase(error.code);
            if phase == "upstream" && context.attempts.is_empty() {
                phase = "routing";
            }
            context.failure_phase = Some(phase.to_owned());
            if let Some(attempt) = context.attempts.last_mut().filter(|_| open_attempt) {
                if let Some(kind) = transport_failure {
                    attempt.transport_error = Some(match kind {
                        super::contract::TransportFailureKind::Network => "network",
                        _ => "tls_decrypt",
                    }.into());
                    // Repeated reporting of the same failure must preserve a
                    // successful invalidation rather than overwrite it as false.
                    if let Some(retired) = retired {
                        attempt.transport_pool_retired = Some(attempt.transport_pool_retired.unwrap_or(false) || retired);
                    }
                }
                attempt.error_message =
                    Some(super::diagnostics::sanitize_error_text(&error.message));
                attempt.failure_phase = Some(phase.to_owned());
            }
        }
    }

    pub(super) fn capture_response_error(&mut self, message: Option<&str>, credential_scope: bool) {
        if let Some(report) = &mut self.report {
            report.credential_scope |= credential_scope && !report.transient_rate_limit;
            if let Some(message) = message.filter(|message| !message.is_empty()) {
                report.error_message = Some(super::diagnostics::sanitize_error_text(message));
            }
        }
        if let (Some(context), Some(message)) = (&mut self.diagnostics, message) {
            if let Some(attempt) = context.attempts.last_mut().filter(|attempt| attempt.status.is_none()) {
                attempt.error_message = Some(super::diagnostics::sanitize_error_text(message));
            }
        }
    }

    pub(super) fn capture_transient_rate_limit(&mut self, transient: bool) {
        if let Some(report) = &mut self.report { report.transient_rate_limit |= transient; if transient { report.credential_scope = false; } }
    }

    pub(super) fn capture_request_fault(&mut self, request_scoped: bool) {
        if let Some(context) = &mut self.diagnostics {
            context.upstream_request_scoped = request_scoped;
        }
    }

    pub(super) fn capture_upstream_error(&mut self, status: u16, value: &serde_json::Value) {
        if super::overload::event(value) { self.observe_overload(); }
        self.capture_transient_rate_limit(super::transient_rate_limit::applies(value));
        self.capture_official_authorization_error(status, value);
        let (message, scope) = super::diagnostics::upstream_error_metadata_status(status, value);
        self.capture_response_error(message.as_deref(), scope);
        self.capture_request_fault(super::upstream_errors::request_fault(status, value));
    }

    fn capture_official_authorization_error(&mut self, status: u16, value: &serde_json::Value) {
        if let Some(report) = self.report.as_mut().filter(|report| report.official_authorization_revision.is_some()) {
            report.official_authorization_error = Some(crate::modules::chatgpt_plan::inference_error(status, value));
        }
    }

    fn finish_diagnostic(
        &mut self,
        status: u16,
        success: bool,
        error: Option<&str>,
    ) -> Option<DiagnosticContext> {
        self.switch_activity = None;
        if self.dispatch_count != 0 {
            self.attempt_result(status, success, error);
        }
        // An adapter may reject or lose a response after the upstream completed.
        // Keep the claim open until the downstream outcome is known in that case.
        if !success || self.downstream.is_none() || self.dispatch_count == 0 {
            if let (Some(delivery), Some(ctx)) = (self.delivery.take(), self.diagnostics.as_ref()) {
                delivery.finish(ctx, self.dispatch_count, status, success, error);
            }
        }
        if self.dispatch_count == 0 {
            let mut context = self.diagnostics.take()?;
            // Rejections retain correlation and typed connection metadata only.
            context.attempts.clear();
            context.payloads.clear();
            context.proxy_route = None;
            context.client_identity_metadata_captured = false;
            context.client_installation_id = None;
            context.client_chatgpt_account_id = None;
            context.first_response_ms = None;
            context.first_upstream_response_ms = None;
            context.output_generation_ms = None;
            context.failure_phase = Some(if context.connection_recovery.is_some() {
                "connection"
            } else {
                // Existing summary/usage readers classify these as non-dispatched.
                // delivery_v1 retains the more specific reason without schema changes.
                match error {
                    Some("large_upload_queue_timeout" | "large_upload_queue_full"
                        | "local_queue_budget_spent" | "admission_timeout") => "preparation",
                    Some("no_available_account" | "account_cooling") => "selection",
                    _ => "routing",
                }
            }.into());
            return Some(context);
        }
        let mut context = self.diagnostics.take()?;
        context.output_generation_ms = context
            .first_response_ms
            .map(|first| (self.response_started.elapsed().as_millis() as u64).saturating_sub(first));
        if !success && context.failure_phase.is_none() {
            context.failure_phase = Some(
                if context.attempts.is_empty() {
                    "routing"
                } else {
                    error
                        .map(super::diagnostics::failure_phase)
                        .unwrap_or("upstream")
                }
                .into(),
            );
            if let Some(attempt) = context.attempts.last_mut().filter(|attempt| attempt.failure_phase.is_none()) {
                attempt.failure_phase = context.failure_phase.clone();
            }
        }
        Some(context)
    }

    pub(super) fn start_turn(&mut self) -> Result<(), ServiceError> {
        if self.stop.stopped() || !self.activity.accepting.load(Ordering::SeqCst) {
            return Err(stopping_error());
        }
        if !self.busy {
            if let Some(capacity) = &self.capacity {
                self.global_permit = Some(capacity.clone().try_acquire_owned().map_err(|_| {
                    ServiceError::new(
                        429,
                        "service_busy",
                        "The API service has reached its concurrent request limit",
                    )
                })?);
            }
            self.activity.count.fetch_add(1, Ordering::SeqCst);
            self.busy = true;
        }
        if self.stop.stopped() || !self.activity.accepting.load(Ordering::SeqCst) {
            self.idle();
            return Err(stopping_error());
        }
        self.started = Instant::now();
        self.response_started = self.started;
        Ok(())
    }

    pub(super) fn idle(&mut self) {
        if self.busy {
            self.activity.count.fetch_sub(1, Ordering::SeqCst);
            self.busy = false;
            self.global_permit = None;
            self.activity.changed.notify_waiters();
        }
    }

    pub(super) fn capture_usage(&mut self, usage: &Option<serde_json::Value>) {
        if let (Some(report), Some(usage)) = (self.report.as_mut(), usage.as_ref()) {
            report.usage = Some(usage.clone());
        }
    }

    pub(super) fn routed(&mut self, caller: &Caller, route: &Route, model: &str) {
        self.route_permit = route.permit.clone();
        let attempt = DiagnosticAttempt {
            session_affinity: route.session_affinity,
            transport_http1_fallback: route.proxy_route.as_ref().and_then(|v| v.get("transportHttp1Fallback")).and_then(serde_json::Value::as_bool),
            authorization_route: Some(if route.chatgpt_plan { "official" } else { "local_gateway" }.into()),
            authorization_fallback: (!route.chatgpt_plan).then(|| route.official_fallback_failure.as_ref()
                .map(|failure| super::official_fallback::trace(&route.account_id, failure))).flatten(),
            account_identity: route.installation_profile.clone(),
            account_id: route.account_id.clone(),
            model_id: route.model.clone(),
            ..Default::default()
        };
        let report = RequestReport {
            peer_ip: self.peer_ip,
            transient_rate_limit: false,
            official_authorization_revision: route.official_authorization_revision.clone(),
            official_registration_id: route.official_registration_id.clone(),
            official_fallback_registration_id: route.official_fallback_registration_id.clone(),
            official_fallback_authorization_revision: route.official_fallback_authorization_revision.clone(),
            official_authorization_error: None,
            official_access_fingerprint: route.chatgpt_plan.then(|| route.headers.get("authorization")
                .and_then(|value| value.to_str().ok()).and_then(|value| value.strip_prefix("Bearer "))
                .map(crate::modules::chatgpt_plan::token_fingerprint)).flatten(),
            operation: self.operation,
            diagnostics: None,
            caller: caller.clone(),
            account_id: route.account_id.clone(),
            requested_model: model.to_string(),
            upstream_model: route.model.clone(),
            status: 499,
            success: false,
            elapsed: Duration::ZERO,
            usage: None,
            input_text_characters: self.request_size.as_ref().and_then(|size| size.input_text_characters),
            error: Some("client_cancelled".to_string()),
            error_message: None,
            credential_scope: false,
            retry_after: None,
            requested_service_tier: None,
            response_service_tier: None,
            reasoning_effort: self.request_size.as_ref()
                .and_then(|size| size.client_reasoning)
                .map(|snapshot| snapshot.summary().to_owned()),
            client_sent_top_p: self.request_size.as_ref().is_some_and(|size| size.client_sent_top_p),
            observed_top_p: None,
            top_p_drift_warning: false,
        };
        self.pending_dispatch = Some(Box::new(PendingDispatch {
            report,
            attempt,
            transport_identity: route.transport_pool().map(str::to_owned),
            quota_account: (route.chatgpt && !route.chatgpt_plan).then(|| route.account_id.clone()),
            proxy_route: route.proxy_route.clone(),
        }));
    }

    pub(super) fn prepared_metadata(&mut self, prepared: &super::mapping::Prepared) {
        self.request_metadata(&prepared.body);
        let client_sent_top_p = self.request_size.as_ref().is_some_and(|size| size.client_sent_top_p)
            || super::diagnostics::client_sent_top_p(&prepared.source_body);
        if let Some(report) = self.metadata_report() {
            report.client_sent_top_p |= client_sent_top_p;
            report.top_p_drift_warning = super::diagnostics::compute_top_p_drift_warning(
                report.client_sent_top_p,
                report.observed_top_p,
            );
        }
        use super::contract::RouteServiceTier;
        use crate::modules::codex_speed::{CLIENT_SERVICE_TIER_HEADER, CLIENT_SERVICE_TIER_VALUE};
        let sent = prepared.body.get("service_tier").and_then(serde_json::Value::as_str);
        let requested = prepared.source_body.get("service_tier").and_then(serde_json::Value::as_str);
        let default_tier = match prepared.route.default_service_tier.as_ref() {
            Some(RouteServiceTier::Default(tier) | RouteServiceTier::ApiServiceDefault(tier)) => {
                Some(tier.as_str())
            }
            _ => None,
        };
        let explicit_standard = prepared.source_headers.get(CLIENT_SERVICE_TIER_HEADER)
            .is_some_and(|value| value == CLIENT_SERVICE_TIER_VALUE);
        let adjustment = if prepared.route.chatgpt_plan {
            requested.or(default_tier)
                .filter(|tier| !matches!(*tier, "" | "auto" | "default"))
                .map(|tier| (tier, "default", "official_default_only"))
        } else if matches!(prepared.route.default_service_tier.as_ref(), Some(RouteServiceTier::MemberOverride(_))) {
            sent.map(|tier| (requested.unwrap_or(if explicit_standard { "default" } else { "auto" }), tier, "member_speed"))
        } else if requested.is_none() && default_tier.is_some() {
            sent.filter(|tier| Some(*tier) == default_tier).map(|tier| ("auto", tier, "gateway_default"))
        } else {
            None
        };
        let attempt = if let Some(pending) = &mut self.pending_dispatch {
            Some(&mut pending.attempt)
        } else {
            self.diagnostics.as_mut().and_then(|context| context.attempts.last_mut())
        };
        if let Some(attempt) = attempt {
            attempt.client_sent_top_p |= client_sent_top_p;
            attempt.top_p_drift_warning = super::diagnostics::compute_top_p_drift_warning(
                attempt.client_sent_top_p,
                attempt.observed_top_p,
            );
            attempt.service_tier_adaptation = adjustment
                .map(|(requested, sent, reason)| crate::models::codex_local_access::CodexLocalAccessServiceTierAdaptation {
                    requested_tier: requested.into(), sent_tier: sent.into(), reason: reason.into(),
                });
        }
    }

    fn metadata_report(&mut self) -> Option<&mut RequestReport> {
        if let Some(pending) = &mut self.pending_dispatch {
            Some(&mut pending.report)
        } else {
            self.report.as_mut()
        }
    }

    pub(super) fn request_metadata(&mut self, body: &serde_json::Value) {
        let has_client_snapshot = self.request_size.as_ref().is_some_and(|size| size.client_reasoning.is_some());
        if let Some(report) = self.metadata_report() {
            report.requested_service_tier = body
                .get("service_tier")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string);
            // Keep the original client summary even after a route adaptation.
            if !has_client_snapshot {
                report.reasoning_effort = super::chatgpt_plan_request::latest_configuration_effort(body)
                    .or_else(|| body.pointer("/reasoning/effort").and_then(serde_json::Value::as_str))
                    .map(str::to_ascii_lowercase);
            }
        }
    }

    pub(super) fn upstream_http_version(&mut self, version: reqwest::Version) {
        if let Some(attempt) = self.diagnostics.as_mut().and_then(|context| context.attempts.last_mut()) {
            attempt.upstream_http_version = Some(format!("{version:?}"));
        }
    }

    pub(super) fn track_rebuild(&mut self, next: Option<Arc<AtomicBool>>) {
        if let Some(previous) = self.rebuild_abort.take() {
            if next
                .as_ref()
                .is_none_or(|next| !Arc::ptr_eq(&previous, next))
            {
                previous.store(true, Ordering::Release);
            }
        }
        self.rebuild_abort = next;
    }

    pub(super) fn routing_identity(&mut self, request: &super::contract::RouteRequest) {
        if let Some(context) = &mut self.diagnostics {
            context.routing_identity = Some(super::contract::RoutingIdentity {
                session_id: request.session_id.clone(),
                thread_id: request.thread_id.clone(),
                parent_thread_id: request.parent_thread_id.clone(),
            });
        }
    }

    pub(super) fn set_operation(&mut self, operation: &'static str) {
        self.operation = operation;
        if let Some(report) = &mut self.report {
            report.operation = operation;
        }
    }

    pub(super) fn response_tier(&mut self, value: Option<&str>) {
        if let (Some(report), Some(value)) = (self.report.as_mut(), value) {
            report.response_service_tier = Some(value.to_string());
        }
    }

    pub(super) fn observe_top_p(&mut self, value: Option<f64>) {
        let Some(value) = value.filter(|value| value.is_finite()) else {
            return;
        };
        let client_sent = self.request_size.as_ref().is_some_and(|size| size.client_sent_top_p)
            || self.report.as_ref().is_some_and(|report| report.client_sent_top_p)
            || self
                .diagnostics
                .as_ref()
                .and_then(|context| context.attempts.last())
                .is_some_and(|attempt| attempt.client_sent_top_p);
        let drift = super::diagnostics::compute_top_p_drift_warning(client_sent, Some(value));
        if let Some(report) = self.report.as_mut() {
            report.client_sent_top_p = client_sent;
            report.observed_top_p = Some(value);
            report.top_p_drift_warning = drift;
        }
        if let Some(attempt) = self
            .diagnostics
            .as_mut()
            .and_then(|context| context.attempts.last_mut())
        {
            attempt.client_sent_top_p = client_sent;
            attempt.observed_top_p = Some(value);
            attempt.top_p_drift_warning = drift;
        }
    }

    pub(super) fn record_response_model(&mut self, route: &Route, event: &serde_json::Value) {
        use super::events::{completed_response, response_terminal_kind};

        if route.wire_api != super::contract::WireApi::Responses
            || !self.dispatch_open
            || !matches!(response_terminal_kind(event), Some("response.completed" | "response.done"))
            || !completed_response(event)
        {
            return;
        }
        let response = event.get("response").unwrap_or(event);
        let model = response.get("model").and_then(serde_json::Value::as_str).filter(|value| {
            !value.is_empty() && value.len() <= 256
                && value.bytes().all(|byte| byte.is_ascii_alphanumeric()
                    || matches!(byte, b'-' | b'_' | b'.' | b'/' | b':'))
        });
        if let Some((attempt, model)) = self.diagnostics.as_mut()
            .and_then(|context| context.attempts.last_mut()).zip(model)
        {
            attempt.response_model = Some(model.to_string());
        }
    }

    pub(super) fn set_retry_after(&mut self, value: Option<Duration>) {
        if let (Some(report), Some(value)) = (self.report.as_mut(), value) {
            report.retry_after = Some(
                report
                    .retry_after
                    .map_or(value, |current| current.max(value)),
            );
        }
    }

    pub(super) fn release_route(&mut self) {
        self.route_permit = None;
    }

    pub(super) async fn complete(
        &mut self,
        status: u16,
        success: bool,
        usage: Option<serde_json::Value>,
        error: Option<String>,
    ) {
        use super::diagnostics::ConnectionRecoveryStopReason as StopReason;
        self.finish_connection_recovery(if success {
            StopReason::Recovered
        } else {
            match error.as_deref() {
                Some("client_cancelled") => StopReason::ClientCancelled,
                Some("service_stopping") => StopReason::ServiceStopping,
                Some("request_timeout" | "upstream_total_timeout") => StopReason::RequestDeadline,
                _ => StopReason::RequestFailed,
            }
        });
        self.finish_overload(status, success);
        // A later candidate may fail locally after a real upstream rejection.
        // Persist that real response under its original account, not the
        // unsent candidate or its preparation/cancellation error.
        let network_exhausted = error.as_deref() == Some(super::network_recovery::CODE);
        let (status, success, error) = if !network_exhausted && !self.dispatch_open && self.dispatch_count > 0 {
            self.report.as_ref().map(|report| (report.status, report.success, report.error.clone()))
                .unwrap_or((status, success, error))
        } else {
            (status, success, error)
        };
        if let Some(abort) = self.rebuild_abort.take().filter(|_| !success) {
            abort.store(true, Ordering::Release);
        }
        if success {
            self.capture_request_fault(false);
        }
        self.idle();
        self.route_permit = None;
        self.pending_dispatch = None;
        let diagnostics = self.finish_diagnostic(status, success, error.as_deref());
        let downstream = self.downstream.take();
        if let Some(mut report) = self.report.take() {
            report.diagnostics = diagnostics.clone();
            report.status = status;
            report.success = success;
            if usage.is_some() {
                report.usage = usage;
            }
            report.error = error;
            if success {
                report.error_message = None;
                report.credential_scope = false;
            }
            report.elapsed = self.started.elapsed();
            // The worker owns the record before the first await. Disconnecting the
            // caller cannot cancel persistence, and shutdown waits for this worker.
            self.persist(Some(report), diagnostics, downstream).await;
        } else {
            self.persist(None, diagnostics, downstream).await;
        }
        self.caller_permit = None;
    }

    fn persistence_task(
        &mut self,
        mut report: Option<RequestReport>,
        mut diagnostics: Option<DiagnosticContext>,
        downstream: Option<oneshot::Receiver<DownstreamOutcome>>,
    ) -> Option<tokio::task::JoinHandle<()>> {
        let rejection = self.dispatch_count == 0;
        let deferred = self.delivery.take();
        let attempts = self.dispatch_count;
        if report.is_none() && diagnostics.is_none()
            || rejection && (self.peer_ip.is_none() || report.is_none() || diagnostics.is_none())
        {
            return None;
        }
        let runtime = tokio::runtime::Handle::try_current().ok()?;
        let host = self.host.clone();
        let activity = self.activity.clone();
        let stop = self.stop.clone();
        let started = self.started;
        let response_started = self.response_started;
        let caller_permit = self.caller_permit.clone();
        activity.tasks.fetch_add(1, Ordering::SeqCst);
        Some(runtime.spawn(async move {
            let _caller_permit = caller_permit;
            let _guard = PersistenceGuard(activity);
            if rejection {
                if let Some(mut report) = report {
                    report.usage = None;
                    report.credential_scope = false;
                    report.diagnostics = diagnostics;
                    if tokio::time::timeout(Duration::from_secs(5), host.record_rejection(report)).await.is_err() {
                        eprintln!("Native API rejection persistence timed out");
                    }
                }
                return;
            }
            settle_downstream(
                &mut report,
                &mut diagnostics,
                downstream,
                stop,
                started,
                response_started,
                DOWNSTREAM_OUTCOME_TIMEOUT,
            )
            .await;
            if let (Some(context), Some(report)) = (&diagnostics, &report) {
                if let Some(delivery) = deferred {
                    delivery.finish(context, attempts, report.status, report.success, report.error.as_deref());
                }
                _guard.0.request_sizes.record(context, report.success, report.status);
            }
            let record = async {
                if let Some(report) = report {
                    if tokio::time::timeout(Duration::from_secs(5), host.record(report))
                        .await
                        .is_err()
                    {
                        eprintln!("Native API request record persistence timed out");
                    }
                }
            };
            let diagnostic = async {
                if let Some(context) = diagnostics {
                    if tokio::time::timeout(Duration::from_secs(5), host.diagnostic(context))
                        .await
                        .is_err()
                    {
                        eprintln!("Native API diagnostic persistence timed out");
                    }
                }
            };
            tokio::join!(record, diagnostic);
        }))
    }

    async fn persist(
        &mut self,
        report: Option<RequestReport>,
        diagnostics: Option<DiagnosticContext>,
        downstream: Option<oneshot::Receiver<DownstreamOutcome>>,
    ) {
        let _ = self.persistence_task(report, diagnostics, downstream);
        // Let an immediately-ready host record run without waiting on slow storage.
        tokio::task::yield_now().await;
    }

    pub(super) async fn fail(&mut self, error: &ServiceError) {
        if let Some(d) = &mut self.delivery { d.client_error(error); }
        let dispatched = self.dispatch_open;
        // Retain the last real attempt for account attribution. A subsequent
        // local decision can still change the error sent to the client.
        if !dispatched && self.dispatch_count > 0 && error.code != "client_cancelled" {
            if let Some(attempt) = self.diagnostics.as_mut().and_then(|ctx| ctx.attempts.last_mut())
                .filter(|a| a.status.is_some() && (a.status != Some(error.status)
                    || a.error_category.as_deref() != Some(error.code)))
            {
                attempt.client_outcome = Some(super::diagnostics::ClientOutcome {
                    status: error.status,
                    code: error.code.to_owned(),
                    local_rejection: error.upstream_not_sent || error.local_rejected_account_id.is_some()
                        || error.owner_quota.is_some()
                        || matches!(error.code, "usage_limit_reached" | "account_cooling" | "no_available_account"),
                });
            }
        }
        self.attempt_error(error);
        if error.code == super::network_recovery::CODE {
            // Keep each attempt's original transport error, but expose the
            // request-wide terminal reason without blaming a credential.
            if let Some(report) = self.report.as_mut() {
                report.error_message = Some(super::diagnostics::sanitize_error_text(&error.message));
                report.credential_scope = false;
            }
        }
        if matches!(error.code, "blocking_capacity_timeout" | "blocking_operation_timeout") {
            tracing::warn!(target: "codex_api", request_id=%self.diagnostic_request_id(),
                status=error.status, code=error.code, elapsed_ms=self.started.elapsed().as_millis() as u64,
                request_bytes=?self.request_size.as_ref().map(|size| size.total_bytes),
                upstream_attempts=self.dispatch_count, "[NativeAPI][state_timeout]");
        }
        if self.dispatch_count == 0 {
            if let Some(report) = self.report.as_mut() {
                report.error_message = Some(super::diagnostics::sanitize_error_text(&error.message));
            }
        }
        if dispatched && error.retry_after.is_some() {
            self.set_retry_after(error.retry_after);
        }
        self.complete(error.status, false, None, Some(error.code.to_string()))
            .await;
    }

    pub(super) async fn complete_local(&mut self) {
        self.idle();
        self.route_permit = None;
        self.pending_dispatch = None;
        let diagnostics = self.finish_diagnostic(200, true, None);
        self.report = None;
        self.persist(None, diagnostics, None).await;
    }

    /// A local handshake rejection negotiates HTTP without contacting upstream.
    pub(super) async fn transport_fallback(&mut self, _error: &ServiceError) {
        debug_assert_eq!(self.dispatch_count, 0);
        self.complete_local().await;
    }
}

impl Drop for RequestTracker {
    fn drop(&mut self) {
        use super::diagnostics::ConnectionRecoveryStopReason as StopReason;
        if let Some(d) = &mut self.delivery {
            d.cancelled(self.stop.stopped());
        }
        self.finish_connection_recovery(if self.stop.stopped() {
            StopReason::ServiceStopping
        } else { StopReason::ClientCancelled });
        self.finish_overload(if self.stop.stopped() { 503 } else { 499 }, false);
        if let Some(abort) = self.rebuild_abort.take() {
            abort.store(true, Ordering::Release);
        }
        self.idle();
        let (status, success, error) = if !self.dispatch_open && self.dispatch_count > 0 {
            self.report.as_ref().map(|report| (report.status, report.success, report.error.clone()))
                .unwrap_or((499, false, Some("client_cancelled".into())))
        } else if self.stop.stopped() {
            (503, false, Some("service_stopping".into()))
        } else {
            (499, false, Some("client_cancelled".into()))
        };
        let diagnostics = self.finish_diagnostic(status, success, error.as_deref());
        let mut report = self.report.take();
        if let Some(report) = &mut report {
            report.elapsed = self.started.elapsed();
            report.status = status;
            report.success = success;
            report.error = error;
            report.diagnostics = diagnostics.clone();
        }
        // Register persistence before releasing the request task so shutdown
        // cannot observe zero tasks between cancellation and recording.
        let downstream = self.downstream.take();
        let _ = self.persistence_task(report, diagnostics, downstream);
        self.activity.tasks.fetch_sub(1, Ordering::SeqCst);
        self.activity.changed.notify_waiters();
    }
}

async fn settle_downstream(
    report: &mut Option<RequestReport>,
    diagnostics: &mut Option<DiagnosticContext>,
    downstream: Option<oneshot::Receiver<DownstreamOutcome>>,
    mut stop: StopSignal,
    started: Instant,
    response_started: Instant,
    max_wait: Duration,
) {
    let (Some(report), Some(receiver)) = (report.as_mut(), downstream) else {
        return;
    };
    // An upstream failure is already terminal. Adapter cancellation or a
    // fallback response must never replace its original error or token usage.
    if !report.success {
        return;
    }
    let outcome = tokio::select! {
        biased;
        result = receiver => result.unwrap_or(DownstreamOutcome::Cancelled),
        _ = stop.wait() => DownstreamOutcome::Failed {
            status: 503, code: "service_stopping".into(), message: "The API service is stopping".into(), retry_after: None,
        },
        _ = tokio::time::sleep(max_wait) => DownstreamOutcome::Failed {
            status: 504, code: "downstream_outcome_timeout".into(), message: "Downstream processing timed out".into(), retry_after: None,
        },
    };
    let failure = match outcome {
        DownstreamOutcome::Success => None,
        DownstreamOutcome::Failed {
            status,
            code,
            message,
            retry_after,
        } => Some((status, code, message, retry_after)),
        DownstreamOutcome::Cancelled => Some((
            499,
            "client_cancelled".into(),
            "Client cancelled the response".into(),
            None,
        )),
    };
    if let Some((status, code, message, retry_after)) = failure {
        report.status = status;
        report.success = false;
        report.error = Some(code);
        report.error_message = Some(message);
        report.credential_scope = false;
        if retry_after.is_some() {
            report.retry_after = retry_after;
        }
        if let Some(context) = diagnostics.as_mut() {
            context.failure_phase = Some("downstream".into());
        }
    }
    let finished = Instant::now();
    report.elapsed = finished.duration_since(started);
    if let Some(context) = diagnostics.as_mut() {
        let elapsed = finished.duration_since(response_started).as_millis() as u64;
        context.output_generation_ms = context.first_response_ms.map(|first| {
            elapsed.saturating_sub(first)
        });
    }
    report.diagnostics = diagnostics.clone();
}

struct PersistenceGuard(Arc<Activity>);

impl Drop for PersistenceGuard {
    fn drop(&mut self) {
        self.0.tasks.fetch_sub(1, Ordering::SeqCst);
        self.0.changed.notify_waiters();
    }
}

pub(super) fn stopping_error() -> ServiceError {
    ServiceError::new(
        503,
        "service_stopping",
        "The API service is stopping; retry after switching completes",
    )
}
