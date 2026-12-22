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
    pub(crate) fn allows_refresh(
        &self,
        automatic: bool,
        now: chrono::DateTime<chrono::Utc>,
    ) -> bool {
        const AUTH_RETRY_MS: i64 = 60 * 60 * 1_000;
        !automatic
            || self.status.as_deref() != Some("expired")
            || self.quota_query_last_error_at.is_none_or(|failed_at| {
                // Current failures are recorded in milliseconds. Older records may use seconds.
                let failed_at_ms = if (1..100_000_000_000).contains(&failed_at) {
                    failed_at * 1_000
                } else {
                    failed_at
                };
                let now_ms = now.timestamp_millis();
                now_ms < failed_at_ms || now_ms.saturating_sub(failed_at_ms) >= AUTH_RETRY_MS
            })
    }

    pub(crate) fn quota_auth_failed(error: &str) -> bool {
        let normalized = error.to_ascii_lowercase();
        ["http=401", "invalid_grant", "refresh token revoked", "code=12153"]
            .iter()
            .any(|signal| normalized.contains(signal))
    }

    pub(crate) fn record_quota_refresh_result(&mut self, error: Option<String>) {
        if let Some(error) = error {
            if Self::quota_auth_failed(&error) {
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
            assert!(account.allows_refresh(true, chrono::Utc::now()));
        }
    }

    #[test]
    fn codebuddy_automatic_refresh_observes_recorded_failure_time() {
        let mut account = account();
        account.record_quota_refresh_result(Some("http=401".into()));
        let failed_at_ms = account.quota_query_last_error_at.unwrap();
        let at = |elapsed_ms: i64| {
            chrono::DateTime::from_timestamp_millis(failed_at_ms + elapsed_ms).unwrap()
        };
        for elapsed_ms in [0, 60_000, 3_599_000, 3_599_999] {
            assert!(!account.allows_refresh(true, at(elapsed_ms)));
        }
        assert!(account.allows_refresh(true, at(3_600_000)));
        assert!(account.allows_refresh(false, at(60_000)));
        account.record_quota_refresh_result(None);
        assert!(account.quota_query_last_error_at.is_none());
        assert!(account.allows_refresh(true, at(60_000)));
    }

    #[test]
    fn codebuddy_automatic_refresh_supports_legacy_seconds_and_missing_times() {
        let mut account = account();
        account.record_quota_refresh_result(Some("http=401".into()));
        let failed_at = 1_797_070_257;
        let at = |seconds: i64| chrono::DateTime::from_timestamp(failed_at + seconds, 0).unwrap();
        account.quota_query_last_error_at = Some(failed_at);
        assert!(!account.allows_refresh(true, at(60)));
        assert!(!account.allows_refresh(true, at(3_599)));
        assert!(account.allows_refresh(true, at(3_600)));
        assert!(account.allows_refresh(true, at(-1)));
        account.quota_query_last_error_at = None;
        assert!(account.allows_refresh(true, at(60)));
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CodebuddyAccountSummary {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query_identity: Option<crate::modules::query_identity::QueryIdentity>,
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
    #[serde(default)]
    pub identity_revision: u64,
    #[serde(default)]
    pub identity_maintenance_version: u32,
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
            identity_revision: 0, identity_maintenance_version: 0, storage_revision: Default::default(),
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
            query_identity: Some(crate::modules::provider_identity::identity(
                "codebuddy", self.uid.as_deref(), &self.email, self.enterprise_id.as_deref(),
            )),
            id: self.id.clone(),
            email: self.email.clone(),
            tags: self.tags.clone(),
            plan_type: self.plan_type.clone(),
            created_at: self.created_at,
            last_used: self.last_used,
        }
    }
}
