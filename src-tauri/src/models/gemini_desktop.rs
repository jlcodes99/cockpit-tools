use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GeminiDesktopStatus {
    Available,
    NotFound,
    Unsupported,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GeminiDesktopAuthFlow {
    #[default]
    Oauth,
    WindowsClient,
}

#[derive(Clone, Debug, Serialize)]
pub struct GeminiDesktopClientInfo {
    pub status: GeminiDesktopStatus,
    pub auth_flow: GeminiDesktopAuthFlow,
    pub native_account_management: bool,
    pub account_picker: bool,
    pub app_path: Option<String>,
    pub version: Option<String>,
    pub running: bool,
    pub active_user_alias: Option<String>,
    pub stored_aliases: Vec<String>,
}

fn deserialize_opt_f32<'de, D>(deserializer: D) -> Result<Option<f32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct OptF32Visitor;
    impl<'de> serde::de::Visitor<'de> for OptF32Visitor {
        type Value = Option<f32>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("null, a float, or a serde_json arbitrary_precision number")
        }

        fn visit_none<E>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_unit<E>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_some<D2>(self, deserializer: D2) -> Result<Self::Value, D2::Error>
        where
            D2: serde::Deserializer<'de>,
        {
            deserializer.deserialize_any(self)
        }

        fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E> {
            Ok(Some(v as f32))
        }

        fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
            Ok(Some(v as f32))
        }

        fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
            Ok(Some(v as f32))
        }

        fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
            v.parse::<f32>().map(Some).map_err(E::custom)
        }

        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> Result<Self::Value, A::Error> {
            let mut parsed = None;
            while let Some((key, value)) = map.next_entry::<String, String>()? {
                if key == "$serde_json::private::Number" {
                    parsed = Some(value.parse::<f32>().map_err(serde::de::Error::custom)?);
                }
            }
            parsed
                .map(Some)
                .ok_or_else(|| serde::de::Error::custom("missing arbitrary_precision number"))
        }
    }
    deserializer.deserialize_option(OptF32Visitor)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GeminiUsageWindow {
    pub budget_pool_type: u32,
    #[serde(default, deserialize_with = "deserialize_opt_f32")]
    pub pct_used: Option<f32>,
    pub refreshes_at: Option<i64>,
    pub remaining: Option<i64>,
    pub cap: Option<i64>,
    pub title: Option<String>,
    pub tooltip: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GeminiOverageCredits {
    pub credits_remaining: Option<i64>,
    pub use_overage_ai_credits: Option<bool>,
    pub expires_at: Option<i64>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub learn_more_url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GeminiUsageSnapshot {
    pub schema_version: u8,
    pub fetched_at: i64,
    pub source: String,
    pub status: String,
    pub error_message: Option<String>,
    pub user_tier: Option<String>,
    pub user_tier_code: Option<i32>,
    pub is_workspace_user: Option<bool>,
    pub five_hour: Option<GeminiUsageWindow>,
    pub weekly: Option<GeminiUsageWindow>,
    pub overage_credits: Option<GeminiOverageCredits>,
    pub smart_model_selection_enabled: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GeminiAuthSource {
    #[default]
    Oauth,
    LocalClient,
    RefreshToken,
    AntigravityImport,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GeminiDesktopAccount {
    pub id: String,
    pub email: Option<String>,
    pub gaia_id: Option<String>,
    pub display_name: Option<String>,
    pub profile_photo_url: Option<String>,
    pub hosted_domain: Option<String>,
    pub user_alias: Option<String>,
    pub auth_source: GeminiAuthSource,
    pub pending_oauth: bool,
    pub needs_reauth: bool,
    pub has_refresh_token: bool,
    pub has_local_snapshot: bool,
    pub reauth_reason: Option<String>,
    pub source_antigravity_account_id: Option<String>,
    pub source_antigravity_plan: Option<String>,
    pub plan_tier: Option<String>,
    pub is_workspace_user: Option<bool>,
    pub usage: Option<GeminiUsageSnapshot>,
    pub tags: Vec<String>,
    pub note: Option<String>,
    #[serde(default)]
    pub has_sensitive_note: bool,
    pub created_at: i64,
    pub updated_at: i64,
    pub last_used_at: Option<i64>,
    pub last_switched_at: Option<i64>,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GeminiAccountNote {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_password: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub two_factor_secret: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone_number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mail_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aux_email: Option<String>,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct GeminiDesktopAccountRecord {
    #[serde(flatten)]
    pub account: GeminiDesktopAccount,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub unverified_portable_token: bool,
    pub id_token: Option<String>,
    pub expiry_timestamp: Option<i64>,
    pub scopes: Vec<String>,
    pub local_auth_snapshot_b64: Option<String>,
    // Snapshot provenance binds opaque ciphertext to the original macOS account.
    pub local_snapshot_origin: Option<String>,
    pub local_credential_fingerprint: Option<String>,
    #[serde(default)]
    pub windows_web_session_captured_at: Option<i64>,
    pub device_bind_mode: Option<u32>,
    pub is_fst: Option<bool>,
    #[serde(default)]
    pub note_details: GeminiAccountNote,
}

#[derive(Clone, Serialize)]
pub struct GeminiOAuthStartResponse {
    pub login_id: String,
    pub auth_url: String,
    pub callback_url: String,
    pub expires_at: i64,
    pub target_account_id: Option<String>,
    pub login_hint: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct GeminiWindowsLoginStartResponse {
    pub login_id: String,
    pub expires_at: i64,
    pub target_account_id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GeminiDesktopSessionStatus {
    Established,
    LoginRequired,
    Rejected,
    Unconfirmed,
}

#[derive(Serialize)]
pub struct GeminiSwitchResult {
    pub account: GeminiDesktopAccount,
    pub user_alias: String,
    pub switched: bool,
    pub launched: bool,
    pub launch_error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_status: Option<GeminiDesktopSessionStatus>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct GeminiRecycledAccount {
    pub recycle_id: String,
    pub deleted_at: i64,
    pub account: GeminiDesktopAccount,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, to_value};

    #[test]
    fn account_view_exposes_exact_public_fields_and_no_credential_material() {
        let record = GeminiDesktopAccountRecord {
            account: GeminiDesktopAccount {
                id: "account".into(),
                email: Some("user@example.test".into()),
                gaia_id: Some("gaia".into()),
                display_name: Some("Example".into()),
                profile_photo_url: Some("https://example.test/profile".into()),
                hosted_domain: Some("example.test".into()),
                user_alias: Some("user0".into()),
                auth_source: GeminiAuthSource::LocalClient,
                has_refresh_token: true,
                has_local_snapshot: true,
                has_sensitive_note: true,
                tags: vec!["work".into()],
                ..Default::default()
            },
            access_token: Some("sensitive_access".into()),
            refresh_token: Some("sensitive_refresh".into()),
            unverified_portable_token: false,
            id_token: Some("sensitive_id".into()),
            scopes: vec!["sensitive_scope".into()],
            expiry_timestamp: Some(500),
            device_bind_mode: Some(2),
            local_auth_snapshot_b64: Some("sensitive_ciphertext".into()),
            local_snapshot_origin: Some("sensitive_origin".into()),
            local_credential_fingerprint: Some("sensitive_fingerprint".into()),
            windows_web_session_captured_at: Some(600),
            is_fst: Some(false),
            note_details: GeminiAccountNote {
                account_password: Some("sensitive_password".into()),
                ..Default::default()
            },
        };
        let value = to_value(&record.account).unwrap();
        let object = value.as_object().unwrap();
        let mut keys: Vec<_> = object.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "auth_source",
                "created_at",
                "display_name",
                "email",
                "gaia_id",
                "has_local_snapshot",
                "has_refresh_token",
                "has_sensitive_note",
                "hosted_domain",
                "id",
                "is_workspace_user",
                "last_switched_at",
                "last_used_at",
                "needs_reauth",
                "note",
                "pending_oauth",
                "plan_tier",
                "profile_photo_url",
                "reauth_reason",
                "source_antigravity_account_id",
                "source_antigravity_plan",
                "tags",
                "updated_at",
                "usage",
                "user_alias",
            ],
        );
        assert_eq!(object["auth_source"], "local_client");
        assert_eq!(object["has_refresh_token"], true);
        assert_eq!(object["has_local_snapshot"], true);
        assert_eq!(object["has_sensitive_note"], true);
        assert!(!value.to_string().contains("\"sensitive_"));
    }

    #[test]
    fn usage_snapshot_wire_fields_preserve_missing_and_explicit_zero_values() {
        let snapshot = GeminiUsageSnapshot {
            schema_version: 1,
            fetched_at: 750,
            source: "gemini_robin".into(),
            status: "ok".into(),
            user_tier: Some("TIER_83".into()),
            user_tier_code: Some(83),
            is_workspace_user: Some(false),
            five_hour: Some(GeminiUsageWindow {
                budget_pool_type: 1,
                pct_used: Some(0.0),
                remaining: Some(0),
                ..Default::default()
            }),
            overage_credits: Some(GeminiOverageCredits {
                credits_remaining: Some(0),
                use_overage_ai_credits: Some(false),
                ..Default::default()
            }),
            smart_model_selection_enabled: Some(false),
            ..Default::default()
        };
        let value = to_value(&snapshot).unwrap();
        assert_eq!(
            value,
            json!({
                "schema_version": 1,
                "fetched_at": 750,
                "source": "gemini_robin",
                "status": "ok",
                "error_message": null,
                "user_tier": "TIER_83",
                "user_tier_code": 83,
                "is_workspace_user": false,
                "five_hour": {
                    "budget_pool_type": 1, "pct_used": 0.0, "refreshes_at": null,
                    "remaining": 0, "cap": null, "title": null, "tooltip": null
                },
                "weekly": null,
                "overage_credits": {
                    "credits_remaining": 0, "use_overage_ai_credits": false,
                    "expires_at": null, "title": null, "description": null, "learn_more_url": null
                },
                "smart_model_selection_enabled": false
            }),
        );
        let decoded: GeminiUsageSnapshot = serde_json::from_value(value).unwrap();
        assert_eq!(decoded, snapshot);
    }

    #[test]
    fn launch_error_is_separate_from_the_successful_native_account_switch() {
        let account = GeminiDesktopAccount {
            id: "fixture".into(),
            user_alias: Some("user1".into()),
            last_switched_at: Some(123),
            ..Default::default()
        };
        let value = to_value(GeminiSwitchResult {
            account,
            user_alias: "user1".into(),
            switched: true,
            launched: false,
            launch_error: Some("GEMINI_DESKTOP_LAUNCH_FAILED".into()),
            session_status: None,
        })
        .unwrap();
        assert_eq!(value["account"]["last_switched_at"], 123);
        assert_eq!(value["account"]["user_alias"], value["user_alias"]);
        assert_eq!(value["switched"], true);
        assert_eq!(value["launched"], false);
        assert_eq!(value["launch_error"], "GEMINI_DESKTOP_LAUNCH_FAILED");
        assert_eq!(
            to_value(GeminiDesktopStatus::Available).unwrap(),
            "available"
        );
        assert_eq!(
            to_value(GeminiDesktopStatus::NotFound).unwrap(),
            "not_found"
        );
        assert_eq!(
            to_value(GeminiDesktopStatus::Unsupported).unwrap(),
            "unsupported"
        );
    }

    #[test]
    fn flattened_record_roundtrips_float_usage_with_arbitrary_precision() {
        let mut record = GeminiDesktopAccountRecord::default();
        record.account.id = "acc-float".into();
        record.account.usage = Some(GeminiUsageSnapshot {
            schema_version: 1,
            fetched_at: 100,
            source: "gemini_robin".into(),
            status: "ok".into(),
            user_tier: Some("Pro".into()),
            user_tier_code: Some(2),
            five_hour: Some(GeminiUsageWindow {
                budget_pool_type: 1,
                pct_used: Some(1.0),
                ..Default::default()
            }),
            weekly: Some(GeminiUsageWindow {
                budget_pool_type: 2,
                pct_used: Some(0.1481),
                ..Default::default()
            }),
            ..Default::default()
        });
        let encoded = serde_json::to_string(&record).unwrap();
        let decoded: GeminiDesktopAccountRecord = serde_json::from_str(&encoded).unwrap();
        assert_eq!(
            decoded
                .account
                .usage
                .as_ref()
                .and_then(|u| u.five_hour.as_ref())
                .and_then(|w| w.pct_used),
            Some(1.0)
        );
        assert_eq!(
            decoded
                .account
                .usage
                .as_ref()
                .and_then(|u| u.weekly.as_ref())
                .and_then(|w| w.pct_used),
            Some(0.1481)
        );
    }
}
