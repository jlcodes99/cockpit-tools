use crate::models::codex::{CodexAccount, CodexQuota, CodexQuotaErrorInfo, CodexResetCredit};
#[path = "codex_reset_credit_history.rs"]
pub mod reset_history;
#[path = "codex_reset_credit_policy.rs"]
pub(crate) mod reset_credit_policy;
use crate::modules::{codex_account, codex_agent_identity, logger};
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION, REFERER, USER_AGENT};
use reqwest::{Method, StatusCode};
use reset_credit_policy::ResetCreditConsumeError;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;

// 使用 wham/usage 端点（Quotio 使用的）
const USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";
const SKYDIVE_USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage?source=skydive";
const PROFILE_USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/profiles/me";
const RESET_CREDITS_URL: &str = "https://chatgpt.com/backend-api/wham/rate-limit-reset-credits";
const RESET_CREDITS_CONSUME_URL: &str =
    "https://chatgpt.com/backend-api/wham/rate-limit-reset-credits/consume";
const SUBSCRIPTION_ACCOUNTS_CHECK_URL: &str =
    "https://chatgpt.com/backend-api/accounts/check/v4-2023-04-27";
const SUBSCRIPTIONS_URL: &str = "https://chatgpt.com/backend-api/subscriptions";
const COCKPIT_API_PROVIDER_ID: &str = "cockpit_api";
const LEGACY_NEW_API_PROVIDER_ID: &str = "new_api";
const COCKPIT_API_PLAN_TYPE: &str = "Cockpit Api";
const LEGACY_NEW_API_EXCLUSIVE_PLAN_TYPE: &str = "NEW_API_EXCLUSIVE";
const COCKPIT_API_BASE_URL: &str = "https://chongcodex.cn/v1";
const CODEX_DESKTOP_ORIGINATOR: &str = "Codex Desktop";
const QUOTA_UNAUTHORIZED_REFRESH_REASON: &str = "配额接口返回 401";
const CHATGPT_WEB_REFERER: &str = "https://chatgpt.com/";
const CHATGPT_WEB_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36";
const RESET_CREDITS_MOCK_JSON_ENV: &str = "CODEX_RESET_CREDITS_MOCK_JSON";
const HTTP_ERROR_BODY_DISPLAY_MAX_CHARS: usize = 4000;

fn get_header_value(headers: &HeaderMap, name: &str) -> String {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("-")
        .to_string()
}

fn extract_detail_code_from_body(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;

    if let Some(code) = value
        .get("detail")
        .and_then(|detail| detail.get("code"))
        .and_then(|code| code.as_str())
    {
        return Some(code.to_string());
    }

    if let Some(code) = value
        .get("error")
        .and_then(|error| error.get("code"))
        .and_then(|code| code.as_str())
    {
        return Some(code.to_string());
    }

    if let Some(code) = value.get("code").and_then(|code| code.as_str()) {
        return Some(code.to_string());
    }

    None
}

fn normalize_http_error_body_for_display(body: &str) -> String {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return "<empty>".to_string();
    }

    let mut compact = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
    let char_count = compact.chars().count();
    if char_count > HTTP_ERROR_BODY_DISPLAY_MAX_CHARS {
        compact = compact
            .chars()
            .take(HTTP_ERROR_BODY_DISPLAY_MAX_CHARS)
            .collect::<String>();
        compact.push_str("...(truncated)");
    }
    compact
}

fn append_http_error_diagnostics(message: &mut String, headers: &HeaderMap, body: &str) {
    message.push_str(&format!(
        " [request-id:{}] [x-request-id:{}] [cf-ray:{}] [body:{}]",
        get_header_value(headers, "request-id"),
        get_header_value(headers, "x-request-id"),
        get_header_value(headers, "cf-ray"),
        normalize_http_error_body_for_display(body)
    ));
}

fn extract_error_code_from_message(message: &str) -> Option<String> {
    let marker = "[error_code:";
    if let Some(start) = message.find(marker) {
        let code_start = start + marker.len();
        let end = message[code_start..].find(']')?;
        return Some(message[code_start..code_start + end].to_string());
    }

    let marker = "error_code=";
    let start = message.find(marker)?;
    let code_start = start + marker.len();
    let tail = &message[code_start..];
    let end = tail
        .find(|ch: char| ch == ',' || ch == ']' || ch.is_whitespace())
        .unwrap_or(tail.len());
    let code = tail[..end].trim();
    if code.is_empty() {
        None
    } else {
        Some(code.to_string())
    }
}

/// Only recognize errors emitted by local proxy preparation. Do not inspect
/// upstream HTTP bodies or quota_error.code: an upstream can return the same code.
pub(crate) fn is_local_proxy_error(message: &str) -> bool {
    let message = message.trim();
    let message = message
        .strip_prefix("Token 已过期，刷新 Token 失败: ")
        .unwrap_or(message);
    let message = message
        .strip_prefix("Token 已过期且刷新失败: ")
        .unwrap_or(message);
    let message = message
        .strip_prefix("配额接口返回 401，刷新 Token 失败: ")
        .unwrap_or(message);
    super::codex_proxy_engine_preflight::is_prerequisite_error(message)
        || matches!(
            message,
            "PROXY_RUNTIME_LIMIT"
                | "PROXY_RUNTIME_BUSY"
                | "PROXY_RUNTIME_READ_TIMEOUT"
                | "PROXY_RUNTIME_CAPACITY"
                | "PROXY_RUNTIME_FAILED"
                | "PROXY_RUNTIME_NOT_READY"
                | "PROXY_ENGINE_STOPPED"
                | "PROXY_ENGINE_STOP_FAILED"
                | "PROXY_STATUS_FAILED"
                | "PROXY_CLIENT_FAILED"
                | "PROXY_INVALID_URL"
                | "PROXY_UNSUPPORTED_PROTOCOL"
                | "PROXY_ENGINE_CONFIG_INVALID"
                | "PROXY_RESOURCE_INVALID"
                | "PROXY_UNSUPPORTED_OPTION"
                | "PROXY_RESOURCE_SELECTION_REQUIRED"
                | "PROXY_BINDING_CHANGED"
                | "PROXY_ACCOUNT_UNSUPPORTED"
                | "UNIFIED_PROXY_LOADING"
                | "UNIFIED_PROXY_TIMEOUT"
                | "UNIFIED_PROXY_STORAGE"
                | "UNIFIED_PROXY_INVALID"
        )
}

/// Returns whether persistence is needed. Local infrastructure failures leave
/// both cached quota and any genuine upstream error untouched.
pub(crate) fn write_quota_error(account: &mut CodexAccount, message: String) -> bool {
    if is_local_proxy_error(&message) {
        if account
            .quota_error
            .as_ref()
            .is_some_and(|previous| is_local_proxy_error(&previous.message))
        {
            account.quota_error = None;
            return true;
        }
        return false;
    }
    account.quota_error = Some(CodexQuotaErrorInfo {
        code: extract_error_code_from_message(&message),
        message,
        timestamp: chrono::Utc::now().timestamp(),
    });
    codex_account::observe_known_access_token_revocation(account);
    true
}

/// 使用率窗口（5小时/周）
#[derive(Debug, Clone, Serialize, Deserialize)]
struct WindowInfo {
    #[serde(rename = "used_percent")]
    used_percent: Option<f64>,
    #[serde(rename = "limit_window_seconds")]
    limit_window_seconds: Option<i64>,
    #[serde(rename = "reset_after_seconds")]
    reset_after_seconds: Option<i64>,
    #[serde(rename = "reset_at")]
    reset_at: Option<i64>,
}

/// 速率限制信息
#[derive(Debug, Clone, Serialize, Deserialize)]
struct RateLimitInfo {
    allowed: Option<bool>,
    #[serde(rename = "limit_reached")]
    limit_reached: Option<bool>,
    #[serde(rename = "primary_window")]
    primary_window: Option<WindowInfo>,
    #[serde(rename = "secondary_window")]
    secondary_window: Option<WindowInfo>,
}

/// 使用率响应
#[derive(Debug, Clone, Serialize, Deserialize)]
struct UsageResponse {
    #[serde(rename = "plan_type")]
    plan_type: Option<String>,
    #[serde(rename = "rate_limit")]
    rate_limit: Option<RateLimitInfo>,
    #[serde(rename = "code_review_rate_limit")]
    code_review_rate_limit: Option<RateLimitInfo>,
    #[serde(rename = "rate_limit_reset_credits")]
    rate_limit_reset_credits: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CodexResetCreditsSnapshot {
    pub(crate) available_count: Option<i64>,
    pub(crate) credits: Vec<CodexResetCredit>,
    pub(crate) next_expires_at: Option<i64>,
    // Never select using the lenient display parser: malformed timestamps and
    // scalar IDs must not become spendable non-expiring cards.
    #[serde(skip)]
    pub(crate) selection: Result<Vec<reset_credit_policy::ResetCreditCandidate>, ()>,
}

fn normalize_remaining_percentage(window: &WindowInfo) -> Result<i32, String> {
    let used = window
        .used_percent
        .ok_or_else(|| "配额窗口缺少 used_percent".to_string())?;
    if !used.is_finite() || !(0.0..=100.0).contains(&used) {
        return Err(format!("配额窗口 used_percent 超出范围: {}", used));
    }
    // Keep a positive fractional allowance usable. Integer reserve thresholds
    // retain their exact boundary under ceil; raw_data keeps full precision.
    Ok((100.0 - used).ceil() as i32)
}

fn normalize_window_minutes(window: &WindowInfo) -> Option<i64> {
    let seconds = window.limit_window_seconds?;
    if seconds <= 0 {
        return None;
    }
    Some((seconds + 59) / 60)
}

fn normalize_reset_time(window: &WindowInfo) -> Option<i64> {
    if let Some(reset_at) = window.reset_at {
        return Some(reset_at);
    }

    let reset_after_seconds = window.reset_after_seconds?;
    if reset_after_seconds < 0 {
        return None;
    }

    Some(chrono::Utc::now().timestamp() + reset_after_seconds)
}

/// 配额查询结果（包含 plan_type）
pub struct FetchQuotaResult {
    pub quota: CodexQuota,
    pub plan_type: Option<String>,
}

#[derive(Debug, Clone)]
struct SubscriptionStatusSnapshot {
    account_id: Option<String>,
    plan_type: Option<String>,
    subscription_active_until: Option<String>,
}

impl SubscriptionStatusSnapshot {
    fn is_free_without_active_subscription(&self) -> bool {
        self.plan_type
            .as_deref()
            .is_some_and(|plan| plan.eq_ignore_ascii_case("free"))
            && subscription_missing_or_expired(self.subscription_active_until.as_deref())
    }
}

pub(super) fn has_confirmed_free_subscription(account: &CodexAccount) -> bool {
    account.subscription_query_last_success_at.is_some()
        && account.subscription_active_until.is_none()
        && account
            .plan_type
            .as_deref()
            .is_some_and(|plan| plan.eq_ignore_ascii_case("free"))
}

#[derive(Debug, Clone)]
pub(crate) struct AccountCheckRecord {
    pub(crate) key: Option<String>,
    pub(crate) node: serde_json::Value,
}

fn now_timestamp() -> i64 {
    chrono::Utc::now().timestamp()
}

fn parse_reset_credit_timestamp_value(value: Option<&serde_json::Value>) -> Option<i64> {
    match value? {
        serde_json::Value::Number(number) => {
            let mut timestamp = number
                .as_i64()
                .or_else(|| number.as_u64().and_then(|raw| i64::try_from(raw).ok()))?;
            if timestamp > 1_000_000_000_000 {
                timestamp /= 1000;
            }
            Some(timestamp)
        }
        serde_json::Value::String(text) => parse_subscription_timestamp(text),
        _ => None,
    }
}

fn extract_reset_credit_timestamp(
    record: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
) -> Option<i64> {
    for key in keys {
        if let Some(timestamp) = parse_reset_credit_timestamp_value(record.get(*key)) {
            return Some(timestamp);
        }
    }
    None
}

fn extract_reset_credit_string(
    record: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
) -> Option<String> {
    for key in keys {
        if let Some(value) = normalize_optional_json_scalar(record.get(*key)) {
            return Some(value);
        }
    }
    None
}

fn normalize_reset_credit_status(status: Option<&str>, expires_at: Option<i64>) -> Option<String> {
    let normalized = status.and_then(|value| normalize_optional_ref(Some(value)));
    if let Some(value) = normalized {
        return Some(value.to_ascii_lowercase());
    }

    if expires_at.is_some_and(|timestamp| timestamp <= now_timestamp()) {
        return Some("expired".to_string());
    }

    None
}

fn is_available_reset_credit(credit: &CodexResetCredit) -> bool {
    credit.has_available_status()
        && credit
            .expires_at
            .is_none_or(|timestamp| timestamp > now_timestamp())
}

fn parse_reset_credit_record(value: &serde_json::Value) -> Option<CodexResetCredit> {
    let record = value.as_object()?;
    let raw_status = extract_reset_credit_string(record, &["status", "state"]);
    let expires_at =
        extract_reset_credit_timestamp(record, &["expires_at", "expire_at", "expiresAt"]);
    let status = normalize_reset_credit_status(raw_status.as_deref(), expires_at);

    Some(CodexResetCredit {
        id: extract_reset_credit_string(record, &["id", "credit_id", "creditId"]),
        status,
        reset_type: extract_reset_credit_string(record, &["type", "reset_type", "resetType"]),
        granted_at: extract_reset_credit_timestamp(
            record,
            &["granted_at", "created_at", "grantedAt"],
        ),
        expires_at,
        redeemed_at: extract_reset_credit_timestamp(
            record,
            &[
                "redeemed_at",
                "used_at",
                "consumed_at",
                "redeemedAt",
                "usedAt",
                "consumedAt",
            ],
        ),
        raw_status,
    })
}

fn reset_credit_fields(payload: &serde_json::Value) -> (Option<i64>, Vec<CodexResetCredit>, Option<i64>) {
    let records = payload
        .get("credits")
        .or_else(|| payload.get("data").and_then(|data| data.get("credits")))
        .and_then(|value| value.as_array());
    let credits = records
        .map(|items| {
            items
                .iter()
                .filter_map(parse_reset_credit_record)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let available_count = payload
        .get("available_count")
        .or_else(|| payload.get("availableCount"))
        .or_else(|| {
            payload.get("data").and_then(|data| {
                data.get("available_count")
                    .or_else(|| data.get("availableCount"))
            })
        })
        .and_then(|value| {
            value
                .as_i64()
                .or_else(|| value.as_u64().and_then(|raw| i64::try_from(raw).ok()))
        })
        .or_else(|| records.map(|_| credits.iter().filter(|c| is_available_reset_credit(c)).count() as i64));

    let next_expires_at = credits
        .iter()
        .filter(|credit| is_available_reset_credit(credit))
        .filter_map(|credit| credit.expires_at)
        .min()
        .or_else(|| {
            [Some(payload), payload.get("data")].into_iter().flatten()
                .filter_map(serde_json::Value::as_object)
                .find_map(|record| extract_reset_credit_timestamp(record, &["next_expires_at", "nextExpiresAt"]))
        });
    (available_count, credits, next_expires_at)
}

fn parse_reset_credits_snapshot(payload: serde_json::Value) -> CodexResetCreditsSnapshot {
    let (available_count, credits, next_expires_at) = reset_credit_fields(&payload);
    CodexResetCreditsSnapshot {
        available_count,
        credits,
        next_expires_at,
        selection: reset_credit_policy::parse_candidates(&payload),
    }
}

fn mock_reset_credits_payload() -> Option<serde_json::Value> {
    if !cfg!(debug_assertions) {
        return None;
    }

    if let Ok(raw) = std::env::var(RESET_CREDITS_MOCK_JSON_ENV) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            match serde_json::from_str(trimmed) {
                Ok(payload) => return Some(payload),
                Err(error) => {
                    logger::log_warn(&format!("Codex reset credit mock JSON 解析失败: {}", error))
                }
            }
        }
    }

    None
}

fn current_chatgpt_timezone_offset_min() -> i32 {
    -(chrono::Local::now().offset().local_minus_utc() / 60)
}

fn normalize_optional_ref(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn normalize_optional_json_scalar(value: Option<&serde_json::Value>) -> Option<String> {
    match value? {
        serde_json::Value::String(text) => normalize_optional_ref(Some(text)),
        serde_json::Value::Number(number) => Some(number.to_string()),
        serde_json::Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

pub(crate) fn parse_subscription_timestamp(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    if trimmed.chars().all(|ch| ch.is_ascii_digit()) {
        let mut timestamp = trimmed.parse::<i64>().ok()?;
        if timestamp >= 1_000_000_000_000 {
            timestamp /= 1000;
        }
        return Some(timestamp);
    }

    chrono::DateTime::parse_from_rfc3339(trimmed)
        .ok()
        .map(|parsed| parsed.timestamp())
}

fn subscription_missing_or_expired(raw: Option<&str>) -> bool {
    let Some(raw) = raw else {
        return true;
    };
    let Some(timestamp) = parse_subscription_timestamp(raw) else {
        return true;
    };
    timestamp <= now_timestamp()
}

fn extract_account_record_field(
    record: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
) -> Option<String> {
    for key in keys {
        if let Some(value) = normalize_optional_json_scalar(record.get(*key)) {
            return Some(value);
        }
    }
    None
}

pub(crate) fn collect_subscription_account_records(
    payload: &serde_json::Value,
) -> Vec<AccountCheckRecord> {
    let mut records = Vec::new();

    if let Some(accounts_value) = payload.get("accounts") {
        if let Some(array) = accounts_value.as_array() {
            for item in array {
                if item.is_object() {
                    records.push(AccountCheckRecord {
                        key: None,
                        node: item.clone(),
                    });
                }
            }
        } else if let Some(object) = accounts_value.as_object() {
            for (key, value) in object {
                if value.is_object() {
                    records.push(AccountCheckRecord {
                        key: Some(key.clone()),
                        node: value.clone(),
                    });
                }
            }
        }
    }

    if records.is_empty() {
        if let Some(array) = payload.as_array() {
            for item in array {
                if item.is_object() {
                    records.push(AccountCheckRecord {
                        key: None,
                        node: item.clone(),
                    });
                }
            }
        }
    }

    records
}

pub(crate) fn account_check_record_parts(
    item: &AccountCheckRecord,
) -> Option<(
    &serde_json::Map<String, serde_json::Value>,
    Option<&serde_json::Map<String, serde_json::Value>>,
)> {
    let record = item.node.as_object()?;
    let account_record = record
        .get("account")
        .and_then(|value| value.as_object())
        .unwrap_or(record);
    let entitlement = record
        .get("entitlement")
        .and_then(|value| value.as_object());
    Some((account_record, entitlement))
}

pub(crate) fn account_check_record_plan_type(item: &AccountCheckRecord) -> Option<String> {
    let (account_record, entitlement) = account_check_record_parts(item)?;
    entitlement
        .and_then(|value| extract_account_record_field(value, &["subscription_plan"]))
        .or_else(|| extract_account_record_field(account_record, &["plan_type", "planType"]))
}

pub(crate) fn account_check_record_is_default(item: &AccountCheckRecord) -> bool {
    account_check_record_parts(item)
        .and_then(|(account_record, _)| account_record.get("is_default"))
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

fn account_check_workspace_id(
    item: &AccountCheckRecord,
    expected_account_id: Option<&str>,
) -> Option<String> {
    let (record, _) = account_check_record_parts(item)?;
    extract_account_record_field(record, &["account_id", "id", "chatgpt_account_id", "workspace_id"])
        .or_else(|| {
            // The map can be keyed by organization as well as workspace. Use
            // its key as a workspace ID only when it matches the known ID.
            expected_account_id
                .filter(|expected| item.key.as_deref().map(str::trim) == Some(*expected))
                .map(str::to_owned)
        })
}

fn parse_account_check_snapshot(
    payload: &serde_json::Value,
    account: &CodexAccount,
) -> Result<SubscriptionStatusSnapshot, String> {
    let records = collect_subscription_account_records(payload);
    if records.is_empty() {
        return Err("accounts/check 返回里没有可用账号".to_string());
    }

    let preferred_organization_id = normalize_optional_ref(account.organization_id.as_deref())
        .or_else(|| {
            codex_account::extract_chatgpt_organization_id_from_access_token(
                &account.tokens.access_token,
            )
        });
    let preferred_account_id =
        normalize_optional_ref(account.account_id.as_deref()).or_else(|| {
            codex_account::extract_chatgpt_account_id_from_access_token(
                &account.tokens.access_token,
            )
        });

    let organization_matches = |item: &AccountCheckRecord| {
        preferred_organization_id.as_deref().is_some_and(|preferred| {
            normalize_optional_ref(item.key.as_deref()).as_deref() == Some(preferred)
        })
    };
    let selected = records
        .iter()
        .find(|item| organization_matches(item))
        .or_else(|| {
            let preferred = preferred_account_id.as_deref()?;
            records.iter().find(|item| {
                account_check_workspace_id(item, Some(preferred)).as_deref() == Some(preferred)
            })
        })
        .or_else(|| {
            records
                .iter()
                .find(|item| account_check_record_is_default(item))
        })
        .or_else(|| {
            records.iter().find(|item| {
                account_check_record_plan_type(item)
                    .is_some_and(|plan_type| !plan_type.eq_ignore_ascii_case("free"))
            })
        })
        .or_else(|| records.first())
        .ok_or_else(|| "accounts/check 返回里没有可用账号".to_string())?;

    let (account_record, entitlement) = account_check_record_parts(selected)
        .ok_or_else(|| "accounts/check 账号记录格式不正确".to_string())?;
    let account_id = account_check_workspace_id(selected, preferred_account_id.as_deref());
    if preferred_account_id.is_some()
        && account_id != preferred_account_id
        && !organization_matches(selected)
    {
        // The default record can belong to a different workspace. Use the
        // existing account-specific subscription query for the known workspace.
        return Ok(SubscriptionStatusSnapshot {
            account_id: preferred_account_id,
            plan_type: None,
            subscription_active_until: None,
        });
    }
    let subscription_active_until = entitlement
        .and_then(|value| extract_subscription_expiry(value, &["expires_at"]))
        .or_else(|| extract_subscription_expiry(account_record, &["expires_at"]));
    let account_plan = extract_account_record_field(account_record, &["plan_type", "planType"]);
    let entitlement_plan =
        entitlement.and_then(|value| extract_account_record_field(value, &["subscription_plan"]));
    let expired_entitlement = subscription_active_until.as_deref()
        .and_then(parse_subscription_timestamp)
        .is_some_and(|expiry| expiry <= now_timestamp());
    let plan_type = if expired_entitlement
        && account_plan.as_deref().is_some_and(|plan| plan.eq_ignore_ascii_case("free"))
    {
        account_plan
    } else {
        entitlement_plan.or(account_plan)
    };

    Ok(SubscriptionStatusSnapshot {
        account_id,
        plan_type,
        subscription_active_until,
    })
}

fn extract_subscription_expiry(
    record: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
) -> Option<String> {
    keys.iter()
        .filter_map(|key| normalize_optional_json_scalar(record.get(*key)))
        .find(|value| parse_subscription_timestamp(value).is_some())
}

fn parse_subscription_snapshot(
    payload: &serde_json::Value,
    fallback_account_id: &str,
) -> SubscriptionStatusSnapshot {
    let record = payload.as_object();
    SubscriptionStatusSnapshot {
        account_id: normalize_optional_ref(Some(fallback_account_id)),
        plan_type: record.and_then(|record| {
            extract_account_record_field(record, &["subscription_plan", "plan_type"])
        }),
        subscription_active_until: record.and_then(|record| {
            extract_subscription_expiry(record, &["active_until", "expires_at"])
        }),
    }
}

fn build_subscription_headers(
    account: &CodexAccount,
    target_path: &str,
    chatgpt_account_id: Option<&str>,
) -> Result<HeaderMap, String> {
    let mut headers = HeaderMap::new();
    headers.insert(
        AUTHORIZATION,
        HeaderValue::from_str(&format!("Bearer {}", account.tokens.access_token))
            .map_err(|e| format!("构建 Authorization 头失败: {}", e))?,
    );
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    headers.insert(REFERER, HeaderValue::from_static(CHATGPT_WEB_REFERER));
    headers.insert(USER_AGENT, HeaderValue::from_static(CHATGPT_WEB_USER_AGENT));
    headers.insert(
        "x-openai-target-path",
        HeaderValue::from_str(target_path)
            .map_err(|e| format!("构建 x-openai-target-path 头失败: {}", e))?,
    );
    headers.insert(
        "x-openai-target-route",
        HeaderValue::from_str(target_path)
            .map_err(|e| format!("构建 x-openai-target-route 头失败: {}", e))?,
    );

    if let Some(account_id) = normalize_optional_ref(chatgpt_account_id) {
        headers.insert(
            "ChatGPT-Account-Id",
            HeaderValue::from_str(&account_id)
                .map_err(|e| format!("构建 ChatGPT-Account-Id 头失败: {}", e))?,
        );
    }

    Ok(headers)
}

async fn fetch_subscription_account_check(
    account: &CodexAccount,
) -> Result<SubscriptionStatusSnapshot, String> {
    let builder = reqwest::Client::builder().timeout(std::time::Duration::from_secs(20));
    let client = crate::modules::codex_proxy_runtime::client_builder(account, builder)
        .await?
        .build()
        .map_err(|_| "PROXY_CLIENT_FAILED")?;
    let headers =
        build_subscription_headers(account, "/backend-api/accounts/check/v4-2023-04-27", None)?;
    let timezone_offset_min = current_chatgpt_timezone_offset_min();

    let response = client
        .get(SUBSCRIPTION_ACCOUNTS_CHECK_URL)
        .query(&[("timezone_offset_min", timezone_offset_min)])
        .headers(headers)
        .send()
        .await
        .map_err(|e| format!("请求订阅账号信息失败: {}", e))?;
    let status = response.status();
    let headers = response.headers().clone();
    let body = response
        .text()
        .await
        .map_err(|e| format!("读取订阅账号信息响应失败: {}", e))?;
    let body_len = body.len();

    logger::log_info(&format!(
        "Codex 订阅账号信息响应: url={}, status={}, request-id={}, x-request-id={}, cf-ray={}, body_len={}",
        SUBSCRIPTION_ACCOUNTS_CHECK_URL,
        status,
        get_header_value(&headers, "request-id"),
        get_header_value(&headers, "x-request-id"),
        get_header_value(&headers, "cf-ray"),
        body_len
    ));

    if !status.is_success() {
        let detail_code = extract_detail_code_from_body(&body);
        let mut error_message = format!("订阅账号信息接口返回错误 {}", status);
        if let Some(code) = detail_code {
            error_message.push_str(&format!(" [error_code:{}]", code));
        }
        error_message.push_str(&format!(" [body_len:{}]", body_len));
        append_http_error_diagnostics(&mut error_message, &headers, &body);
        return Err(error_message);
    }

    let payload: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("订阅账号信息 JSON 解析失败: {}", e))?;
    parse_account_check_snapshot(&payload, account)
}

async fn fetch_subscriptions_snapshot(
    account: &CodexAccount,
    account_id: &str,
) -> Result<SubscriptionStatusSnapshot, String> {
    let builder = reqwest::Client::builder().timeout(std::time::Duration::from_secs(20));
    let client = crate::modules::codex_proxy_runtime::client_builder(account, builder)
        .await?
        .build()
        .map_err(|_| "PROXY_CLIENT_FAILED")?;
    let headers = build_subscription_headers(account, "/backend-api/subscriptions", None)?;

    let response = client
        .get(SUBSCRIPTIONS_URL)
        .query(&[("account_id", account_id)])
        .headers(headers)
        .send()
        .await
        .map_err(|e| format!("请求订阅信息失败: {}", e))?;
    let status = response.status();
    let headers = response.headers().clone();
    let body = response
        .text()
        .await
        .map_err(|e| format!("读取订阅信息响应失败: {}", e))?;
    let body_len = body.len();

    logger::log_info(&format!(
        "Codex 订阅信息响应: url={}, status={}, request-id={}, x-request-id={}, cf-ray={}, body_len={}",
        SUBSCRIPTIONS_URL,
        status,
        get_header_value(&headers, "request-id"),
        get_header_value(&headers, "x-request-id"),
        get_header_value(&headers, "cf-ray"),
        body_len
    ));

    if !status.is_success() {
        let detail_code = extract_detail_code_from_body(&body);
        let mut error_message = format!("订阅信息接口返回错误 {}", status);
        if let Some(code) = detail_code {
            error_message.push_str(&format!(" [error_code:{}]", code));
        }
        error_message.push_str(&format!(" [body_len:{}]", body_len));
        append_http_error_diagnostics(&mut error_message, &headers, &body);
        return Err(error_message);
    }

    let payload: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("订阅信息 JSON 解析失败: {}", e))?;
    Ok(parse_subscription_snapshot(&payload, account_id))
}

async fn fetch_subscription_status_snapshot(
    account: &CodexAccount,
) -> Result<SubscriptionStatusSnapshot, String> {
    let snapshot = fetch_subscription_account_check(account).await?;
    resolve_subscription_status_snapshot(account, snapshot, async |account_id| {
        fetch_subscriptions_snapshot(account, account_id).await
    })
    .await
}

async fn resolve_subscription_status_snapshot(
    account: &CodexAccount,
    mut snapshot: SubscriptionStatusSnapshot,
    fetch_subscriptions: impl AsyncFnOnce(&str) -> Result<SubscriptionStatusSnapshot, String>,
) -> Result<SubscriptionStatusSnapshot, String> {
    // The account check can confirm a downgrade to Free while the paid
    // subscriptions endpoint no longer accepts the same access token.
    if snapshot.is_free_without_active_subscription() {
        return Ok(snapshot);
    }

    // A future entitlement date can differ from the end of the paid
    // subscription. Prefer the workspace's subscription record when available.
    let has_active_entitlement =
        !subscription_missing_or_expired(snapshot.subscription_active_until.as_deref());
    let account_id = snapshot
        .account_id
        .clone()
        .or_else(|| normalize_optional_ref(account.account_id.as_deref()))
        .or_else(|| {
            codex_account::extract_chatgpt_account_id_from_access_token(
                &account.tokens.access_token,
            )
        });
    let Some(account_id) = account_id else {
        return if has_active_entitlement {
            Ok(snapshot)
        } else {
            Err("未获取到 account_id，无法请求 subscriptions".to_string())
        };
    };

    let subscriptions = match fetch_subscriptions(&account_id).await {
        Ok(subscriptions) => subscriptions,
        Err(error) if codex_account::is_terminal_subscription_auth_error(&error) => return Err(error),
        Err(_) if has_active_entitlement => {
            logger::log_warn("Codex 订阅明细查询失败，使用本次账号检查的有效期");
            return Ok(snapshot);
        }
        Err(error) => return Err(error),
    };
    snapshot.account_id = Some(account_id);
    if !has_active_entitlement {
        snapshot.plan_type = subscriptions.plan_type.or(snapshot.plan_type);
    }
    // A renewal can already be active while subscriptions still returns the
    // previous billing period. Only a current detail may replace live access.
    if !has_active_entitlement
        || !subscription_missing_or_expired(subscriptions.subscription_active_until.as_deref())
    {
        snapshot.subscription_active_until = subscriptions
            .subscription_active_until
            .or(snapshot.subscription_active_until);
    }
    Ok(snapshot)
}

fn apply_subscription_query_error(account: &mut CodexAccount, error: &str) {
    account.subscription_query_last_error = Some(error.to_string());
    codex_account::observe_subscription_auth_error(account, error);
}

async fn refresh_subscription_state(account: &mut CodexAccount) -> Result<(), String> {
    account.subscription_query_last_attempt_at = Some(now_timestamp());
    account.subscription_query_next_retry_at = None;
    let snapshot = match fetch_subscription_status_snapshot(account).await {
        Ok(snapshot) => snapshot,
        Err(error) => {
            apply_subscription_query_error(account, &error);
            return Err(error);
        }
    };

    apply_subscription_snapshot(account, snapshot);
    Ok(())
}

// Subscription and token metadata can describe a Team workspace without
// distinguishing its Business billing mode. Only retain a matching usage
// reading for this identity. A new usage response can always replace it.
pub(super) fn keep_business_usage_plan(
    account: &CodexAccount,
    workspace: Option<&str>,
    incoming: Option<&str>,
) -> bool {
    let Some(plan @ ("business" | "self_serve_business_usage_based")) = account.plan_type.as_deref()
    else {
        return false;
    };
    let Some(usage) = account.quota.as_ref().and_then(|q| q.raw_data.as_ref()) else {
        return false;
    };
    incoming.is_some_and(|p| p.eq_ignore_ascii_case("team"))
        && account.quota_error.is_none()
        && workspace.is_some_and(|id| !id.trim().is_empty())
        && workspace == account.account_id.as_deref()
        && usage["plan_type"] == plan
        && usage.get("account_id").is_none_or(|id| id.as_str() == workspace)
        && usage.get("user_id").is_none_or(|id| id.as_str().is_some() && id.as_str() == account.user_id.as_deref())
}

fn apply_subscription_snapshot(account: &mut CodexAccount, snapshot: SubscriptionStatusSnapshot) {
    let is_free = snapshot.is_free_without_active_subscription();
    let keep_business = keep_business_usage_plan(
        account,
        snapshot.account_id.as_deref(),
        snapshot.plan_type.as_deref(),
    );
    if snapshot.account_id.is_some() {
        account.account_id = snapshot.account_id;
    }
    if snapshot.plan_type.is_some() && !keep_business {
        account.plan_type = snapshot.plan_type;
    }
    if is_free || snapshot
        .subscription_active_until
        .as_deref()
        .and_then(parse_subscription_timestamp)
        .is_some()
    {
        account.subscription_active_until = if is_free {
            None
        } else {
            snapshot.subscription_active_until
        };
        account.subscription_query_last_success_at = Some(now_timestamp());
        account.subscription_query_last_error = None;
    } else {
        account.subscription_query_last_error = Some("订阅接口未返回有效订阅时间".into());
    }
}

async fn refresh_account_tokens(account: &mut CodexAccount, reason: &str) -> Result<(), String> {
    logger::log_info(&format!(
        "Codex 账号 {} 触发强制 Token 刷新: {}",
        account.email, reason
    ));

    let refreshed = codex_account::force_refresh_managed_account(&account.id, reason)
        .await
        .map_err(|e| format!("{}，刷新 Token 失败: {}", reason, e))?;
    *account = refreshed;
    Ok(())
}

async fn refresh_account_tokens_after_observed(
    account: &mut CodexAccount,
    observed_generation: u64,
    reason: &str,
) -> Result<(), String> {
    logger::log_info(&format!(
        "Codex 账号 {} 触发强制 Token 刷新: {} (observed_generation={})",
        account.email, reason, observed_generation
    ));

    let refreshed = codex_account::force_refresh_managed_account_after_observed(
        &account.id,
        observed_generation,
        reason,
    )
    .await
    .map_err(|e| format!("{}，刷新 Token 失败: {}", reason, e))?;
    *account = refreshed;
    Ok(())
}

/// 查询单个账号的配额
pub async fn fetch_quota(account: &CodexAccount) -> Result<FetchQuotaResult, String> {
    fetch_quota_at(account, USAGE_URL, false).await
}

async fn fetch_quota_at(
    account: &CodexAccount,
    usage_url: &str,
    import_preview: bool,
) -> Result<FetchQuotaResult, String> {
    use crate::modules::codex_device_restrictions as restrictions;
    let observation_started = restrictions::now();
    let account_id = account.account_id.clone().or_else(|| {
        codex_account::extract_chatgpt_account_id_from_access_token(&account.tokens.access_token)
    });

    logger::log_info(&format!(
        "Codex 配额请求: {} (account_id: {:?})",
        usage_url, account_id
    ));
    crate::modules::codex_auth_diagnostic::log_event(
        "quota_request_start",
        serde_json::json!({
            "account_id": account.id,
            "email": account.email,
            "account_id_claim": account.account_id,
            "token_generation": account.token_generation,
            "tokens": crate::modules::codex_auth_diagnostic::tokens_summary(&account.tokens),
        }),
    );

    let response = send_codex_api_request_with_agent_auth_base_url(
        account,
        Method::GET,
        usage_url,
        None,
        codex_agent_identity::AGENT_IDENTITY_AUTH_API_BASE_URL,
        import_preview,
    )
    .await?;
    let status = response.status;
    let headers = response.headers;
    let body = response.body;

    let request_id = get_header_value(&headers, "request-id");
    let x_request_id = get_header_value(&headers, "x-request-id");
    let cf_ray = get_header_value(&headers, "cf-ray");
    let body_len = body.len();

    logger::log_info(&format!(
        "Codex 配额响应元信息: url={}, status={}, request-id={}, x-request-id={}, cf-ray={}, body_len={}",
        usage_url, status, request_id, x_request_id, cf_ray, body_len
    ));

    if !status.is_success() {
        if restrictions::explicit_message(&body) {
            restrictions::observe_account(account, restrictions::QUOTA, "usage_response", observation_started, true).await;
            return Err(restrictions::paused_message());
        }
        let detail_code = extract_detail_code_from_body(&body);

        crate::modules::codex_auth_diagnostic::log_event(
            "quota_request_failed",
            serde_json::json!({
                "account_id": account.id,
                "email": account.email,
                "status": status.as_u16(),
                "detail_code": detail_code.clone(),
                "request_id": request_id.clone(),
                "x_request_id": x_request_id.clone(),
                "cf_ray": cf_ray.clone(),
                "body_length": body_len,
                "token_generation": account.token_generation,
                "tokens": crate::modules::codex_auth_diagnostic::tokens_summary(&account.tokens),
            }),
        );

        logger::log_error(&format!(
            "Codex 配额接口返回非成功状态: url={}, status={}, request-id={}, x-request-id={}, cf-ray={}, detail_code={:?}, body_len={}, body={}",
            usage_url,
            status,
            request_id,
            x_request_id,
            cf_ray,
            detail_code,
            body_len,
            normalize_http_error_body_for_display(&body)
        ));

        let mut error_message = format!("API 返回错误 {}", status);
        if let Some(code) = detail_code {
            error_message.push_str(&format!(" [error_code:{}]", code));
        }
        error_message.push_str(&format!(" [body_len:{}]", body_len));
        if let Some(value) = headers.get("retry-after").and_then(|v| v.to_str().ok()) {
            let seconds = value.parse::<u64>().ok().or_else(|| chrono::DateTime::parse_from_rfc2822(value).ok()
                .map(|at| at.timestamp().saturating_sub(chrono::Utc::now().timestamp()).max(0) as u64));
            if let Some(seconds) = seconds {
                error_message.push_str(&format!(" [retry_after_seconds:{}]", seconds));
            }
        }
        append_http_error_diagnostics(&mut error_message, &headers, &body);
        return Err(error_message);
    }

    // 解析响应
    validate_usage_identity(account, &body)?;
    let usage: UsageResponse =
        serde_json::from_str(&body).map_err(|e| format!("解析 JSON 失败: {}", e))?;

    let mut quota = parse_quota_from_usage(&usage, &body)?;
    if usage_url == USAGE_URL && !import_preview {
        if let Some(raw) = quota.raw_data.as_mut().and_then(serde_json::Value::as_object_mut) {
            raw.remove("cockpit_skydive");
            let workspace = skydive_workspace(account_id.as_deref(), &account.email, raw);
            if let Some(usage) = fetch_skydive_usage(account, workspace).await {
                raw.insert("cockpit_skydive".into(), json!({
                    "checked_at": chrono::Utc::now().timestamp(),
                    "usage": usage,
                }));
            }
        }
    }
    let plan_type = usage.plan_type.clone();

    restrictions::observe_account(account, restrictions::QUOTA, "usage_response", observation_started, false).await;
    Ok(FetchQuotaResult { quota, plan_type })
}

// Imported OAuth sessions can lack a workspace claim. A successful first-party
// usage response for this same email can supply it for this request only.
fn skydive_workspace<'a>(
    stored: Option<&'a str>,
    email: &str,
    usage: &'a serde_json::Map<String, serde_json::Value>,
) -> Option<&'a str> {
    stored.map(str::trim).filter(|id| !id.is_empty()).or_else(|| {
        if email.trim().is_empty() || !usage.get("email")?.as_str()?.eq_ignore_ascii_case(email) {
            return None;
        }
        usage.get("account_id")?.as_str().map(str::trim).filter(|id| !id.is_empty())
    })
}

// Only the source-specific usage response describes the Skydive quota.
async fn fetch_skydive_usage(
    account: &CodexAccount,
    account_id: Option<&str>,
) -> Option<serde_json::Value> {
    let account_id = account_id?;
    if account.is_agent_identity_auth()
        || account.is_api_key_auth()
        || account.is_web_session_auth()
    {
        return None;
    }
    let timeout = std::time::Duration::from_secs(8);
    let builder = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none());
    let client = tokio::time::timeout(
        timeout,
        crate::modules::codex_proxy_runtime::client_builder(account, builder),
    )
    .await
    .ok()?
    .ok()?
    .build()
    .ok()?;
    tokio::time::timeout(timeout, request_skydive_usage(&client, account, account_id))
        .await
        .ok()?
}

async fn request_skydive_usage(
    client: &reqwest::Client,
    account: &CodexAccount,
    account_id: &str,
) -> Option<serde_json::Value> {
    let response: serde_json::Value = client
        .get(SKYDIVE_USAGE_URL)
        .headers(build_codex_api_headers(account, Some(account_id)).ok()?)
        .header("OAI-App-Brand", "chatgpt")
        .header("x-openai-codex-pricing-chooser", "1")
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .await
        .ok()?;
    parse_skydive_usage(&response, account_id, &account.email)
}

fn parse_skydive_usage(
    response: &serde_json::Value,
    account_id: &str,
    email: &str,
) -> Option<serde_json::Value> {
    if response.get("account_id")?.as_str()? != account_id
        || !response.get("email")?.as_str()?.eq_ignore_ascii_case(email)
    {
        return None;
    }
    let limit = response.get("rate_limit")?;
    let windows = ["primary_window", "secondary_window"]
        .into_iter()
        .filter_map(|key| {
            let window = limit.get(key)?;
            let used = window.get("used_percent")?.as_f64()?;
            if !used.is_finite() || !(0.0..=100.0).contains(&used) {
                return None;
            }
            Some((window, used))
        });
    // A trial is its own weekly allowance. For shared plans, show the most
    // restrictive of the two usage windows and its associated reset time.
    let (window, used) = windows.max_by(|(left, left_used), (right, right_used)| {
        let trial = |value: &serde_json::Value| {
            value.get("is_trial").and_then(serde_json::Value::as_bool) == Some(true)
        };
        trial(left)
            .cmp(&trial(right))
            .then_with(|| left_used.total_cmp(right_used))
    })?;
    let reset_at = window.get("reset_at").and_then(serde_json::Value::as_i64);
    Some(json!({
        "remaining_percent": 100.0 - used,
        "is_trial": window.get("is_trial").and_then(serde_json::Value::as_bool) == Some(true),
        "reset_at": reset_at,
        "will_reset": window.get("will_reset").and_then(serde_json::Value::as_bool),
        "allowed": limit.get("allowed").and_then(serde_json::Value::as_bool),
        "limit_reached": limit.get("limit_reached").and_then(serde_json::Value::as_bool),
    }))
}

#[cfg(test)]
mod skydive_usage_tests {
    use super::*;

    #[test]
    fn an_import_without_a_workspace_uses_only_matching_official_usage() {
        let data = json!({"account_id":"workspace-a", "email":"A@example.test"});
        let usage = data.as_object().unwrap();
        assert_eq!(skydive_workspace(None, "a@example.test", usage), Some("workspace-a"));
        assert_eq!(skydive_workspace(None, "other@example.test", usage), None);
        assert_eq!(skydive_workspace(Some("workspace-b"), "a@example.test", usage), Some("workspace-b"));
        assert_eq!(skydive_workspace(None, "a@example.test", &serde_json::Map::new()), None);
    }

    #[test]
    fn trial_usage_is_independent_of_shared_limits_and_validated() {
        let mut response = json!({
            "account_id": "account-a",
            "email": "a@example.com",
            "rate_limit": {
                "allowed": true,
                "limit_reached": false,
                "primary_window": {"used_percent": 25, "is_trial": true, "reset_at": 2000000000, "will_reset": true},
                "secondary_window": {"used_percent": 99},
            }
        });
        let parse =
            |value: &serde_json::Value| parse_skydive_usage(value, "account-a", "a@example.com");
        let usage = parse(&response).unwrap();
        assert_eq!(usage["remaining_percent"].as_f64(), Some(75.0));
        assert_eq!(usage["is_trial"], true);
        assert_eq!(usage["reset_at"], 2000000000);
        response["rate_limit"]["primary_window"]["used_percent"] = json!(100);
        assert_eq!(
            parse(&response).unwrap()["remaining_percent"].as_f64(),
            Some(0.0)
        );
        response["rate_limit"]["primary_window"]["used_percent"] = json!(0);
        assert_eq!(
            parse(&response).unwrap()["remaining_percent"].as_f64(),
            Some(100.0)
        );
        response["email"] = json!("b@example.com");
        assert!(parse(&response).is_none());
        response["email"] = json!("a@example.com");
        response["account_id"] = json!("account-b");
        assert!(parse(&response).is_none());
    }

    #[test]
    fn shared_usage_selects_the_most_restrictive_window() {
        let mut response = json!({
            "account_id": "account-a",
            "email": "a@example.com",
            "rate_limit": {
                "primary_window": {"used_percent": 10, "reset_at": 2000000000},
                "secondary_window": {"used_percent": 75, "reset_at": 2000000100},
            }
        });
        let parse =
            |value: &serde_json::Value| parse_skydive_usage(value, "account-a", "a@example.com");
        let usage = parse(&response).unwrap();
        assert_eq!(usage["remaining_percent"].as_f64(), Some(25.0));
        assert_eq!(usage["reset_at"], 2000000100);
        assert_eq!(usage["is_trial"], false);
        response["rate_limit"]["primary_window"]["used_percent"] = json!(101);
        response["rate_limit"]["secondary_window"]["used_percent"] = json!(-1);
        assert!(parse(&response).is_none());
    }
}

fn validate_usage_identity(account: &CodexAccount, body: &str) -> Result<(), String> {
    let payload: serde_json::Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    for (key, expected) in [
        ("account_id", account.account_id.as_deref()),
        ("user_id", account.user_id.as_deref()),
    ] {
        if let (Some(expected), Some(actual)) = (expected, payload.get(key).and_then(|v| v.as_str())) {
            if expected != actual {
                return Err("CODEX_QUOTA_IDENTITY_MISMATCH".into());
            }
        }
    }
    Ok(())
}

/// 从使用率响应中解析配额信息
fn parse_quota_from_usage(usage: &UsageResponse, raw_body: &str) -> Result<CodexQuota, String> {
    let rate_limit = usage.rate_limit.as_ref();
    let primary_window = rate_limit.and_then(|r| r.primary_window.as_ref());
    let secondary_window = rate_limit.and_then(|r| r.secondary_window.as_ref());

    // Primary window = 5小时配额（session）
    let (hourly_percentage, hourly_reset_time, hourly_window_minutes) =
        if let Some(primary) = primary_window {
            (
                normalize_remaining_percentage(primary)?,
                normalize_reset_time(primary),
                normalize_window_minutes(primary),
            )
        } else {
            (100, None, None)
        };

    // Secondary window = 周配额
    let (weekly_percentage, weekly_reset_time, weekly_window_minutes) =
        if let Some(secondary) = secondary_window {
            (
                normalize_remaining_percentage(secondary)?,
                normalize_reset_time(secondary),
                normalize_window_minutes(secondary),
            )
        } else {
            (100, None, None)
        };

    // 保存原始响应
    let raw_data: Option<serde_json::Value> = serde_json::from_str(raw_body).ok();
    let (reset_credits_available, reset_credits, reset_credits_next_expires_at) = usage
        .rate_limit_reset_credits
        .as_ref()
        .map(reset_credit_fields)
        .unwrap_or_default();

    // Imports may be confirmed minutes after the preview. Timestamp the
    // response now so later writes cannot move either window's cost cutoff.
    let sampled = chrono::Utc::now().timestamp_millis();
    Ok(CodexQuota {
        hourly_percentage,
        hourly_reset_time,
        hourly_sampled_at_ms: primary_window.map(|_| sampled),
        weekly_sampled_at_ms: secondary_window.map(|_| sampled),
        early_primary_reset: None,
        hourly_window_minutes,
        hourly_window_present: Some(primary_window.is_some()),
        weekly_percentage,
        weekly_reset_time,
        weekly_window_minutes,
        weekly_window_present: Some(secondary_window.is_some()),
        reset_credits_available,
        reset_credits,
        reset_credits_next_expires_at,
        raw_data,
    })
}

#[test]
fn reset_credit_usage_reads_inline_cards_and_summary_expiry_without_requiring_details() {
    let parse = |value: serde_json::Value| {
        let raw = json!({"rate_limit_reset_credits":value,
            "rate_limit":{"primary_window":{"used_percent":25}}});
        let usage: UsageResponse = serde_json::from_value(raw.clone()).unwrap();
        parse_quota_from_usage(&usage, &raw.to_string()).unwrap()
    };
    let quota = parse(json!({"available_count":1,"credits":[
        {"id":"used","status":"consumed","used_at":1700000000},
        {"id":"valid","status":"available","expires_at":4102444800000_i64}
    ]}));
    assert_eq!(quota.reset_credits_available, Some(1));
    assert_eq!(quota.reset_credits[0].redeemed_at, Some(1700000000));
    assert_eq!(quota.reset_credits[1].expires_at, Some(4102444800));
    assert_eq!(quota.reset_credits_next_expires_at, Some(4102444800));
    let summary = parse(json!({"available_count":1,"next_expires_at":"2100-01-01T00:00:00Z"}));
    assert_eq!(summary.reset_credits_next_expires_at, Some(4102444800));
    assert!(summary.reset_credits.is_empty());
    let count = parse(json!({"available_count":2}));
    assert_eq!(count.reset_credits_available, Some(2));
    assert_eq!(count.reset_credits_next_expires_at, None);
    let malformed = parse(json!({"available_count":"bad","credits":"bad"}));
    assert_eq!(malformed.hourly_percentage, 75);
    assert_eq!(malformed.reset_credits_available, None);
}

#[test]
fn reset_credit_details_match_switch_status_and_keep_reported_total() {
    let data = json!({"credits":[
        {"used_at":1700000000, "expires_at":4102444000_i64},
        {"redeemed_at":1700000000, "status":"available"},
        {"status":"pending"}, {"status":"future-state"},
        {"expires_at":1}, {"status":"available","expires_at":4102444800_i64}, {}
    ]});
    let (count, _, expiry) = reset_credit_fields(&data);
    assert_eq!(count, Some(2));
    assert_eq!(expiry, Some(4102444800));
    assert_eq!(
        reset_credit_fields(&json!({"available_count":1,"credits":[{"status":"pending"}]})).0,
        Some(1)
    );
    assert_eq!(
        reset_credit_fields(&json!({"credits":[{"used_at":1700000000}]})).0,
        Some(0)
    );
}

fn is_new_api_account(account: &CodexAccount) -> bool {
    // Older WorkBuddy links carry the generic Cockpit Api plan label, but
    // their credentials and credits do not belong to the relay quota API.
    if codex_account::is_workbuddy_upstream_provider(account) {
        return false;
    }
    account
        .api_provider_id
        .as_deref()
        .map(|value| {
            let value = value.trim();
            value.eq_ignore_ascii_case(COCKPIT_API_PROVIDER_ID)
                || value.eq_ignore_ascii_case(LEGACY_NEW_API_PROVIDER_ID)
        })
        .unwrap_or(false)
        || is_cockpit_api_base_url(account.api_base_url.as_deref())
        || account
            .plan_type
            .as_deref()
            .map(|value| {
                let value = value.trim();
                value.eq_ignore_ascii_case(COCKPIT_API_PLAN_TYPE)
                    || value.eq_ignore_ascii_case(LEGACY_NEW_API_EXCLUSIVE_PLAN_TYPE)
            })
            .unwrap_or(false)
}

pub(crate) const RELAY_BALANCE_DISABLED: &str = "PROVIDER_RELAY_BALANCE_DISABLED";

pub(crate) fn relay_balance_disabled() -> bool {
    crate::modules::config::get_user_config().codex_hide_relay_quota
}

pub(crate) fn account_relay_balance_disabled(account: &CodexAccount) -> bool {
    account.is_api_key_auth() && is_new_api_account(account) && relay_balance_disabled()
}

pub fn supports_quota_refresh(account: &CodexAccount) -> bool {
    !codex_account::is_pending_oauth_account(account)
        && (!account.is_api_key_auth() || (is_new_api_account(account) && !relay_balance_disabled()))
}

fn supports_quota_refresh_for_priority(
    account: &CodexAccount,
    priority: crate::modules::codex_quota_refresh_scheduler::RefreshPriority,
) -> bool {
    if priority == crate::modules::codex_quota_refresh_scheduler::RefreshPriority::Background
        && codex_account::is_account_background_auth_blocked(account)
    {
        return false;
    }
    supports_quota_refresh(account)
        || (priority == crate::modules::codex_quota_refresh_scheduler::RefreshPriority::Manual
            && codex_account::is_workbuddy_upstream_provider(account))
}

/// Refresh the linked source without persisting credits as Codex quota windows.
async fn refresh_workbuddy_credits_with<F, Fut>(
    account: &CodexAccount,
    refresh: F,
) -> Result<CodexQuota, String>
where
    F: FnOnce(String) -> Fut,
    Fut: std::future::Future<Output = Result<(), String>>,
{
    codex_account::clear_workbuddy_codex_quota(account)?;
    let source_id = account
        .api_credential_ref
        .as_deref()
        .unwrap_or_default()
        .trim();
    let result = refresh(source_id.to_string()).await;
    // CLI credits are published by the independent login store.
    result?;
    Ok(workbuddy_quota_unavailable())
}

// Explicit presence flags mean callers cannot interpret zeroes as exhausted windows.
fn workbuddy_quota_unavailable() -> CodexQuota {
    CodexQuota {
        hourly_percentage: 0,
        hourly_reset_time: None,
        hourly_sampled_at_ms: None,
        weekly_sampled_at_ms: None,
        early_primary_reset: None,
        hourly_window_minutes: None,
        hourly_window_present: Some(false),
        weekly_percentage: 0,
        weekly_reset_time: None,
        weekly_window_minutes: None,
        weekly_window_present: Some(false),
        reset_credits_available: None,
        reset_credits: Vec::new(),
        reset_credits_next_expires_at: None,
        raw_data: None,
    }
}

fn normalize_api_base_url_for_match(raw: Option<&str>) -> Option<String> {
    let parsed = reqwest::Url::parse(raw?.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?;
    let port = parsed
        .port()
        .map(|value| format!(":{}", value))
        .unwrap_or_default();
    let path = parsed.path().trim_end_matches('/');
    Some(format!("{}://{}{}{}", parsed.scheme(), host, port, path).to_ascii_lowercase())
}

fn is_cockpit_api_base_url(raw: Option<&str>) -> bool {
    let Some(actual) = normalize_api_base_url_for_match(raw) else {
        return false;
    };
    let Some(expected) = normalize_api_base_url_for_match(Some(COCKPIT_API_BASE_URL)) else {
        return false;
    };
    actual == expected
}

fn build_new_api_profile_url(account: &CodexAccount) -> Result<String, String> {
    let base_url = account
        .api_base_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or("Cockpit Api 账号缺少 Base URL")?;
    let mut parsed = reqwest::Url::parse(base_url)
        .map_err(|err| format!("Cockpit Api Base URL 无效: {}", err))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Cockpit Api Base URL 仅支持 http/https".to_string());
    }
    parsed.set_path("/api/cockpit-tools/token-profile");
    parsed.set_query(None);
    parsed.set_fragment(None);
    Ok(parsed.to_string())
}

fn read_i64(value: &serde_json::Value, key: &str) -> i64 {
    value
        .get(key)
        .and_then(|item| {
            item.as_i64()
                .or_else(|| item.as_u64().and_then(|raw| i64::try_from(raw).ok()))
        })
        .unwrap_or(0)
}

fn read_bool(value: &serde_json::Value, key: &str) -> bool {
    value
        .get(key)
        .and_then(|item| item.as_bool())
        .unwrap_or(false)
}

fn new_api_percentage(available: i64, total: i64, unlimited: bool) -> i32 {
    if unlimited {
        return 100;
    }
    if total <= 0 {
        return 0;
    }
    let percentage = (available.max(0) as f64 / total.max(1) as f64) * 100.0;
    percentage.round().clamp(0.0, 100.0) as i32
}

async fn fetch_new_api_quota(account: &CodexAccount) -> Result<FetchQuotaResult, String> {
    let api_key = account
        .openai_api_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or("Cockpit Api 账号缺少 OPENAI_API_KEY")?;
    let profile_url = build_new_api_profile_url(account)?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|err| err.to_string())?;
    let response = client
        .get(&profile_url)
        .bearer_auth(api_key)
        .header(ACCEPT, "application/json")
        .send()
        .await
        .map_err(|err| format!("请求 Cockpit Api 额度失败: {}", err))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|err| format!("读取 Cockpit Api 额度响应失败: {}", err))?;
    if !status.is_success() {
        return Err(format!("Cockpit Api 额度接口返回 HTTP {}", status.as_u16()));
    }

    let root: serde_json::Value = serde_json::from_str(&body)
        .map_err(|err| format!("解析 Cockpit Api 额度 JSON 失败: {}", err))?;
    if root.get("success").and_then(|item| item.as_bool()) == Some(false) {
        let message = root
            .get("message")
            .and_then(|item| item.as_str())
            .unwrap_or("Cockpit Api 额度接口返回失败");
        return Err(message.to_string());
    }
    let data = root.get("data").unwrap_or(&root);
    let usage = data.get("usage").ok_or("Cockpit Api 额度响应缺少 usage")?;
    let total = read_i64(usage, "total_granted");
    let used = read_i64(usage, "total_used");
    let available = read_i64(usage, "total_available");
    let unlimited = read_bool(usage, "unlimited_quota");
    let percentage = new_api_percentage(available, total, unlimited);
    let expires_at = read_i64(usage, "expires_at");
    let reset_time = if expires_at > 0 {
        Some(expires_at)
    } else {
        None
    };

    Ok(FetchQuotaResult {
        quota: CodexQuota {
            hourly_percentage: percentage,
            hourly_reset_time: reset_time,
            hourly_sampled_at_ms: None,
            weekly_sampled_at_ms: None,
            early_primary_reset: None,
            hourly_window_minutes: None,
            hourly_window_present: Some(true),
            weekly_percentage: 0,
            weekly_reset_time: None,
            weekly_window_minutes: None,
            weekly_window_present: Some(false),
            reset_credits_available: None,
            reset_credits: Vec::new(),
            reset_credits_next_expires_at: None,
            raw_data: Some(json!({
                "provider": "cockpit-api",
                "object": "codex_cockpit_api_quota",
                "profile": data,
                "usage": usage,
                "total_granted": total,
                "total_used": used,
                "total_available": available,
                "unlimited_quota": unlimited
            })),
        },
        plan_type: Some(
            data.get("plan_type")
                .and_then(|item| item.as_str())
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| COCKPIT_API_PLAN_TYPE.to_string()),
        ),
    })
}

fn build_codex_api_headers(
    account: &CodexAccount,
    account_id: Option<&str>,
) -> Result<HeaderMap, String> {
    let mut headers = HeaderMap::new();
    if !account.is_agent_identity_auth() {
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&format!("Bearer {}", account.tokens.access_token))
                .map_err(|e| format!("构建 Authorization 头失败: {}", e))?,
        );
    }
    // 与官方 codex `default_client` 一致：只带 originator + codex 形态 User-Agent，
    // 不伪装成 chatgpt.com 网页请求（不写 Referer / sec-fetch-* / OpenAI-Beta / oai-language）。
    // 请求体的 Content-Type 由 `.json(body)` 自动补齐，与官方 consume 请求一致。
    headers.insert(
        USER_AGENT,
        HeaderValue::from_str(&codex_desktop_user_agent())
            .map_err(|e| format!("构建 User-Agent 头失败: {}", e))?,
    );
    headers.insert(
        "originator",
        HeaderValue::from_static(CODEX_DESKTOP_ORIGINATOR),
    );

    if account
        .agent_identity
        .as_ref()
        .is_some_and(|identity| identity.chatgpt_account_is_fedramp)
    {
        headers.insert("x-openai-fedramp", HeaderValue::from_static("true"));
    }

    if let Some(account_id) = normalize_optional_ref(account_id) {
        headers.insert(
            "ChatGPT-Account-Id",
            HeaderValue::from_str(&account_id)
                .map_err(|e| format!("构建 ChatGPT-Account-Id 头失败: {}", e))?,
        );
    }

    Ok(headers)
}

/// 官方 codex 的 User-Agent 形态：`<originator>/<version> (<os> <os_version>; <arch>)`。
///
/// 桌面端还会在尾部追加终端/宿主信息，本工具无法复现该段，只保留官方形态的前缀部分。
fn codex_desktop_user_agent() -> String {
    let os_type = match std::env::consts::OS {
        "macos" => "Mac OS",
        "windows" => "Windows",
        "linux" => "Linux",
        value => value,
    };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        value => value,
    };
    let os_version = sysinfo::System::os_version().unwrap_or_default();
    let os_label = if os_version.trim().is_empty() {
        os_type.to_string()
    } else {
        format!("{} {}", os_type, os_version.trim())
    };

    format!(
        "{}/{version} ({os_label}; {arch})",
        CODEX_DESKTOP_ORIGINATOR,
        version = crate::modules::codex_oauth::official_client_version()
    )
}

struct CodexApiResponse {
    status: StatusCode,
    headers: HeaderMap,
    body: String,
}

pub(crate) async fn fetch_profile_lifetime_tokens(account: &CodexAccount) -> Result<Option<u64>, String> {
    fetch_profile_lifetime_tokens_at(account, PROFILE_USAGE_URL).await
}

async fn fetch_profile_lifetime_tokens_at(
    account: &CodexAccount,
    url: &str,
) -> Result<Option<u64>, String> {
    if account.is_api_key_auth()
        || account.is_agent_identity_auth()
        || account.is_web_session_auth()
        || codex_account::is_pending_oauth_account(account)
        || account.tokens.access_token.trim().is_empty()
    {
        return Err("CODEX_PROFILE_USAGE_OAUTH_REQUIRED".into());
    }

    let response = send_codex_api_request(account, Method::GET, url, None).await?;
    if !response.status.is_success() {
        return Err(format!("CODEX_PROFILE_USAGE_HTTP_{}", response.status.as_u16()));
    }
    #[derive(Deserialize)]
    struct ProfileUsage {
        stats: Option<ProfileUsageStats>,
    }
    #[derive(Deserialize)]
    struct ProfileUsageStats {
        lifetime_tokens: Option<u64>,
    }
    let profile: ProfileUsage = serde_json::from_str(&response.body)
        .map_err(|_| "CODEX_PROFILE_USAGE_INVALID_RESPONSE".to_string())?;
    Ok(profile.stats.and_then(|stats| stats.lifetime_tokens))
}

async fn send_codex_api_request(
    account: &CodexAccount,
    method: Method,
    url: &str,
    json_body: Option<&serde_json::Value>,
) -> Result<CodexApiResponse, String> {
    send_codex_api_request_with_agent_auth_base_url(
        account,
        method,
        url,
        json_body,
        codex_agent_identity::AGENT_IDENTITY_AUTH_API_BASE_URL,
        false,
    )
    .await
}

async fn send_codex_api_request_with_agent_auth_base_url(
    account: &CodexAccount,
    method: Method,
    url: &str,
    json_body: Option<&serde_json::Value>,
    agent_auth_base_url: &str,
    import_preview: bool,
) -> Result<CodexApiResponse, String> {
    let account_id = account.account_id.clone().or_else(|| {
        codex_account::extract_chatgpt_account_id_from_access_token(&account.tokens.access_token)
    });
    use crate::modules::codex_proxy_runtime;
    let builder = reqwest::Client::builder().timeout(std::time::Duration::from_secs(20));
    let builder = if import_preview {
        codex_proxy_runtime::import_preview_client_builder(account, builder).await?
    } else {
        codex_proxy_runtime::client_builder(account, builder).await?
    };
    let client = builder
        .build()
        .map_err(|error| format!("创建 Codex 上游客户端失败: {}", error))?;
    let mut current = account.clone();
    let mut expected_task_id: Option<String> = None;

    for attempt in 0..=1 {
        let mut headers = build_codex_api_headers(&current, account_id.as_deref())?;
        let mut assertion_task_id = None;
        if current.is_agent_identity_auth() {
            let (updated, auth_headers, task_id) =
                codex_agent_identity::build_authentication_headers_with_base_url(
                    &current,
                    expected_task_id.as_deref(),
                    agent_auth_base_url,
                )
                .await?;
            current = updated;
            headers.extend(auth_headers);
            assertion_task_id = Some(task_id);
        }

        let mut request = client.request(method.clone(), url).headers(headers);
        if let Some(body) = json_body {
            request = request.json(body);
        }
        let response = request
            .send()
            .await
            .map_err(|error| format!("请求失败: {}", error))?;
        let status = response.status();
        let headers = response.headers().clone();
        let raw_body = response
            .text()
            .await
            .map_err(|error| format!("读取响应失败: {}", error))?;

        if current.is_agent_identity_auth()
            && attempt == 0
            && codex_agent_identity::is_task_invalid_response(status, &raw_body)
        {
            expected_task_id = assertion_task_id;
            continue;
        }

        let body = if status.is_success() {
            raw_body
        } else {
            codex_agent_identity::redact_sensitive_body(&current, &raw_body)
        };
        return Ok(CodexApiResponse {
            status,
            headers,
            body,
        });
    }

    Err("Agent Identity task 恢复后请求仍失败".to_string())
}

pub(crate) async fn fetch_reset_credits(account: &CodexAccount) -> Result<CodexResetCreditsSnapshot, String> {
    if let Some(payload) = mock_reset_credits_payload() {
        logger::log_info("Codex reset credit 查询使用显式 mock JSON");
        return Ok(parse_reset_credits_snapshot(payload));
    }

    let response = send_codex_api_request(account, Method::GET, RESET_CREDITS_URL, None)
        .await
        .map_err(|error| format!("请求主动重置次数明细失败: {}", error))?;
    let status = response.status;
    let headers = response.headers;
    let body = response.body;

    logger::log_info(&format!(
        "Codex 主动重置次数明细响应: url={}, status={}, request-id={}, x-request-id={}, cf-ray={}, body_len={}",
        RESET_CREDITS_URL,
        status,
        get_header_value(&headers, "request-id"),
        get_header_value(&headers, "x-request-id"),
        get_header_value(&headers, "cf-ray"),
        body.len()
    ));

    if !status.is_success() {
        let detail_code = extract_detail_code_from_body(&body);
        let mut error_message = format!("主动重置次数明细接口返回错误 {}", status);
        if let Some(code) = detail_code {
            error_message.push_str(&format!(" [error_code:{}]", code));
        }
        error_message.push_str(&format!(" [body_len:{}]", body.len()));
        append_http_error_diagnostics(&mut error_message, &headers, &body);
        return Err(error_message);
    }

    let payload: serde_json::Value = serde_json::from_str(&body)
        .map_err(|e| format!("主动重置次数明细 JSON 解析失败: {}", e))?;
    Ok(parse_reset_credits_snapshot(payload))
}

pub async fn fetch_account_reset_credits(
    account_id: &str,
) -> Result<CodexResetCreditsSnapshot, String> {
    fetch_account_reset_credits_checked(account_id, None).await
}

pub(crate) async fn fetch_account_reset_credits_for_identity(
    account_id: &str,
    expected_identity: &str,
) -> Result<CodexResetCreditsSnapshot, String> {
    fetch_account_reset_credits_checked(account_id, Some(expected_identity)).await
}

fn check_reset_identity(account: &CodexAccount, expected: Option<&str>) -> Result<(), String> {
    if expected.is_some_and(|identity| {
        crate::modules::codex_reset_automation::account_identity(account) != identity
    }) {
        return Err(crate::modules::codex_reset_automation::message("conflict"));
    }
    Ok(())
}

async fn fetch_account_reset_credits_checked(
    account_id: &str,
    expected_identity: Option<&str>,
) -> Result<CodexResetCreditsSnapshot, String> {
    let mut account = codex_account::prepare_account_for_injection(account_id).await?;
    check_reset_identity(&account, expected_identity)?;
    if account.is_api_key_auth() {
        return Err("API Key 账号不支持主动重置额度".to_string());
    }

    if !account.is_agent_identity_auth()
        && crate::modules::codex_oauth::is_token_expired(&account.tokens.access_token)
    {
        refresh_account_tokens(&mut account, "查询主动重置记录前 Token 已过期").await?;
        check_reset_identity(&account, expected_identity)?;
        sync_subscription_expiry_from_current_id_token(&mut account);
        codex_account::save_account_preserving_egress_proxy(&account)?;
    }

    let started = if expected_identity.is_none() {
        codex_account::begin_reset_credit_details(&account)
    } else {
        None
    };
    let result = match fetch_reset_credits(&account).await {
        Ok(snapshot) => Ok(snapshot),
        Err(error) if !account.is_agent_identity_auth() && is_unauthorized_error(&error) => {
            refresh_account_tokens(&mut account, "主动重置记录接口返回 401").await?;
            check_reset_identity(&account, expected_identity)?;
            sync_subscription_expiry_from_current_id_token(&mut account);
            codex_account::save_account_preserving_egress_proxy(&account)?;
            fetch_reset_credits(&account).await
        }
        Err(error) => Err(error),
    };
    // The display query also supplies expiry information for sorting. Manual
    // redemption always obtains and validates its own fresh selection.
    if let (Some(started), Ok(snapshot)) = (started, &result) {
        codex_account::remember_reset_credit_details(&account, snapshot, started);
    }
    result
}

// Matches the official Codex backend-client consume response. HTTP 2xx
// acknowledges the request; only the outcome confirms a redemption.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ResetCreditConsumeOutcome {
    Reset,
    NothingToReset,
    NoCredit,
    AlreadyRedeemed,
}

impl ResetCreditConsumeOutcome {
    pub(crate) fn into_result(self) -> Result<(), String> {
        use crate::modules::codex_reset_automation::message;
        match self {
            Self::Reset | Self::AlreadyRedeemed => Ok(()),
            Self::NothingToReset => Err(message("nothingToReset")),
            Self::NoCredit => Err(message("noCredits")),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResetCreditReceipt {
    pub credit_id: Option<String>,
    pub windows_reset: Option<u32>,
}

#[derive(Clone, Debug)]
pub(crate) struct ResetCreditConsumeResponse {
    pub outcome: ResetCreditConsumeOutcome,
    pub receipt: Option<ResetCreditReceipt>,
}

fn parse_reset_credit_consume_response(body: &str) -> Result<ResetCreditConsumeResponse, String> {
    let unknown_outcome = || crate::modules::codex_reset_automation::message("unknownOutcome");
    let value: serde_json::Value = serde_json::from_str(body).map_err(|_| unknown_outcome())?;
    let code = value.get("code").ok_or_else(unknown_outcome)?;
    let outcome = ResetCreditConsumeOutcome::deserialize(code).map_err(|_| unknown_outcome())?;
    let credit_id = matches!(
        outcome,
        ResetCreditConsumeOutcome::Reset | ResetCreditConsumeOutcome::AlreadyRedeemed
    )
    .then(|| {
        value
            .pointer("/credit/id")
            .and_then(serde_json::Value::as_str)
    })
    .flatten()
    .filter(|id| !id.trim().is_empty())
    .map(str::to_owned);
    let windows_reset = value
        .get("windows_reset")
        .and_then(serde_json::Value::as_u64)
        .and_then(|count| u32::try_from(count).ok());
    let receipt = (credit_id.is_some() || windows_reset.is_some()).then_some(ResetCreditReceipt {
        credit_id,
        windows_reset,
    });
    Ok(ResetCreditConsumeResponse { outcome, receipt })
}

async fn post_reset_credit_once(
    account: &CodexAccount,
    redeem_request_id: &str,
    expected_identity: &str,
    credit_id: Option<&str>,
) -> Result<ResetCreditConsumeResponse, ResetCreditConsumeError> {
    check_reset_identity(account, Some(expected_identity))?;
    let request_body = reset_credit_policy::consume_body(redeem_request_id, credit_id)
        .map_err(|_| crate::modules::codex_reset_automation::message("selectionUnavailable"))?;
    let response = send_codex_api_request(
        account,
        Method::POST,
        RESET_CREDITS_CONSUME_URL,
        Some(&request_body),
    )
    .await
    .map_err(|error| format!("请求主动重置失败: {}", error))?;
    let status = response.status;
    let headers = response.headers;
    let body = response.body;

    logger::log_info(&format!(
        "Codex 主动重置响应: url={}, status={}, request-id={}, x-request-id={}, cf-ray={}, body_len={}",
        RESET_CREDITS_CONSUME_URL,
        status,
        get_header_value(&headers, "request-id"),
        get_header_value(&headers, "x-request-id"),
        get_header_value(&headers, "cf-ray"),
        body.len()
    ));

    if status.is_success() {
        return Ok(parse_reset_credit_consume_response(&body)?);
    }

    let detail_code = extract_detail_code_from_body(&body);
    let conflict_code = detail_code.clone().or_else(|| {
        serde_json::from_str::<serde_json::Value>(&body)
            .ok()?
            .get("detail")?
            .as_str()
            .map(str::to_owned)
    });
    let mut error_message = format!("主动重置接口返回错误 {}", status);
    if let Some(code) = &detail_code {
        error_message.push_str(&format!(" [error_code:{}]", code));
    }
    error_message.push_str(&format!(" [body_len:{}]", body.len()));
    append_http_error_diagnostics(&mut error_message, &headers, &body);
    // An unknown conflict may represent an in-flight redemption. Keep its
    // idempotency key unless the response explicitly identifies a rejected card.
    let rejection_code = credit_id.and(conflict_code.as_deref()).map(str::trim);
    Err(ResetCreditConsumeError::from_http_status(status.as_u16(), rejection_code, error_message))
}

fn is_unauthorized_error(message: &str) -> bool {
    message.contains("401") || message.contains(&StatusCode::UNAUTHORIZED.to_string())
}

fn is_quota_api_unauthorized_error(message: &str) -> bool {
    let trimmed = message.trim_start();
    trimmed
        .strip_prefix("API 返回错误 401")
        .is_some_and(|rest| rest.is_empty() || !rest.as_bytes()[0].is_ascii_digit())
}

fn is_retryable_quota_unauthorized_error(message: &str) -> bool {
    if !is_quota_api_unauthorized_error(message) {
        return false;
    }
    let code = extract_error_code_from_message(message).map(|code| code.trim().to_ascii_lowercase());
    !matches!(
        code.as_deref(),
        Some(
            "token_revoked"
                | "token_invalidated"
                | "deactivated_workspace"
                | "account_deactivated"
        )
    )
}

fn should_retry_quota_after_unauthorized(
    account: &CodexAccount,
    error: &str,
    already_refreshed: bool,
) -> bool {
    !already_refreshed
        && !account.is_api_key_auth()
        && !account.is_agent_identity_auth()
        && !account.is_web_session_auth()
        && !codex_account::is_pending_oauth_account(account)
        && !account.requires_reauth
        && codex_account::account_has_refresh_token(account)
        && is_retryable_quota_unauthorized_error(error)
}

#[derive(Debug)]
enum QuotaFetchFailure {
    Fetch(String),
    RefreshAfterUnauthorized {
        initial_error: String,
        refresh_error: String,
    },
}

async fn fetch_quota_with_unauthorized_retry(
    account: &mut CodexAccount,
    already_refreshed: bool,
    mut fetch: impl AsyncFnMut(&CodexAccount) -> Result<FetchQuotaResult, String>,
    refresh: impl AsyncFnOnce(&mut CodexAccount, u64) -> Result<(), String>,
) -> Result<(FetchQuotaResult, std::time::Instant), (QuotaFetchFailure, std::time::Instant)> {
    let mut query_started = std::time::Instant::now();
    match fetch(account).await {
        Ok(result) => Ok((result, query_started)),
        Err(initial_error)
            if should_retry_quota_after_unauthorized(account, &initial_error, already_refreshed) =>
        {
            let observed_generation = account.token_generation;
            if let Err(refresh_error) = refresh(account, observed_generation).await {
                return Err((
                    QuotaFetchFailure::RefreshAfterUnauthorized {
                        initial_error,
                        refresh_error,
                    },
                    query_started,
                ));
            }
            query_started = std::time::Instant::now();
            match fetch(account).await {
                Ok(result) => Ok((result, query_started)),
                Err(retry_error) => Err((QuotaFetchFailure::Fetch(retry_error), query_started)),
            }
        }
        Err(error) => Err((QuotaFetchFailure::Fetch(error), query_started)),
    }
}

pub(crate) async fn consume_reset_credit_with_request_id(
    account_id: &str,
    redeem_request_id: &str,
    expected_identity: &str,
    credit_id: Option<&str>,
) -> Result<ResetCreditConsumeResponse, ResetCreditConsumeError> {
    // Validate even in explicit mock mode, without weakening the saved shape.
    reset_credit_policy::consume_body(redeem_request_id, credit_id)
        .map_err(|_| crate::modules::codex_reset_automation::message("selectionUnavailable"))?;
    let mut account = codex_account::prepare_account_for_injection(account_id).await?;
    check_reset_identity(&account, Some(expected_identity))?;
    if account.is_api_key_auth() {
        return Err("API Key 账号不支持主动重置额度".to_string().into());
    }
    if mock_reset_credits_payload().is_some() {
        logger::log_info(&format!(
            "Codex 主动重置使用显式 mock JSON 空操作: account_id={}",
            account_id
        ));
        return Ok(ResetCreditConsumeResponse {
            outcome: ResetCreditConsumeOutcome::Reset,
            receipt: None,
        });
    }

    if !account.is_agent_identity_auth()
        && crate::modules::codex_oauth::is_token_expired(&account.tokens.access_token)
    {
        refresh_account_tokens(&mut account, "主动重置前 Token 已过期").await?;
        check_reset_identity(&account, Some(expected_identity))?;
        sync_subscription_expiry_from_current_id_token(&mut account);
        codex_account::save_account_preserving_egress_proxy(&account)?;
    }

    match post_reset_credit_once(&account, redeem_request_id, expected_identity, credit_id).await {
        Ok(outcome) => Ok(outcome),
        Err(ResetCreditConsumeError::Unauthorized(_)) if !account.is_agent_identity_auth() => {
            refresh_account_tokens(&mut account, "主动重置接口返回 401").await?;
            check_reset_identity(&account, Some(expected_identity))?;
            sync_subscription_expiry_from_current_id_token(&mut account);
            codex_account::save_account_preserving_egress_proxy(&account)?;
            post_reset_credit_once(&account, redeem_request_id, expected_identity, credit_id).await
        }
        Err(error) => Err(error),
    }
}

/// 从 id_token 中提取订阅标识并同步更新账号和索引
fn sync_subscription_from_token(
    account: &mut CodexAccount,
    plan_type: Option<String>,
    subscription_active_until: Option<String>,
) {
    let mut changed = false;
    if let Some(ref new_plan) = plan_type {
        let old_plan = account.plan_type.clone();
        if account.plan_type.as_deref() != Some(new_plan) {
            logger::log_info(&format!(
                "Codex 账号 {} 订阅标识已更新: {:?} -> {:?}",
                account.email, old_plan, plan_type
            ));
            account.plan_type = plan_type;
            changed = true;
        }
    }

    if let Some(ref next_expiry) = subscription_active_until {
        if account.subscription_active_until.as_deref() != Some(next_expiry) {
            account.subscription_active_until = Some(next_expiry.clone());
            changed = true;
        }
    }

    if changed {
        if let Err(e) = codex_account::update_account_plan_type_in_index(
            &account.id,
            &account.plan_type,
            &account.subscription_active_until,
        ) {
            logger::log_warn(&format!("更新索引 plan_type 失败: {}", e));
        }
    }
}

fn sync_subscription_expiry_from_current_id_token(account: &mut CodexAccount) {
    if has_confirmed_free_subscription(account)
        || (account.subscription_query_last_success_at.is_some()
            && account.subscription_active_until.is_some())
    {
        return;
    }
    if let Ok((_, _, _, subscription_active_until, _, _)) =
        codex_account::extract_user_info(&account.tokens.id_token)
    {
        sync_subscription_from_token(account, None, subscription_active_until);
    }
}

/// 刷新账号配额并保存（包含 token 自动刷新）
async fn refresh_account_quota_once(
    account_id: &str,
    runtime_snapshot: &codex_account::CodexQuotaRuntimeSnapshot,
) -> Result<CodexQuota, String> {
    let mut account = match codex_account::prepare_account_for_quota_query_with_runtime_snapshot(
        account_id,
        runtime_snapshot,
    )
    .await
    {
        Ok(account) => account,
        Err(error) if error == codex_account::PENDING_OAUTH_QUOTA_ERROR => return Err(error),
        Err(error) => {
            if codex_account::is_refresh_ownership_deferred_error(&error) {
                logger::log_warn(&format!(
                    "Codex 额度查询暂缓 Token 轮换，保留已有额度: account_id={}, reason={}",
                    account_id, error
                ));
                if let Some(existing_quota) =
                    codex_account::load_account(account_id).and_then(|account| account.quota)
                {
                    return Ok(existing_quota);
                }
                return Err("暂未获取到最新额度，请稍后重试".to_string());
            }
            if let Some(mut stored_account) = codex_account::load_account(account_id) {
                if write_quota_error(&mut stored_account, error.clone()) {
                    if let Err(save_error) = codex_account::save_account_preserving_egress_proxy(&stored_account) {
                        logger::log_warn(&format!(
                            "准备 Codex 账号失败后写入配额错误失败: {}",
                            save_error
                        ));
                    }
                }
            }
            return Err(error);
        }
    };
    if codex_account::is_workbuddy_upstream_provider(&account) {
        return refresh_workbuddy_credits_with(&account, |source_id| async move {
            crate::modules::codex_native_api::workbuddy_cli::credits::refresh_account(&source_id).await
        })
        .await;
    }
    let relay = account.is_api_key_auth();
    if relay {
        if !is_new_api_account(&account) {
            return Err("API Key 账号不支持刷新配额，请在网页端查看。".to_string());
        }
        if account_relay_balance_disabled(&account) {
            return Err(RELAY_BALANCE_DISABLED.into());
        }
    }
    if relay || account.is_agent_identity_auth() {
        let query_started = std::time::Instant::now();
        let response = if relay {
            fetch_new_api_quota(&account).await
        } else {
            fetch_quota(&account).await
        };
        let result = match response {
            Ok(result) => result,
            Err(error) => {
                let saved_error = error.clone();
                let saved = tokio::task::spawn_blocking(move || {
                    codex_account::save_quota_sync_failure(&account, saved_error, query_started)
                })
                .await;
                if !matches!(saved, Ok(Ok(()))) {
                    logger::log_warn(
                        "[Codex Quota Sync] failed to persist provider refresh failure",
                    );
                }
                return Err(error);
            }
        };
        let quota = result.quota.clone();
        let plan_type = result.plan_type;
        tokio::task::spawn_blocking(move || {
            codex_account::save_refreshed_quota(&account, quota, plan_type, query_started)
        })
        .await
        .map_err(|error| error.to_string())??;
        return Ok(result.quota);
    }

    // 检查 token 是否过期，如果过期则刷新
    let mut refreshed_before_fetch = false;
    if !account.is_web_session_auth()
        && crate::modules::codex_oauth::is_token_expired(&account.tokens.access_token)
    {
        match refresh_account_tokens(&mut account, "Token 已过期").await {
            Ok(()) => {
                refreshed_before_fetch = true;
                logger::log_info(&format!("账号 {} 的 Token 刷新成功", account.email));

                sync_subscription_expiry_from_current_id_token(&mut account);

                codex_account::save_account_preserving_egress_proxy(&account)?;
            }
            Err(e) => {
                logger::log_error(&format!("账号 {} Token 刷新失败: {}", account.email, e));
                let message = e;
                if write_quota_error(&mut account, message.clone()) {
                    if let Err(save_err) = codex_account::save_account_preserving_egress_proxy(&account) {
                        logger::log_warn(&format!("写入 Codex 配额错误失败: {}", save_err));
                    }
                }
                return Err(message);
            }
        }
    }

    let (result, quota_query_started) = match fetch_quota_with_unauthorized_retry(
        &mut account,
        refreshed_before_fetch,
        async |current| fetch_quota(current).await,
        async |current, observed_generation| {
            refresh_account_tokens_after_observed(
                current,
                observed_generation,
                QUOTA_UNAUTHORIZED_REFRESH_REASON,
            )
            .await?;
            logger::log_info(&format!(
                "账号 {} 收到配额 401 后 Token 刷新成功，准备重试配额请求",
                current.email
            ));
            let previous_expiry = current.subscription_active_until.clone();
            sync_subscription_expiry_from_current_id_token(current);
            if current.subscription_active_until != previous_expiry {
                codex_account::save_account_preserving_egress_proxy(current)?;
            }
            Ok(())
        },
    )
    .await
    {
        Ok(ok) => ok,
        Err((failure, query_started)) => {
            let (persisted_error, returned_error) = match failure {
                QuotaFetchFailure::Fetch(error) => (error.clone(), error),
                QuotaFetchFailure::RefreshAfterUnauthorized {
                    initial_error,
                    refresh_error,
                } => {
                    logger::log_error(&format!(
                        "账号 {} 收到配额 401 后自动刷新 Token 失败: {}",
                        account.email, refresh_error
                    ));
                    (initial_error, refresh_error)
                }
            };
            let saved = tokio::task::spawn_blocking(move || {
                codex_account::save_quota_sync_failure(&account, persisted_error, query_started)
            })
            .await;
            if !matches!(saved, Ok(Ok(()))) {
                logger::log_warn("[Codex Quota Sync] failed to persist refresh failure");
            }
            return Err(returned_error);
        }
    };

    // Commit only quota fields against the current credential/workspace identity.
    let fresh_quota = result.quota.clone();
    let fresh_plan = result.plan_type.clone();
    let routing_oauth = !account.is_api_key_auth()
        && !account.is_agent_identity_auth()
        && !account.is_web_session_auth();
    tokio::task::spawn_blocking(move || {
        codex_account::save_refreshed_quota(&account, fresh_quota, fresh_plan, quota_query_started)
    })
    .await
    .map_err(|e| e.to_string())??;
    crate::modules::codex_local_access::confirm_gateway_quota_refresh(
        account_id, &result.quota, quota_query_started,
    );
    if routing_oauth {
        crate::modules::codex_local_access::confirm_routing_quota_refresh(
            account_id, &result.quota, quota_query_started,
        );
    }
    crate::modules::codex_local_access::clear_native_quota_cooldown_after_refresh(
        account_id, &result.quota, quota_query_started,
    ).await;
    Ok(result.quota)
}

async fn refresh_account_quota_with_runtime_snapshot(
    account_id: &str,
    runtime_snapshot: &codex_account::CodexQuotaRuntimeSnapshot,
) -> Result<CodexQuota, String> {
    crate::modules::codex_auth_diagnostic::log_event(
        "quota_refresh_flow_start",
        serde_json::json!({"account_id": account_id}),
    );
    let result = refresh_account_quota_once(account_id, runtime_snapshot).await;
    crate::modules::codex_auth_diagnostic::log_event(
        "quota_refresh_flow_finished",
        serde_json::json!({
            "account_id": account_id,
            "success": result.is_ok(),
            "error": result.as_ref().err(),
        }),
    );
    crate::modules::codex_local_access::reevaluate_bound_oauth_quota_reserve_after_refresh(
        account_id,
        result.is_ok(),
    )
    .await;
    result
}

pub async fn refresh_account_quota(account_id: &str) -> Result<CodexQuota, String> {
    crate::modules::codex_quota_refresh_scheduler::refresh_account(account_id, None).await
}

pub async fn refresh_account_quota_background(account_id: &str) -> Result<CodexQuota, String> {
    crate::modules::codex_quota_refresh_scheduler::refresh_account_background(account_id, None)
        .await
}

pub(crate) async fn refresh_active_account_quota(
    account_id: &str,
    runtime: Option<Arc<codex_account::CodexQuotaRuntimeSnapshot>>,
) -> Result<CodexQuota, String> {
    // Revalidate settings after queueing; disabling refresh must cancel pending sync.
    let id = account_id.to_string();
    let allowed = tokio::task::spawn_blocking(move || {
        crate::modules::codex_quota_sync::is_eligible(&id)
    })
    .await
    .map_err(|e| e.to_string())?;
    if !allowed {
        return Err("CODEX_QUOTA_SYNC_DISABLED".into());
    }
    let runtime = match runtime {
        Some(runtime) => runtime,
        None => Arc::new(codex_account::CodexQuotaRuntimeSnapshot::capture().await?),
    };
    let sync_started = std::time::Instant::now();
    let mut result = refresh_account_quota_once(account_id, &runtime).await;
    if result.is_ok() && !crate::modules::codex_quota_sync::observed_since(account_id, sync_started) {
        // Ownership deferral returns cached quota for existing manual callers.
        // The activity worker must back off instead of treating it as a new GET.
        result = Err("CODEX_QUOTA_SYNC_DEFERRED".into());
    }
    crate::modules::codex_local_access::reevaluate_bound_oauth_quota_reserve_after_refresh(
        account_id, result.is_ok(),
    ).await;
    result
}

const BACKGROUND_AUTH_REQUIRED: &str = "CODEX_BACKGROUND_AUTH_REQUIRED";

pub(crate) async fn refresh_account_quota_unqueued(
    account_id: &str,
    runtime_snapshot: Option<&codex_account::CodexQuotaRuntimeSnapshot>,
    priority: crate::modules::codex_quota_refresh_scheduler::RefreshPriority,
) -> Result<CodexQuota, String> {
    let id = account_id.to_owned();
    let account = tokio::task::spawn_blocking(move || codex_account::load_account_checked(&id))
        .await.map_err(|e| e.to_string())??
        .ok_or_else(|| format!("账号不存在: {}", account_id))?;
    // A queued request may outlive the credentials that caused it to be scheduled.
    if priority == crate::modules::codex_quota_refresh_scheduler::RefreshPriority::Background
        && codex_account::is_account_background_auth_blocked(&account)
    {
        return Err(BACKGROUND_AUTH_REQUIRED.into());
    }
    if account.is_api_key_auth()
        || account.is_agent_identity_auth()
        || account.is_web_session_auth()
    {
        let runtime_snapshot = codex_account::CodexQuotaRuntimeSnapshot::empty();
        return refresh_account_quota_with_runtime_snapshot(account_id, &runtime_snapshot).await;
    }
    if let Some(runtime_snapshot) = runtime_snapshot {
        return refresh_account_quota_with_runtime_snapshot(account_id, runtime_snapshot).await;
    }
    let runtime_snapshot = codex_account::CodexQuotaRuntimeSnapshot::capture().await?;
    refresh_account_quota_with_runtime_snapshot(account_id, &runtime_snapshot).await
}

/// OAuth 刚完成时使用授权回调返回并已落库的凭据查询配额。
///
/// 此时旧官方运行态可能仍持有同一账号的旧 auth.json，因此不能走常规额度准备逻辑，
/// 否则 live authority 同步会把刚授权的新 Token 覆盖回旧 Token。
pub async fn refresh_freshly_authorized_account_quota(
    account_id: &str,
    expected_token_generation: u64,
) -> Result<CodexQuota, String> {
    let account = codex_account::load_account(account_id)
        .ok_or_else(|| format!("账号不存在: {}", account_id))?;
    if account.token_generation != expected_token_generation {
        return Err("授权完成后的账号凭据已发生变化，已跳过本次配额刷新".to_string());
    }
    if crate::modules::codex_oauth::is_token_expired(&account.tokens.access_token) {
        return Err("授权返回的 access_token 已过期，无法刷新配额".to_string());
    }

    let query_started = std::time::Instant::now();
    let result = match fetch_quota(&account).await {
        Ok(result) => result,
        Err(error) => {
            if let Some(mut latest) = codex_account::load_account(account_id) {
                if latest.token_generation == expected_token_generation {
                    if write_quota_error(&mut latest, error.clone()) {
                        if let Err(save_error) = codex_account::save_account_preserving_egress_proxy(&latest) {
                            logger::log_warn(&format!(
                                "写入 OAuth 授权后配额错误失败: account_id={}, error={}",
                                account_id, save_error
                            ));
                        }
                    }
                }
            }
            return Err(error);
        }
    };

    codex_account::save_refreshed_quota(
        &account, result.quota.clone(), result.plan_type.clone(), query_started,
    )?;
    if !account.is_api_key_auth()
        && !account.is_agent_identity_auth()
        && !account.is_web_session_auth()
    {
        crate::modules::codex_local_access::confirm_routing_quota_refresh(
            account_id, &result.quota, query_started,
        );
    }

    crate::modules::codex_local_access::reevaluate_bound_oauth_quota_reserve_after_refresh(
        account_id, true,
    )
    .await;
    Ok(result.quota)
}

pub async fn probe_import_account_quota(account: &CodexAccount) -> Result<CodexQuota, String> {
    probe_import_account_quota_at(account, USAGE_URL).await
}

async fn probe_import_account_quota_at(account: &CodexAccount, usage_url: &str) -> Result<CodexQuota, String> {
    if codex_account::is_workbuddy_upstream_provider(account) {
        return Ok(workbuddy_quota_unavailable());
    }
    if account.is_agent_identity_auth() {
        return fetch_quota_at(account, usage_url, true).await.map(|result| result.quota);
    }
    if account.is_api_key_auth() {
        if is_new_api_account(account) {
            if account_relay_balance_disabled(account) {
                return Err(RELAY_BALANCE_DISABLED.into());
            }
            return fetch_new_api_quota(account)
                .await
                .map(|result| result.quota);
        }
        return Err("API Key 账号不支持自动查询额度".to_string());
    }

    if crate::modules::codex_oauth::is_token_expired(&account.tokens.access_token) {
        return Err("access_token 已过期，无法在导入前查询额度".to_string());
    }

    fetch_quota_at(account, usage_url, true).await.map(|result| result.quota)
}

pub async fn refresh_account_subscription_info(
    account_id: &str,
) -> Result<CodexAccount, String> {
    let _flight = super::codex_subscription_refresh::account_gate(account_id)
        .lock_owned()
        .await;
    let mut account = codex_account::prepare_account_for_injection(account_id).await?;
    if account.is_api_key_auth() {
        return Err("API Key 账号不支持刷新订阅信息".to_string());
    }
    if account.is_agent_identity_auth() {
        let quota = fetch_quota(&account).await?;
        account = codex_account::load_account(&account.id).unwrap_or(account);
        if quota.plan_type.is_some() {
            sync_subscription_from_token(&mut account, quota.plan_type, None);
            account = codex_account::save_account_preserving_egress_proxy(&account)?;
        }
        return Ok(account);
    }

    if crate::modules::codex_oauth::is_token_expired(&account.tokens.access_token) {
        refresh_account_tokens(&mut account, "订阅信息刷新前 Token 已过期").await?;
    }

    query_and_save_subscription(account).await
}

pub(crate) async fn query_and_save_subscription(
    mut account: CodexAccount,
) -> Result<CodexAccount, String> {
    let original = account.clone();
    let result = refresh_subscription_state(&mut account).await;
    let saved = tokio::task::spawn_blocking(move || {
        codex_account::save_subscription_refresh(&original, &account)
    })
    .await
    .map_err(|error| error.to_string())?;
    if let Err(error) = result {
        if let Err(save_error) = saved {
            logger::log_warn(&format!("写入订阅刷新状态失败: {save_error}"));
        }
        return Err(error);
    }
    saved
}

fn attach_runtime_snapshot_to_account_ids(
    account_ids: Vec<String>,
    runtime_snapshot: Arc<codex_account::CodexQuotaRuntimeSnapshot>,
) -> Vec<(String, Arc<codex_account::CodexQuotaRuntimeSnapshot>)> {
    account_ids
        .into_iter()
        .map(|account_id| (account_id, runtime_snapshot.clone()))
        .collect()
}

/// 按账号 ID 列表限流并发刷新配额（分组/勾选批量共用）。
///
/// `respect_group_quota_refresh=true`：跳过分组策略为「不刷新」的账号。
/// 显式「刷新分组」应传 `false`。
pub async fn refresh_quotas_for_account_ids(
    account_ids: &[String],
) -> Result<Vec<(String, Result<CodexQuota, String>)>, String> {
    refresh_quotas_for_account_ids_with_options(account_ids, true).await
}

pub async fn refresh_quotas_for_account_ids_with_options(
    account_ids: &[String],
    respect_group_quota_refresh: bool,
) -> Result<Vec<(String, Result<CodexQuota, String>)>, String> {
    refresh_quotas_for_account_ids_with_options_and_runtime_snapshot(
        account_ids,
        respect_group_quota_refresh,
        None,
        crate::modules::codex_quota_refresh_scheduler::RefreshPriority::Manual,
    )
    .await
}

pub async fn refresh_quotas_for_account_ids_in_background(
    account_ids: &[String],
    respect_group_quota_refresh: bool,
) -> Result<Vec<(String, Result<CodexQuota, String>)>, String> {
    refresh_quotas_for_account_ids_with_options_and_runtime_snapshot(
        account_ids,
        respect_group_quota_refresh,
        None,
        crate::modules::codex_quota_refresh_scheduler::RefreshPriority::Background,
    )
    .await
}

async fn refresh_quotas_for_account_ids_with_options_and_runtime_snapshot(
    account_ids: &[String],
    respect_group_quota_refresh: bool,
    runtime_snapshot: Option<Arc<codex_account::CodexQuotaRuntimeSnapshot>>,
    priority: crate::modules::codex_quota_refresh_scheduler::RefreshPriority,
) -> Result<Vec<(String, Result<CodexQuota, String>)>, String> {
    use futures_util::StreamExt;
    use std::collections::HashSet;

    let background_epoch = crate::modules::codex_quota_refresh_scheduler::background_epoch();
    if priority == crate::modules::codex_quota_refresh_scheduler::RefreshPriority::Manual {
        crate::modules::codex_quota_refresh_scheduler::cancel_queued_background_refreshes(None);
    }

    if account_ids.is_empty() {
        return Ok(Vec::new());
    }

    let effective_ids: Vec<String> = if respect_group_quota_refresh {
        let ids = account_ids.to_vec();
        tokio::task::spawn_blocking(move || {
            codex_account::filter_account_ids_by_quota_refresh_policy(&ids)
        })
        .await
        .map_err(|error| error.to_string())?
    } else {
        account_ids
            .iter()
            .map(|id| id.trim().to_string())
            .filter(|id| !id.is_empty())
            .collect()
    };

    let effective_ids: Vec<String> = if priority
        == crate::modules::codex_quota_refresh_scheduler::RefreshPriority::Background
    {
        let ids = effective_ids;
        tokio::task::spawn_blocking(move || codex_account::filter_unfrozen_account_ids(&ids))
            .await
            .map_err(|error| error.to_string())?
    } else {
        effective_ids
    };

    // 去重并保持输入顺序，避免重复刷新同一账号
    let mut seen = HashSet::new();
    let unique_ids: Vec<String> = effective_ids
        .into_iter()
        .filter_map(|id| {
            if seen.insert(id.clone()) {
                Some(id)
            } else {
                None
            }
        })
        .collect();

    if unique_ids.is_empty() {
        return Ok(Vec::new());
    }

    let needs_runtime_snapshot = if runtime_snapshot.is_some() {
        false
    } else {
        let ids = unique_ids.clone();
        tokio::task::spawn_blocking(move || {
            codex_account::load_accounts_for_routing(&ids).any(|account| {
                !account.is_api_key_auth() && !account.is_agent_identity_auth() && !account.is_web_session_auth()
                    && (priority != crate::modules::codex_quota_refresh_scheduler::RefreshPriority::Background
                        || !codex_account::is_account_background_auth_blocked(&account))
            })
        }).await.map_err(|error| error.to_string())?
    };
    let runtime_snapshot = match runtime_snapshot {
        Some(runtime_snapshot) => runtime_snapshot,
        None if needs_runtime_snapshot => {
            Arc::new(codex_account::CodexQuotaRuntimeSnapshot::capture().await?)
        }
        None => Arc::new(codex_account::CodexQuotaRuntimeSnapshot::empty()),
    };
    let mut requests = futures_util::stream::iter(attach_runtime_snapshot_to_account_ids(
        unique_ids,
        runtime_snapshot,
    ))
    .map(|(account_id, runtime_snapshot)| async move {
        let result = crate::modules::codex_quota_refresh_scheduler::refresh_account_with_priority(
            &account_id,
            Some(runtime_snapshot),
            priority,
            Some(background_epoch),
        )
        .await;
        (account_id, result)
    })
    .buffered(4)
    .collect::<Vec<_>>()
    .await;
    requests.retain(|(_, result)| !matches!(result, Err(error)
        if error == RELAY_BALANCE_DISABLED || error == BACKGROUND_AUTH_REQUIRED));
    Ok(requests)
}

/// 刷新所有账号配额（自动跳过分组「不刷新」账号）
pub async fn refresh_all_quotas() -> Result<Vec<(String, Result<CodexQuota, String>)>, String> {
    refresh_all_quotas_with_options(
        false,
        crate::modules::codex_quota_refresh_scheduler::RefreshPriority::Manual,
    )
    .await
}

/// 后台自动刷新所有账号配额；运行中的 OAuth 账号由官方 app-server 自己维护凭据，
/// 避免外部轮换 refresh_token 后让已运行进程进入 Auth/relogin。
pub async fn refresh_all_quotas_for_background(
) -> Result<Vec<(String, Result<CodexQuota, String>)>, String> {
    refresh_all_quotas_with_options(
        true,
        crate::modules::codex_quota_refresh_scheduler::RefreshPriority::Background,
    )
    .await
}

async fn refresh_all_quotas_with_options(
    skip_running_oauth_accounts: bool,
    priority: crate::modules::codex_quota_refresh_scheduler::RefreshPriority,
) -> Result<Vec<(String, Result<CodexQuota, String>)>, String> {
    let disabled =
        tokio::task::spawn_blocking(codex_account::load_quota_refresh_disabled_account_ids)
            .await
            .map_err(|error| error.to_string())?;
    let runtime_snapshot = if skip_running_oauth_accounts {
        Some(Arc::new(
            codex_account::CodexQuotaRuntimeSnapshot::capture().await?,
        ))
    } else {
        None
    };
    let running_oauth_account_ids = if let Some(runtime_snapshot) = runtime_snapshot.as_ref() {
        runtime_snapshot
            .running_oauth_account_ids()
            .map(|account_ids| account_ids.clone())
            .unwrap_or_else(|error| {
                logger::log_warn(&format!(
                    "[Codex配额] 无法确认运行中账号，自动刷新将跳过 OAuth 账号: {}",
                    error
                ));
                codex_account::list_accounts()
                    .into_iter()
                    .filter(|account| !account.is_api_key_auth())
                    .map(|account| account.id)
                    .collect()
            })
    } else {
        std::collections::HashSet::new()
    };
    let account_ids: Vec<String> = codex_account::list_accounts()
        .into_iter()
        .filter(|account| supports_quota_refresh_for_priority(account, priority))
        .filter(|account| {
            priority != crate::modules::codex_quota_refresh_scheduler::RefreshPriority::Background
                || !account.frozen
        })
        .filter(|account| !disabled.contains(&account.id))
        .filter(|account| !running_oauth_account_ids.contains(&account.id))
        .map(|account| account.id)
        .collect();
    refresh_quotas_for_account_ids_with_options_and_runtime_snapshot(
        &account_ids,
        false,
        runtime_snapshot,
        priority,
    )
    .await
}

#[cfg(test)]
#[tokio::test]
async fn regression_renewed_entitlement_survives_stale_subscription_detail() {
    let account = CodexAccount::new("a".into(), "a@example.invalid".into(),
        crate::models::codex::CodexTokens {
            id_token: String::new(), access_token: String::new(), refresh_token: None,
        });
    let future = "2099-01-01T00:00:00Z";
    let old = "2020-01-01T00:00:00Z";
    for (error, terminal) in [
        ("订阅明细接口返回错误 403 Forbidden [error_code:account_deactivated]", true),
        ("订阅明细接口返回错误 401 Unauthorized [error_code:token_revoked]", true),
        ("订阅明细接口返回错误 403 Forbidden", false),
        ("订阅明细接口返回错误 500", false),
    ] {
        let snapshot = SubscriptionStatusSnapshot {
            account_id: Some("workspace".into()),
            plan_type: Some("pro".into()),
            subscription_active_until: Some(future.into()),
        };
        let result = resolve_subscription_status_snapshot(&account, snapshot, async |_| Err(error.into())).await;
        assert_eq!(result.err().as_deref(), terminal.then_some(error));
    }
    for (entitlement, detail, expected) in [
        (future, old, future), (future, "2098-01-01T00:00:00Z", "2098-01-01T00:00:00Z"),
        (old, future, future), (old, old, old),
    ] {
        let snapshot = SubscriptionStatusSnapshot {
            account_id: Some("workspace".into()),
            plan_type: Some("chatgptprolite".into()),
            subscription_active_until: Some(entitlement.into()),
        };
        let result = resolve_subscription_status_snapshot(&account, snapshot, async |id| {
            Ok(parse_subscription_snapshot(&json!({"active_until":detail,"plan_type":"prolite"}), id))
        }).await.unwrap();
        assert_eq!(result.subscription_active_until.as_deref(), Some(expected));
    }
}

#[cfg(test)]
mod quota_unauthorized_retry_tests {
    use super::*;
    use crate::models::codex::{CodexAuthMode, CodexTokens};

    fn oauth_account(refresh_token: Option<&str>) -> CodexAccount {
        let mut account = CodexAccount::new(
            "codex_test_account".to_string(),
            "user@example.com".to_string(),
            CodexTokens {
                id_token: "id-token-v1".to_string(),
                access_token: "access-token-v1".to_string(),
                refresh_token: refresh_token.map(str::to_string),
            },
        );
        account.token_generation = 4;
        account
    }

    #[test]
    fn delayed_import_keeps_the_preview_sample_for_only_the_reported_window() {
        let raw = json!({ "rate_limit": { "primary_window": {
            "used_percent": 25, "reset_at": 2_000_000_000, "limit_window_seconds": 18000
        } } });
        let usage: UsageResponse = serde_json::from_value(raw.clone()).unwrap();
        let quota = parse_quota_from_usage(&usage, &raw.to_string()).unwrap();
        let sampled = quota.hourly_sampled_at_ms.expect("preview must timestamp the returned quota");
        let confirmed = sampled / 1000 + 120;
        let mut account = oauth_account(None);
        account.replace_quota_preserving_team_history(quota, confirmed);
        assert_eq!(account.usage_updated_at, Some(confirmed));
        let saved = account.quota.unwrap();
        assert_eq!(saved.hourly_sampled_at_ms, Some(sampled));
        assert_eq!(saved.weekly_sampled_at_ms, None);
    }

    fn sample_fetch_result(weekly_percentage: i32) -> FetchQuotaResult {
        FetchQuotaResult {
            quota: CodexQuota {
                hourly_percentage: 100,
                hourly_reset_time: None,
                hourly_sampled_at_ms: None,
                weekly_sampled_at_ms: None,
                early_primary_reset: None,
                hourly_window_minutes: Some(300),
                hourly_window_present: Some(true),
                weekly_percentage,
                weekly_reset_time: None,
                weekly_window_minutes: Some(10080),
                weekly_window_present: Some(true),
                reset_credits_available: None,
                reset_credits: Vec::new(),
                reset_credits_next_expires_at: None,
                raw_data: None,
            },
            plan_type: Some("pro".to_string()),
        }
    }

    #[test]
    fn business_usage_survives_team_subscription_only_for_the_same_workspace() {
        let expiry = "2099-01-01T00:00:00Z";
        let refresh = |account: &mut CodexAccount, workspace: &str, plan: &str| {
            apply_subscription_snapshot(account, SubscriptionStatusSnapshot {
                account_id: Some(workspace.into()),
                plan_type: Some(plan.into()),
                subscription_active_until: Some(expiry.into()),
            });
        };
        for plan in ["business", "self_serve_business_usage_based"] {
            let mut account = oauth_account(None);
            account.account_id = Some("workspace".into());
            account.user_id = Some("user".into());
            account.plan_type = Some(plan.into());
            let mut quota = sample_fetch_result(70).quota;
            quota.raw_data = Some(json!({"plan_type": plan}));
            account.quota = Some(quota);
            assert!(!keep_business_usage_plan(&account, None, Some("team")));
            assert!(!keep_business_usage_plan(&account, Some("workspace"), Some("free")));
            refresh(&mut account, "workspace", "team");
            assert_eq!(account.plan_type.as_deref(), Some(plan));
            assert_eq!(account.subscription_active_until.as_deref(), Some(expiry));

            for raw in [
                None,
                Some(json!({"plan_type":"team"})),
                Some(json!({"plan_type":plan,"account_id":"other"})),
                Some(json!({"plan_type":plan,"user_id":"other"})),
            ] {
                let mut changed = account.clone();
                changed.quota.as_mut().unwrap().raw_data = raw;
                refresh(&mut changed, "workspace", "team");
                assert_eq!(changed.plan_type.as_deref(), Some("team"));
            }
            let mut other = account.clone();
            refresh(&mut other, "other", "team");
            assert_eq!(other.plan_type.as_deref(), Some("team"));
            refresh(&mut account, "workspace", "enterprise");
            assert_eq!(account.plan_type.as_deref(), Some("enterprise"));
        }
    }

    #[test]
    fn retryable_unauthorized_classifier_matches_only_retryable_401_api_errors() {
        assert!(is_retryable_quota_unauthorized_error(
            "API 返回错误 401 Unauthorized [error_code:token_expired] [body_len:149]"
        ));
        assert!(is_retryable_quota_unauthorized_error(
            "API 返回错误 401 Unauthorized [body_len:0]"
        ));
        assert!(is_retryable_quota_unauthorized_error(
            "API 返回错误 401 Unauthorized [error_code:invalid_token]"
        ));

        for terminal in [
            "API 返回错误 401 Unauthorized [error_code:token_revoked]",
            "API 返回错误 401 Unauthorized [error_code:token_invalidated]",
            "API 返回错误 401 Unauthorized [error_code:deactivated_workspace]",
            "API 返回错误 401 Unauthorized [error_code:account_deactivated]",
            "API 返回错误 500 Internal Server Error [body_len:401]",
            "API 返回错误 403 Forbidden [cf-ray:abc401def]",
            "API 返回错误 4010 Custom",
        ] {
            assert!(
                !is_retryable_quota_unauthorized_error(terminal),
                "unexpected retryable match for: {terminal}"
            );
        }
    }

    #[test]
    fn local_proxy_error_strips_401_refresh_prefix() {
        assert!(is_local_proxy_error(
            "配额接口返回 401，刷新 Token 失败: PROXY_RUNTIME_BUSY"
        ));
        assert!(!is_local_proxy_error(
            "配额接口返回 401，刷新 Token 失败: refresh_token_expired"
        ));
    }

    #[tokio::test]
    async fn retries_once_after_401_token_expired_and_succeeds_with_refreshed_account() {
        let mut account = oauth_account(Some("rt-v1"));
        let mut fetch_tokens = Vec::new();
        let mut observed_generations = Vec::new();

        let (result, _) = fetch_quota_with_unauthorized_retry(
            &mut account,
            false,
            async |current| {
                fetch_tokens.push(current.tokens.access_token.clone());
                if fetch_tokens.len() == 1 {
                    Err(
                        "API 返回错误 401 Unauthorized [error_code:token_expired] [body_len:149]"
                            .to_string(),
                    )
                } else {
                    Ok(sample_fetch_result(88))
                }
            },
            async |current, observed_generation| {
                observed_generations.push(observed_generation);
                current.tokens.access_token = "access-token-v2".to_string();
                current.token_generation += 1;
                Ok(())
            },
        )
        .await
        .expect("retry after 401 refresh should succeed");

        assert_eq!(result.quota.weekly_percentage, 88);
        assert_eq!(fetch_tokens, vec!["access-token-v1", "access-token-v2"]);
        assert_eq!(observed_generations, vec![4]);
        assert_eq!(account.token_generation, 5);
    }

    #[tokio::test]
    async fn retries_at_most_once_when_refreshed_token_still_returns_401() {
        let mut account = oauth_account(Some("rt-v1"));
        let mut fetch_count = 0usize;
        let mut refresh_count = 0usize;

        let Err((failure, _)) = fetch_quota_with_unauthorized_retry(
            &mut account,
            false,
            async |_| {
                fetch_count += 1;
                Err(format!(
                    "API 返回错误 401 Unauthorized [error_code:token_expired] [attempt:{}]",
                    fetch_count
                ))
            },
            async |current, _| {
                refresh_count += 1;
                current.tokens.access_token = "access-token-v2".to_string();
                current.token_generation += 1;
                Ok(())
            },
        )
        .await
        else {
            panic!("expected retry failure");
        };

        assert_eq!(fetch_count, 2);
        assert_eq!(refresh_count, 1);
        match failure {
            QuotaFetchFailure::Fetch(error) => assert!(error.contains("[attempt:2]")),
            other => panic!("unexpected failure variant: {other:?}"),
        }
    }

    #[tokio::test]
    async fn refresh_failure_after_401_preserves_initial_api_error_for_persistence() {
        let mut account = oauth_account(Some("rt-v1"));
        let mut fetch_count = 0usize;

        let Err((failure, _)) = fetch_quota_with_unauthorized_retry(
            &mut account,
            false,
            async |_| {
                fetch_count += 1;
                Err("API 返回错误 401 Unauthorized [error_code:token_expired]".to_string())
            },
            async |_, _| {
                Err("配额接口返回 401，刷新 Token 失败: Codex 登录授权已过期".to_string())
            },
        )
        .await
        else {
            panic!("expected refresh failure");
        };

        assert_eq!(fetch_count, 1);
        match failure {
            QuotaFetchFailure::RefreshAfterUnauthorized {
                initial_error,
                refresh_error,
            } => {
                assert!(initial_error.starts_with("API 返回错误 401 Unauthorized"));
                assert!(refresh_error.contains("配额接口返回 401，刷新 Token 失败"));
            }
            QuotaFetchFailure::Fetch(error) => {
                panic!("expected RefreshAfterUnauthorized, got {error}")
            }
        }
    }

    #[tokio::test]
    async fn skips_refresh_for_terminal_revocations_and_ineligible_accounts() {
        let mut cases = Vec::new();

        let revoked_err = "API 返回错误 401 Unauthorized [error_code:token_revoked]";
        cases.push((oauth_account(Some("rt-v1")), false, revoked_err));

        let mut web_session = oauth_account(Some("rt-v1"));
        web_session.token_source_mode = "chatgpt_web_session".to_string();
        let expired_err = "API 返回错误 401 Unauthorized [error_code:token_expired]";
        cases.push((web_session, false, expired_err));

        let mut no_refresh_token = oauth_account(None);
        no_refresh_token.tokens.refresh_token = Some("   ".to_string());
        cases.push((no_refresh_token, false, expired_err));

        let mut already_requires_reauth = oauth_account(Some("rt-v1"));
        already_requires_reauth.requires_reauth = true;
        cases.push((already_requires_reauth, false, expired_err));

        let mut api_key = oauth_account(Some("rt-v1"));
        api_key.auth_mode = CodexAuthMode::Apikey;
        cases.push((api_key, false, expired_err));

        cases.push((oauth_account(Some("rt-v1")), true, expired_err));

        for (mut account, already_refreshed, error_message) in cases {
            let mut refreshed = false;
            let result = fetch_quota_with_unauthorized_retry(
                &mut account,
                already_refreshed,
                async |_| Err(error_message.to_string()),
                async |_, _| {
                    refreshed = true;
                    Ok(())
                },
            )
            .await;

            assert!(result.is_err());
            assert!(
                !refreshed,
                "refresh must not run for an ineligible account"
            );
        }
    }

    #[test]
    fn subscription_terminal_auth_error_marks_requires_reauth_only_for_terminal_401_403() {
        for terminal in [
            "订阅账号信息接口返回错误 401 Unauthorized [error_code:token_revoked]",
            "订阅账号信息接口返回错误 401 Unauthorized [error_code:token_invalidated]",
            "订阅账号信息接口返回错误 403 Forbidden [error_code:account_deactivated]",
            "订阅信息接口返回错误 401 Unauthorized [error_code:deactivated_workspace]",
        ] {
            let mut account = oauth_account(Some("rt-v1"));
            apply_subscription_query_error(&mut account, terminal);
            assert!(account.requires_reauth, "{terminal}");
            assert!(account.reauth_reason.is_some(), "{terminal}");
            assert!(
                codex_account::is_account_background_auth_blocked(&account),
                "{terminal}"
            );
        }

        for non_terminal in [
            "订阅账号信息接口返回错误 401 Unauthorized [error_code:token_expired]",
            "订阅账号信息接口返回错误 403 Forbidden [cf-ray:abc]",
            "订阅账号信息接口返回错误 400 Bad Request [body:account_deactivated]",
            "订阅账号信息接口返回错误 429 Too Many Requests",
            "订阅账号信息接口返回错误 500 Internal Server Error",
        ] {
            let mut account = oauth_account(Some("rt-v1"));
            apply_subscription_query_error(&mut account, non_terminal);
            assert!(!account.requires_reauth, "{non_terminal}");
            assert!(account.reauth_reason.is_none(), "{non_terminal}");
        }
    }

    #[test]
    fn background_quota_refresh_skips_auth_blocked_but_manual_remains_available() {
        use crate::modules::codex_quota_refresh_scheduler::RefreshPriority;

        let healthy = oauth_account(Some("rt-v1"));
        let mut reauth = oauth_account(Some("rt-v1"));
        reauth.requires_reauth = true;
        reauth.reauth_reason = Some("Token 刷新失败: error_code=invalid_grant".into());

        let mut deactivated = oauth_account(Some("rt-v1"));
        deactivated.quota_error = Some(CodexQuotaErrorInfo {
            code: Some("account_deactivated".into()),
            message: "API 返回错误 403 Forbidden [error_code:account_deactivated]".into(),
            timestamp: 1,
        });

        assert!(supports_quota_refresh_for_priority(&healthy, RefreshPriority::Background));
        assert!(!supports_quota_refresh_for_priority(&reauth, RefreshPriority::Background));
        assert!(!supports_quota_refresh_for_priority(&deactivated, RefreshPriority::Background));

        assert!(supports_quota_refresh_for_priority(&healthy, RefreshPriority::Manual));
        assert!(supports_quota_refresh_for_priority(&reauth, RefreshPriority::Manual));
        assert!(supports_quota_refresh_for_priority(&deactivated, RefreshPriority::Manual));
    }

    #[tokio::test]
    async fn subscription_401_persists_reauth_skips_next_round_and_recovers_on_reauth() {
        let Some(_) = crate::modules::account_storage_tests::isolated_data(concat!(
            module_path!(),
            "::subscription_401_persists_reauth_skips_next_round_and_recovers_on_reauth"
        )) else {
            return;
        };
        let email = "sub-revoked@example.invalid";
        let make_tokens = |generation: &str| {
            use base64::Engine as _;
            let payload = json!({
                "email": email,
                "exp": 4102444800_i64,
                "https://api.openai.com/auth": {
                    "chatgpt_user_id": "user-a",
                    "account_id": "ws-a",
                    "organization_id": "org-a",
                    "chatgpt_plan_type": "team"
                }
            });
            let token = format!(
                "header.{}.{generation}",
                base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload.to_string())
            );
            CodexTokens {
                access_token: token.clone(),
                id_token: token,
                refresh_token: Some(generation.into()),
            }
        };
        let original = codex_account::upsert_account(make_tokens("gen-1")).unwrap();
        let mut failed = original.clone();
        failed.subscription_query_last_attempt_at = Some(100);
        apply_subscription_query_error(
            &mut failed,
            "订阅账号信息接口返回错误 401 Unauthorized [error_code:token_revoked]",
        );
        let saved = codex_account::save_subscription_refresh(&original, &failed).unwrap();
        assert!(saved.requires_reauth);
        assert!(saved
            .reauth_reason
            .as_deref()
            .is_some_and(|r| r.contains("token_revoked")));
        assert!(codex_account::is_account_background_auth_blocked(&saved));

        assert_eq!(
            refresh_account_quota_background(&saved.id).await.unwrap_err(),
            BACKGROUND_AUTH_REQUIRED,
        );
        // Background batch refresh skips the blocked account cleanly.
        let batch = refresh_quotas_for_account_ids_in_background(&[saved.id.clone()], false)
            .await
            .unwrap();
        assert!(batch.is_empty());

        // Re-login clears requires_reauth, reauth_reason, and stale terminal subscription error.
        let renewed =
            codex_account::upsert_account_for_reauth(make_tokens("gen-2"), &saved.id).unwrap();
        assert!(!renewed.requires_reauth);
        assert!(renewed.reauth_reason.is_none());
        assert!(renewed.subscription_query_last_error.is_none());
        assert!(!codex_account::is_account_background_auth_blocked(&renewed));

        // A late stale subscription failure from gen-1 cannot poison gen-2.
        assert_eq!(
            codex_account::save_subscription_refresh(&original, &failed).unwrap_err(),
            "CODEX_STALE_QUOTA_REQUEST"
        );
        assert!(!codex_account::load_account(&saved.id)
            .unwrap()
            .requires_reauth);
    }
}
