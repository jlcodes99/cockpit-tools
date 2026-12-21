use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgyQuotaCheck {
    /// Unix time in microseconds at the start of this refresh.
    pub started_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<AgyQuotaError>,
    #[serde(default)]
    pub fallback_succeeded: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgyQuotaError {
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub validation_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appeal_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli: Option<AgyCliDiagnostic>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgyCliDiagnostic {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub proxy_source: AgyProxySource,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgyProxySource {
    Account,
    Cockpit,
    Direct,
    Inherited,
    Provider,
}
