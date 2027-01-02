use crate::modules::config::{deserialize_enum_or_default, parse_persisted_enum};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

fn deserialize_optional_enum<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    Ok(Option::<String>::deserialize(deserializer)?.and_then(parse_persisted_enum))
}

fn deserialize_access_scope<'de, D>(deserializer: D) -> Result<CodexLocalAccessScope, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(parse_persisted_enum(String::deserialize(deserializer)?)
        .unwrap_or_else(default_access_scope_for_existing_config))
}

fn deserialize_stored_key_budget<'de, D>(deserializer: D) -> Result<CodexApiKeyBudget, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let mut value = serde_json::Value::deserialize(deserializer)?;
    if let Some(period) = value.get_mut("period").filter(|period| {
        period
            .as_str()
            .is_some_and(|name| parse_persisted_enum::<CodexBudgetPeriod>(name.to_owned()).is_none())
    }) {
        *period = serde_json::json!(CodexBudgetPeriod::default());
    }
    serde_json::from_value(value).map_err(serde::de::Error::custom)
}

fn deserialize_image_account_policies<'de, D>(
    deserializer: D,
) -> Result<HashMap<String, CodexLocalAccessImageGenerationPolicy>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(HashMap::<String, String>::deserialize(deserializer)?
        .into_iter()
        .map(|(id, policy)| (id, parse_persisted_enum(policy).unwrap_or_default()))
        .collect())
}

fn deserialize_account_speeds<'de, D>(
    deserializer: D,
) -> Result<HashMap<String, super::codex::CodexAppSpeed>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(HashMap::<String, String>::deserialize(deserializer)?
        .into_iter()
        .filter_map(|(id, speed)| parse_persisted_enum(speed).map(|speed| (id, speed)))
        .collect())
}

fn deserialize_capability_support<'de, D>(
    deserializer: D,
) -> Result<std::collections::BTreeMap<String, CodexLocalAccessCapabilitySupport>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(std::collections::BTreeMap::<String, String>::deserialize(deserializer)?
        .into_iter()
        .filter_map(|(id, support)| parse_persisted_enum(support).map(|support| (id, support)))
        .collect())
}

fn deserialize_connection_source<'de, D>(
    deserializer: D,
) -> Result<Option<CodexLocalAccessConnectionSource>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct StoredSource {
        peer_ip: std::net::IpAddr,
        kind: String,
    }

    Ok(Option::<StoredSource>::deserialize(deserializer)?.and_then(|source| {
        parse_persisted_enum(source.kind).map(|kind| CodexLocalAccessConnectionSource {
            peer_ip: source.peer_ip,
            kind,
        })
    }))
}

pub const DEFAULT_CODEX_IMAGE_GENERATION_MODEL: &str = "gpt-image-2.6";
pub const DEFAULT_MAX_ACCOUNT_CONCURRENCY: u16 = 4;
pub const DEFAULT_MAX_RETRY_INTERVAL_MS: u64 = 10 * 1000;

fn default_image_generation_model() -> String {
    DEFAULT_CODEX_IMAGE_GENERATION_MODEL.to_string()
}

pub fn default_image_generation_models() -> Vec<String> {
    [
        DEFAULT_CODEX_IMAGE_GENERATION_MODEL,
        "gpt-image-2.5",
        "gpt-image-2",
        "gpt-image-2.6-sunburst",
        "gpt-image-2.6-flare",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

/// Exact native Codex Images routes. Custom/vendor suffixes still require API keys.
pub fn is_codex_oauth_image_model(model: &str) -> bool {
    matches!(model.trim(), "gpt-image-2" | "gpt-image-2.5" | "gpt-image-2.5-sunburst" | "gpt-image-2.5-flare" | "gpt-image-2.6" | "gpt-image-2.6-sunburst" | "gpt-image-2.6-flare")
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", from = "StoredQuotaFloors")]
pub struct CodexLocalAccessQuotaFloors {
    pub hourly_percent: Option<i32>,
    pub weekly_percent: Option<i32>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StoredQuotaFloors {
    Legacy(i32),
    #[serde(rename_all = "camelCase")]
    Windows { hourly_percent: Option<i32>, weekly_percent: Option<i32> },
}

impl From<StoredQuotaFloors> for CodexLocalAccessQuotaFloors {
    fn from(value: StoredQuotaFloors) -> Self {
        match value {
            StoredQuotaFloors::Legacy(floor) => Self { hourly_percent: Some(floor), weekly_percent: Some(floor) },
            StoredQuotaFloors::Windows { hourly_percent, weekly_percent } => Self { hourly_percent, weekly_percent },
        }
    }
}

impl CodexLocalAccessQuotaFloors {
    pub fn is_empty(self) -> bool {
        self.hourly_percent.is_none() && self.weekly_percent.is_none()
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CodexLocalAccessRoutingStrategy {
    Auto,
    Random,
    SingleAccount,
    QuotaHighFirst,
    QuotaLowFirst,
    PlanHighFirst,
    PlanLowFirst,
    ExpirySoonFirst,
    FiveHourResetSoonFirst,
    WeeklyResetSoonFirst,
    Custom,
}

impl Default for CodexLocalAccessRoutingStrategy {
    fn default() -> Self {
        Self::Auto
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CodexLocalAccessScope {
    Localhost,
    Lan,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum CodexLocalAccessClientBaseUrlHost {
    #[serde(rename = "localhost")]
    Localhost,
    #[serde(rename = "127.0.0.1")]
    Ipv4Loopback,
}

impl Default for CodexLocalAccessClientBaseUrlHost {
    fn default() -> Self {
        Self::Localhost
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CodexLocalAccessImageGenerationMode {
    Enabled,
    ImagesOnly,
    Disabled,
}

/// API Service 成员账号的生图策略。`Inherit` 对 OAuth 账号表示按官方账号能力，
/// 对 API Key 账号表示默认禁用托管 image_generation。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CodexLocalAccessImageGenerationPolicy {
    Inherit,
    Enabled,
    Disabled,
}

impl Default for CodexLocalAccessImageGenerationPolicy {
    fn default() -> Self {
        Self::Inherit
    }
}

impl Default for CodexLocalAccessImageGenerationMode {
    fn default() -> Self {
        Self::Enabled
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CodexLocalAccessGatewayMode {
    Legacy,
    Sidecar,
    Native,
}

impl Default for CodexLocalAccessGatewayMode {
    fn default() -> Self {
        Self::Native
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CodexLocalAccessRequestKind {
    Text,
    ImageGeneration,
    ImageEdit,
    Other,
}

impl Default for CodexLocalAccessRequestKind {
    fn default() -> Self {
        Self::Other
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CodexLocalAccessImageGenerationStatus {
    Unknown,
    Available,
    Unavailable,
    Disabled,
}

impl Default for CodexLocalAccessImageGenerationStatus {
    fn default() -> Self {
        Self::Unknown
    }
}

fn default_access_scope_for_existing_config() -> CodexLocalAccessScope {
    CodexLocalAccessScope::Lan
}

fn default_model_pricing_version() -> u64 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessCustomRoutingRule {
    pub account_id: String,
    #[serde(default)]
    pub priority: i32,
    #[serde(default = "default_custom_routing_weight")]
    pub weight: u32,
    #[serde(default)]
    pub is_backup: bool,
    #[serde(default)]
    pub is_preferred: bool,
}

fn default_custom_routing_weight() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessAccountModelRule {
    pub account_id: String,
    #[serde(default)]
    pub excluded_models: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessModelAlias {
    pub source_model: String,
    pub alias: String,
    #[serde(default)]
    pub fork: bool,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessPriceOverride {
    pub input: Option<f64>,
    pub cached_input: Option<f64>,
    pub output: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessModelPricing {
    pub model_id: String,
    /// Only explicitly edited long-context prices override the multiplier policy.
    /// Legacy configurations retain their existing derived-price behavior.
    #[serde(default, skip_serializing_if = "is_false")]
    pub standard_long_price_override: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_context_threshold_tokens: Option<u64>,
    #[serde(default)]
    pub input_usd_per_million: f64,
    #[serde(default)]
    pub output_usd_per_million: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_input_usd_per_million: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard_long_input_usd_per_million: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard_long_output_usd_per_million: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard_long_cached_input_usd_per_million: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority_input_usd_per_million: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority_output_usd_per_million: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority_cached_input_usd_per_million: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority_long_input_usd_per_million: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority_long_output_usd_per_million: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority_long_cached_input_usd_per_million: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fast_long_override: Option<CodexLocalAccessPriceOverride>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ultrafast_long_override: Option<CodexLocalAccessPriceOverride>,
}

fn default_session_affinity_ttl_ms() -> i64 {
    60 * 60 * 1000
}

fn default_max_retry_interval_ms() -> u64 {
    DEFAULT_MAX_RETRY_INTERVAL_MS
}

fn default_max_concurrent_image_requests() -> u16 {
    1
}

fn default_max_account_concurrency() -> u16 {
    DEFAULT_MAX_ACCOUNT_CONCURRENCY
}

fn default_account_concurrency_wait_ms() -> u64 {
    120 * 1000
}

fn default_legacy_request_read_timeout_ms() -> u64 {
    60 * 1000
}

fn default_legacy_upstream_connect_timeout_ms() -> u64 {
    60 * 1000
}

fn default_legacy_stream_idle_timeout_ms() -> u64 {
    120 * 1000
}

fn default_legacy_stream_total_timeout_ms() -> u64 {
    300 * 1000
}

fn default_sidecar_stream_open_timeout_ms() -> u64 {
    120 * 1000
}

fn default_sidecar_stream_idle_timeout_ms() -> u64 {
    300 * 1000
}

fn default_sidecar_image_stream_open_timeout_ms() -> u64 {
    // Native image responses may not send headers until generation completes.
    10 * 60 * 1000
}

fn default_sidecar_image_stream_idle_timeout_ms() -> u64 {
    180 * 1000
}

fn default_sidecar_stream_open_max_attempts() -> u8 {
    1
}

fn default_sidecar_stream_keepalive_seconds() -> u16 {
    15
}

fn default_websocket_connect_timeout_ms() -> u64 {
    30 * 1000
}

fn default_websocket_connect_budget_ms() -> u64 {
    60 * 1000
}

fn default_websocket_initial_message_timeout_ms() -> u64 {
    30 * 1000
}

fn default_websocket_fragment_timeout_ms() -> u64 {
    60 * 1000
}

fn default_websocket_idle_timeout_ms() -> u64 {
    5 * 60 * 1000
}

fn default_websocket_heartbeat_interval_ms() -> u64 {
    30 * 1000
}

fn default_upstream_send_retry_attempts() -> u8 {
    4
}

fn default_upstream_send_retry_base_delay_ms() -> u64 {
    500
}

fn default_upstream_send_retry_max_delay_ms() -> u64 {
    5000
}

fn default_single_account_status_retry_attempts() -> u8 {
    3
}

fn default_single_account_status_retry_base_delay_ms() -> u64 {
    1000
}

fn default_single_account_status_retry_max_delay_ms() -> u64 {
    5000
}

fn default_sidecar_streaming_bootstrap_retries() -> u8 {
    2
}

fn default_timeout_preset_long_wait() -> String {
    "long_wait".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessTimeouts {
    #[serde(default = "default_legacy_request_read_timeout_ms")]
    pub legacy_request_read_timeout_ms: u64,
    #[serde(default = "default_legacy_upstream_connect_timeout_ms")]
    pub legacy_upstream_connect_timeout_ms: u64,
    #[serde(default = "default_legacy_stream_idle_timeout_ms")]
    pub legacy_stream_idle_timeout_ms: u64,
    #[serde(default = "default_legacy_stream_total_timeout_ms")]
    pub legacy_stream_total_timeout_ms: u64,
    #[serde(default = "default_sidecar_stream_open_timeout_ms")]
    pub sidecar_stream_open_timeout_ms: u64,
    #[serde(default = "default_sidecar_stream_idle_timeout_ms")]
    pub sidecar_stream_idle_timeout_ms: u64,
    #[serde(default = "default_sidecar_image_stream_open_timeout_ms")]
    pub sidecar_image_stream_open_timeout_ms: u64,
    #[serde(default = "default_sidecar_image_stream_idle_timeout_ms")]
    pub sidecar_image_stream_idle_timeout_ms: u64,
    #[serde(default = "default_sidecar_stream_open_max_attempts")]
    pub sidecar_stream_open_max_attempts: u8,
    #[serde(default = "default_sidecar_stream_keepalive_seconds")]
    pub sidecar_stream_keepalive_seconds: u16,
    #[serde(default = "default_websocket_connect_timeout_ms")]
    pub websocket_connect_timeout_ms: u64,
    #[serde(default = "default_websocket_connect_budget_ms")]
    pub websocket_connect_budget_ms: u64,
    #[serde(default = "default_websocket_initial_message_timeout_ms")]
    pub websocket_initial_message_timeout_ms: u64,
    #[serde(default = "default_websocket_fragment_timeout_ms")]
    pub websocket_fragment_timeout_ms: u64,
    #[serde(default = "default_websocket_idle_timeout_ms")]
    pub websocket_idle_timeout_ms: u64,
    #[serde(default = "default_websocket_heartbeat_interval_ms")]
    pub websocket_heartbeat_interval_ms: u64,
    #[serde(default = "default_upstream_send_retry_attempts")]
    pub upstream_send_retry_attempts: u8,
    #[serde(default = "default_upstream_send_retry_base_delay_ms")]
    pub upstream_send_retry_base_delay_ms: u64,
    #[serde(default = "default_upstream_send_retry_max_delay_ms")]
    pub upstream_send_retry_max_delay_ms: u64,
    #[serde(default = "default_single_account_status_retry_attempts")]
    pub single_account_status_retry_attempts: u8,
    #[serde(default = "default_single_account_status_retry_base_delay_ms")]
    pub single_account_status_retry_base_delay_ms: u64,
    #[serde(default = "default_single_account_status_retry_max_delay_ms")]
    pub single_account_status_retry_max_delay_ms: u64,
    #[serde(default = "default_sidecar_streaming_bootstrap_retries")]
    pub sidecar_streaming_bootstrap_retries: u8,
}

impl Default for CodexLocalAccessTimeouts {
    fn default() -> Self {
        Self {
            legacy_request_read_timeout_ms: default_legacy_request_read_timeout_ms(),
            legacy_upstream_connect_timeout_ms: default_legacy_upstream_connect_timeout_ms(),
            legacy_stream_idle_timeout_ms: default_legacy_stream_idle_timeout_ms(),
            legacy_stream_total_timeout_ms: default_legacy_stream_total_timeout_ms(),
            sidecar_stream_open_timeout_ms: default_sidecar_stream_open_timeout_ms(),
            sidecar_stream_idle_timeout_ms: default_sidecar_stream_idle_timeout_ms(),
            sidecar_image_stream_open_timeout_ms: default_sidecar_image_stream_open_timeout_ms(),
            sidecar_image_stream_idle_timeout_ms: default_sidecar_image_stream_idle_timeout_ms(),
            sidecar_stream_open_max_attempts: default_sidecar_stream_open_max_attempts(),
            sidecar_stream_keepalive_seconds: default_sidecar_stream_keepalive_seconds(),
            websocket_connect_timeout_ms: default_websocket_connect_timeout_ms(),
            websocket_connect_budget_ms: default_websocket_connect_budget_ms(),
            websocket_initial_message_timeout_ms: default_websocket_initial_message_timeout_ms(),
            websocket_fragment_timeout_ms: default_websocket_fragment_timeout_ms(),
            websocket_idle_timeout_ms: default_websocket_idle_timeout_ms(),
            websocket_heartbeat_interval_ms: default_websocket_heartbeat_interval_ms(),
            upstream_send_retry_attempts: default_upstream_send_retry_attempts(),
            upstream_send_retry_base_delay_ms: default_upstream_send_retry_base_delay_ms(),
            upstream_send_retry_max_delay_ms: default_upstream_send_retry_max_delay_ms(),
            single_account_status_retry_attempts: default_single_account_status_retry_attempts(),
            single_account_status_retry_base_delay_ms:
                default_single_account_status_retry_base_delay_ms(),
            single_account_status_retry_max_delay_ms:
                default_single_account_status_retry_max_delay_ms(),
            sidecar_streaming_bootstrap_retries: default_sidecar_streaming_bootstrap_retries(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessTimeoutPreset {
    pub id: String,
    pub name: String,
    pub timeouts: CodexLocalAccessTimeouts,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessProviderGatewayModelCapability {
    #[serde(default)]
    pub supports_vision: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessProviderGateway {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_scheme: Option<String>,
    pub base_url: String,
    pub api_key: String,
    pub upstream_model: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub upstream_models: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wire_api: Option<String>,
    #[serde(default)]
    pub supports_vision: bool,
    #[serde(default, skip_serializing_if = "std::collections::HashMap::is_empty")]
    pub model_capabilities:
        std::collections::HashMap<String, CodexLocalAccessProviderGatewayModelCapability>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vision_routing_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessModelRoute {
    pub id: String,
    pub namespace: String,
    pub provider_account_id: String,
    pub provider_gateway: CodexLocalAccessProviderGateway,
    /// 原生 provider 路由：非空时 sidecar 直接交给该 provider 的执行器（当前为 xai）。
    ///
    /// Grok 供应商账号没有上游 API Key，请求不能走 Provider Gateway 直连，
    /// 只能由 sidecar 用绑定的 Grok 账号凭据发出，因此这类路由标记为原生 provider。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_provider: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessModelRouting {
    pub default_route: String,
    pub failure_policy: String,
    #[serde(default)]
    pub routes: Vec<CodexLocalAccessModelRoute>,
}

/// Fixed-source ACP grant. Pool members use the same session and tool protocol.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessWorkbuddyDelegate {
    pub provider_account_id: String,
    pub model_id: String,
    pub public_model: String,
    pub reasoning_effort: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SwitchNoticeMode {
    Off,
    #[default]
    Simple,
    Detailed,
    Full,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessApiKey {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switch_notice_mode: Option<SwitchNoticeMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workbuddy_delegate: Option<CodexLocalAccessWorkbuddyDelegate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_desktop_catalog: Option<AcpDesktopCatalog>,
    pub id: String,
    pub label: String,
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_gateway: Option<CodexLocalAccessProviderGateway>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_routing: Option<CodexLocalAccessModelRouting>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inherit_account_pool: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_pool_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub account_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub priority_account_ids: Vec<String>,
    #[serde(default, skip_serializing)]
    pub preferred_account_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_prefix: Option<String>,
    #[serde(default)]
    pub allowed_models: Vec<String>,
    #[serde(default)]
    pub excluded_models: Vec<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_optional_enum",
    )]
    pub max_reasoning_effort: Option<CodexReasoningLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_limit: Option<u64>,
    #[serde(default)]
    pub token_used: u64,
    #[serde(default, deserialize_with = "deserialize_stored_key_budget")]
    pub budget: CodexApiKeyBudget,
    #[serde(default)]
    pub budget_usage: CodexApiKeyBudgetUsage,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessAccountPool {
    pub id: String,
    pub label: String,
    pub account_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodexReasoningLevel {
    None,
    Minimal,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
    Ultra,
}

impl CodexReasoningLevel {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "none" => Some(Self::None),
            "minimal" => Some(Self::Minimal),
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            "xhigh" => Some(Self::Xhigh),
            "max" => Some(Self::Max),
            "ultra" => Some(Self::Ultra),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CodexBudgetPeriod {
    #[default]
    Lifetime,
    Daily,
    Weekly,
    Monthly,
}

/// USD is stored in millionths; period boundaries use UTC, weeks start Monday.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodexApiKeyBudget {
    pub period: CodexBudgetPeriod,
    pub limit_microusd: Option<u64>,
    pub daily_limit_microusd: Option<u64>,
    pub max_concurrent: Option<u32>,
    pub daily_image_limit: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodexBudgetBucket {
    pub start: i64,
    pub used_microusd: u64,
    pub image_requests: u64,
}

/// Accounting counters are independent of repricable display statistics.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodexApiKeyBudgetUsage {
    pub lifetime_microusd: u64,
    pub unmetered_requests: u64,
    pub daily: CodexBudgetBucket,
    pub weekly: CodexBudgetBucket,
    pub monthly: CodexBudgetBucket,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessQuotaReserve {
    pub hourly_percent: i32,
    pub weekly_percent: i32,
    // Legacy `strict: false` no longer disables quota protection.
    #[serde(default = "default_true", skip_deserializing)]
    pub strict: bool,
    #[serde(default = "default_quota_safety_margin")]
    pub safety_margin_percent: i32,
}

pub fn default_quota_safety_margin() -> i32 { 3 }

pub const CODEX_CAPABILITY_IDS: &[&str] = &[
    "function",
    "custom",
    "namespace",
    "tool_search_client",
    "responses_tool_search",
    "code_mode_only",
    "tool_search",
    "web_search",
    "image_generation",
    "file_search",
    "code_interpreter",
    "computer_use",
    "mcp",
    "programmatic_tool_calling",
    "image_input",
    "file_input",
    "audio_input",
    "video_input",
    "compact",
];

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CodexLocalAccessCapabilitySupport {
    Supported,
    Unsupported,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessCapabilityOverride {
    pub account_id: String,
    pub model: String,
    #[serde(default, deserialize_with = "deserialize_capability_support")]
    pub capabilities: std::collections::BTreeMap<String, CodexLocalAccessCapabilitySupport>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessCapabilityFallbackConfig {
    // Kept in snapshots for compatibility; routing is always automatic.
    #[serde(default = "default_true", skip_deserializing)]
    pub enabled: bool,
    #[serde(default)]
    pub account_ids: Vec<String>,
    #[serde(default)]
    pub overrides: Vec<CodexLocalAccessCapabilityOverride>,
}

impl Default for CodexLocalAccessCapabilityFallbackConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            account_ids: Vec::new(),
            overrides: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessCompatModel {
    pub account_id: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessMultiAgentConfig {
    #[serde(default = "default_true", skip_deserializing)]
    pub optimize: bool,
    #[serde(default = "default_true", skip_deserializing)]
    pub orphan_delegation: bool,
    #[serde(default, skip_deserializing, skip_serializing)]
    pub compat_models: Vec<CodexLocalAccessCompatModel>,
}
impl Default for CodexLocalAccessMultiAgentConfig {
    fn default() -> Self {
        Self {
            optimize: true,
            orphan_delegation: true,
            compat_models: Vec::new(),
        }
    }
}

/// Resource policy for the shared WorkBuddy and Antigravity session manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexAcpLimits {
    pub max_resident: u16,
    pub max_concurrent: u16,
    /// Zero means no platform-specific cap; the shared limit still applies.
    pub workbuddy_max_concurrent: u16,
    pub antigravity_max_concurrent: u16,
    pub workbuddy_idle_minutes: u16,
    pub antigravity_idle_minutes: u16,
}

impl Default for CodexAcpLimits {
    fn default() -> Self {
        Self {
            max_resident: 8,
            max_concurrent: 8,
            workbuddy_max_concurrent: 0,
            antigravity_max_concurrent: 0,
            workbuddy_idle_minutes: 15,
            antigravity_idle_minutes: 60,
        }
    }
}

impl CodexAcpLimits {
    pub(crate) fn is_valid(&self) -> bool {
        (1..=64).contains(&self.max_resident)
            && (1..=self.max_resident).contains(&self.max_concurrent)
            && self.workbuddy_max_concurrent <= 64
            && self.antigravity_max_concurrent <= 64
            && self.workbuddy_idle_minutes <= 60
            && self.antigravity_idle_minutes <= 60
    }

    // An invalid optional section must not quarantine the entire account pool.
    // Command input is deserialized strictly and validated before writing.
    pub(crate) fn from_stored(value: &serde_json::Value) -> Option<Self> {
        Self::deserialize(value).ok().filter(Self::is_valid)
    }
}

fn deserialize_acp_limits<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<CodexAcpLimits, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(CodexAcpLimits::from_stored(&value).unwrap_or_else(|| {
        crate::modules::logger::log_codex_api_warn(
            "本地接入的 ACP 限制配置无效，本次使用默认值，保留原配置直到重新保存该设置",
        );
        CodexAcpLimits::default()
    }))
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexAcpStatus {
    pub limits: CodexAcpLimits,
    pub running: bool,
    pub resident: usize,
    pub executing: usize,
    pub waiting: usize,
    pub releasable: usize,
    pub released: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcpPoolModel {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<i64>,
    #[serde(default)]
    pub tool_capabilities: AcpToolCapabilities,
    pub id: String,
    pub name: String,
    pub reasoning_efforts: Vec<String>,
    pub default_reasoning_effort: Option<String>,
    #[serde(default)]
    pub supports_images: bool,
    #[serde(default)]
    pub supports_embedded_context: bool,
}

impl AcpPoolModel {
    pub(crate) fn advertised_window(model: &serde_json::Value) -> Option<i64> {
        // A generation/output token limit is not the model context capacity.
        [model, &model["_meta"], &model["model_info"]].into_iter().find_map(|fields| {
            ["contextWindow", "context_window", "maxContextTokens", "codebuddy.ai/contextWindow",
             "contextLength", "context_length", "maxContextWindow", "max_context_window"]
                .iter()
                .find_map(|key| {
                    let value = &fields[*key];
                    value.as_i64().or_else(|| value.as_str()?.trim().parse().ok()).filter(|n| *n > 0)
                })
        })
    }
}

// Both ACP transports support concurrent client calls and their own search.
// A model or agent can advertise a narrower set.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AcpLaunchSettings {
    pub working_dir: Option<String>,
    pub model_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible_model_ids: Option<Vec<String>>,
    pub reasoning_effort: Option<String>,
    pub oauth_account_id: Option<String>,
    pub image_account_ids: Vec<String>,
    pub image_account_models: std::collections::HashMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AcpToolCapabilities {
    pub parallel: bool,
    pub web_search: bool,
}
impl Default for AcpToolCapabilities {
    fn default() -> Self {
        Self { parallel: true, web_search: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcpDesktopCatalog {
    pub revision: u64,
    pub models: Vec<AcpPoolModel>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessCollection {
    #[serde(default)]
    pub switch_notice_mode: SwitchNoticeMode,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub antigravity_account_models: HashMap<String, Vec<AcpPoolModel>>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub workbuddy_account_models: HashMap<String, Vec<AcpPoolModel>>,
    pub enabled: bool,
    pub port: u16,
    pub api_key: String,
    #[serde(default)]
    pub api_keys: Vec<CodexLocalAccessApiKey>,
    /// Monotonic tombstones: unrelated stale snapshots cannot re-enable a
    /// restored/revoked native WorkBuddy profile, even after its key is deleted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workbuddy_delegate_revoked_key_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub account_pools: Vec<CodexLocalAccessAccountPool>,
    #[serde(default)]
    pub account_pool_revision: u64,
    #[serde(
        default = "default_access_scope_for_existing_config",
        deserialize_with = "deserialize_access_scope",
    )]
    pub access_scope: CodexLocalAccessScope,
    #[serde(default, deserialize_with = "deserialize_enum_or_default")]
    pub client_base_url_host: CodexLocalAccessClientBaseUrlHost,
    #[serde(default, deserialize_with = "deserialize_enum_or_default")]
    pub image_generation_mode: CodexLocalAccessImageGenerationMode,
    #[serde(default = "default_image_generation_model")]
    pub image_generation_model: String,
    #[serde(default = "default_image_generation_models")]
    pub image_generation_models: Vec<String>,
    #[serde(default)]
    pub image_generation_deleted_models: Vec<String>,
    #[serde(default)]
    pub image_generation_model_catalog_revision: u64,
    /// None preserves the legacy image relay model without expanding account catalogs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_generation_main_model: Option<String>,
    #[serde(default, deserialize_with = "deserialize_image_account_policies")]
    pub image_generation_account_policies: HashMap<String, CodexLocalAccessImageGenerationPolicy>,
    /// Inactive Codex image policies saved by an explicit authorization-mode switch.
    #[serde(
        default,
        skip_serializing_if = "HashMap::is_empty",
        deserialize_with = "deserialize_image_account_policies",
    )]
    pub chatgpt_plan_codex_image_policies: HashMap<String, CodexLocalAccessImageGenerationPolicy>,
    /// Reject stale whole-collection writes after a member authorization transaction.
    #[serde(default)]
    pub chatgpt_plan_service_revision: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paused_account_ids: Vec<String>,
    /// Display-only origins. Actual route and checkpoint IDs remain independent.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub official_account_source_ids: HashMap<String, String>,
    /// The original service member's selected independent ChatGPT credential.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub official_account_bindings: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub service_account_identity_fingerprints: HashMap<String, String>,
    /// 生图转发账号池：生图请求只允许落到所选 OAuth / API Key 来源。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub image_generation_account_ids: Vec<String>,
    /// 生图来源账号 ID → 用户明确选择的完整上游图片模型 ID。
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub image_generation_account_models: HashMap<String, String>,
    #[serde(default, deserialize_with = "deserialize_enum_or_default")]
    pub gateway_mode: CodexLocalAccessGatewayMode,
    #[serde(default)]
    pub capability_fallback: CodexLocalAccessCapabilityFallbackConfig,
    #[serde(default)]
    pub multi_agent: CodexLocalAccessMultiAgentConfig,
    #[serde(default, deserialize_with = "deserialize_acp_limits")]
    pub acp_limits: CodexAcpLimits,
    /// Marks the one-time switch to the native default. Later user choices survive upgrades.
    #[serde(default)]
    pub native_gateway_default_migrated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_proxy_url: Option<String>,
    #[serde(default, deserialize_with = "deserialize_enum_or_default")]
    pub routing_strategy: CodexLocalAccessRoutingStrategy,
    #[serde(default)]
    pub custom_routing_rules: Vec<CodexLocalAccessCustomRoutingRule>,
    #[serde(default)]
    pub account_model_rules: Vec<CodexLocalAccessAccountModelRule>,
    /// Minimum included quota to retain for individual OAuth pool members.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub account_quota_floors: HashMap<String, CodexLocalAccessQuotaFloors>,
    #[serde(
        default,
        skip_serializing_if = "HashMap::is_empty",
        deserialize_with = "deserialize_account_speeds",
    )]
    pub account_speeds: HashMap<String, super::codex::CodexAppSpeed>,
    /// Optional per-account concurrency limit overrides (0 = unlimited, clamped to 64).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub account_concurrency_limits: HashMap<String, u16>,
    #[serde(default)]
    pub model_aliases: Vec<CodexLocalAccessModelAlias>,
    /// Public model ID for Codex summaries on the native gateway.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compaction_model: Option<String>,
    /// 仅实例供应商网关使用：不把模型别名写进 sidecar 的 `oauth-model-alias`。
    /// 该别名只用于把对话请求改写到 API Key 供应商；写进 OAuth 通道会把经 ChatGPT 账号
    /// 执行的请求（例如生图转发）改成上游模型名，被 ChatGPT 后端以「不支持该模型」拒绝。
    #[serde(default, skip_serializing_if = "is_false")]
    pub suppress_oauth_model_alias: bool,
    #[serde(default = "default_model_pricing_version")]
    pub model_pricing_version: u64,
    #[serde(default)]
    pub model_pricings: Vec<CodexLocalAccessModelPricing>,
    #[serde(default)]
    pub excluded_models: Vec<String>,
    #[serde(default = "default_true")]
    pub session_affinity: bool,
    #[serde(default = "default_true")]
    pub session_identity_mapping_enabled: bool,
    #[serde(default = "default_session_affinity_ttl_ms")]
    pub session_affinity_ttl_ms: i64,
    #[serde(default)]
    pub session_affinity_default_enabled_migrated: bool,
    #[serde(default)]
    pub responses_websockets_enabled: bool,
    /// Opt in to the native Chat adapter's local tool discovery bridge.
    #[serde(default)]
    pub chat_client_tool_search: bool,
    #[serde(default)]
    pub chat_skip_old_reasoning: bool,
    /// Zero (including older configurations without this field) uses the eligible pool.
    #[serde(default)]
    pub max_retry_credentials: u16,
    #[serde(default = "default_max_retry_interval_ms")]
    pub max_retry_interval_ms: u64,
    /// Applies availability defaults once, before subsequent user edits.
    #[serde(default)]
    pub availability_defaults_v1_migrated: bool,
    #[serde(default)]
    pub timeouts: CodexLocalAccessTimeouts,
    #[serde(default = "default_timeout_preset_long_wait")]
    pub active_timeout_preset_id: String,
    #[serde(default)]
    pub timeout_presets: Vec<CodexLocalAccessTimeoutPreset>,
    #[serde(default)]
    pub disable_cooling: bool,
    #[serde(default = "default_true")]
    pub debug_logs: bool,
    /// Explicit opt-in: stores bounded, field-redacted local request snapshots.
    /// Plain text inside prompts may still contain private information.
    #[serde(default)]
    pub request_payload_logging: bool,
    /// Explicit opt-in: automatically remove local OAuth pool members from the
    /// API service pool (and named pools) when terminal re-authentication or
    /// account deactivation is confirmed. Never deletes account store records.
    #[serde(default, skip_serializing_if = "is_false")]
    pub auto_remove_reauth_accounts: bool,
    #[serde(default)]
    pub immediate_sse_response: bool,
    #[serde(default = "default_max_concurrent_image_requests")]
    pub max_concurrent_image_requests: u16,
    /// 账号并发数：同一账号同时允许的会话数；0 表示不限制。
    #[serde(default = "default_max_account_concurrency")]
    pub max_account_concurrency: u16,
    /// Compatibility marker; existing saved concurrency limits are preserved.
    #[serde(default)]
    pub account_concurrency_default_migrated: bool,
    /// 账号并发达到上限后的等待时长（毫秒）；0 表示不等待，直接拒绝。
    #[serde(default = "default_account_concurrency_wait_ms")]
    pub account_concurrency_wait_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bound_oauth_account_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bound_oauth_quota_reserve: Option<CodexLocalAccessQuotaReserve>,
    pub account_ids: Vec<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[cfg(test)]
mod collection_tests {
    use super::CodexLocalAccessCollection;
    use serde_json::{json, Value};

    #[test]
    fn collection_ignores_legacy_free_filter_without_changing_membership() {
        for old_filter in [Value::Bool(true), Value::Bool(false), Value::Null] {
            let mut saved = json!({
                "enabled": false,
                "port": 1455,
                "apiKey": "fixture",
                "accountIds": ["paid-member", "free-member"],
                "createdAt": 1,
                "updatedAt": 1,
            });
            if !old_filter.is_null() {
                saved["restrictFreeAccounts"] = old_filter;
            }
            let collection: CodexLocalAccessCollection = serde_json::from_value(saved).unwrap();
            assert_eq!(collection.account_ids, ["paid-member", "free-member"]);
            let round_trip = serde_json::to_value(collection).unwrap();
            assert!(round_trip.get("restrictFreeAccounts").is_none());
        }
    }

    #[test]
    fn collection_defaults_auto_remove_reauth_accounts_to_false_for_legacy_json() {
        let legacy = json!({
            "enabled": false,
            "port": 1455,
            "apiKey": "fixture",
            "accountIds": ["oauth-a"],
            "createdAt": 1,
            "updatedAt": 1,
        });
        let collection: CodexLocalAccessCollection = serde_json::from_value(legacy).unwrap();
        assert!(!collection.auto_remove_reauth_accounts);
        let serialized = serde_json::to_value(&collection).unwrap();
        assert!(serialized.get("autoRemoveReauthAccounts").is_none());

        let enabled = json!({
            "enabled": false,
            "port": 1455,
            "apiKey": "fixture",
            "accountIds": ["oauth-a"],
            "autoRemoveReauthAccounts": true,
            "createdAt": 1,
            "updatedAt": 1,
        });
        let parsed: CodexLocalAccessCollection = serde_json::from_value(enabled).unwrap();
        assert!(parsed.auto_remove_reauth_accounts);
        let serialized_enabled = serde_json::to_value(&parsed).unwrap();
        assert_eq!(serialized_enabled["autoRemoveReauthAccounts"], Value::Bool(true));
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessUsageStats {
    #[serde(default)]
    pub request_count: u64,
    #[serde(default)]
    pub success_count: u64,
    #[serde(default)]
    pub failure_count: u64,
    #[serde(default)]
    pub client_canceled_count: u64,
    #[serde(default)]
    pub upstream_response_failed_count: u64,
    #[serde(default)]
    pub stream_incomplete_count: u64,
    #[serde(default)]
    pub total_latency_ms: u64,
    #[serde(default)]
    pub text_request_count: u64,
    #[serde(default)]
    pub image_request_count: u64,
    #[serde(default)]
    pub image_generation_request_count: u64,
    #[serde(default)]
    pub image_edit_request_count: u64,
    #[serde(default)]
    pub image_generation_capability_failure_count: u64,
    #[serde(default)]
    pub input_tokens: u64,
    #[serde(default)]
    pub output_tokens: u64,
    #[serde(default)]
    pub total_tokens: u64,
    #[serde(default)]
    pub cached_tokens: u64,
    #[serde(default)]
    pub reasoning_tokens: u64,
    #[serde(default)]
    pub estimated_cost_usd: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_text: Option<CodexLocalAccessInputTextStats>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessInputTextStats {
    pub characters: u64,
    pub measured_requests: u64,
}

impl CodexLocalAccessInputTextStats {
    pub(crate) fn add(&mut self, other: Self) {
        self.characters = self.characters.saturating_add(other.characters);
        self.measured_requests = self.measured_requests.saturating_add(other.measured_requests);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessAccountStats {
    pub account_id: String,
    pub email: String,
    #[serde(default)]
    pub usage: CodexLocalAccessUsageStats,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessModelStats {
    pub model_id: String,
    #[serde(default)]
    pub usage: CodexLocalAccessUsageStats,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessApiKeyStats {
    pub api_key_id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub usage: CodexLocalAccessUsageStats,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessStatsWindow {
    #[serde(default)]
    pub since: i64,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub totals: CodexLocalAccessUsageStats,
    #[serde(default)]
    pub accounts: Vec<CodexLocalAccessAccountStats>,
    #[serde(default)]
    pub models: Vec<CodexLocalAccessModelStats>,
    #[serde(default)]
    pub api_keys: Vec<CodexLocalAccessApiKeyStats>,
    #[serde(default)]
    pub trend: Vec<CodexLocalAccessUsageTrendPoint>,
    #[serde(default)]
    pub trend_hourly: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessUsageTrendPoint {
    pub bucket_start: i64,
    #[serde(default)]
    pub usage: CodexLocalAccessUsageStats,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessAccountWindowQuery {
    #[serde(default)]
    pub sample_at: Option<i64>,
    pub account_id: String,
    pub window_key: String,
    pub start_at: i64,
    pub end_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessAccountWindowStats {
    pub sample_cost_usd: Option<f64>,
    pub account_id: String,
    pub window_key: String,
    pub request_count: u64,
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
    pub estimated_cost_usd: f64,
}

/// Immutable outbound route captured for a request; no credentials or raw URLs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessProxyRoute {
    /// node, proxy, direct, or unknown.
    pub kind: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodexLocalAccessSourceKind {
    Local,
    Lan,
    Remote,
}

impl CodexLocalAccessSourceKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Lan => "lan",
            Self::Remote => "remote",
        }
    }

    pub(crate) fn from_str(value: &str) -> Option<Self> {
        match value {
            "local" => Some(Self::Local),
            "lan" => Some(Self::Lan),
            "remote" => Some(Self::Remote),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessConnectionSource {
    pub peer_ip: std::net::IpAddr,
    pub kind: CodexLocalAccessSourceKind,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessUsageEvent {
    #[serde(skip)]
    pub(crate) local_rejection: bool,
    /// Internal atomic audit companion; never treated as usage or accepted from sidecars.
    #[serde(skip)]
    pub(crate) rejection_diagnostics: Option<Box<CodexLocalAccessRequestDetail>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_connection_source",
    )]
    pub connection_source: Option<CodexLocalAccessConnectionSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_settlement: Option<CodexRequestBudgetSettlement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authorization_route: Option<String>,
    /// Derived from recorded attempts when reading a page; never inferred from today's mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authorization_fallback: Option<CodexLocalAccessAuthorizationFallbackTrace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_tier_adaptation: Option<CodexLocalAccessServiceTierAdaptation>,
    #[serde(default)]
    pub timestamp: i64,
    #[serde(default)]
    pub request_id: String,
    #[serde(default)]
    pub account_id: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub api_key_id: String,
    #[serde(default)]
    pub api_key_label: String,
    /// 来自客户端静态 header `x-cockpit-instance-id`（多开 profile 目录名）。
    #[serde(default)]
    pub client_instance_id: String,
    /// Absent for historical requests without a recorded outbound route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_route: Option<CodexLocalAccessProxyRoute>,
    #[serde(default)]
    pub model_id: String,
    /// 客户端请求的模型（保留路由命名空间前缀，如 `cpa/gpt-5.6-sol`）。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub requested_model: String,
    /// 实际发送给上游的模型（账号映射与路由改写之后）。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub upstream_model: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_optional_enum",
    )]
    pub gateway_mode: Option<CodexLocalAccessGatewayMode>,
    #[serde(default, deserialize_with = "deserialize_enum_or_default")]
    pub request_kind: CodexLocalAccessRequestKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_tier: Option<String>,
    /// Final outbound field value (auto when omitted), independent from upstream feedback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_service_tier: Option<String>,
    /// Verbatim upstream response value; OAuth feedback does not confirm scheduling.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_service_tier: Option<String>,
    /// Request reasoning effort (e.g. low/medium/high/xhigh/max), when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    #[serde(default)]
    pub success: bool,
    #[serde(default)]
    pub http_status: Option<u16>,
    #[serde(default)]
    pub error_category: String,
    #[serde(default)]
    pub error_message: String,
    #[serde(default)]
    pub latency_ms: u64,
    /// First nonempty upstream response fragment, measured from request start.
    /// Historical records remain None; this is not a generated-token metric.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_response_ms: Option<u64>,
    /// Generation time paired with output_tokens. ACP totals span tool handoffs.
    /// Approximate output timing; absent on historical and unsupported paths.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_generation_ms: Option<u64>,
    /// Unicode scalar values in text received from the client.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_text_characters: Option<u64>,
    #[serde(default)]
    pub input_tokens: u64,
    #[serde(default)]
    pub output_tokens: u64,
    #[serde(default)]
    pub total_tokens: u64,
    #[serde(default)]
    pub cached_tokens: u64,
    #[serde(default)]
    pub reasoning_tokens: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_breakdown: Option<CodexTokenBreakdown>,
    #[serde(default)]
    pub estimated_cost_usd: f64,
    #[serde(default = "default_model_pricing_version")]
    pub model_pricing_version: u64,
    #[serde(default)]
    pub input_usd_per_million: f64,
    #[serde(default)]
    pub output_usd_per_million: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_input_usd_per_million: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexRequestBudgetSettlement {
    pub amount_microusd: u64,
    pub metered: bool,
    pub settled_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub struct CodexTokenInputBreakdown {
    #[serde(default)]
    pub total_tokens: u64,
    #[serde(default)]
    pub uncached_tokens: u64,
    #[serde(default)]
    pub cache_read_tokens: u64,
    #[serde(default)]
    pub cache_write_tokens: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write_ttl_12h_tokens: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub struct CodexTokenOutputBreakdown {
    #[serde(default)]
    pub total_tokens: u64,
    #[serde(default)]
    pub non_reasoning_tokens: u64,
    #[serde(default)]
    pub reasoning_tokens: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AcpUsageDetails {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_handoff: Option<bool>,
    /// Sum of the generation windows covered by this ACP usage record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation_ms: Option<u64>,
    pub context_used: Option<u64>,
    pub context_window: Option<u64>,
    pub credits: Option<f64>,
    pub cost: Option<AcpCurrencyCost>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcpCurrencyCost {
    pub amount:f64,
    pub currency:String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub struct CodexTokenBreakdown {
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub acp: Option<AcpUsageDetails>,
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub quality: String,
    #[serde(default)]
    pub total_tokens: u64,
    #[serde(default)]
    pub input: CodexTokenInputBreakdown,
    #[serde(default)]
    pub output: CodexTokenOutputBreakdown,
    #[serde(default)]
    pub unclassified_tokens: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessStats {
    #[serde(default)]
    pub since: i64,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub totals: CodexLocalAccessUsageStats,
    #[serde(default)]
    pub accounts: Vec<CodexLocalAccessAccountStats>,
    #[serde(default)]
    pub models: Vec<CodexLocalAccessModelStats>,
    #[serde(default)]
    pub api_keys: Vec<CodexLocalAccessApiKeyStats>,
    #[serde(default)]
    pub daily: CodexLocalAccessStatsWindow,
    #[serde(default)]
    pub weekly: CodexLocalAccessStatsWindow,
    #[serde(default)]
    pub monthly: CodexLocalAccessStatsWindow,
    #[serde(default)]
    pub events: Vec<CodexLocalAccessUsageEvent>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessUsageEventPage {
    pub events: Vec<CodexLocalAccessUsageEvent>,
    pub total: u64,
    pub page: u32,
    pub page_size: u32,
    pub total_pages: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessCapabilityFallbackTrace {
    pub reason: String,
    pub capabilities: Vec<String>,
    pub from_account_id: String,
    pub from_model: String,
    pub to_account_id: String,
    pub to_model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessAuthorizationFallbackTrace {
    pub reason: String,
    #[serde(default)]
    pub trigger_stage: String,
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

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessServiceTierAdaptation {
    pub requested_tier: String,
    pub sent_tier: String,
    pub reason: String,
}

impl CodexLocalAccessServiceTierAdaptation {
    pub(crate) fn is_valid_for_route(&self, route: Option<&str>) -> bool {
        if self.requested_tier.is_empty() || self.requested_tier.len() > 64
            || !self.requested_tier.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
            return false;
        }
        match (route, self.reason.as_str()) {
            (Some("official"), "official_default_only") => self.sent_tier == "default"
                && !matches!(self.requested_tier.as_str(), "auto" | "default"),
            (Some("local_gateway"), "member_speed" | "gateway_default") =>
                matches!(self.sent_tier.as_str(), "default" | "priority" | "ultrafast"),
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessImageRequestDiagnostic {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_model: Option<String>,
    pub upstream_model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub responses_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_status: Option<u16>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CodexAffinitySource {
    Assigned,
    Reused,
    Parent,
    Pinned,
}

/// The identifiers are random, local to this running scheduler. No API key,
/// raw routing identity or prompt content is stored in the affinity trace.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodexSessionAffinity {
    pub source: CodexAffinitySource,
    pub(crate) gateway: uuid::Uuid,
    pub(crate) binding: uuid::Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) alias: Option<uuid::Uuid>,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessRequestAttempt {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_failover: Option<crate::modules::codex_native_api::diagnostics::QuotaFailover>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_outcome: Option<crate::modules::codex_native_api::diagnostics::ClientOutcome>,
    /// Derived for the local detail dialog only, never part of request storage.
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub account_quota_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_reasoning: Option<crate::modules::codex_native_api::diagnostics::ReasoningSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_reasoning: Option<crate::modules::codex_native_api::diagnostics::ReasoningSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_affinity: Option<CodexSessionAffinity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_request: Option<CodexLocalAccessImageRequestDiagnostic>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_size: Option<crate::modules::codex_native_api::diagnostics::RequestSize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_request_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub responses_history_rejection: Option<crate::modules::codex_native_api::diagnostics::ResponsesHistoryRejection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overload_retry: Option<crate::modules::codex_native_api::diagnostics::OverloadRetry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authorization_route: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authorization_fallback: Option<CodexLocalAccessAuthorizationFallbackTrace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_tier_adaptation: Option<CodexLocalAccessServiceTierAdaptation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_request_id: Option<String>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_installation_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_chatgpt_account_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_identity: Option<crate::modules::codex_api_identity::InstallationProfile>,
    #[serde(default)]
    pub upstream_identity_captured: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_thread_id: Option<String>,
    #[serde(default)]
    pub account_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_email: Option<String>,
    #[serde(default)]
    pub model_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_model: Option<String>,
    #[serde(default)]
    pub transport: String,
    #[serde(default)]
    pub started_at_ms: i64,
    #[serde(default)]
    pub latency_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    #[serde(default)]
    pub success: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_phase: Option<String>,
    /// Only records an actual capability-driven selection, not ordinary retries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability_fallback: Option<CodexLocalAccessCapabilityFallbackTrace>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessRequestPayload {
    pub stage: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt_sequence: Option<u32>,
    #[serde(default)]
    pub transport: String,
    #[serde(default)]
    pub content_type: String,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub original_bytes: u64,
    /// SHA-256 of the redacted local snapshot, never of secret-bearing source bytes.
    #[serde(default)]
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessRequestDetail {
    pub request_id: String,
    #[serde(default)]
    pub client_identity_metadata_captured: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_installation_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_chatgpt_account_id: Option<String>,
    #[serde(default)]
    pub client_identity_captured: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_thread_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_response_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_phase: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_diagnostic_items")]
    pub attempts: Vec<CodexLocalAccessRequestAttempt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection_recovery: Option<crate::modules::codex_native_api::diagnostics::ConnectionRecoveryDiagnostic>,
    #[serde(default, deserialize_with = "deserialize_optional_diagnostic_items")]
    pub payloads: Vec<CodexLocalAccessRequestPayload>,
    #[serde(default)]
    pub captured_at_ms: i64,
    #[serde(default)]
    pub truncated: bool,
}

fn deserialize_optional_diagnostic_items<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    // Legacy sidecars serialize absent Go slices as null when body recording is off.
    Option::<Vec<T>>::deserialize(deserializer).map(Option::unwrap_or_default)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessAccountCooldown {
    pub model_id: String,
    pub next_retry_at: i64,
    pub remaining_ms: i64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessAccountHealth {
    pub account_id: String,
    pub email: String,
    pub available: bool,
    pub consecutive_failures: u32,
    pub last_success_at: Option<i64>,
    pub last_failure_at: Option<i64>,
    pub last_failure_status: Option<u16>,
    pub last_failure_category: Option<String>,
    pub last_failure_message: Option<String>,
    pub image_generation_status: CodexLocalAccessImageGenerationStatus,
    pub image_generation_checked_at: Option<i64>,
    pub scheduler_available: Option<bool>,
    pub scheduler_reason: Option<String>,
    pub scheduler_next_retry_at: Option<i64>,
    pub cooldowns: Vec<CodexLocalAccessAccountCooldown>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessAccountPoolHealth {
    pub request_id: String,
    pub api_key_id: String,
    pub api_key_label: String,
    pub provider: String,
    pub model: String,
    pub request_kind: String,
    pub error_code: String,
    pub error_message: String,
    pub diagnostic_available: bool,
    pub candidate_auths: usize,
    pub scoped_auths: usize,
    pub available_auths: usize,
    pub unavailable_auths: usize,
    pub model_excluded_auths: usize,
    pub quota_reserved_auths: usize,
    pub image_policy_blocked_auths: usize,
    #[serde(default)]
    pub account_statuses: Vec<CodexLocalAccessAccountPoolMemberHealth>,
    #[serde(default)]
    pub scope_diagnostics: Vec<CodexLocalAccessAccountPoolScopeDiagnostic>,
    pub last_failure_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessAccountPoolScopeDiagnostic {
    #[serde(default)]
    pub account_id: String,
    #[serde(default)]
    pub account_email: String,
    #[serde(default)]
    pub reason_code: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessAccountPoolMemberHealth {
    pub account_id: String,
    pub account_email: String,
    pub available: bool,
    pub reason_code: String,
    pub reason_message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessProfileAttachment {
    pub profile_dir: String,
    pub attached: bool,
    pub config_attached: bool,
    pub auth_attached: bool,
    pub model_provider: Option<String>,
    pub base_url: Option<String>,
    pub expected_base_url: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workbuddy_cli: Option<WorkbuddyCliStatus>,
    pub project_state_deferred: bool,
    /// Only set on the activation response. The service and profile were already switched.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal_launch_error: Option<String>,
    #[serde(default)]
    pub service_members: Vec<CodexLocalAccessServiceMember>,
    pub recovering: bool,
    pub recovery_attempt: usize,
    pub recovery_total: usize,
    pub collection: Option<CodexLocalAccessCollection>,
    pub running: bool,
    pub preparing: bool,
    pub preparation_total: usize,
    pub preparation_completed: usize,
    pub refreshing_accounts: bool,
    pub account_refresh_total: usize,
    pub account_refresh_completed: usize,
    pub default_profile: Option<CodexLocalAccessProfileAttachment>,
    pub api_port_url: Option<String>,
    pub base_url: Option<String>,
    pub lan_base_url: Option<String>,
    pub model_ids: Vec<String>,
    pub model_pricing_presets: Vec<CodexLocalAccessModelPricing>,
    pub last_error: Option<String>,
    pub member_count: usize,
    pub stats_snapshot_pending: bool,
    pub stats: CodexLocalAccessStats,
    pub account_health: Vec<CodexLocalAccessAccountHealth>,
    pub account_pool_health: Vec<CodexLocalAccessAccountPoolHealth>,
    /// 手动恢复后仍在抑制窗口内的账号：界面据此隐藏这些账号的账号池异常行，
    /// 避免恢复过程中仍在飞行的旧请求失败状态立刻把行重新点亮。
    #[serde(default)]
    pub recovery_suppressed_account_ids: Vec<String>,
    pub quota_reserve_status: Option<CodexLocalAccessQuotaReserveStatus>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkbuddyCliStatus {
    // Retain the original one-profile status for existing clients.
    pub member_id: Option<String>,
    pub in_pool: bool,
    pub version: Option<String>,
    pub setup_error: Option<&'static str>,
    pub members: Vec<WorkbuddyCliMemberStatus>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkbuddyCliMemberStatus {
    pub member_id: String,
    pub in_pool: bool,
    pub setup_error: Option<&'static str>,
    pub credits: WorkbuddyCliCredits,
}

/// Only the recognized credit categories and their numeric billing facts
/// cross the UI boundary. Never forward provider package names or raw rows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkbuddyCliCreditGroup {
    pub kind: &'static str,
    pub remaining: f64,
    pub total: Option<f64>,
    pub reset_at_ms: Option<i64>,
    pub expires_at_ms: Option<i64>,
}

/// The desktop OAuth account is a separate source.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkbuddyCliCredits {
    /// Per-profile sequence for ordering command replies, events and polls.
    pub revision: u64,
    pub queued: bool,
    /// Authentication failures on the inference channel affect eligibility;
    /// a billing-only permission denial does not.
    #[serde(skip)]
    pub login_unavailable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_type: Option<String>,
    pub remaining: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<WorkbuddyCliCreditGroup>,
    pub expiring_24h: Option<f64>,
    pub next_expiry_at: Option<i64>,
    pub updated_at: Option<i64>,
    pub stale: bool,
    pub refreshing: bool,
    pub error: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkbuddyCliCreditRow {
    pub member_id: String,
    pub credits: WorkbuddyCliCredits,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessServiceMember {
    pub source_account_id: String,
    pub account_id: String,
    pub mode: String,
    pub paused: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessAppendAccountSkipped {
    pub account_id: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessAppendAccountsResult {
    pub state: CodexLocalAccessState,
    pub synced_account_ids: Vec<String>,
    pub added_account_ids: Vec<String>,
    pub skipped_accounts: Vec<CodexLocalAccessAppendAccountSkipped>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessTestFailure {
    pub title: String,
    pub stage: String,
    pub cause: String,
    pub suggestion: String,
    pub status: Option<u16>,
    pub model_id: Option<String>,
    pub detail: Option<String>,
    pub gateway_output: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessTestResult {
    pub model_id: Option<String>,
    pub latency_ms: Option<u64>,
    pub output: Option<String>,
    pub failure: Option<CodexLocalAccessTestFailure>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessChatResult {
    pub model_id: String,
    pub latency_ms: Option<u64>,
    pub output: Option<String>,
    pub failure: Option<CodexLocalAccessTestFailure>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessPortCleanupResult {
    pub killed_count: u32,
    pub state: CodexLocalAccessState,
}

/// 实例级本地网关（provider gateway / 混合模型路由 / 绑定 OAuth 本地网关）的运行态快照。
///
/// 仅面向 UI 只读展示：端口与密钥来自 profile 级 `state.json`，`status` 由进程状态与
/// sidecar 健康探测共同决定，不能仅凭文件存在推断“正在运行”。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexInstanceGatewayView {
    pub id: String,
    pub kind: String,
    pub runtime_id: String,
    pub profile_dir: String,
    pub instance_id: String,
    pub instance_name: String,
    pub is_default: bool,
    pub account_id: Option<String>,
    pub account_label: Option<String>,
    pub bind_host: String,
    pub port: Option<u16>,
    pub base_url: Option<String>,
    pub wire_api: Option<String>,
    pub upstream_models: Vec<String>,
    pub status: String,
    pub managed: bool,
    pub log_api_key_id: String,
    /// 最近一次启动自愈失败原因；成功恢复或探测到运行中时为空。
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLocalAccessQuotaReserveStatus {
    pub account_id: String,
    pub snapshot_updated_at: Option<i64>,
    pub snapshot_fresh: bool,
    pub blocked: bool,
    pub warning: bool,
    pub effective_window: Option<String>,
    pub effective_remaining_percent: Option<f64>,
    pub effective_reserve_percent: Option<i32>,
    pub strict: bool,
    pub safety_margin_percent: i32,
    pub in_flight: usize,
    pub awaiting_confirmation: bool,
}
