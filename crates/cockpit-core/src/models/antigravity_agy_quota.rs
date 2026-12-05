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
    pub exit_code: Option<i32>,
}
