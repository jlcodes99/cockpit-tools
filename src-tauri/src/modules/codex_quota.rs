use crate::models::codex::{CodexAccount, CodexQuota, CodexQuotaErrorInfo, CodexResetCredit};
#[path = "codex_reset_credit_history.rs"]
pub mod reset_history;
use crate::modules::{
    codex_account, codex_agent_identity, codex_reset_credit_policy as reset_credit_policy, logger,
};
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION, REFERER, USER_AGENT};
use reqwest::{Method, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;

// 使用 wham/usage 端点（Quotio 使用的）
const USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";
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

/// 主动重置次数
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ResetCreditsInfo {
    available_count: Option<i64>,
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
    rate_limit_reset_credits: Option<ResetCreditsInfo>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CodexResetCreditsSnapshot {
    pub(crate) available_count: Option<i64>,
    pub(crate) credits: Vec<CodexResetCredit>,
    pub(crate) next_expires_at: Option<i64>,
    // Never select using the lenient display parser: malformed timestamps and
    // scalar IDs on available cards must not become spendable non-expiring cards.
    #[serde(skip)]
    pub(crate) selection: Result<Vec<reset_credit_policy::ResetCreditCandidate>, ()>,
}

pub(crate) fn select_reset_credit(
    snapshot: &CodexResetCreditsSnapshot,
    now: i64,
) -> Result<String, String> {
    use crate::modules::codex_reset_automation::message;
    let candidates = snapshot
        .selection
        .as_ref()
        .map_err(|_| message("selectionUnavailable"))?;
    reset_credit_policy::select_earliest(candidates, now)
        .map(str::to_owned)
        .ok_or_else(|| {
            message(if snapshot.available_count.is_some_and(|count| count > 0) {
                "selectionUnavailable"
            } else {
                "noCredits"
            })
        })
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
    reset_credit_policy::parse_timestamp_value(value)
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
    let status = credit
        .status
        .as_deref()
        .or(credit.raw_status.as_deref())
        .unwrap_or("available")
        .trim()
        .to_ascii_lowercase();
    if matches!(
        status.as_str(),
        "redeemed" | "used" | "consumed" | "expired"
    ) {
        return false;
    }

    credit
        .expires_at
        .map(|timestamp| timestamp > now_timestamp())
        .unwrap_or(true)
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
            &["redeemed_at", "used_at", "consumed_at", "redeemedAt"],
        ),
        raw_status,
    })
}

fn parse_reset_credits_snapshot(payload: serde_json::Value) -> CodexResetCreditsSnapshot {
    let credits = payload
        .get("credits")
        .or_else(|| payload.get("data").and_then(|data| data.get("credits")))
        .and_then(|value| value.as_array())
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
        .or_else(|| {
            Some(
                credits
                    .iter()
                    .filter(|credit| is_available_reset_credit(credit))
                    .count() as i64,
            )
        });

    let next_expires_at = credits
        .iter()
        .filter(|credit| is_available_reset_credit(credit))
        .filter_map(|credit| credit.expires_at)
        .min();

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
    snapshot.subscription_active_until = subscriptions
        .subscription_active_until
        .or(snapshot.subscription_active_until);
    Ok(snapshot)
}

async fn refresh_subscription_state(account: &mut CodexAccount) -> Result<(), String> {
    account.subscription_query_last_attempt_at = Some(now_timestamp());
    account.subscription_query_next_retry_at = None;
    let snapshot = match fetch_subscription_status_snapshot(account).await {
        Ok(snapshot) => snapshot,
        Err(error) => {
            account.subscription_query_last_error = Some(error.clone());
            return Err(error);
        }
    };

    apply_subscription_snapshot(account, snapshot);
    Ok(())
}

fn apply_subscription_snapshot(account: &mut CodexAccount, snapshot: SubscriptionStatusSnapshot) {
    let is_free = snapshot.is_free_without_active_subscription();
    if snapshot.account_id.is_some() {
        account.account_id = snapshot.account_id;
    }
    if snapshot.plan_type.is_some() {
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

    let quota = parse_quota_from_usage(&usage, &body)?;
    let plan_type = usage.plan_type.clone();

    restrictions::observe_account(account, restrictions::QUOTA, "usage_response", observation_started, false).await;
    Ok(FetchQuotaResult { quota, plan_type })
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

    Ok(CodexQuota {
        hourly_percentage,
        hourly_reset_time,
        hourly_window_minutes,
        hourly_window_present: Some(primary_window.is_some()),
        weekly_percentage,
        weekly_reset_time,
        weekly_window_minutes,
        weekly_window_present: Some(secondary_window.is_some()),
        reset_credits_available: usage
            .rate_limit_reset_credits
            .as_ref()
            .and_then(|credits| credits.available_count),
        reset_credits: Vec::new(),
        reset_credits_next_expires_at: None,
        raw_data,
    })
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
    !account.is_api_key_auth() || (is_new_api_account(account) && !relay_balance_disabled())
}

fn supports_quota_refresh_for_priority(
    account: &CodexAccount,
    priority: crate::modules::codex_quota_refresh_scheduler::RefreshPriority,
) -> bool {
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
    // The WorkBuddy refresh can commit cached-data error state before returning.
    // Notify both pages on success and failure without inventing a Codex quota.
    if let Some(app) = crate::get_app_handle() {
        use tauri::Emitter;
        let _ = app.emit(
            "accounts:changed",
            json!({"platformId": "workbuddy", "accountId": source_id, "reason": "refresh"}),
        );
    }
    result?;
    Ok(workbuddy_quota_unavailable())
}

// Explicit presence flags mean callers cannot interpret zeroes as exhausted windows.
fn workbuddy_quota_unavailable() -> CodexQuota {
    CodexQuota {
        hourly_percentage: 0,
        hourly_reset_time: None,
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
    let client = reqwest::Client::new();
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

    match fetch_reset_credits(&account).await {
        Ok(snapshot) => Ok(snapshot),
        Err(error) if !account.is_agent_identity_auth() && is_unauthorized_error(&error) => {
            refresh_account_tokens(&mut account, "主动重置记录接口返回 401").await?;
            check_reset_identity(&account, expected_identity)?;
            sync_subscription_expiry_from_current_id_token(&mut account);
            codex_account::save_account_preserving_egress_proxy(&account)?;
            fetch_reset_credits(&account).await
        }
        Err(error) => Err(error),
    }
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ResetCreditConsumeError {
    /// HTTP 401 Unauthorized: eligible for one token-refresh retry with the exact same pair.
    Unauthorized(String),
    /// Ambiguous transport/timeout/5xx/unknown-200/in-progress error: keep pending pair.
    Ambiguous(String),
    /// Server definitively rejected the request without redeeming: safe to clear pending.
    DefinitiveRejection(String),
}

impl ResetCreditConsumeError {
    pub(crate) fn as_message(&self) -> &str {
        match self {
            Self::Unauthorized(msg) | Self::Ambiguous(msg) | Self::DefinitiveRejection(msg) => msg,
        }
    }

    pub(crate) fn into_message(self) -> String {
        match self {
            Self::Unauthorized(msg) | Self::Ambiguous(msg) | Self::DefinitiveRejection(msg) => msg,
        }
    }

    pub(crate) fn is_definitive_rejection(&self) -> bool {
        matches!(self, Self::DefinitiveRejection(_))
    }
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
    check_reset_identity(account, Some(expected_identity))
        .map_err(ResetCreditConsumeError::Ambiguous)?;
    let request_body = reset_credit_policy::consume_body(redeem_request_id, credit_id)
        .map_err(|_| {
            ResetCreditConsumeError::Ambiguous(crate::modules::codex_reset_automation::message(
                "selectionUnavailable",
            ))
        })?;
    let response = send_codex_api_request(
        account,
        Method::POST,
        RESET_CREDITS_CONSUME_URL,
        Some(&request_body),
    )
    .await
    .map_err(|error| ResetCreditConsumeError::Ambiguous(format!("请求主动重置失败: {}", error)))?;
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
        return parse_reset_credit_consume_response(&body)
            .map_err(ResetCreditConsumeError::Ambiguous);
    }

    let detail_code = extract_detail_code_from_body(&body);
    let rejection_code = detail_code
        .clone()
        .or_else(|| reset_credit_policy::extract_consume_rejection_code(&body));
    let mut error_message = format!("主动重置接口返回错误 {}", status);
    if let Some(code) = detail_code {
        error_message.push_str(&format!(" [error_code:{}]", code));
    }
    error_message.push_str(&format!(" [body_len:{}]", body.len()));
    append_http_error_diagnostics(&mut error_message, &headers, &body);

    if status == StatusCode::UNAUTHORIZED {
        Err(ResetCreditConsumeError::Unauthorized(error_message))
    } else if reset_credit_policy::is_definitive_consume_rejection(
        status.as_u16(),
        rejection_code.as_deref(),
        credit_id.is_some(),
    ) {
        Err(ResetCreditConsumeError::DefinitiveRejection(error_message))
    } else {
        Err(ResetCreditConsumeError::Ambiguous(error_message))
    }
}

fn is_unauthorized_error(message: &str) -> bool {
    message.contains("401") || message.contains(&StatusCode::UNAUTHORIZED.to_string())
}

pub async fn consume_reset_credit(account_id: &str) -> Result<(), String> {
    crate::modules::codex_reset_automation::consume_manual(account_id).await
}

pub(crate) async fn consume_reset_credit_with_request_id(
    account_id: &str,
    redeem_request_id: &str,
    expected_identity: &str,
    credit_id: Option<&str>,
) -> Result<ResetCreditConsumeResponse, ResetCreditConsumeError> {
    // Validate even in explicit mock mode, without weakening the saved shape.
    reset_credit_policy::consume_body(redeem_request_id, credit_id).map_err(|_| {
        ResetCreditConsumeError::Ambiguous(crate::modules::codex_reset_automation::message(
            "selectionUnavailable",
        ))
    })?;
    let mut account = codex_account::prepare_account_for_injection(account_id)
        .await
        .map_err(ResetCreditConsumeError::Ambiguous)?;
    check_reset_identity(&account, Some(expected_identity))
        .map_err(ResetCreditConsumeError::Ambiguous)?;
    if account.is_api_key_auth() {
        return Err(ResetCreditConsumeError::Ambiguous(
            "API Key 账号不支持主动重置额度".to_string(),
        ));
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
        refresh_account_tokens(&mut account, "主动重置前 Token 已过期")
            .await
            .map_err(ResetCreditConsumeError::Ambiguous)?;
        check_reset_identity(&account, Some(expected_identity))
            .map_err(ResetCreditConsumeError::Ambiguous)?;
        sync_subscription_expiry_from_current_id_token(&mut account);
        codex_account::save_account_preserving_egress_proxy(&account)
            .map_err(ResetCreditConsumeError::Ambiguous)?;
    }

    match post_reset_credit_once(&account, redeem_request_id, expected_identity, credit_id).await {
        Ok(outcome) => Ok(outcome),
        Err(ResetCreditConsumeError::Unauthorized(_)) if !account.is_agent_identity_auth() => {
            refresh_account_tokens(&mut account, "主动重置接口返回 401")
                .await
                .map_err(ResetCreditConsumeError::Ambiguous)?;
            check_reset_identity(&account, Some(expected_identity))
                .map_err(ResetCreditConsumeError::Ambiguous)?;
            sync_subscription_expiry_from_current_id_token(&mut account);
            codex_account::save_account_preserving_egress_proxy(&account)
                .map_err(ResetCreditConsumeError::Ambiguous)?;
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
            let source =
                crate::modules::workbuddy_account::refresh_account_token(&source_id).await?;
            if let Some(error) = source.quota_query_last_error {
                return Err(error);
            }
            Ok(())
        })
        .await;
    }
    if account.is_api_key_auth() {
        if is_new_api_account(&account) {
            if account_relay_balance_disabled(&account) {
                return Err(RELAY_BALANCE_DISABLED.into());
            }
            let result = match fetch_new_api_quota(&account).await {
                Ok(result) => result,
                Err(e) => {
                    if write_quota_error(&mut account, e.clone()) {
                        if let Err(save_err) = codex_account::save_account_preserving_egress_proxy(&account) {
                            logger::log_warn(&format!("写入 Cockpit Api 配额错误失败: {}", save_err));
                        }
                    }
                    return Err(e);
                }
            };
            if result.plan_type.is_some() {
                sync_subscription_from_token(&mut account, result.plan_type.clone(), None);
            }
            account.replace_quota_preserving_team_history(result.quota.clone(), now_timestamp());
            account.quota_error = None;
            account.usage_updated_at = Some(now_timestamp());
            codex_account::save_account_preserving_egress_proxy(&account)?;
            crate::modules::codex_quota_sync::publish(&account);
            return Ok(result.quota);
        }
        return Err("API Key 账号不支持刷新配额，请在网页端查看。".to_string());
    }
    if account.is_agent_identity_auth() {
        let query_started = std::time::Instant::now();
        let result = match fetch_quota(&account).await {
            Ok(result) => result,
            Err(error) => {
                let saved_error = error.clone();
                let saved = tokio::task::spawn_blocking(move || {
                    codex_account::save_quota_sync_failure(&account, saved_error, query_started)
                })
                .await;
                if !matches!(saved, Ok(Ok(()))) {
                    logger::log_warn(
                        "[Codex Quota Sync] failed to persist Agent Identity refresh failure",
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
    if crate::modules::codex_oauth::is_token_expired(&account.tokens.access_token) {
        match refresh_account_tokens(&mut account, "Token 已过期").await {
            Ok(()) => {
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

    let quota_query_started = std::time::Instant::now();
    let result = match fetch_quota(&account).await {
        Ok(result) => result,
        Err(e) => {
            let error = e.clone();
            let saved = tokio::task::spawn_blocking(move || {
                codex_account::save_quota_sync_failure(&account, error, quota_query_started)
            })
            .await;
            if !matches!(saved, Ok(Ok(()))) {
                logger::log_warn("[Codex Quota Sync] failed to persist refresh failure");
            }
            return Err(e);
        }
    };

    // Commit only quota fields against the current credential/workspace identity.
    let fresh_quota = result.quota.clone();
    let fresh_plan = result.plan_type.clone();
    tokio::task::spawn_blocking(move || {
        codex_account::save_refreshed_quota(&account, fresh_quota, fresh_plan, quota_query_started)
    })
    .await
    .map_err(|e| e.to_string())??;
    crate::modules::codex_local_access::confirm_gateway_quota_refresh(
        account_id, &result.quota, quota_query_started,
    );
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

pub(crate) async fn refresh_account_quota_unqueued(
    account_id: &str,
    runtime_snapshot: Option<&codex_account::CodexQuotaRuntimeSnapshot>,
) -> Result<CodexQuota, String> {
    let account = codex_account::load_account(account_id)
        .ok_or_else(|| format!("账号不存在: {}", account_id))?;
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

    let needs_runtime_snapshot = unique_ids.iter().any(|account_id| {
        codex_account::load_account(account_id).is_some_and(|account| {
            !account.is_api_key_auth()
                && !account.is_agent_identity_auth()
                && !account.is_web_session_auth()
        })
    });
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
    requests.retain(|(_, result)| !matches!(result, Err(error) if error == RELAY_BALANCE_DISABLED));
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
mod tests {
    use super::{
        attach_runtime_snapshot_to_account_ids, build_codex_api_headers, is_local_proxy_error,
        normalize_http_error_body_for_display, normalize_remaining_percentage, write_quota_error,
        parse_account_check_snapshot, parse_reset_credits_snapshot,
        send_codex_api_request_with_agent_auth_base_url, WindowInfo, CODEX_DESKTOP_ORIGINATOR,
        HTTP_ERROR_BODY_DISPLAY_MAX_CHARS,
    };
    use crate::models::codex::{CodexAccount, CodexAgentIdentity, CodexTokens};
    use base64::{engine::general_purpose, Engine as _};
    use ed25519_dalek::{pkcs8::EncodePrivateKey, SigningKey};
    use rand::rngs::OsRng;
    use reqwest::header::{REFERER, USER_AGENT};
    use reqwest::Method;
    use serde_json::json;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn batch_quota_jobs_share_one_runtime_snapshot() {
        let runtime_snapshot =
            Arc::new(crate::modules::codex_account::CodexQuotaRuntimeSnapshot::empty());
        let jobs = attach_runtime_snapshot_to_account_ids(
            vec!["account-a".to_string(), "account-b".to_string()],
            runtime_snapshot.clone(),
        );

        assert_eq!(jobs.len(), 2);
        assert!(jobs
            .iter()
            .all(|(_, snapshot)| Arc::ptr_eq(snapshot, &runtime_snapshot)));
    }

    fn agent_identity_test_account() -> CodexAccount {
        let signing_key = SigningKey::generate(&mut OsRng);
        let private_key = signing_key.to_pkcs8_der().expect("encode PKCS#8");
        let mut account = CodexAccount::new(
            format!("agent-quota-{}", uuid::Uuid::new_v4()),
            "agent@example.com".to_string(),
            CodexTokens {
                id_token: String::new(),
                access_token: String::new(),
                refresh_token: None,
            },
        );
        account.account_id = Some("team-test".to_string());
        account.agent_identity = Some(CodexAgentIdentity {
            agent_runtime_id: "runtime-test".to_string(),
            agent_private_key: general_purpose::STANDARD.encode(private_key.as_bytes()),
            task_id: Some("task-old".to_string()),
            account_id: "team-test".to_string(),
            chatgpt_user_id: "user-test".to_string(),
            email: Some(account.email.clone()),
            plan_type: Some("k12".to_string()),
            chatgpt_account_is_fedramp: true,
        });
        account
    }

    fn subscription_test_account() -> CodexAccount {
        CodexAccount::new(
            "subscription-test".to_string(),
            "subscription@example.com".to_string(),
            CodexTokens {
                id_token: String::new(),
                access_token: String::new(),
                refresh_token: None,
            },
        )
    }

    #[tokio::test]
    async fn codex_profile_lifetime_tokens_uses_the_selected_oauth_and_exact_total() {
        let _env_guard = crate::modules::test_support::env_lock().lock().unwrap();
        let mut account = subscription_test_account();
        account.id = format!("profile-usage-{}", uuid::Uuid::new_v4());
        account.tokens.access_token = "synthetic-profile-oauth".into();
        account.account_id = Some("selected-workspace".into());
        account.egress_proxy_disabled = true;
        crate::modules::codex_account::save_account(&account).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/backend-api/wham/profiles/me", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            for (status, body) in [
                ("200 OK", r#"{"stats":{"lifetime_tokens":630000000,"peak_daily_tokens":11}}"#),
                ("200 OK", r#"{"stats":{"lifetime_tokens":0}}"#),
                ("200 OK", r#"{"stats":{"lifetime_tokens":null,"peak_daily_tokens":11}}"#),
                ("200 OK", r#"{"metadata":{"stats_error":"temporarily unavailable"}}"#),
                ("401 Unauthorized", r#"{"error":"synthetic upstream body"}"#),
                ("200 OK", r#"{"stats":{"lifetime_tokens":-7}}"#),
            ] {
                let (mut stream, _) = listener.accept().await.unwrap();
                let request = read_test_http_request(&mut stream).await.to_ascii_lowercase();
                assert!(request.starts_with("get /backend-api/wham/profiles/me http/"));
                assert!(request.contains("authorization: bearer synthetic-profile-oauth\r\n"));
                assert!(request.contains("chatgpt-account-id: selected-workspace\r\n"));
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).await.unwrap();
            }
        });
        assert_eq!(super::fetch_profile_lifetime_tokens_at(&account, &url).await, Ok(Some(630_000_000)));
        assert_eq!(super::fetch_profile_lifetime_tokens_at(&account, &url).await, Ok(Some(0)));
        assert_eq!(super::fetch_profile_lifetime_tokens_at(&account, &url).await, Ok(None));
        assert_eq!(super::fetch_profile_lifetime_tokens_at(&account, &url).await, Ok(None));
        assert_eq!(
            super::fetch_profile_lifetime_tokens_at(&account, &url).await,
            Err("CODEX_PROFILE_USAGE_HTTP_401".into())
        );
        assert_eq!(
            super::fetch_profile_lifetime_tokens_at(&account, &url).await,
            Err("CODEX_PROFILE_USAGE_INVALID_RESPONSE".into())
        );
        server.await.unwrap();
        account.auth_mode = crate::models::codex::CodexAuthMode::Apikey;
        assert_eq!(
            super::fetch_profile_lifetime_tokens_at(&account, &url).await,
            Err("CODEX_PROFILE_USAGE_OAUTH_REQUIRED".into())
        );
    }

    #[test]
    fn quota_sync_rejects_an_upstream_identity_mismatch() {
        let mut account = subscription_test_account();
        account.account_id = Some("workspace-a".into());
        account.user_id = Some("user-a".into());
        assert!(super::validate_usage_identity(&account, r#"{"account_id":"workspace-a","user_id":"user-a"}"#).is_ok());
        assert!(super::validate_usage_identity(&account, r#"{"account_id":"workspace-b","user_id":"user-a"}"#).is_err());
        assert!(super::validate_usage_identity(&account, r#"{"account_id":"workspace-a","user_id":"user-b"}"#).is_err());
        assert!(super::validate_usage_identity(&account, r#"{"rate_limit":{}}"#).is_ok());
    }

    fn cached_quota_test_account() -> CodexAccount {
        let mut account = subscription_test_account();
        account.quota = Some(
            serde_json::from_value(json!({
                "hourly_percentage": 83,
                "weekly_percentage": 41,
                "weekly_reset_time": 123456789,
                "reset_credits_available": 2,
                "raw_data": { "cached": true }
            }))
            .expect("cached quota"),
        );
        account.usage_updated_at = Some(123456000);
        account
    }

    #[test]
    fn local_proxy_errors_preserve_cached_quota_without_persistence() {
        for error in [
            "PROXY_RUNTIME_LIMIT",
            "PROXY_RUNTIME_BUSY",
            "PROXY_RUNTIME_CAPACITY",
            "PROXY_RUNTIME_READ_TIMEOUT",
            "PROXY_RUNTIME_FAILED",
            "PROXY_RUNTIME_NOT_READY",
            "PROXY_ENGINE_TIMEOUT",
            "PROXY_ENGINE_START_FAILED",
            "PROXY_ENGINE_CONFIG_INVALID",
            "PROXY_ENGINE_MISSING",
            "PROXY_CLIENT_FAILED",
            "PROXY_STATUS_FAILED",
            "PROXY_INVALID_URL",
            "PROXY_RESOURCE_SELECTION_REQUIRED",
            "UNIFIED_PROXY_LOADING",
            "UNIFIED_PROXY_TIMEOUT",
            "ENGINE_INSTALL_BUSY",
            "Token 已过期且刷新失败: PROXY_RUNTIME_BUSY",
            "Token 已过期，刷新 Token 失败: PROXY_RUNTIME_READ_TIMEOUT",
            "Token 已过期，刷新 Token 失败: Token 已过期且刷新失败: PROXY_RUNTIME_LIMIT",
        ] {
            let mut account = cached_quota_test_account();
            let before = serde_json::to_value(&account).unwrap();
            assert!(is_local_proxy_error(error), "{error}");
            assert!(!write_quota_error(&mut account, error.into()), "{error}");
            assert_eq!(serde_json::to_value(&account).unwrap(), before, "{error}");
        }
    }

    #[test]
    fn local_proxy_errors_preserve_genuine_upstream_error() {
        let mut account = cached_quota_test_account();
        assert!(write_quota_error(
            &mut account,
            "API 返回错误 401 Unauthorized [error_code:token_expired]".into()
        ));
        let before = serde_json::to_value(&account).unwrap();
        assert!(!write_quota_error(
            &mut account,
            "PROXY_RUNTIME_BUSY".into()
        ));
        assert_eq!(serde_json::to_value(&account).unwrap(), before);
    }

    #[test]
    fn upstream_access_revocation_marks_reauth_without_losing_cached_quota() {
        let mut account = cached_quota_test_account();
        let quota = serde_json::to_value(&account.quota).unwrap();
        let tokens = serde_json::to_value(&account.tokens).unwrap();
        assert!(write_quota_error(
            &mut account,
            "API error 401 [error_code:token_revoked]".into()
        ));
        assert!(account.requires_reauth);
        assert!(account.reauth_reason.is_some());
        assert_eq!(serde_json::to_value(&account.quota).unwrap(), quota);
        assert_eq!(serde_json::to_value(&account.tokens).unwrap(), tokens);
        assert!(!write_quota_error(&mut account, "PROXY_RUNTIME_BUSY".into()));
        assert_eq!(account.quota_error.as_ref().unwrap().code.as_deref(), Some("token_revoked"));
    }

    #[test]
    fn local_proxy_error_clears_only_legacy_local_error() {
        let mut account = cached_quota_test_account();
        let before = serde_json::to_value(&account).unwrap();
        account.quota_error = Some(crate::models::codex::CodexQuotaErrorInfo {
            code: None,
            message: "PROXY_RUNTIME_LIMIT".into(),
            timestamp: 123450000,
        });
        assert!(write_quota_error(
            &mut account,
            "PROXY_ENGINE_TIMEOUT".into()
        ));
        assert_eq!(serde_json::to_value(&account).unwrap(), before);
        assert!(!write_quota_error(
            &mut account,
            "PROXY_ENGINE_TIMEOUT".into()
        ));
    }

    #[test]
    fn upstream_errors_with_proxy_codes_are_still_persisted() {
        for message in [
            "API 返回错误 401 Unauthorized [error_code:token_expired]",
            "API 返回错误 403 Forbidden [error_code:PROXY_RUNTIME_LIMIT]",
            "API 返回错误 429 Too Many Requests [body:PROXY_RUNTIME_BUSY]",
            "Token 已过期且刷新失败: Token 刷新失败: status=401 Unauthorized, error_code=invalid_grant",
            "Token 已过期，刷新 Token 失败: Token 刷新失败: status=403 Forbidden, error_code=PROXY_ENGINE_TIMEOUT",
            "API 返回错误 500 [body:Token 已过期且刷新失败: PROXY_RUNTIME_LIMIT]",
            "PROXY_RUNTIME_BUSY_UNRECOGNIZED",
        ] {
            let mut account = cached_quota_test_account();
            let quota = serde_json::to_value(&account.quota).unwrap();
            assert!(!is_local_proxy_error(message), "{message}");
            assert!(write_quota_error(&mut account, message.into()), "{message}");
            assert_eq!(account.quota_error.as_ref().unwrap().message, message);
            let before = serde_json::to_value(&account).unwrap();
            assert!(!write_quota_error(&mut account, "PROXY_RUNTIME_CAPACITY".into()));
            assert_eq!(serde_json::to_value(&account).unwrap(), before);
            assert_eq!(serde_json::to_value(&account.quota).unwrap(), quota);
            assert_eq!(account.usage_updated_at, Some(123456000));
        }
    }

    fn assertion_task_id(request: &str) -> Option<String> {
        let authorization = request.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("authorization")
                .then(|| value.trim())
        })?;
        let encoded = authorization.strip_prefix("AgentAssertion ")?;
        let payload = general_purpose::URL_SAFE_NO_PAD.decode(encoded).ok()?;
        serde_json::from_slice::<serde_json::Value>(&payload)
            .ok()?
            .get("task_id")?
            .as_str()
            .map(str::to_string)
    }

    async fn read_test_http_request(stream: &mut tokio::net::TcpStream) -> String {
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 2048];
        let header_end = loop {
            let read = stream.read(&mut chunk).await.expect("read request");
            assert!(read > 0, "connection closed before request headers");
            bytes.extend_from_slice(&chunk[..read]);
            if let Some(index) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
                break index + 4;
            }
        };
        let headers = String::from_utf8_lossy(&bytes[..header_end]);
        let content_length = headers
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().ok())
                    .flatten()
            })
            .unwrap_or(0);
        while bytes.len() < header_end + content_length {
            let read = stream.read(&mut chunk).await.expect("read request body");
            assert!(read > 0, "connection closed before request body");
            bytes.extend_from_slice(&chunk[..read]);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    }

    #[test]
    fn displays_empty_http_error_body_explicitly() {
        assert_eq!(normalize_http_error_body_for_display(" \n\t "), "<empty>");
    }

    #[test]
    fn rejects_missing_or_invalid_window_usage_percent() {
        let window = |used_percent| WindowInfo {
            used_percent,
            limit_window_seconds: Some(300),
            reset_after_seconds: None,
            reset_at: None,
        };

        assert!(normalize_remaining_percentage(&window(None)).is_err());
        assert!(normalize_remaining_percentage(&window(Some(-1.0))).is_err());
        assert!(normalize_remaining_percentage(&window(Some(101.0))).is_err());
        assert!(normalize_remaining_percentage(&window(Some(f64::NAN))).is_err());
        assert_eq!(normalize_remaining_percentage(&window(Some(89.75))).unwrap(), 11);
        assert_eq!(normalize_remaining_percentage(&window(Some(99.75))).unwrap(), 1);
        assert_eq!(normalize_remaining_percentage(&window(Some(100.0))).unwrap(), 0);
        assert_eq!(
            normalize_remaining_percentage(&window(Some(37.0))).unwrap(),
            63
        );
    }

    #[test]
    fn compacts_and_truncates_http_error_body_for_display() {
        let body = format!(
            " first\n\nsecond   {} ",
            "x".repeat(HTTP_ERROR_BODY_DISPLAY_MAX_CHARS)
        );
        let display = normalize_http_error_body_for_display(&body);

        assert!(display.starts_with("first second "));
        assert!(display.ends_with("...(truncated)"));
        assert!(display.chars().count() <= HTTP_ERROR_BODY_DISPLAY_MAX_CHARS + 14);
    }

    #[test]
    fn parses_reset_credit_details_and_next_expiry() {
        let snapshot = parse_reset_credits_snapshot(json!({
            "available_count": 1,
            "credits": [
                {
                    "id": "credit-1",
                    "status": "available",
                    "type": "rate_limit_reset",
                    "granted_at": "2099-06-19T00:00:00Z",
                    "expires_at": "2099-06-25T08:30:00Z"
                },
                {
                    "id": "credit-2",
                    "status": "redeemed",
                    "granted_at": 1781846400,
                    "expires_at": 1782451200,
                    "redeemed_at": 1781900000
                }
            ]
        }));

        assert_eq!(snapshot.available_count, Some(1));
        assert_eq!(snapshot.credits.len(), 2);
        assert_eq!(snapshot.credits[0].id.as_deref(), Some("credit-1"));
        assert_eq!(snapshot.credits[0].status.as_deref(), Some("available"));
        assert_eq!(snapshot.credits[0].granted_at, Some(4085510400));
        assert_eq!(snapshot.credits[0].expires_at, Some(4086059400));
        assert_eq!(snapshot.next_expires_at, Some(4086059400));
    }

    #[test]
    fn derives_reset_credit_count_when_available_count_missing() {
        let future = chrono::Utc::now().timestamp() + 3600;
        let past = chrono::Utc::now().timestamp() - 3600;
        let snapshot = parse_reset_credits_snapshot(json!({
            "credits": [
                { "id": "available", "expires_at": future },
                { "id": "expired", "expires_at": past },
                { "id": "used", "status": "used", "expires_at": future }
            ]
        }));

        assert_eq!(snapshot.available_count, Some(1));
        assert_eq!(snapshot.next_expires_at, Some(future));
        assert_eq!(snapshot.credits[1].status.as_deref(), Some("expired"));
    }

    #[test]
    fn select_reset_credit_prefers_earliest_expiring_over_oldest_granted() {
        let now = 1_800_000_000;
        let snapshot = parse_reset_credits_snapshot(json!({
            "available_count": 3,
            "credits": [
                {
                    "id": "old-redeemed",
                    "status": "redeemed",
                    "expires_at": ""
                },
                {
                    "id": "granted-earlier-expires-later",
                    "status": "available",
                    "granted_at": now - 86_400 * 10,
                    "expires_at": now + 86_400 * 20
                },
                {
                    "id": "no-expiry",
                    "status": "available",
                    "granted_at": now - 86_400 * 30,
                    "expires_at": null
                },
                {
                    "id": "granted-later-expires-sooner",
                    "status": "available",
                    "granted_at": now - 3_600,
                    "expires_at": now + 86_400 * 2
                }
            ]
        }));
        assert_eq!(
            super::select_reset_credit(&snapshot, now).as_deref(),
            Ok("granted-later-expires-sooner")
        );
    }

    #[test]
    fn account_check_prefers_organization_key_for_subscription() {
        let mut account = subscription_test_account();
        account.organization_id = Some("org-team".to_string());
        account.account_id = Some("account-personal".to_string());
        let snapshot = parse_account_check_snapshot(
            &json!({
                "accounts": {
                    "org-personal": {
                        "account": {
                            "account_id": "account-personal",
                            "plan_type": "free",
                            "is_default": true
                        },
                        "entitlement": {
                            "subscription_plan": "free",
                            "expires_at": "2027-01-01T00:00:00Z"
                        }
                    },
                    "org-team": {
                        "account": {
                            "account_id": "account-team",
                            "plan_type": "team"
                        },
                        "entitlement": {
                            "subscription_plan": "team",
                            "expires_at": "2027-06-01T00:00:00Z"
                        }
                    }
                }
            }),
            &account,
        )
        .expect("parse accounts/check");

        assert_eq!(snapshot.account_id.as_deref(), Some("account-team"));
        assert_eq!(snapshot.plan_type.as_deref(), Some("team"));
        assert_eq!(
            snapshot.subscription_active_until.as_deref(),
            Some("2027-06-01T00:00:00Z")
        );
    }

    #[test]
    fn subscription_account_check_reads_team_entitlement_from_workspace_key() {
        let mut account = subscription_test_account();
        account.account_id = Some("workspace-team".into());
        account.plan_type = Some("free".into());
        let snapshot = parse_account_check_snapshot(
            &json!({
                "account_ordering": ["personal", "workspace-team"],
                "accounts": {
                    "personal": {
                        "account": {"account_id":"personal", "plan_type":"free", "is_default":true}
                    },
                    "workspace-team": {
                        "account": {"plan_type":"team"},
                        "entitlement": {"subscription_plan":"team", "expires_at":"2099-06-01T00:00:00Z"}
                    }
                }
            }),
            &account,
        ).unwrap();
        assert_eq!(snapshot.account_id.as_deref(), Some("workspace-team"));
        assert_eq!(snapshot.plan_type.as_deref(), Some("team"));
        assert_eq!(snapshot.subscription_active_until.as_deref(), Some("2099-06-01T00:00:00Z"));

        super::apply_subscription_snapshot(&mut account, snapshot);
        assert_eq!(account.plan_type.as_deref(), Some("team"));
    }

    #[test]
    fn subscription_lookup_does_not_use_another_workspaces_expiry() {
        let mut account = subscription_test_account();
        account.account_id = Some("target".into());
        let snapshot = parse_account_check_snapshot(
            &json!({
                "accounts": {
                    "default": {
                        "account": { "account_id": "other", "is_default": true },
                        "entitlement": { "subscription_plan": "plus", "expires_at": "2028-01-01T00:00:00Z" }
                    }
                }
            }),
            &account,
        )
        .unwrap();
        assert_eq!(snapshot.account_id.as_deref(), Some("target"));
        assert_eq!(snapshot.plan_type, None);
        assert_eq!(snapshot.subscription_active_until, None);
    }

    #[test]
    fn subscription_account_check_prefers_explicit_workspace_id_over_conflicting_key() {
        let mut account = subscription_test_account();
        account.account_id = Some("target".into());
        let snapshot = parse_account_check_snapshot(
            &json!({"accounts": {"target": {
                "account": {"account_id":"other", "plan_type":"team"},
                "entitlement": {"subscription_plan":"team", "expires_at":"2099-06-01T00:00:00Z"}
            }}}),
            &account,
        ).unwrap();
        assert_eq!(snapshot.account_id.as_deref(), Some("target"));
        assert_eq!(snapshot.plan_type, None);
        assert_eq!(snapshot.subscription_active_until, None);
    }

    #[test]
    fn subscriptions_use_the_first_valid_expiry_and_plan_fields() {
        for inactive_field in [serde_json::Value::Null, json!(""), json!("invalid")] {
            let snapshot = super::parse_subscription_snapshot(
                &json!({
                    "subscription_plan": null,
                    "plan_type": "plus",
                    "active_until": inactive_field,
                    "expires_at": 1_900_000_000_000_i64
                }),
                "target",
            );
            let mut account = subscription_test_account();
            account.subscription_active_until = Some("2000-01-01T00:00:00Z".into());
            super::apply_subscription_snapshot(&mut account, snapshot);
            assert_eq!(
                account.subscription_active_until.as_deref(),
                Some("1900000000000")
            );
            assert_eq!(account.plan_type.as_deref(), Some("plus"));
            assert!(account.subscription_query_last_success_at.is_some());
        }

        let snapshot = super::parse_subscription_snapshot(
            &json!({"active_until":"2030-01-01T08:00:00+08:00","expires_at":"2031-01-01T00:00:00Z"}),
            "target",
        );
        assert_eq!(
            snapshot.subscription_active_until.as_deref(),
            Some("2030-01-01T08:00:00+08:00")
        );
    }

    #[test]
    fn subscription_account_check_uses_account_expiry_when_entitlement_expiry_is_invalid() {
        let mut account = subscription_test_account();
        account.account_id = Some("target".into());
        let snapshot = parse_account_check_snapshot(
            &json!({"accounts": {"target": {
                "account": {"account_id":"target", "plan_type":"plus", "expires_at":"2030-01-01T08:00:00+08:00"},
                "entitlement": {"subscription_plan":"plus", "expires_at":"invalid"}
            }}}),
            &account,
        )
        .unwrap();
        assert_eq!(
            snapshot.subscription_active_until.as_deref(),
            Some("2030-01-01T08:00:00+08:00")
        );
    }

    #[tokio::test]
    async fn subscription_details_override_a_later_entitlement_expiry() {
        let mut account = subscription_test_account();
        account.account_id = Some("target".into());
        let now = chrono::Utc::now();
        let paid_expiry = (now - chrono::Duration::hours(2)).to_rfc3339();
        let entitlement_expiry = (now + chrono::Duration::hours(6)).to_rfc3339();
        let snapshot = parse_account_check_snapshot(
            &json!({"accounts": {"target": {
                "account": {"account_id":"target", "plan_type":"plus"},
                "entitlement": {"subscription_plan":"plus", "expires_at": entitlement_expiry}
            }}}),
            &account,
        )
        .unwrap();
        let snapshot =
            super::resolve_subscription_status_snapshot(&account, snapshot, async |id| {
                assert_eq!(id, "target");
                Ok(super::parse_subscription_snapshot(
                    &json!({"subscription_plan":"plus", "active_until": paid_expiry}),
                    id,
                ))
            })
            .await
            .unwrap();

        super::apply_subscription_snapshot(&mut account, snapshot);
        assert_eq!(
            account.subscription_active_until.as_deref(),
            Some(paid_expiry.as_str())
        );
        assert!(super::subscription_missing_or_expired(
            account.subscription_active_until.as_deref()
        ));
        assert!(account.subscription_query_last_success_at.is_some());
    }

    #[tokio::test]
    async fn unavailable_subscription_details_keep_a_usable_account_check_expiry() {
        let mut account = subscription_test_account();
        account.account_id = Some("target".into());
        let snapshot = parse_account_check_snapshot(
            &json!({"accounts": {"target": {
                "account": {"account_id":"target", "plan_type":"team"},
                "entitlement": {"subscription_plan":"team", "expires_at":"2099-01-01T00:00:00Z"}
            }}}),
            &account,
        )
        .unwrap();
        let snapshot =
            super::resolve_subscription_status_snapshot(&account, snapshot, async |_| {
                Err("subscription endpoint forbidden".into())
            })
            .await
            .unwrap();

        super::apply_subscription_snapshot(&mut account, snapshot);
        assert_eq!(
            account.subscription_active_until.as_deref(),
            Some("2099-01-01T00:00:00Z")
        );
    }

    #[tokio::test]
    async fn confirmed_free_subscription_needs_no_paid_lookup_and_keeps_oauth() {
        for entitlement in [
            serde_json::Value::Null,
            json!({"subscription_plan":"plus","expires_at":"2000-01-01T00:00:00Z"}),
        ] {
            let mut account = subscription_test_account();
            account.account_id = Some("target".into());
            account.plan_type = Some("plus".into());
            account.subscription_active_until = Some("2000-01-01T00:00:00Z".into());
            let tokens = serde_json::to_value(&account.tokens).unwrap();
            let snapshot = parse_account_check_snapshot(
                &json!({
                    "accounts": {"target": {
                        "account": {"account_id": "target", "plan_type": "free"},
                        "entitlement": entitlement
                    }}
                }),
                &account,
            )
            .unwrap();
            assert!(snapshot.is_free_without_active_subscription());
            let snapshot =
                super::resolve_subscription_status_snapshot(&account, snapshot, async |_| {
                    panic!("a confirmed Free account does not need the subscription endpoint");
                })
                .await
                .unwrap();
            super::apply_subscription_snapshot(&mut account, snapshot);
            assert_eq!(account.plan_type.as_deref(), Some("free"));
            assert!(account.subscription_active_until.is_none());
            assert!(account.subscription_query_last_success_at.is_some());
            assert!(account.subscription_query_last_error.is_none());
            assert!(!account.requires_reauth);
            assert_eq!(serde_json::to_value(&account.tokens).unwrap(), tokens);
        }
    }

    #[test]
    fn account_check_fallback_prefers_default_then_paid() {
        let account = subscription_test_account();
        let default_snapshot = parse_account_check_snapshot(
            &json!({
                "accounts": {
                    "org-paid": {
                        "account": { "account_id": "paid", "plan_type": "plus" },
                        "entitlement": {
                            "subscription_plan": "plus",
                            "expires_at": "2027-06-01T00:00:00Z"
                        }
                    },
                    "org-default": {
                        "account": {
                            "account_id": "default",
                            "plan_type": "free",
                            "is_default": true
                        },
                        "entitlement": {
                            "subscription_plan": "free",
                            "expires_at": "2027-01-01T00:00:00Z"
                        }
                    }
                }
            }),
            &account,
        )
        .expect("parse default account");
        assert_eq!(default_snapshot.account_id.as_deref(), Some("default"));

        let paid_snapshot = parse_account_check_snapshot(
            &json!({
                "accounts": [
                    {
                        "account": { "account_id": "free", "plan_type": "free" },
                        "entitlement": { "subscription_plan": "free" }
                    },
                    {
                        "account": { "account_id": "paid", "plan_type": "plus" },
                        "entitlement": {
                            "subscription_plan": "plus",
                            "expires_at": "2027-06-01T00:00:00Z"
                        }
                    }
                ]
            }),
            &account,
        )
        .expect("parse paid account");
        assert_eq!(paid_snapshot.account_id.as_deref(), Some("paid"));
        assert_eq!(paid_snapshot.plan_type.as_deref(), Some("plus"));
    }

    #[tokio::test]
    async fn import_quota_probes_an_unsaved_oauth_account() {
        let account = CodexAccount::new(
            format!("quota-import-{}", uuid::Uuid::new_v4()),
            "import@example.com".into(),
            CodexTokens {
                id_token: String::new(),
                access_token: "at-synthetic-import-test".into(),
                refresh_token: None,
            },
        );
        assert!(crate::modules::codex_account_proxy::eligible(&account));
        assert!(crate::modules::codex_account::load_account(&account.id).is_none());

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let usage_url = format!("http://{}/usage", listener.local_addr().unwrap());
        assert!(matches!(
            super::fetch_quota_at(&account, &usage_url, false).await,
            Err(error) if error == "PROXY_ACCOUNT_UNSUPPORTED"
        ));

        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let request = read_test_http_request(&mut stream).await;
            assert!(request.starts_with("GET /usage HTTP/1.1"));
            assert!(request.contains("Bearer at-synthetic-import-test"));
            let body = r#"{"rate_limit":{"primary_window":{"used_percent":23}}}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).await.unwrap();
        });
        let quota = super::probe_import_account_quota_at(&account, &usage_url)
            .await
            .expect("probe quota before saving the account");
        assert_eq!(quota.hourly_percentage, 77);
        server.await.unwrap();
        assert!(crate::modules::codex_account::load_account(&account.id).is_none());
    }

    #[tokio::test]
    async fn agent_identity_quota_request_uses_common_headers_and_recovers_task_once() {
        let account = agent_identity_test_account();
        let headers = build_codex_api_headers(&account, account.account_id.as_deref())
            .expect("build common headers");
        assert!(headers.get("authorization").is_none());
        assert_eq!(headers.get("originator").unwrap(), CODEX_DESKTOP_ORIGINATOR);
        assert_eq!(headers.get("chatgpt-account-id").unwrap(), "team-test");
        assert_eq!(headers.get("x-openai-fedramp").unwrap(), "true");
        assert!(
            headers
                .get(USER_AGENT)
                .and_then(|value| value.to_str().ok())
                .is_some_and(|value| value.starts_with("Codex Desktop/")),
            "额度请求必须使用官方 codex 形态 User-Agent: {:?}",
            headers.get(USER_AGENT)
        );
        assert!(headers.get("openai-beta").is_none());
        assert!(headers.get(REFERER).is_none());
        assert!(headers.get("sec-fetch-site").is_none());

        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock upstream");
        let base_url = format!("http://{}", listener.local_addr().expect("local address"));
        let requests = Arc::new(Mutex::new(Vec::<String>::new()));
        let captured = Arc::clone(&requests);
        let server = tokio::spawn(async move {
            let mut usage_calls = 0;
            for _ in 0..3 {
                let (mut stream, _) = listener.accept().await.expect("accept request");
                let request = read_test_http_request(&mut stream).await;
                let request_line = request.lines().next().unwrap_or_default().to_string();
                captured.lock().expect("capture request").push(request);
                let (status, body) = if request_line.contains("/task/register") {
                    ("200 OK", r#"{"task_id":"task-new"}"#)
                } else if usage_calls == 0 {
                    usage_calls += 1;
                    (
                        "401 Unauthorized",
                        r#"{"error":{"code":"invalid_task_id"}}"#,
                    )
                } else {
                    usage_calls += 1;
                    ("200 OK", r#"{"ok":true}"#)
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream
                    .write_all(response.as_bytes())
                    .await
                    .expect("write response");
            }
        });

        let response = send_codex_api_request_with_agent_auth_base_url(
            &account,
            Method::GET,
            &format!("{base_url}/usage"),
            None,
            &base_url,
            false,
        )
        .await
        .expect("recover task and retry quota request");
        assert!(response.status.is_success());
        server.await.expect("mock server");

        let requests = requests.lock().expect("captured requests");
        assert_eq!(requests.len(), 3);
        let usage_requests = requests
            .iter()
            .filter(|request| {
                request
                    .lines()
                    .next()
                    .is_some_and(|line| line.contains("/usage"))
            })
            .collect::<Vec<_>>();
        assert_eq!(usage_requests.len(), 2);
        assert_eq!(
            assertion_task_id(usage_requests[0]),
            Some("task-old".to_string())
        );
        assert_eq!(
            assertion_task_id(usage_requests[1]),
            Some("task-new".to_string())
        );
        assert!(usage_requests.iter().all(|request| {
            let lower = request.to_ascii_lowercase();
            lower.contains("user-agent: codex desktop/")
                && lower.contains("originator: codex desktop")
                && lower.contains("chatgpt-account-id: team-test")
                && lower.contains("x-openai-fedramp: true")
                && !lower.contains("openai-beta")
                && !lower.contains("referer:")
                && !lower.contains("sec-fetch-site:")
        }));
    }
}

#[cfg(test)]
mod workbuddy_quota_tests {
    use super::*;
    use crate::models::codex::{CodexApiProviderMode, CodexTokens};

    struct Storage {
        _directory: tempfile::TempDir,
        previous: Option<std::ffi::OsString>,
    }

    impl Storage {
        fn new() -> Self {
            let directory = tempfile::tempdir().unwrap();
            let previous = std::env::var_os("COCKPIT_TOOLS_TEST_DATA_DIR");
            std::env::set_var("COCKPIT_TOOLS_TEST_DATA_DIR", directory.path());
            Self {
                _directory: directory,
                previous,
            }
        }
    }

    impl Drop for Storage {
        fn drop(&mut self) {
            match self.previous.take() {
                Some(previous) => std::env::set_var("COCKPIT_TOOLS_TEST_DATA_DIR", previous),
                None => std::env::remove_var("COCKPIT_TOOLS_TEST_DATA_DIR"),
            }
        }
    }

    fn linked_account() -> CodexAccount {
        let mut account = CodexAccount::new_api_key(
            format!("workbuddy-quota-{}", uuid::Uuid::new_v4()),
            "fixture@example.invalid".into(),
            String::new(),
            CodexApiProviderMode::Custom,
            Some(codex_account::WORKBUDDY_ACP_BASE_URL.into()),
            Some("workbuddy_acp".into()),
            Some("WorkBuddy".into()),
            vec!["workbuddy-default".into()],
        );
        account.openai_api_key = None;
        account.api_credential_kind = Some("workbuddy_acp".into());
        account.api_credential_ref = Some("fixture-source".into());
        account.plan_type = Some("Cockpit Api".into());
        account
    }

    fn stale_quota(account: &mut CodexAccount) {
        account.quota = Some(
            serde_json::from_value(json!({
                "hourly_percentage": 83,
                "weekly_percentage": 41,
                "raw_data": {"provider_usage": {"credits": 123}}
            }))
            .unwrap(),
        );
        account.quota_error = Some(CodexQuotaErrorInfo {
            code: None,
            message: "Cockpit Api 账号缺少 OPENAI_API_KEY".into(),
            timestamp: 1,
        });
        account.usage_updated_at = Some(1);
        account.team_quota_history = Some(
            serde_json::from_value(json!({
                "user_id": "old-user", "account_id": "old-workspace", "observed_at": 1,
                "hourly_percentage": 83, "weekly_percentage": 41
            }))
            .unwrap(),
        );
    }

    fn assert_no_windows(quota: &CodexQuota) {
        assert_eq!(quota.hourly_window_present, Some(false));
        assert_eq!(quota.weekly_window_present, Some(false));
        assert!(quota.hourly_reset_time.is_none());
        assert!(quota.weekly_reset_time.is_none());
        assert!(quota.hourly_window_minutes.is_none());
        assert!(quota.weekly_window_minutes.is_none());
        assert!(quota.reset_credits_available.is_none());
        assert!(quota.reset_credits.is_empty());
        assert!(quota.raw_data.is_none());
    }

    #[test]
    fn workbuddy_legacy_cockpit_plan_is_not_relay_quota() {
        let mut account = linked_account();
        assert!(!is_new_api_account(&account));
        assert!(!supports_quota_refresh(&account));
        assert!(!account_relay_balance_disabled(&account));
        account.plan_type = Some("WorkBuddy".into());
        assert!(!is_new_api_account(&account));
        assert!(!supports_quota_refresh(&account));
    }

    #[test]
    fn workbuddy_manual_bulk_refresh_does_not_add_a_second_background_schedule() {
        use crate::modules::codex_quota_refresh_scheduler::RefreshPriority;
        let account = linked_account();
        assert!(supports_quota_refresh_for_priority(
            &account,
            RefreshPriority::Manual
        ));
        assert!(!supports_quota_refresh_for_priority(
            &account,
            RefreshPriority::Background
        ));
    }

    #[test]
    fn workbuddy_exclusion_preserves_ordinary_relay_and_oauth_classification() {
        let mut relay = linked_account();
        relay.api_credential_kind = None;
        relay.api_credential_ref = None;
        relay.api_base_url = Some("https://relay.example.invalid/v1".into());
        relay.api_provider_id = Some("custom".into());
        assert!(is_new_api_account(&relay));
        relay.plan_type = None;
        relay.api_provider_id = Some("new_api".into());
        assert!(is_new_api_account(&relay));
        relay.api_provider_id = Some("cockpit_api".into());
        assert!(is_new_api_account(&relay));
        relay.api_provider_id = Some("custom".into());
        assert!(!is_new_api_account(&relay));
        let oauth = CodexAccount::new(
            "oauth-fixture".into(),
            "fixture@example.invalid".into(),
            CodexTokens {
                id_token: String::new(),
                access_token: String::new(),
                refresh_token: None,
            },
        );
        assert!(supports_quota_refresh(&oauth));
    }

    #[tokio::test]
    async fn workbuddy_manual_refresh_clears_stale_quota_without_openai_key() {
        let _lock = crate::modules::test_support::env_lock()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let _storage = Storage::new();
        let mut account = linked_account();
        stale_quota(&mut account);
        codex_account::save_account(&account).unwrap();
        let quota = refresh_workbuddy_credits_with(&account, |source_id| async move {
            assert_eq!(source_id, "fixture-source");
            Ok(())
        })
        .await
        .unwrap();
        assert_no_windows(&quota);
        let current = codex_account::load_account(&account.id).unwrap();
        assert!(current.quota.is_none());
        assert!(current.quota_error.is_none());
        assert!(current.team_quota_history.is_none());
        assert!(current.usage_updated_at.is_none());
        assert!(current.openai_api_key.is_none());
        assert_eq!(current.api_credential_ref, account.api_credential_ref);
        assert_eq!(current.plan_type.as_deref(), Some("Cockpit Api"));
    }

    #[tokio::test]
    async fn workbuddy_credit_refresh_failure_is_not_reported_as_success_or_zero_quota() {
        let _lock = crate::modules::test_support::env_lock()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let _storage = Storage::new();
        let mut account = linked_account();
        stale_quota(&mut account);
        codex_account::save_account(&account).unwrap();
        let result = refresh_workbuddy_credits_with(&account, |source_id| async move {
            assert_eq!(source_id, "fixture-source");
            Err("fixture credits query failed".to_string())
        })
        .await;
        assert_eq!(result.unwrap_err(), "fixture credits query failed");
        let current = codex_account::load_account(&account.id).unwrap();
        assert!(current.quota.is_none());
        assert!(current.openai_api_key.is_none());
        assert_eq!(current.api_credential_ref, account.api_credential_ref);
    }

    #[tokio::test]
    async fn workbuddy_missing_source_refresh_fails_without_openai_credentials_or_network() {
        let _lock = crate::modules::test_support::env_lock()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let _storage = Storage::new();
        let account = linked_account();
        codex_account::save_account(&account).unwrap();
        let error = refresh_account_quota_once(
            &account.id,
            &codex_account::CodexQuotaRuntimeSnapshot::empty(),
        )
        .await
        .unwrap_err();
        assert_eq!(error, "账号不存在");
        assert!(codex_account::load_account(&account.id)
            .unwrap()
            .quota
            .is_none());
    }

    #[tokio::test]
    async fn workbuddy_import_probe_has_no_codex_windows_or_network_dependency() {
        let quota = probe_import_account_quota_at(&linked_account(), "invalid-fixture-url")
            .await
            .unwrap();
        assert_no_windows(&quota);
    }

    #[test]
    fn workbuddy_quota_cleanup_merges_metadata_and_rejects_rebound_accounts() {
        let _lock = crate::modules::test_support::env_lock()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let _storage = Storage::new();
        let original = linked_account();
        let mut current = original.clone();
        stale_quota(&mut current);
        current.account_note = Some("newer metadata".into());
        current.egress_proxy_disabled = true;
        codex_account::save_account(&current).unwrap();
        codex_account::clear_workbuddy_codex_quota(&original).unwrap();
        let current = codex_account::load_account(&original.id).unwrap();
        assert!(current.quota.is_none());
        assert!(current.quota_error.is_none());
        assert_eq!(current.account_note.as_deref(), Some("newer metadata"));
        assert!(current.egress_proxy_disabled);
        let mut rebound = current;
        stale_quota(&mut rebound);
        rebound.api_credential_ref = Some("different-source".into());
        codex_account::save_account(&rebound).unwrap();
        assert_eq!(
            codex_account::clear_workbuddy_codex_quota(&original).unwrap_err(),
            "CODEX_STALE_QUOTA_REQUEST"
        );
        let current = codex_account::load_account(&original.id).unwrap();
        assert!(current.quota.is_some());
        assert!(current.quota_error.is_some());
    }
}

#[cfg(test)]
mod reset_credit_outcome_tests {
    use super::*;

    #[test]
    fn reset_credit_consume_checks_business_result_of_successful_http_response() {
        for (body, applied) in [
            (r#"{"code":"reset","windows_reset":2}"#, true),
            (r#"{"code":"already_redeemed"}"#, true),
            (r#"{"code":"nothing_to_reset"}"#, false),
            (r#"{"code":"no_credit"}"#, false),
        ] {
            let response = parse_reset_credit_consume_response(body).unwrap();
            assert_eq!(response.outcome.into_result().is_ok(), applied, "{body}");
        }
        for body in ["", "{}", r#"{"code":"unknown"}"#, "<html>OK</html>"] {
            assert!(parse_reset_credit_consume_response(body).is_err(), "{body}");
        }
    }

    #[test]
    fn reset_credit_receipt_uses_returned_card_id_without_requiring_optional_fields() {
        let response = parse_reset_credit_consume_response(
            r#"{"code":"reset","credit":{"id":"actual-card"},"windows_reset":2}"#,
        )
        .unwrap();
        assert_eq!(
            response.receipt,
            Some(ResetCreditReceipt {
                credit_id: Some("actual-card".into()),
                windows_reset: Some(2),
            })
        );
        let legacy =
            parse_reset_credit_consume_response(r#"{"code":"reset","credit":null}"#).unwrap();
        assert_eq!(legacy.outcome, ResetCreditConsumeOutcome::Reset);
        assert!(legacy.receipt.is_none());
        let no_op = parse_reset_credit_consume_response(
            r#"{"code":"nothing_to_reset","credit":{"id":"unused"},"windows_reset":0}"#,
        )
        .unwrap();
        assert_eq!(
            no_op.receipt,
            Some(ResetCreditReceipt {
                credit_id: None,
                windows_reset: Some(0)
            })
        );
    }
}
