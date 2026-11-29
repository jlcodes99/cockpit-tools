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

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticAttempt {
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

#[cfg(test)]
#[path = "diagnostic_identity_tests.rs"]
mod identity_tests;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn management_requests_require_exact_fields_and_real_loopback() {
        assert!(parse_management(
            &Method::POST,
            "/v1/cockpit/diagnostics/config",
            br#"{"requestPayloadLogging":true}"#,
            false
        )
        .unwrap()
        .requires_internal_key());
        for body in [
            br#"{}"#.as_slice(),
            br#"{"requestPayloadLogging":true,"accountIds":["victim"]}"#,
        ] {
            assert!(
                parse_management(&Method::POST, "/v1/cockpit/diagnostics/config", body, false)
                    .is_err()
            );
        }
        assert_eq!(
            parse_management(
                &Method::POST,
                "/v1/cockpit/service-tier-default",
                br#"{"speed":"fast","revision":2}"#,
                false
            )
            .unwrap(),
            ManagementRequest::ServiceTier {
                speed: "fast".into(),
                revision: 2,
                loopback: false
            }
        );
        assert!(parse_management(
            &Method::POST,
            "/v1/cockpit/service-tier-default",
            br#"{"speed":"fast","revision":0}"#,
            true
        )
        .is_err());
    }

    #[test]
    fn reset_ids_are_bounded_nonempty_and_deduplicated() {
        assert_eq!(
            parse_management(
                &Method::POST,
                "/v1/cockpit/accounts/reset-scheduler",
                br#"{"accountIds":["a"," a "]}"#,
                false
            )
            .unwrap(),
            ManagementRequest::ResetScheduler {
                account_ids: vec!["a".into()]
            }
        );
        assert!(parse_management(
            &Method::POST,
            "/v1/cockpit/auth/reset",
            br#"{"accountIds":[]}"#,
            true
        )
        .is_err());
        assert!(parse_management(&Method::GET, "/v1/cockpit/auth/reset", b"", true).is_err());
        assert!(!ManagementRequest::Quota.requires_internal_key());
    }

    #[test]
    fn management_accepts_all_three_speed_choices_and_rejects_unknown_values() {
        for speed in ["standard", "fast", "ultrafast"] {
            let body = serde_json::json!({"speed":speed,"revision":1}).to_string();
            let request = parse_management(
                &Method::POST,
                "/v1/cockpit/service-tier-default",
                body.as_bytes(),
                true,
            )
            .unwrap();
            assert!(request.requires_internal_key());
            assert_eq!(
                request,
                ManagementRequest::ServiceTier {
                    speed: speed.into(),
                    revision: 1,
                    loopback: true
                }
            );
        }
        assert!(parse_management(
            &Method::POST,
            "/v1/cockpit/service-tier-default",
            br#"{"speed":"turbo","revision":1}"#,
            true
        )
        .is_err());
    }
}

#[cfg(test)]
mod connection_metadata_tests {
    use super::*;

    #[test]
    fn connection_recovery_optional_context_is_pointer_sized_and_wire_compatible() {
        assert_eq!(
            std::mem::size_of::<Option<Box<ConnectionRecoveryDiagnostic>>>(),
            std::mem::size_of::<usize>(),
            "cold connection recovery metadata must not inflate every request tracker"
        );
        let recovery = ConnectionRecoveryDiagnostic {
            attempts: vec![UnsentConnectionAttempt {
                sequence: 1,
                started_at_ms: 100,
                finished_at_ms: 101,
                latency_ms: 1,
                failure: ConnectFailureMetadata {
                    is_connect: true,
                    io_error_kind: Some(ConnectIoErrorKind::ConnectionRefused),
                    ..Default::default()
                },
            }],
            total_attempts: 1,
            stop_reason: Some(ConnectionRecoveryStopReason::Recovered),
            finished_at_ms: Some(102),
            ..Default::default()
        };
        let context = DiagnosticContext {
            connection_recovery: Some(Box::new(recovery.clone())),
            ..Default::default()
        };
        assert_eq!(
            std::mem::size_of_val(&context.connection_recovery),
            std::mem::size_of::<usize>(),
            "the actual DiagnosticContext field must remain pointer sized"
        );
        eprintln!(
            "connection diagnostic layout: optional={} context={} report={} tracker={} bytes",
            std::mem::size_of_val(&context.connection_recovery),
            std::mem::size_of::<DiagnosticContext>(),
            std::mem::size_of::<super::super::contract::RequestReport>(),
            std::mem::size_of::<super::super::lifecycle::RequestTracker>(),
        );
        let encoded = serde_json::to_value(&context).unwrap();
        assert_eq!(encoded["connectionRecovery"], serde_json::to_value(&recovery).unwrap());
        let decoded: DiagnosticContext = serde_json::from_value(encoded).unwrap();
        assert_eq!(decoded.connection_recovery.as_deref(), Some(&recovery));
        let absent = serde_json::to_value(DiagnosticContext::default()).unwrap();
        assert!(absent.get("connectionRecovery").is_none());
        let legacy: DiagnosticContext = serde_json::from_value(absent).unwrap();
        assert!(legacy.connection_recovery.is_none());
    }

    #[test]
    fn connection_metadata_nested_other_preserves_connection_refused_and_os_code() {
        let refused = std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "synthetic-private-detail");
        let outer = std::io::Error::other(std::io::Error::other(refused));
        assert_eq!(ConnectFailureMetadata::typed_io_metadata(&outer),
            (Some(ConnectIoErrorKind::ConnectionRefused), None));

        #[cfg(windows)]
        let code = 10061;
        #[cfg(not(windows))]
        let code = 111;
        let inner = std::io::Error::from_raw_os_error(code);
        let expected_kind = inner.kind();
        let outer = std::io::Error::other(inner);
        let (kind, stored_code) = ConnectFailureMetadata::typed_io_metadata(&outer);
        assert_eq!(stored_code, Some(code));
        if expected_kind == std::io::ErrorKind::ConnectionRefused {
            assert_eq!(kind, Some(ConnectIoErrorKind::ConnectionRefused));
        }
    }

    #[test]
    fn connection_metadata_broken_pipe_is_not_downgraded_by_inner_other() {
        let source = std::io::Error::new(std::io::ErrorKind::BrokenPipe,
            std::io::Error::other("synthetic-private-detail"));
        assert_eq!(ConnectFailureMetadata::typed_io_metadata(&source),
            (Some(ConnectIoErrorKind::BrokenPipe), None));
        assert_eq!(serde_json::to_string(&ConnectIoErrorKind::BrokenPipe).unwrap(), "\"broken_pipe\"");
    }

    #[tokio::test]
    async fn connection_metadata_loopback_error_contains_only_typed_facts() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let error = reqwest::Client::builder().no_proxy().build().unwrap()
            .get(format!("http://{address}/synthetic-private-path?token=synthetic-secret"))
            .send().await.unwrap_err();
        assert!(error.is_connect());
        let metadata = ConnectFailureMetadata::from_reqwest(&error);
        assert!(metadata.is_connect);
        assert!(!metadata.is_builder);
        assert_eq!(metadata.io_error_kind, Some(ConnectIoErrorKind::ConnectionRefused));
        let encoded = serde_json::to_string(&metadata).unwrap();
        assert!(!encoded.contains("synthetic-secret"));
        assert!(!encoded.contains("synthetic-private-path"));
        assert!(!encoded.contains(&address.to_string()));
    }

    #[test]
    fn connection_metadata_builder_is_typed_and_untrusted_fields_are_rejected() {
        let error = reqwest::Client::new().get("https://[invalid:synthetic-secret").build().unwrap_err();
        let metadata = ConnectFailureMetadata::from_reqwest(&error);
        assert!(metadata.is_builder);
        assert!(!serde_json::to_string(&metadata).unwrap().contains("synthetic-secret"));
        assert!(serde_json::from_value::<ConnectFailureMetadata>(serde_json::json!({
            "isConnect": true, "isTimeout": false, "isBuilder": false,
            "ioErrorKind": "http://synthetic:secret@example.invalid"
        })).is_err());
        assert!(serde_json::from_value::<ConnectFailureMetadata>(serde_json::json!({
            "isConnect": true, "isTimeout": false, "isBuilder": false,
            "source": "synthetic-secret"
        })).is_err());
    }
}
