use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodebuddyAccount {
    pub id: String,
    pub email: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nickname: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enterprise_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enterprise_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,

    pub access_token: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dosage_notify_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dosage_notify_zh: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dosage_notify_en: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payment_type: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub quota_raw: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auth_raw: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_raw: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage_raw: Option<serde_json::Value>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_reason: Option<String>,

    // 签到相关字段
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_checkin_time: Option<i64>,
    #[serde(default)]
    pub checkin_streak: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checkin_rewards: Option<serde_json::Value>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub quota_query_last_error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quota_query_last_error_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage_updated_at: Option<i64>,

    pub created_at: i64,
    pub last_used: i64,
    /// Last successful credential switch; absent for historical/imported accounts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_switched_at: Option<i64>,
}

impl CodebuddyAccount {
    pub(crate) fn record_quota_refresh_result(&mut self, error: Option<String>) {
        if let Some(error) = error {
            let normalized = error.to_ascii_lowercase();
            if ["http=401", "invalid_grant", "refresh token revoked", "code=12153"]
                .iter()
                .any(|signal| normalized.contains(signal))
            {
                self.status = Some("expired".to_owned());
                self.status_reason = None;
            }
            self.quota_query_last_error = Some(error);
            self.quota_query_last_error_at = Some(chrono::Utc::now().timestamp_millis());
        } else {
            self.quota_query_last_error = None;
            self.quota_query_last_error_at = None;
            if self.status.as_deref() == Some("expired") {
                self.status = Some("normal".to_owned());
                self.status_reason = None;
            }
        }
    }
}

#[cfg(test)]
mod quota_auth_status_tests {
    use super::CodebuddyAccount;

    fn account() -> CodebuddyAccount {
        serde_json::from_value(serde_json::json!({
            "id": "test",
            "email": "test@example.com",
            "access_token": "fixture-token",
            "quota_raw": {"balance": 8500},
            "created_at": 0,
            "last_used": 0
        }))
        .unwrap()
    }

    #[test]
    fn codebuddy_quota_auth_failure_marks_expired_and_success_clears_it() {
        for error in ["http=401 Unauthorized", "invalid_grant", "refresh token revoked", "code=12153"] {
            let mut account = account();
            let cached_quota = account.quota_raw.clone();
            account.record_quota_refresh_result(Some(error.to_owned()));
            assert_eq!(account.status.as_deref(), Some("expired"));
            assert_eq!(account.quota_query_last_error.as_deref(), Some(error));
            assert_eq!(account.quota_raw, cached_quota);

            account.record_quota_refresh_result(Some("request timed out".to_owned()));
            assert_eq!(account.status.as_deref(), Some("expired"));

            account.record_quota_refresh_result(None);
            assert_eq!(account.status.as_deref(), Some("normal"));
            assert!(account.quota_query_last_error.is_none());
        }
    }

    #[test]
    fn codebuddy_quota_non_auth_failure_does_not_mark_expired() {
        for error in ["http=403 Forbidden", "http=429 Too Many Requests", "http=500", "request timed out"] {
            let mut account = account();
            account.record_quota_refresh_result(Some(error.to_owned()));
            assert!(account.status.is_none());
            assert_eq!(account.quota_query_last_error.as_deref(), Some(error));
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodebuddyAccountSummary {
    pub id: String,
    pub email: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_type: Option<String>,
    pub created_at: i64,
    pub last_used: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodebuddyAccountIndex {
    pub version: String,
    pub accounts: Vec<CodebuddyAccountSummary>,
    #[serde(skip)]
    pub(crate) storage_revision: crate::modules::provider_account_index::Revision,
}

impl CodebuddyAccountIndex {
    pub fn new() -> Self {
        Self {
            version: "1.0".to_string(),
            accounts: Vec::new(),
            storage_revision: Default::default(),
        }
    }
}

impl Default for CodebuddyAccountIndex {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodebuddyOAuthStartResponse {
    pub login_id: String,
    pub verification_uri: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verification_uri_complete: Option<String>,
    pub expires_in: u64,
    pub interval_seconds: u64,
}

#[derive(Debug, Clone)]
pub struct CodebuddyOAuthCompletePayload {
    pub email: String,
    pub uid: Option<String>,
    pub nickname: Option<String>,
    pub enterprise_id: Option<String>,
    pub enterprise_name: Option<String>,

    pub access_token: String,
    pub refresh_token: Option<String>,
    pub token_type: Option<String>,
    pub expires_at: Option<i64>,
    pub domain: Option<String>,

    pub plan_type: Option<String>,
    pub dosage_notify_code: Option<String>,
    pub dosage_notify_zh: Option<String>,
    pub dosage_notify_en: Option<String>,
    pub payment_type: Option<String>,

    pub quota_raw: Option<serde_json::Value>,
    pub auth_raw: Option<serde_json::Value>,
    pub profile_raw: Option<serde_json::Value>,
    pub usage_raw: Option<serde_json::Value>,

    pub status: Option<String>,
    pub status_reason: Option<String>,

    // 签到相关字段
    pub last_checkin_time: Option<i64>,
    pub checkin_streak: i32,
    pub checkin_rewards: Option<serde_json::Value>,
}

impl CodebuddyAccount {
    pub fn summary(&self) -> CodebuddyAccountSummary {
        CodebuddyAccountSummary {
            id: self.id.clone(),
            email: self.email.clone(),
            tags: self.tags.clone(),
            plan_type: self.plan_type.clone(),
            created_at: self.created_at,
            last_used: self.last_used,
        }
    }
}
