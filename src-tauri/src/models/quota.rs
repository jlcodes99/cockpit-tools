use serde::{Deserialize, Serialize};

#[path = "../../../crates/cockpit-core/src/models/antigravity_quota_summary.rs"]
mod antigravity_quota_summary;
pub use antigravity_quota_summary::{QuotaSummaryGroup, QuotaSummaryWindow};

/// 模型配额信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelQuota {
    pub name: String,
    #[serde(default)]
    pub display_name: Option<String>,
    pub percentage: i32, // 剩余百分比 0-100
    pub reset_time: String,
    /// Exact exhaustion from the quota summary, before integer rounding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_exhausted: Option<bool>,
}

/// AI 积分信息（来自 loadCodeAssist paidTier.availableCredits）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreditInfo {
    pub credit_type: String,
    #[serde(default)]
    pub credit_amount: Option<String>,
    #[serde(default)]
    pub minimum_credit_amount_for_usage: Option<String>,
}

/// 配额数据结构
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuotaData {
    pub models: Vec<ModelQuota>,
    pub last_updated: i64,
    /// Entire snapshot retained after an empty refresh, including models and credits.
    #[serde(default)]
    pub quota_data_stale: bool,
    /// Window summary failed; model-level data may still be current.
    #[serde(default)]
    pub quota_summary_stale: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_summary_updated_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_summary_groups: Option<Vec<QuotaSummaryGroup>>,
    #[serde(default)]
    pub is_forbidden: bool,
    /// 订阅等级 (FREE/PRO/ULTRA)
    #[serde(default)]
    pub subscription_tier: Option<String>,
    /// AI 积分列表（仅付费账号可能有）
    #[serde(default)]
    pub credits: Vec<CreditInfo>,
    /// 账号层级 ID（如 free-tier、g1-pro-tier）
    #[serde(default)]
    pub tier_id: Option<String>,
    /// 是否使用 GCP ToS
    #[serde(default)]
    pub is_gcp_tos: Option<bool>,
    /// GCP / Enterprise 项目 ID
    #[serde(default)]
    pub project_id: Option<String>,
}

impl QuotaData {
    pub fn new() -> Self {
        Self {
            models: Vec::new(),
            last_updated: chrono::Utc::now().timestamp(),
            quota_data_stale: false,
            quota_summary_stale: false,
            quota_summary_updated_at: None,
            quota_summary_groups: None,
            is_forbidden: false,
            subscription_tier: None,
            credits: Vec::new(),
            tier_id: None,
            is_gcp_tos: None,
            project_id: None,
        }
    }

    pub fn add_model(
        &mut self,
        name: String,
        display_name: Option<String>,
        percentage: i32,
        reset_time: String,
    ) {
        self.models.push(ModelQuota {
            name,
            display_name,
            percentage,
            reset_time,
            summary_exhausted: None,
        });
    }
}

impl Default for QuotaData {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn retained_snapshot_staleness_survives_serialization() {
        let quota: QuotaData = serde_json::from_value(json!({
            "models": [],
            "last_updated": 42,
            "quota_data_stale": true
        }))
        .unwrap();
        assert_eq!(
            serde_json::to_value(quota).unwrap()["quota_data_stale"],
            true
        );
    }

    #[test]
    fn historical_snapshots_default_to_fresh_without_the_provenance_field() {
        let quota: QuotaData = serde_json::from_value(json!({
            "models": [],
            "last_updated": 42
        }))
        .unwrap();
        assert_eq!(
            serde_json::to_value(quota).unwrap()["quota_data_stale"],
            false
        );
    }
}
