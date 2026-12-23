use super::{quota::QuotaData, token::TokenData};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[path = "../../../crates/cockpit-core/src/models/antigravity_agy_quota.rs"]
mod agy_quota;
pub(crate) use agy_quota::{AgyCliDiagnostic, AgyProxySource, AgyQuotaCheck, AgyQuotaError};

/// 账号数据结构
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub email: String,
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// 用户备注
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// 账号 2FA Base32 秘钥（仅存储在本地账号详情文件中）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub two_factor_secret: Option<String>,
    /// 账号登录密码（仅存储在本地账号详情文件中）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_password: Option<String>,
    /// 账号绑定手机号（仅存储在本地账号详情文件中）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone_number: Option<String>,
    /// 可打开的邮件查询地址（仅存储在本地账号详情文件中）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mail_url: Option<String>,
    /// 辅助邮箱（仅存储在本地账号详情文件中）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aux_email: Option<String>,
    /// 仅保存了邮箱/备注、尚未完成 OAuth 的待授权卡片。
    #[serde(default)]
    pub pending_oauth: bool,
    pub token: TokenData,
    /// The other OAuth client for this identity. Written only by storage_value.
    #[serde(default, skip_serializing)]
    pub(crate) alternate_login: Option<TokenData>,
    pub quota: Option<QuotaData>,
    /// Disabled accounts are ignored by the proxy token pool (e.g. revoked refresh_token -> invalid_grant).
    #[serde(default)]
    pub disabled: bool,
    /// Optional human-readable reason for disabling.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disabled_reason: Option<String>,
    /// Unix timestamp when the account was disabled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disabled_at: Option<i64>,
    /// 受配额保护禁用的模型列表
    #[serde(default, skip_serializing_if = "HashSet::is_empty")]
    pub protected_models: HashSet<String>,
    /// 最近一次配额错误信息
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_error: Option<QuotaErrorInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agy_quota_check: Option<AgyQuotaCheck>,
    /// Local per-account choice. Absent on pre-existing accounts (official CLI).
    #[serde(default)]
    pub direct_quota: bool,
    /// Unix seconds of the last account-matched agy statusLine plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) agy_plan_checked_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage_updated_at: Option<i64>,
    pub created_at: i64,
    pub last_used: i64,
    /// Last successful credential switch; absent for historical/imported accounts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_switched_at: Option<i64>,
    /// Changes when a removed account is imported again or restored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) storage_generation: Option<String>,
    /// Legacy Antigravity exit URL (may contain credentials). Never serialized to IPC, exports or
    /// websocket clients; only `modules::account::storage_value` writes it into the encrypted file.
    #[serde(default, skip_serializing)]
    pub egress_proxy_url: Option<String>,
}

impl Account {
    pub fn new(id: String, email: String, token: TokenData) -> Self {
        let now = chrono::Utc::now().timestamp();
        Self {
        last_switched_at: None,
            egress_proxy_url: None,
            id,
            email,
            name: None,
            tags: Vec::new(),
            notes: None,
            two_factor_secret: None,
            account_password: None,
            phone_number: None,
            mail_url: None,
            aux_email: None,
            pending_oauth: false,
            token,
            alternate_login: None,
            quota: None,
            disabled: false,
            disabled_reason: None,
            disabled_at: None,
            protected_models: HashSet::new(),
            quota_error: None,
            agy_quota_check: None,
            direct_quota: false,
            agy_plan_checked_at: None,
            usage_updated_at: None,
            created_at: now,
            last_used: now,
            storage_generation: Some(uuid::Uuid::new_v4().to_string()),
        }
    }

    pub(crate) fn require_saved_login(&self) -> Result<(), String> {
        if self.pending_oauth || self.token.refresh_token.trim().is_empty() {
            return Err("ANTIGRAVITY_UNIFIED_LOGIN_REQUIRED".into());
        }
        if self.token.lacks_aicode_scope() {
            return Err("ANTIGRAVITY_INSUFFICIENT_SCOPE".into());
        }
        Ok(())
    }

    // Old records may store unified credentials in the secondary slot.
    pub(crate) fn prefer_unified_login(&mut self) {
        self.select_login(true);
        if self.token.is_unified_oauth() {
            self.token.oauth_client_key = Some(crate::modules::oauth::UNIFIED_OAUTH_CLIENT_KEY.into());
        }
    }

    pub(crate) fn select_login(&mut self, unified: bool) -> bool {
        if let Some(other) = &mut self.alternate_login {
            if self.token.is_unified_oauth() != unified && other.is_unified_oauth() == unified {
                std::mem::swap(&mut self.token, other);
                return true;
            }
        }
        false
    }

    pub(crate) fn replace_login(&mut self, next: TokenData) {
        let different = self.token.is_unified_oauth() != next.is_unified_oauth();
        let previous = std::mem::replace(&mut self.token, next);
        if different && !previous.refresh_token.trim().is_empty() {
            self.alternate_login = (previous.refresh_token != self.token.refresh_token).then_some(previous);
        }
    }

    pub fn update_last_used(&mut self) {
        self.last_used = chrono::Utc::now().timestamp();
    }

    pub fn update_quota(&mut self, mut quota: QuotaData) {
        let is_known_tier = |tier: &String| {
            let tier = tier.trim();
            !tier.is_empty() && !tier.eq_ignore_ascii_case("unknown")
        };
        quota.subscription_tier = quota.subscription_tier.filter(is_known_tier).or_else(|| {
            self.quota
                .as_ref()?
                .subscription_tier
                .clone()
                .filter(is_known_tier)
        });
        self.quota = Some(quota);
    }

    /// Token 失效（invalid_grant）导致的禁用，刷新成功后可自动解除
    pub fn is_invalid_grant_disabled(&self) -> bool {
        self.disabled
            && self
                .disabled_reason
                .as_deref()
                .is_some_and(|r| r.starts_with("invalid_grant"))
    }

    /// 清除禁用状态（三个字段一起重置）
    pub fn clear_disabled(&mut self) {
        self.disabled = false;
        self.disabled_reason = None;
        self.disabled_at = None;
    }
}

/// 配额错误信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuotaErrorInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<u16>,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub validation_url: Option<String>,
    pub timestamp: i64,
}

/// 账号索引数据（accounts.json）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountIndex {
    pub version: String,
    pub accounts: Vec<AccountSummary>,
    pub current_account_id: Option<String>,
}

/// 账号摘要信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountSummary {
    pub id: String,
    pub email: String,
    pub name: Option<String>,
    pub created_at: i64,
    pub last_used: i64,
}

impl AccountIndex {
    pub fn new() -> Self {
        Self {
            version: "2.0".to_string(),
            accounts: Vec::new(),
            current_account_id: None,
        }
    }
}

impl Default for AccountIndex {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod antigravity_login_tests {
    use super::*;

    #[test]
    fn legacy_records_can_switch_and_prefer_an_existing_unified_login() {
        let token = TokenData::new("access".into(), "old".into(), 3600, None, None, None);
        let mut account = Account::new("fixture".into(), "fixture@example.test".into(), token);
        account.notes = Some("note".into());
        account.tags = vec!["work".into()];
        account.prefer_unified_login();
        account.require_saved_login().unwrap();
        account.pending_oauth = true;
        assert!(account.require_saved_login().is_err());
        account.pending_oauth = false;
        account.token.granted_scopes = Some("openid email".into());
        assert_eq!(account.require_saved_login().unwrap_err(), "ANTIGRAVITY_INSUFFICIENT_SCOPE");
        account.token.granted_scopes = None;
        assert_eq!(account.token.refresh_token, "old");

        let mut other = account.token.clone();
        other.refresh_token = "new".into();
        other.granted_scopes = Some(crate::modules::oauth::FLEXIBLE_API_SCOPE.into());
        account.alternate_login = Some(other);
        account.prefer_unified_login();
        account.prefer_unified_login();
        account.require_saved_login().unwrap();
        assert_eq!(account.token.refresh_token, "new");
        assert_eq!(account.token.oauth_client_key.as_deref(), Some("antigravity_unified"));
        assert_eq!(account.id, "fixture");
        assert_eq!(account.notes.as_deref(), Some("note"));
        assert_eq!(account.tags, ["work"]);
        assert_eq!(account.alternate_login.unwrap().refresh_token, "old");
    }
}
