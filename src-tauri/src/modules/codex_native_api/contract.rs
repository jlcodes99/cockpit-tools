//! Host boundary for the native Responses service. No transport or legacy gateway logic lives here.
use std::{sync::Arc, time::Duration};

use axum::http::HeaderMap;
use futures_util::future::BoxFuture;
use serde_json::Value;

pub use super::multi_agent_compat::{ModelProfile, Options as MultiAgentOptions};

pub(crate) const MIXED_MODEL_ROUTING_CALLER_ID: &str = "mixed_model_routing";

/// Maximum time that the native gateway may keep a request alive while every
/// eligible account is cooling after a real 429. The normal retry setting is
/// intentionally short for generic failures. Rate-limit recovery needs a
/// separate bounded window so long-running conversations do not immediately
/// surface a terminal 429 when the next account will become usable shortly.
pub(crate) const MAX_RECOVERABLE_RATE_LIMIT_WAIT: Duration = Duration::from_secs(5 * 60);

/// Return the bounded wait used by a cooldown round. Only upstream 429s get
/// the extended window. Other status codes retain the configured retry cap.
pub(crate) fn recoverable_cooldown_wait_limit(configured: Duration, status: u16) -> Duration {
    if status == 429 {
        recoverable_route_cooldown_wait_limit(configured)
    } else {
        configured
    }
}

/// Route selection uses typed cooldown errors before a request has a status
/// code. Apply the same bounded window to those explicit account/quota states.
pub(crate) fn recoverable_route_cooldown_wait_limit(configured: Duration) -> Duration {
    if configured >= Duration::from_secs(10) {
        configured.max(MAX_RECOVERABLE_RATE_LIMIT_WAIT)
    } else {
        configured
    }
}

#[derive(Clone, Debug, Default)]
pub struct MultiAgentPolicy {
    pub options: MultiAgentOptions,
    pub models: Vec<ModelProfile>,
}

#[derive(Clone, Debug)]
pub struct Caller {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug)]
pub struct RouteRequest {
    pub model: String,
    pub session_id: Option<String>,
    pub thread_id: Option<String>,
    pub parent_thread_id: Option<String>,
    /// True only for explicit parallel subagent spawns (e.g. x-openai-subagent: collab_spawn).
    pub explicit_subagent: bool,
    pub preferred_account_id: Option<String>,
    pub soft_preferred_account_id: Option<String>,
    /// Host-only target; public callers must not acquire broader scope through this header.
    pub target_account_id: Option<String>,
    pub force_refresh: bool,
    pub image_generation_requested: bool,
    /// Actual image content in this turn/history, independent of image-generation tools.
    pub image_input: bool,
    /// Accounts already attempted for this request, never the whole session.
    pub excluded_account_ids: Vec<String>,
    pub requires_permit: bool,
    /// Named non-Responses operation; preserves model ACLs while selecting compatible credentials.
    pub auxiliary: Option<String>,
    /// Effective request features before provider-specific normalization.
    pub required_capabilities: Vec<String>,
    /// Select only explicitly configured backups; never relax caller/model scope.
    pub capability_fallback_from: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct CapabilityFallbackDecision {
    pub enabled: bool,
    pub unsupported: Vec<String>,
}

/// Validated client routing identities before account-specific upstream rewriting.
#[derive(Clone, Debug, Default)]
pub struct RoutingIdentity {
    pub session_id: Option<String>,
    pub thread_id: Option<String>,
    pub parent_thread_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ExecutionPolicy {
    pub compaction_model: Option<String>,
    /// Internal host capability. The application always enables it; legacy
    /// capability injection remains available for migration and isolation tests.
    pub account_switch_rebuild: bool,
    pub open_timeout: Duration,
    pub idle_timeout: Duration,
    pub image_open_timeout: Duration,
    pub image_idle_timeout: Duration,
    /// Total opening attempts for a streaming request, including its first try.
    pub stream_open_max_attempts: u8,
    /// Zero matches Go: no overall deadline for ordinary requests.
    pub total_timeout: Duration,
    /// Recovery after the first typed transport failure, shared across routes.
    /// This does not limit a healthy first attempt or an active response stream.
    pub network_recovery_timeout: Duration,
    pub network_recovery_max_failures: u8,
    /// Maximum distinct credentials per selection round, including the first.
    /// Zero means no credential-count limit (pool, time and replay fences still apply).
    pub credential_retries: u16,
    pub retry_max_delay: Duration,
    pub continuous_overload_retry: bool,
    pub send_retries: u8,
    pub send_retry_max_delay: Duration,
    pub retry_base_delay: Duration,
    pub status_retries: u8,
    pub status_retry_base_delay: Duration,
    pub status_retry_max_delay: Duration,
    pub bootstrap_retries: u8,
    pub keepalive: Duration,
    pub immediate_sse: bool,
    pub websocket_connect_timeout: Duration,
    pub websocket_connect_budget: Duration,
    pub chat_skip_old_reasoning: bool,
    pub websocket_initial_timeout: Duration,
    pub websocket_fragment_timeout: Duration,
    pub websocket_idle_timeout: Duration,
    pub websocket_heartbeat: Duration,
}

impl Default for ExecutionPolicy {
    fn default() -> Self {
        Self {
            compaction_model: None,
            account_switch_rebuild: true,
            open_timeout: Duration::from_secs(30),
            idle_timeout: Duration::from_secs(180),
            image_open_timeout: Duration::from_secs(600),
            image_idle_timeout: Duration::from_secs(180),
            stream_open_max_attempts: 1,
            total_timeout: Duration::ZERO,
            network_recovery_timeout: super::network_recovery::DEFAULT_TIMEOUT,
            network_recovery_max_failures: super::network_recovery::DEFAULT_MAX_FAILURES,
            credential_retries: 0,
            retry_max_delay: Duration::from_secs(1),
            continuous_overload_retry: false,
            send_retries: 0,
            send_retry_max_delay: Duration::from_millis(1200),
            retry_base_delay: Duration::from_millis(200),
            status_retries: 0,
            status_retry_base_delay: Duration::from_millis(300),
            status_retry_max_delay: Duration::from_millis(1500),
            bootstrap_retries: 0,
            keepalive: Duration::ZERO,
            immediate_sse: false,
            websocket_connect_timeout: Duration::from_secs(30),
            websocket_connect_budget: Duration::from_secs(60),
            chat_skip_old_reasoning: false,
            websocket_initial_timeout: Duration::from_secs(30),
            websocket_fragment_timeout: Duration::from_secs(60),
            websocket_idle_timeout: Duration::from_secs(180),
            websocket_heartbeat: Duration::ZERO,
        }
    }
}

impl ExecutionPolicy {
    pub fn for_images(mut self) -> Self {
        self.open_timeout = self.image_open_timeout;
        self.idle_timeout = self.image_idle_timeout;
        self.network_recovery_timeout = self.network_recovery_timeout.max(self.image_open_timeout);
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResponsesSearch {
    Native,
    Disabled,
    /// Use a function only when the upstream has no native search support.
    FunctionFallback,
}

/// Pool invalidation identifies one client's generation. Dial failover
/// compares the configured binding, before the per-account loopback router.
#[derive(PartialEq, Eq)]
pub struct TransportIdentity {
    pub pool: String,
    pub proxy_binding: Option<[u8; 32]>,
}

impl TransportIdentity {
    pub fn new(pool: String, proxy_binding: Option<[u8; 32]>) -> Arc<Self> {
        Arc::new(Self { pool, proxy_binding })
    }

    pub fn binding_id(raw: &str) -> [u8; 32] {
        use sha2::{Digest, Sha256};
        let raw = raw.trim();
        // HTTP/SOCKS credentials can select different exits. Retain them
        // in the comparison only. Do not treat opaque catalog IDs as URLs.
        if raw.split_once("://").is_some_and(|(scheme, _)| {
            matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https" | "socks5" | "socks5h")
        }) {
            if let Ok(mut url) = reqwest::Url::parse(raw) {
                url.set_fragment(None);
                return Sha256::digest(url.as_str().trim_end_matches('/').as_bytes()).into();
            }
        }
        Sha256::digest(raw.as_bytes()).into()
    }
}

#[derive(Clone)]
pub struct Route {
    /// An explicit Responses declaration belongs to this attempt only.
    pub client_tool_search: Option<ResponsesSearch>,
    /// Local observation only, never a routing instruction or a wire header.
    pub session_affinity: Option<crate::models::codex_local_access::CodexSessionAffinity>,
    pub account_id: String,
    /// Credential namespace for continuation state; business membership remains account_id.
    pub continuity_account_id: Option<String>,
    /// Stable owner identity (including workspace), independent of token refreshes.
    pub owner_id: String,
    /// Stable installation identity; independent of continuation ownership.
    pub installation_profile: Option<crate::modules::codex_api_identity::InstallationProfile>,
    /// Opaque configuration/credential digest and client generation. Never sent upstream.
    pub transport_identity: Option<Arc<TransportIdentity>>,
    /// SIWC authorization epoch used for this attempt; internal only.
    pub official_authorization_revision: Option<String>,
    pub official_registration_id: Option<String>,
    /// Persistent official binding which authorized this same-source local fallback.
    pub official_fallback_registration_id: Option<String>,
    pub official_fallback_authorization_revision: Option<String>,
    /// Opaque snapshot of the caller ACL and official route authorization.
    pub authorization_scope_fingerprint: Option<String>,
    pub official_fallback_failure: Option<OfficialFallbackFailure>,
    /// Responses base: e.g. https://chatgpt.com/backend-api/codex or https://api.openai.com/v1.
    pub base_url: String,
    pub model: String,
    pub headers: HeaderMap,
    pub client: reqwest::Client,
    pub proxy_url: Option<String>,
    /// Sanitized route diagnostics; never forwarded as an upstream header.
    pub proxy_route: Option<Value>,
    pub chatgpt: bool,
    /// Independent Sign in with ChatGPT plan grant; never a Codex backend route.
    pub chatgpt_plan: bool,
    /// Upstream wire protocol, independently of the protocol used by the caller.
    pub wire_api: WireApi,
    pub compact_endpoint: Option<EndpointOverride>,
    pub websocket_endpoint: Option<EndpointOverride>,
    pub default_service_tier: Option<RouteServiceTier>,
    /// Held until the request or stream actually ends.
    pub permit: Option<Arc<dyn Send + Sync>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RouteServiceTier {
    Default(String),
    ApiServiceDefault(String),
    MemberOverride(crate::models::codex::CodexAppSpeed),
}

impl Route {
    pub(super) fn transport_pool(&self) -> Option<&str> {
        self.transport_identity.as_ref().map(|identity| identity.pool.as_str())
    }

    pub(super) fn uses_codex_session_mapping(&self) -> bool {
        self.chatgpt && !self.chatgpt_plan
    }

    pub fn continuity_id(&self) -> &str {
        self.continuity_account_id
            .as_deref()
            .unwrap_or(&self.account_id)
    }
}

#[derive(Clone)]
pub struct EndpointOverride {
    pub base_url: String,
    /// Destination-specific credentials; callers retain only sanitized request headers.
    pub headers: HeaderMap,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WireApi {
    #[default]
    Responses,
    Chat,
    Anthropic,
}

#[derive(Clone, Debug)]
pub struct ImageRouteRequest {
    pub model: Option<String>,
    /// Main Responses model, when image generation is requested through that API.
    pub responses_model: Option<String>,
    pub edit: bool,
    pub target_account_id: Option<String>,
    pub force_refresh: bool,
    pub preferred_account_id: Option<String>,
    /// Sources already attempted before any image output; never session-wide.
    pub excluded_account_ids: Vec<String>,
}

#[derive(Clone)]
pub struct ImageRoute {
    pub route: Route,
    pub image_model: String,
    pub main_model: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportFailureKind {
    TlsDecrypt,
    TlsDecryptHttp2,
    Network,
}

#[derive(Clone, Debug)]
pub(crate) struct OwnerQuotaRejection {
    /// A bounded retry on the original account can use local cooldown evidence.
    pub wait: Option<Duration>,
    /// The original routing decision would have allowed a binding fallback.
    pub binding_unavailable: bool,
    /// Another eligible account passed the current quota and cooldown checks.
    pub backup_available: bool,
}

#[derive(Clone, Debug)]
pub struct ServiceError {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
    /// Structured public upstream error details, sanitized at the output boundary.
    pub response_error: Option<Value>,
    pub retry_after: Option<Duration>,
    pub credential_scope: bool,
    pub transient_rate_limit: bool,
    /// Local, typed transport evidence; never inferred from an upstream message.
    pub transport_failure: Option<TransportFailureKind>,
    /// Proven local build/connect failure before an HTTP request reached upstream.
    /// Timeouts, read failures and WebSocket upgrade failures do not establish this.
    pub upstream_not_sent: bool,
    /// Internal identity of a candidate rejected by a local pre-dispatch gate
    /// (quota admission or pre-send authorization validation). This is never
    /// exposed in the public error response.
    pub local_rejected_account_id: Option<String>,
    /// Local routing evidence for owner-bound recovery, never sent to clients.
    pub(crate) owner_quota: Option<OwnerQuotaRejection>,
}

impl ServiceError {
    /// These deadline codes are produced by our transport, never copied from
    /// upstream error text. Retiring a pool grants no permission to replay.
    pub(crate) fn transport_failure_kind(&self) -> Option<TransportFailureKind> {
        self.transport_failure.or_else(|| match self.code {
            "upstream_connect_timeout"
            | "upstream_idle_timeout"
            | "upstream_timeout"
            | "websocket_connect_timeout"
            | "websocket_send_timeout"
            | "websocket_initial_timeout" => Some(TransportFailureKind::Network),
            _ => None,
        })
    }

    pub fn new(status: u16, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
            response_error: None,
            retry_after: None,
            credential_scope: false,
            transient_rate_limit: false,
            transport_failure: None,
            upstream_not_sent: false,
            local_rejected_account_id: None,
            owner_quota: None,
        }
    }

    pub fn with_retry_after(mut self, delay: Option<Duration>) -> Self {
        self.retry_after = delay;
        self
    }

    pub fn with_error_details(mut self, error: Value) -> Self {
        self.transient_rate_limit = super::transient_rate_limit::applies(&error);
        if self.transient_rate_limit {
            self.status = 429;
            self.credential_scope = false;
        }
        self.response_error = Some(error);
        self
    }

    pub fn with_credential_scope(mut self, credential_scope: bool) -> Self {
        self.credential_scope = credential_scope && !self.transient_rate_limit;
        self
    }

    pub fn with_upstream_not_sent(mut self, upstream_not_sent: bool) -> Self {
        self.upstream_not_sent = upstream_not_sent;
        self
    }

    pub fn with_local_rejected_account(mut self, account_id: impl Into<String>) -> Self {
        self.local_rejected_account_id = Some(account_id.into());
        self.upstream_not_sent = true;
        self
    }

    pub(crate) fn oauth_preparation_failed(&self) -> bool {
        matches!(
            (self.status, self.code),
            (401, "reauthorization_required" | "credentials_unavailable")
                | (503, "credential_refresh_failed")
                | (504, "credential_refresh_timeout")
        )
    }

    pub(crate) fn account_binding_unavailable(&self) -> bool {
        (self.status == 409 && self.code == "account_binding_unavailable")
            || self.owner_quota.as_ref().is_some_and(|quota| quota.binding_unavailable)
    }
}

impl std::fmt::Display for ServiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ServiceError {}

#[derive(Clone, Debug)]
pub struct RequestReport {
    /// Address of the accepted TCP socket. Forwarded headers are not consulted.
    pub peer_ip: Option<std::net::IpAddr>,
    pub transient_rate_limit: bool,
    /// One-way fingerprint of the actual SIWC access token for stale-error fencing.
    /// Never serialized into public logs or request payloads.
    pub official_access_fingerprint: Option<String>,
    pub official_authorization_revision: Option<String>,
    pub official_registration_id: Option<String>,
    /// Persistent official binding which authorized this same-source local fallback.
    pub official_fallback_registration_id: Option<String>,
    pub official_fallback_authorization_revision: Option<String>,
    /// Classified authorization evidence for this attempt, never public payload data.
    pub official_authorization_error: Option<String>,
    pub operation: &'static str,
    pub diagnostics: Option<super::diagnostics::DiagnosticContext>,
    pub caller: Caller,
    pub account_id: String,
    pub requested_model: String,
    pub upstream_model: String,
    pub status: u16,
    pub success: bool,
    pub elapsed: Duration,
    pub usage: Option<Value>,
    pub input_text_characters: Option<u64>,
    pub error: Option<String>,
    pub error_message: Option<String>,
    pub credential_scope: bool,
    pub retry_after: Option<Duration>,
    pub requested_service_tier: Option<String>,
    pub response_service_tier: Option<String>,
    pub reasoning_effort: Option<String>,
}

/// A proven pre-output official rejection, or a transport connection failure.
#[derive(Clone, Debug)]
pub struct OfficialFallbackFailure {
    pub trigger_stage: &'static str,
    pub status: u16,
    pub code: String,
    pub message: Option<String>,
    pub retry_after: Option<Duration>,
}

/// An explicitly configured, single-source WorkBuddy native-delegate grant.
/// Deliberately not Debug/Serialize: the credential is passed only to the private CLI bootstrap.
pub struct WorkbuddyDelegateSelection {
    /// Authenticated by the official CLI itself; never pair with a desktop token.
    pub(crate) standalone_cli: Option<std::sync::Arc<super::workbuddy_cli::Binding>>,
    pub image_generation: bool,
    pub acp_tools: crate::models::codex_local_access::AcpToolCapabilities,
    pub route: Route,
    pub source_generation: String,
    pub access_token: String,
    pub domestic: bool,
    pub effort: String,
    pub shared_model_catalog: bool,
    pub antigravity_source: Option<crate::models::Account>,
}

/// Publishing the cursor and session preference is deferred until a candidate is accepted.
pub type RouteCommit<'a> = BoxFuture<'a, Option<crate::models::codex_local_access::CodexSessionAffinity>>;

pub trait Host: Send + Sync + 'static {
    /// The pool may suppress a composer sample without rerouting the user's turn.
    fn composer_prediction_allowed<'a>(
        &'a self, _source: Option<&'a str>, _target: &'a Route,
    ) -> BoxFuture<'a, Result<bool, ServiceError>> {
        Box::pin(async { Ok(true) })
    }

    /// Only a confirmed pool removal retires a manual choice. A paused,
    /// temporarily unavailable or incompatible member is still in the pool.
    fn thread_choice_removed<'a>(
        &'a self, _caller: &'a Caller, _account: &'a str,
    ) -> BoxFuture<'a, Result<bool, ServiceError>> {
        Box::pin(async { Ok(false) })
    }

    /// Local display policy. Account identifiers never become public text.
    fn switch_notice<'a>(&'a self, _caller: &'a Caller, _from: &'a str,
        _to: &'a str, _model: &'a str, reason: String) -> BoxFuture<'a, Option<String>> {
        Box::pin(async move { Some(reason) })
    }

    /// Only native Cockpit listeners may accept a local profile grant. Profile
    /// listeners additionally restrict the grant to their own Codex home.
    fn permits_acp_profile(&self, _home: &std::path::Path) -> bool { false }

    #[cfg(test)]
    fn antigravity_fixture(&self) -> bool { false }

    /// Resolve an explicit native-delegate grant before generic routing, history
    /// rebuilding, account reselection or retry policy can run. None preserves
    /// the existing cloud/text and ordinary provider paths.
    fn workbuddy_delegate_route<'a>(
        &'a self,
        _caller: &'a Caller,
        _public_model: &'a str,
        _member: Option<&'a str>,
        _member_required: bool,
        _effort: Option<&'a str>,
        _excluded_members: &'a [String],
    ) -> BoxFuture<'a, Result<Option<WorkbuddyDelegateSelection>, ServiceError>> {
        Box::pin(async { Ok(None) })
    }
    /// Retire only the failed client generation. Fast in-memory work only;
    /// existing streams keep their client clones and must not be cancelled.
    fn invalidate_transport(&self, _identity: &str) -> bool {
        false
    }
    /// Proven HTTP/2 TLS corruption; default hosts only retire the failed pool.
    fn invalidate_http2_transport(&self, identity: &str) -> bool {
        self.invalidate_transport(identity)
    }
    /// Caller-visible model profiles and protocol-derived multi-agent policy.
    /// Before routing only boundary/tool preparation is requested; a selected
    /// route determines whether its protocol needs portable message input.
    fn multi_agent_policy<'a>(
        &'a self,
        _caller: &'a Caller,
        _route: Option<&'a Route>,
        _requested_model: &'a str,
    ) -> BoxFuture<'a, Result<MultiAgentPolicy, ServiceError>> {
        Box::pin(async { Ok(MultiAgentPolicy::default()) })
    }
    /// Fast in-memory observations only; implementations must not wait for disk or network.
    fn observe_rate_limits(
        &self,
        _account_id: &str,
        _snapshot: super::rate_limits::QuotaSnapshot,
        _model: &str,
        _request_started: std::time::Instant,
    ) {
    }
    fn quota_request_started(&self, _account_id: &str) {}
    fn check_quota_before_send(&self, _account_id: &str, _caller: &Caller, _model: &str) -> Result<(), ServiceError> { Ok(()) }
    /// Enqueue a bounded single-flight refresh; never perform I/O synchronously.
    fn request_quota_refresh(&self, _account_id: &str) {}
    /// A runtime policy notification; must not perform blocking I/O.
    fn set_cooling_disabled(&self, _disabled: bool) {}
    /// Disabling affinity clears only the transient routing preference cache.
    fn set_session_affinity_enabled(&self, _enabled: bool) {}
    fn prepare_body<'a>(
        &'a self,
        _caller: &'a Caller,
        _route: &'a Route,
        _headers: &'a HeaderMap,
        body: Value,
        _dedicated_image: bool,
        _compact: bool,
    ) -> BoxFuture<'a, Result<Value, ServiceError>> {
        Box::pin(async move { Ok(body) })
    }
    fn payload_logging_enabled(&self) -> BoxFuture<'_, bool> {
        Box::pin(async { false })
    }
    fn overload_attempt(&self, _request_id: &str, _attempt: &super::diagnostics::DiagnosticAttempt) {}
    fn overload_outcome(&self, _request_id: &str, _outcome: &str, _account_id: Option<&str>) {}
    fn diagnostic(&self, _context: super::diagnostics::DiagnosticContext) -> BoxFuture<'_, ()> {
        Box::pin(async {})
    }
    fn record_rejection(&self, _report: RequestReport) -> BoxFuture<'_, ()> {
        Box::pin(async {})
    }
    fn reasoning_ceiling<'a>(
        &'a self,
        _caller: &'a Caller,
    ) -> BoxFuture<'a, Result<Option<crate::models::codex_local_access::CodexReasoningLevel>, ServiceError>> {
        Box::pin(async { Ok(None) })
    }
    fn management<'a>(
        &'a self,
        _caller: &'a Caller,
        _request: super::diagnostics::ManagementRequest,
    ) -> BoxFuture<'a, Result<Value, ServiceError>> {
        Box::pin(async {
            Err(ServiceError::new(
                404,
                "not_found",
                "Management endpoint not configured",
            ))
        })
    }
    fn route_failed<'a>(
        &'a self,
        _account_id: &'a str,
        _status: u16,
        _retry_after: Option<Duration>,
    ) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }
    fn route_failed_for_model<'a>(
        &'a self,
        account_id: &'a str,
        _model: &'a str,
        status: u16,
        retry_after: Option<Duration>,
        _credential_scope: bool,
    ) -> BoxFuture<'a, ()> {
        self.route_failed(account_id, status, retry_after)
    }

    fn route_failed_with_context<'a>(
        &'a self,
        account_id: &'a str,
        model: &'a str,
        status: u16,
        retry_after: Option<Duration>,
        credential_scope: bool,
        _message: Option<&'a str>,
    ) -> BoxFuture<'a, ()> {
        self.route_failed_for_model(account_id, model, status, retry_after, credential_scope)
    }
    fn route_failed_attempt<'a>(
        &'a self,
        route: &'a Route,
        model: &'a str,
        status: u16,
        retry_after: Option<Duration>,
        credential_scope: bool,
        message: Option<&'a str>,
    ) -> BoxFuture<'a, ()> {
        self.route_failed_with_context(
            &route.account_id,
            model,
            status,
            retry_after,
            credential_scope,
            message,
        )
    }
    fn route_quota_exhausted<'a>(
        &'a self, route: &'a Route, status: u16, retry_after: Option<Duration>,
    ) -> BoxFuture<'a, ()> {
        self.route_failed_attempt(route, &route.model, status, retry_after, true, None)
    }
    fn route_transient_rate_limited<'a>(
        &'a self, route: &'a Route, model: &'a str, retry_after: Option<Duration>,
    ) -> BoxFuture<'a, ()> {
        self.route_failed_attempt(route, model, 429, retry_after, false, None)
    }
    fn retry_cooldown_wait<'a>(
        &'a self,
        _caller: &'a Caller,
        _request: RouteRequest,
        _max_wait: Duration,
    ) -> BoxFuture<'a, Result<Option<Duration>, ServiceError>> {
        Box::pin(async { Ok(None) })
    }
    fn responses_websocket_passthrough<'a>(
        &'a self,
        _caller: &'a Caller,
        route: &'a Route,
    ) -> BoxFuture<'a, Result<bool, ServiceError>> {
        Box::pin(async move { Ok(route.wire_api == WireApi::Responses) })
    }
    /// Resolve a service-wide model ID in the authenticated caller's namespace.
    fn scope_compaction_model<'a>(
        &'a self,
        _caller: &'a Caller,
        _requested: &'a str,
        target: &'a str,
    ) -> BoxFuture<'a, Result<String, ServiceError>> {
        Box::pin(async move { Ok(target.to_owned()) })
    }
    fn execution_policy(&self) -> BoxFuture<'_, Result<ExecutionPolicy, ServiceError>> {
        Box::pin(async { Ok(ExecutionPolicy::default()) })
    }
    fn websockets_enabled(&self) -> BoxFuture<'_, Result<bool, ServiceError>> {
        Box::pin(async { Ok(true) })
    }
    fn authorize<'a>(&'a self, bearer: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>>;
    fn authorize_management<'a>(&'a self, bearer: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>> {
        self.authorize(bearer)
    }
    fn caller_permit<'a>(&'a self, _caller: &'a Caller) -> BoxFuture<'a, Result<Option<Arc<dyn Send + Sync>>, ServiceError>> {
        Box::pin(async { Ok(None) })
    }
    /// A verified rebuild may use an eligible backup before waiting for an exhausted owner.
    fn route_for_rebuild<'a>(
        &'a self, caller: &'a Caller, request: RouteRequest,
    ) -> BoxFuture<'a, Result<Route, ServiceError>> {
        self.route(caller, request)
    }
    fn route<'a>(
        &'a self,
        caller: &'a Caller,
        request: RouteRequest,
    ) -> BoxFuture<'a, Result<Route, ServiceError>>;
    /// Refresh credentials or transport inside the previous credential namespace.
    /// Hosts with request-local route overrides must preserve those overrides
    /// and recheck their authorization instead of applying the default selector.
    fn refresh_route<'a>(
        &'a self,
        caller: &'a Caller,
        _previous: &'a Route,
        request: RouteRequest,
    ) -> BoxFuture<'a, Result<Route, ServiceError>> {
        self.route(caller, request)
    }
    /// Validate a control on an already occupied socket without acquiring a
    /// second concurrency permit or selecting a replacement account.
    fn validate_websocket_control<'a>(
        &'a self, _caller: &'a Caller, _route: &'a Route, _request: &'a RouteRequest,
    ) -> BoxFuture<'a, Result<(), ServiceError>> { Box::pin(async { Ok(()) }) }
    /// Persist an observed upstream rejection before deciding whether history
    /// can be replayed. Candidate selection and local preflight are not attempts.
    fn observe_official_failure<'a>(
        &'a self,
        _route: &'a Route,
        _model: &'a str,
        _failure: &'a OfficialFallbackFailure,
    ) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }
    /// Resolve a same-source local route after an official failure. The host
    /// rechecks caller scope and the current authorization revision. Never
    /// mutate the durable official binding or select another source here.
    fn fallback_to_local<'a>(
        &'a self,
        _caller: &'a Caller,
        _failed: &'a Route,
        _request: RouteRequest,
        _failure: OfficialFallbackFailure,
    ) -> BoxFuture<'a, Result<Option<Route>, ServiceError>> {
        Box::pin(async { Ok(None) })
    }
    fn route_audio_candidate<'a>(
        &'a self, caller: &'a Caller, request: RouteRequest,
    ) -> BoxFuture<'a, Result<(Route, Option<RouteCommit<'a>>), ServiceError>> {
        Box::pin(async move { self.route(caller, request).await.map(|route| (route, None)) })
    }

    /// Transient routing evidence only. This must never change authorization,
    /// quota state, or routing of requests without audio.
    fn note_astra_audio_rejection(&self, _caller: &Caller, _route: &Route) {}

    fn capability_fallback_decision<'a>(
        &'a self,
        _caller: &'a Caller,
        _route: &'a Route,
        _request: &'a RouteRequest,
    ) -> BoxFuture<'a, Result<CapabilityFallbackDecision, ServiceError>> {
        Box::pin(async { Ok(CapabilityFallbackDecision::default()) })
    }
    fn models<'a>(&'a self, caller: &'a Caller) -> BoxFuture<'a, Result<Value, ServiceError>>;
    /// Local estimate preprocessing, after public model visibility was checked.
    /// This must not acquire an account permit or issue an upstream request.
    fn token_count_model<'a>(
        &'a self,
        _caller: &'a Caller,
        model: &'a str,
    ) -> BoxFuture<'a, Result<String, ServiceError>> {
        Box::pin(async move { Ok(model.to_owned()) })
    }
    fn image_route<'a>(
        &'a self,
        _caller: &'a Caller,
        _request: ImageRouteRequest,
    ) -> BoxFuture<'a, Result<ImageRoute, ServiceError>> {
        Box::pin(async {
            Err(ServiceError::new(
                503,
                "image_source_unavailable",
                "No image source is configured",
            ))
        })
    }
    fn record(&self, report: RequestReport) -> BoxFuture<'_, ()>;
}
