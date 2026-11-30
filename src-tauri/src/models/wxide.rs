use serde::{Deserialize, Serialize};

/// WXIDE 微信扫码授权流程的启动响应，供 CodeBuddy CN 添加账号弹窗使用。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WxideOAuthStartResponse {
    pub login_id: String,
    pub verification_uri: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verification_uri_complete: Option<String>,
    pub expires_in: u64,
    pub interval_seconds: u64,
}

/// WXIDE 微信扫码授权完成后的账号载荷，CodeBuddy CN 渠道据此落库。
#[derive(Debug, Clone)]
pub struct WxideOAuthCompletePayload {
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
}
