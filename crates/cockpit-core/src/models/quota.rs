use serde::{Deserialize, Serialize};

#[path = "antigravity_quota_summary.rs"]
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
    #[serde(default)]
    pub is_gcp_tos: Option<bool>,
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
#[allow(dead_code, unused_imports)]
#[path = "../../../../src-tauri/src/models/quota.rs"]
mod desktop_quota;

#[cfg(test)]
mod tests {
    use super::super::{Account, TokenData};
    use super::*;
    use serde_json::json;

    #[test]
    fn core_account_save_preserves_desktop_retained_quota_provenance() {
        let mut desktop = desktop_quota::QuotaData::new();
        desktop.quota_data_stale = true;
        desktop.quota_summary_stale = true;
        desktop.add_model("gemini-3-flash".into(), None, 80, String::new());
        desktop.credits.push(desktop_quota::CreditInfo {
            credit_type: "AI_CREDITS".into(),
            credit_amount: Some("90".into()),
            minimum_credit_amount_for_usage: None,
        });
        let account = Account::new(
            "quota-roundtrip-fixture".into(),
            "fixture@example.test".into(),
            TokenData::new("access".into(), "refresh".into(), 3600, None, None, None),
        );
        let mut shared_account = serde_json::to_value(account).unwrap();
        shared_account["quota"] = serde_json::to_value(desktop).unwrap();

        // CLI account edits decode and re-encode the core Account schema.
        let mut core: Account = serde_json::from_value(shared_account).unwrap();
        core.notes = Some("updated by CLI".into());
        let saved = serde_json::to_value(core).unwrap();
        let reloaded: desktop_quota::QuotaData =
            serde_json::from_value(saved["quota"].clone()).unwrap();
        assert!(reloaded.quota_data_stale);
        assert_eq!(reloaded.models[0].percentage, 80);
        assert_eq!(reloaded.credits[0].credit_amount.as_deref(), Some("90"));
    }

    #[test]
    fn historical_core_quota_defaults_to_fresh_without_provenance() {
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
