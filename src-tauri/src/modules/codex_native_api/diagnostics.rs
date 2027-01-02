//! Transport-neutral diagnostics and the authenticated local management surface.
use std::{collections::HashMap, net::SocketAddr, sync::Arc};

use axum::{
    body::to_bytes,
    extract::{ConnectInfo, Request, State},
    http::Method,
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{contract::ServiceError, server::AppState};
pub use super::reasoning_diagnostics::{ReasoningSnapshot, RecordedEffort};
pub use super::request_metrics::{OverloadRetry, RequestSize, ResponsesHistoryRejection};

#[path = "diagnostic_error.rs"]
mod error;
pub(crate) use error::error_object;
pub(crate) use error::is_cloudflare_challenge;
pub(super) use error::cloudflare_gateway_message;
pub(crate) use error::upstream_error_metadata_status;
pub(super) use error::{
    failure_phase, sanitize_error_text, transport_failure, upstream_error_metadata,
};

// Only fixed protocol codes and typed hints may enter the audio diagnostics.
// The actual HTTP response can be a successful stream with a later error.
fn audio_error(value: &Value) -> Option<(&'static str, Option<bool>)> {
    let error = error_object(value);
    let code = match error["code"].as_str()? {
        "audio_processing_unavailable" => "audio_processing_unavailable",
        "audio_too_large" => "audio_too_large",
        _ => return None,
    };
    let retryable = error["retryable"].as_bool().or_else(|| value["retryable"].as_bool());
    Some((code, retryable))
}

pub(super) fn trace_audio_error(
    tracker: &super::lifecycle::RequestTracker,
    phase: &'static str,
    value: &Value,
    previous_wait: Option<std::time::Duration>,
    fence_active: Option<bool>,
) {
    let Some((code, retryable)) = audio_error(value) else { return };
    let wait = previous_wait.max(super::events::retry_after_event(value));
    tracing::info!(target: "codex_api", request_id=tracker.diagnostic_request_id(),
        phase, code, http_status=tracker.upstream_header_status,
        event_status=super::upstream_errors::explicit_error_status(value),
        reported_retryable=retryable, retry_after_ms=wait.map(|value| value.as_millis() as u64),
        retry_after_ms_hint=super::overload::diagnostics::event_hint_ms(value),
        pre_execution=super::bootstrap::pre_execution(value), fence_active,
        "[NativeAPI][audio_error]");
}

#[test]
fn audio_diagnostics_keep_only_recognized_codes_and_explicit_retry_hints() {
    use serde_json::json;
    assert_eq!(audio_error(&json!({"type":"response.failed","response":{"error":{
        "code":"audio_processing_unavailable","retryable":true,"message":"private"
    }}})), Some(("audio_processing_unavailable", Some(true))));
    assert_eq!(audio_error(&json!({"error":{"code":"audio_too_large","retryable":"unverified"}})),
        Some(("audio_too_large", None)));
    assert_eq!(audio_error(&json!({"error":{"code":"private","message":"audio_too_large"}})), None);
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticContext {
    pub request_id: String,
    #[serde(default)]
    pub client_identity_metadata_captured: bool,
    #[serde(default)]
    pub client_installation_id: Option<String>,
    #[serde(default)]
    pub client_chatgpt_account_id: Option<String>,
    pub client_instance_id: Option<String>,
    #[serde(default)]
    pub client_identity_captured: bool,
    #[serde(default)]
    pub client_session_id: Option<String>,
    #[serde(default)]
    pub client_thread_id: Option<String>,
    /// Internal routing feedback only; displayed header identities stay verbatim.
    #[serde(skip)]
    pub routing_identity: Option<super::contract::RoutingIdentity>,
    /// Internal failure classification, independent of optional payload logging.
    #[serde(skip)]
    pub upstream_request_scoped: bool,
    pub endpoint: String,
    pub method: String,
    pub started_at_ms: i64,
    pub first_response_ms: Option<u64>,
    #[serde(skip)]
    pub initial_local_prepare_ms: Option<u64>,
    #[serde(skip)]
    pub first_upstream_response_ms: Option<u64>,
    pub output_generation_ms: Option<u64>,
    pub proxy_route: Option<Value>,
    pub failure_phase: Option<String>,
    pub attempts: Vec<DiagnosticAttempt>,
    /// Connection failures proven to precede HTTP dispatch. Never inference attempts.
    /// Keep cold recovery state off every healthy request/report's inline layout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection_recovery: Option<Box<ConnectionRecoveryDiagnostic>>,
    pub payloads: Vec<DiagnosticPayload>,
    pub truncated: bool,
}

pub(crate) const MAX_UNSENT_CONNECTION_ATTEMPTS: usize = 32;

/// Typed, bounded metadata only: no source strings, URLs, headers or credentials.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectFailureMetadata {
    pub is_connect: bool,
    pub is_timeout: bool,
    pub is_builder: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub io_error_kind: Option<ConnectIoErrorKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_os_error: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectIoErrorKind {
    ConnectionRefused,
    ConnectionReset,
    ConnectionAborted,
    NotConnected,
    BrokenPipe,
    TimedOut,
    AddrNotAvailable,
    PermissionDenied,
    UnexpectedEof,
    Other,
}

impl ConnectFailureMetadata {
    pub(super) fn from_reqwest(source: &reqwest::Error) -> Self {
        let (io_error_kind, raw_os_error) = Self::typed_io_metadata(source);
        Self {
            is_connect: source.is_connect(),
            is_timeout: source.is_timeout(),
            is_builder: source.is_builder(),
            io_error_kind,
            raw_os_error,
        }
    }

    fn typed_io_metadata(source: &(dyn std::error::Error + 'static)) -> (Option<ConnectIoErrorKind>, Option<i32>) {
        let mut selected: Option<(ConnectIoErrorKind, Option<i32>)> = None;
        let mut current: Option<&(dyn std::error::Error + 'static)> = Some(source);
        for _ in 0..32 {
            let Some(error) = current else { break };
            if let Some(io) = error.downcast_ref::<std::io::Error>() {
                use std::io::ErrorKind;
                let kind = match io.kind() {
                    ErrorKind::ConnectionRefused => ConnectIoErrorKind::ConnectionRefused,
                    ErrorKind::ConnectionReset => ConnectIoErrorKind::ConnectionReset,
                    ErrorKind::ConnectionAborted => ConnectIoErrorKind::ConnectionAborted,
                    ErrorKind::NotConnected => ConnectIoErrorKind::NotConnected,
                    ErrorKind::BrokenPipe => ConnectIoErrorKind::BrokenPipe,
                    ErrorKind::TimedOut => ConnectIoErrorKind::TimedOut,
                    ErrorKind::AddrNotAvailable => ConnectIoErrorKind::AddrNotAvailable,
                    ErrorKind::PermissionDenied => ConnectIoErrorKind::PermissionDenied,
                    ErrorKind::UnexpectedEof => ConnectIoErrorKind::UnexpectedEof,
                    _ => ConnectIoErrorKind::Other,
                };
                let code = io.raw_os_error();
                // Prefer specific typed evidence, then an OS code. Equal-quality
                // inner causes win; kind and code always belong to the same node.
                let quality = (kind != ConnectIoErrorKind::Other, code.is_some());
                if selected.as_ref().is_none_or(|(old_kind, old_code)| {
                    quality >= (*old_kind != ConnectIoErrorKind::Other, old_code.is_some())
                }) {
                    selected = Some((kind, code));
                }
                current = io.get_ref().map(|inner| inner as &(dyn std::error::Error + 'static))
                    .or_else(|| error.source());
            } else {
                current = error.source();
            }
        }
        selected.map_or((None, None), |(kind, code)| (Some(kind), code))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionRecoveryStopReason {
    Recovered,
    FailureLimit,
    RecoveryDeadline,
    RequestDeadline,
    ClientCancelled,
    ServiceStopping,
    NonRetryable,
    RequestFailed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UnsentConnectionAttempt {
    pub sequence: u32,
    pub started_at_ms: i64,
    pub finished_at_ms: i64,
    pub latency_ms: u64,
    pub failure: ConnectFailureMetadata,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectionRecoveryDiagnostic {
    pub attempts: Vec<UnsentConnectionAttempt>,
    pub total_attempts: u32,
    pub dropped_attempts: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_reason: Option<ConnectionRecoveryStopReason>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at_ms: Option<i64>,
}

impl ConnectionRecoveryDiagnostic {
    pub(crate) fn normalize(&mut self) {
        self.attempts.sort_by_key(|attempt| attempt.sequence);
        self.attempts.dedup_by_key(|attempt| attempt.sequence);
        self.total_attempts = self.total_attempts.max(
            self.attempts.iter().map(|attempt| attempt.sequence).max().unwrap_or(0),
        );
        self.attempts.truncate(MAX_UNSENT_CONNECTION_ATTEMPTS);
        for attempt in &mut self.attempts {
            attempt.started_at_ms = attempt.started_at_ms.max(0);
            attempt.finished_at_ms = attempt.finished_at_ms.max(attempt.started_at_ms);
        }
        self.dropped_attempts = self.total_attempts.saturating_sub(self.attempts.len() as u32);
        self.finished_at_ms = self.finished_at_ms.map(|value| value.max(0));
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientOutcome {
    pub status: u16,
    pub code: String,
    pub local_rejection: bool,
}

pub const TOP_P_DRIFT_THRESHOLD: f64 = 0.005;
const TOP_P_DRIFT_EPSILON: f64 = 1e-12;

pub(crate) fn is_false(value: &bool) -> bool {
    !*value
}

pub(crate) fn client_sent_top_p(body: &Value) -> bool {
    body.get("top_p").is_some_and(|value| !value.is_null())
}

pub(crate) fn extract_observed_top_p(value: &Value) -> Option<f64> {
    value
        .get("response")
        .and_then(|response| response.get("top_p"))
        .or_else(|| value.get("top_p"))
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite())
}

pub(crate) fn compute_top_p_drift_warning(
    client_sent_top_p: bool,
    observed_top_p: Option<f64>,
) -> bool {
    !client_sent_top_p
        && observed_top_p.is_some_and(|value| {
            value.is_finite() && (value - 1.0).abs() + TOP_P_DRIFT_EPSILON >= TOP_P_DRIFT_THRESHOLD
        })
}

/// Only the decision is persisted. No input, credentials or upstream text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QuotaFailover {
    Switched,
    SelectedAccount,
    HistoryUnavailable,
    NoCandidate,
    RetryLimit,
    NotReplayable,
    SelectionFailed,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticAttempt {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_failover: Option<QuotaFailover>,
    /// Only when the gateway ends the request differently after this attempt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_outcome: Option<ClientOutcome>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_reasoning: Option<ReasoningSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_reasoning: Option<ReasoningSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_affinity: Option<crate::models::codex_local_access::CodexSessionAffinity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_request: Option<crate::models::codex_local_access::CodexLocalAccessImageRequestDiagnostic>,
    #[serde(skip)]
    pub failure_cooldown_recorded: bool,
    #[serde(skip)]
    pub confirmed_quota_cooldown_recorded: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_size: Option<RequestSize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_request_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub responses_history_rejection: Option<ResponsesHistoryRejection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overload_retry: Option<OverloadRetry>,
    pub authorization_route: Option<String>,
    pub sequence: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transport_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transport_pool_retired: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transport_http1_fallback: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_http_version: Option<String>,
    #[serde(default)]
    pub upstream_identity_metadata_captured: bool,
    #[serde(default)]
    pub upstream_installation_id: Option<String>,
    #[serde(default)]
    pub upstream_chatgpt_account_id: Option<String>,
    #[serde(default)]
    pub account_identity: Option<crate::modules::codex_api_identity::InstallationProfile>,
    pub account_id: String,
    pub account_email: Option<String>,
    pub model_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_model: Option<String>,
    pub transport: String,
    #[serde(default)]
    pub upstream_identity_captured: bool,
    #[serde(default)]
    pub upstream_session_id: Option<String>,
    #[serde(default)]
    pub upstream_thread_id: Option<String>,
    pub started_at_ms: i64,
    pub latency_ms: u64,
    pub status: Option<u16>,
    pub success: bool,
    pub error_category: Option<String>,
    pub error_message: Option<String>,
    pub failure_phase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability_fallback: Option<CapabilityFallbackTrace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authorization_fallback: Option<AuthorizationFallbackTrace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_tier_adaptation: Option<crate::models::codex_local_access::CodexLocalAccessServiceTierAdaptation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_request_id: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub client_sent_top_p: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_top_p: Option<f64>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub top_p_drift_warning: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthorizationFallbackTrace {
    #[serde(default)]
    pub trigger_stage: String,
    pub reason: String,
    pub from_account_id: String,
    pub to_account_id: String,
    pub from_route: String,
    pub to_route: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityFallbackTrace {
    pub reason: String,
    pub capabilities: Vec<String>,
    pub from_account_id: String,
    pub from_model: String,
    pub to_account_id: String,
    pub to_model: String,
}

#[derive(Clone, Debug, Default)]
pub(super) struct HeaderIdentity {
    pub captured: bool,
    pub session: Option<String>,
    pub thread: Option<String>,
    pub metadata_captured: bool,
    pub installation: Option<String>,
    pub account: Option<String>,
}

pub(super) fn capture_header_identity(headers: &axum::http::HeaderMap) -> HeaderIdentity {
    fn identity(value: Option<&axum::http::HeaderValue>) -> Result<Option<String>, ()> {
        let Some(value) = value else {
            return Ok(None);
        };
        let value = std::str::from_utf8(value.as_bytes()).map_err(|_| ())?;
        if value.is_empty() {
            return Ok(None);
        }
        if value.len() > 4096 || value.chars().any(char::is_control) {
            return Err(());
        }
        Ok(Some(value.to_owned()))
    }
    let session_header = headers
        .get("session-id")
        .filter(|value| !value.as_bytes().is_empty())
        .or_else(|| headers.get("session_id"));
    let session = identity(session_header);
    let thread = identity(headers.get("thread-id").filter(|value|!value.as_bytes().is_empty()).or_else(||headers.get("thread_id")));
    let mut snapshot = match (session, thread) {
        (Ok(session), Ok(thread)) => HeaderIdentity {
            captured: true,
            session,
            thread,
            ..Default::default()
        },
        _ => HeaderIdentity::default(),
    };
    if let (Ok(installation), Ok(account)) = (
        identity(headers.get("x-codex-installation-id")),
        identity(headers.get("chatgpt-account-id")),
    ) {
        snapshot.metadata_captured = true;
        snapshot.installation = installation;
        snapshot.account = account;
    }
    snapshot
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticPayload {
    pub stage: String,
    pub attempt_sequence: Option<u32>,
    pub transport: String,
    pub content_type: String,
    pub headers: HashMap<String, String>,
    pub body: String,
    pub truncated: bool,
    pub original_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManagementRequest {
    DiagnosticsConfig {
        enabled: bool,
    },
    DiagnosticsEvents,
    ResetAuth {
        account_ids: Vec<String>,
    },
    ResetScheduler {
        account_ids: Vec<String>,
    },
    Quota,
    Connection,
    Usage { range: String },
    KeyStats { query: crate::modules::codex_remote_service::KeyQuery },
    KeyRequests { query: crate::modules::codex_remote_service::KeyQuery },
    KeySession { query: crate::modules::codex_remote_service::KeyQuery },
    ServiceTier {
        speed: String,
        revision: u64,
        loopback: bool,
    },
}

impl ManagementRequest {
    pub fn requires_internal_key(&self) -> bool {
        matches!(
            self,
            Self::DiagnosticsConfig { .. } | Self::DiagnosticsEvents | Self::ServiceTier { .. }
        )
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DiagnosticsConfig {
    request_payload_logging: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ResetAccounts {
    account_ids: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ServiceTier {
    speed: String,
    revision: u64,
}

fn invalid_request() -> ServiceError {
    ServiceError::new(400, "invalid_request", "Invalid management request")
}

fn parse_management(
    method: &Method,
    path: &str,
    body: &[u8],
    loopback: bool,
) -> Result<ManagementRequest, ServiceError> {
    let post = *method == Method::POST;
    match path {
        "/v1/cockpit/diagnostics/config" if post => {
            let input: DiagnosticsConfig =
                serde_json::from_slice(body).map_err(|_| invalid_request())?;
            Ok(ManagementRequest::DiagnosticsConfig {
                enabled: input.request_payload_logging,
            })
        }
        "/v1/cockpit/diagnostics/events" if *method == Method::GET => {
            Ok(ManagementRequest::DiagnosticsEvents)
        }
        "/v1/cockpit/quota" if *method == Method::GET => Ok(ManagementRequest::Quota),
        "/v1/cockpit/connection" if *method == Method::GET => Ok(ManagementRequest::Connection),
        "/v1/cockpit/usage" if *method == Method::GET => Ok(ManagementRequest::Usage { range: "week".into() }),
        "/v1/cockpit/stats" if *method == Method::GET => Ok(ManagementRequest::KeyStats { query: Default::default() }),
        "/v1/cockpit/requests" if *method == Method::GET => Ok(ManagementRequest::KeyRequests { query: Default::default() }),
        "/v1/cockpit/session" if *method == Method::GET => Ok(ManagementRequest::KeySession { query: Default::default() }),
        "/v1/cockpit/auth/reset" | "/v1/cockpit/accounts/reset-scheduler" if post => {
            let input: ResetAccounts =
                serde_json::from_slice(body).map_err(|_| invalid_request())?;
            if input.account_ids.is_empty() || input.account_ids.len() > 1024 {
                return Err(invalid_request());
            }
            let mut account_ids = Vec::new();
            for id in input.account_ids {
                let id = id.trim();
                if id.is_empty() || id.len() > 256 || id.chars().any(char::is_control) {
                    return Err(invalid_request());
                }
                if !account_ids.iter().any(|existing| existing == id) {
                    account_ids.push(id.to_string());
                }
            }
            if path.ends_with("auth/reset") {
                Ok(ManagementRequest::ResetAuth { account_ids })
            } else {
                Ok(ManagementRequest::ResetScheduler { account_ids })
            }
        }
        "/v1/cockpit/service-tier-default" if post => {
            let input: ServiceTier = serde_json::from_slice(body).map_err(|_| invalid_request())?;
            if input.revision == 0
                || !matches!(input.speed.as_str(), "standard" | "fast" | "ultrafast")
            {
                return Err(invalid_request());
            }
            Ok(ManagementRequest::ServiceTier {
                speed: input.speed,
                revision: input.revision,
                loopback,
            })
        }
        _ => Err(ServiceError::new(
            404,
            "not_found",
            "Management endpoint not found",
        )),
    }
}

/// Register the six exact management paths with their corresponding GET/POST methods.
/// ConnectInfo comes from the accepted socket, never Forwarded/X-Forwarded-For.
pub(super) async fn management(
    State(state): State<Arc<AppState>>,
    request: Request,
) -> Result<Json<Value>, ServiceError> {
    let _tracker = state.begin()?;
    let readonly_self = matches!(request.uri().path(), "/v1/cockpit/connection" | "/v1/cockpit/usage" | "/v1/cockpit/stats" | "/v1/cockpit/requests" | "/v1/cockpit/session");
    let caller = state.authorize_for(request.headers(), readonly_self).await?;
    let range = request.uri().query().and_then(|query| url::form_urlencoded::parse(query.as_bytes())
        .find(|(key, _)| key == "range").map(|(_, value)| value.into_owned())).unwrap_or_else(|| "week".into());
    let loopback = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .is_some_and(|peer| peer.0.ip().is_loopback());
    let (parts, body) = request.into_parts();
    let mut stop = state.stop.clone();
    let body = tokio::select! {
        _ = stop.wait() => return Err(super::lifecycle::stopping_error()),
        result = tokio::time::timeout(state.options.request_timeout, to_bytes(body, 16 * 1024)) => {
            result.map_err(|_| ServiceError::new(408, "request_body_timeout", "Management request timed out"))?
                .map_err(|_| ServiceError::new(413, "request_too_large", "Management request is too large"))?
        }
    };
    let mut request = parse_management(&parts.method, parts.uri.path(), &body, loopback)?;
    if matches!(request,ManagementRequest::KeyStats{..}|ManagementRequest::KeyRequests{..}|ManagementRequest::KeySession{..}) {
        let query: crate::modules::codex_remote_service::KeyQuery =
            serde_urlencoded::from_str(parts.uri.query().unwrap_or_default()).map_err(|_|invalid_request())?;
        request=if matches!(request,ManagementRequest::KeyStats{..}) {
            ManagementRequest::KeyStats{query}
        } else if matches!(request,ManagementRequest::KeySession{..}) {ManagementRequest::KeySession{query}}
        else { ManagementRequest::KeyRequests{query} };
    }
    if matches!(request, ManagementRequest::Usage { .. }) {
        if !matches!(range.as_str(), "day" | "week" | "month" | "all") { return Err(invalid_request()); }
        request = ManagementRequest::Usage { range };
    }
    tokio::select! {
        _ = stop.wait() => Err(super::lifecycle::stopping_error()),
        result = tokio::time::timeout(state.options.request_timeout, state.host.management(&caller, request)) =>
            result.map_err(|_| ServiceError::new(504, "management_timeout", "Management operation timed out"))?.map(Json),
    }
}
