use super::{
    json_f64_field, json_timestamp_field, push_usage_detail, CodexModelProviderUsageSummary,
    CODEX_MODEL_PROVIDER_TEST_TIMEOUT_SECS,
};
use serde_json::Value;
use std::time::{Duration, Instant};

const OPENCODE_GO_USAGE_URL: &str = "https://opencode.ai/zen/go/v1/usage";

pub(super) fn is_opencode_go_endpoint(base_url: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(base_url.trim()) else {
        return false;
    };
    url.scheme() == "https"
        && url.host_str() == Some("opencode.ai")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(
            url.path().trim_end_matches('/'),
            "/zen/go" | "/zen/go/v1" | "/inference/go/openai/v1" | "/inference/go/v1"
        )
}

pub(super) fn kimi_code_endpoint(base_url: &str) -> Option<&'static str> {
    let url = reqwest::Url::parse(base_url.trim()).ok()?;
    if url.scheme() != "https" || url.port().is_some() || !url.username().is_empty()
        || url.password().is_some() || !matches!(url.path().trim_end_matches('/'), "/coding" | "/coding/v1")
    {
        return None;
    }
    match url.host_str()? {
        "api.kimi.ai" => Some("https://api.kimi.ai/coding/v1/usages"),
        "api.kimi.com" => Some("https://api.kimi.com/coding/v1/usages"),
        _ => None,
    }
}

pub(super) async fn query_kimi_code(url: &str, key: &str) -> Result<CodexModelProviderUsageSummary, String> {
    let (body, latency) = fetch_windows(url, key).await?;
    summarize_kimi_code(&body, latency)
}

pub(super) async fn query_opencode_go(key: &str) -> Result<CodexModelProviderUsageSummary, String> {
    let (body, latency) = fetch_windows(OPENCODE_GO_USAGE_URL, key).await?;
    summarize_opencode_go(&body, latency)
}

async fn fetch_windows(url: &str, key: &str) -> Result<(Value, u64), String> {
    let started = Instant::now();
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(CODEX_MODEL_PROVIDER_TEST_TIMEOUT_SECS))
        .build()
        .map_err(|_| "CREATE_HTTP_CLIENT_FAILED")?;
    let response = client
        .get(url)
        .bearer_auth(key)
        .send()
        .await
        .map_err(|_| "PROVIDER_USAGE_NETWORK_FAILED")?;
    if !response.status().is_success() {
        return Err(format!(
            "PROVIDER_USAGE_HTTP_{}",
            response.status().as_u16()
        ));
    }
    let body = response
        .json()
        .await
        .map_err(|_| "PROVIDER_USAGE_PARSE_FAILED")?;
    Ok((body, started.elapsed().as_millis() as u64))
}

fn summarize_opencode_go(
    body: &Value,
    latency_ms: u64,
) -> Result<CodexModelProviderUsageSummary, String> {
    let mut min_remaining: f64 = 100.0;
    let mut details = Vec::new();
    for (key, remaining_key, reset_key, label) in [
        (
            "rolling",
            "intervalRemainingPercent",
            "intervalExpiresAt",
            "5-hour",
        ),
        (
            "weekly",
            "weeklyRemainingPercent",
            "weeklyExpiresAt",
            "Weekly",
        ),
        (
            "monthly",
            "monthlyRemainingPercent",
            "monthlyExpiresAt",
            "Monthly",
        ),
    ] {
        let legacy_key = format!("{key}Usage");
        let window = body["usage"]
            .get(key)
            .or_else(|| body.get(&legacy_key))
            .ok_or("PROVIDER_USAGE_PARSE_FAILED: OpenCode Go window missing")?;
        let remaining = match window["status"].as_str() {
            Some("rate-limited") => 0.0,
            Some("ok") => {
                100.0
                    - json_f64_field(window, &["percent"])
                        .filter(|amount| (0.0..=100.0).contains(amount))
                        .ok_or("PROVIDER_USAGE_PARSE_FAILED: OpenCode Go percent")?
            }
            _ => return Err("PROVIDER_USAGE_PARSE_FAILED: OpenCode Go window status".into()),
        };
        let reset = json_timestamp_field(window, &["resetsAt", "resetAt"]);
        min_remaining = min_remaining.min(remaining);
        push_usage_detail(
            &mut details,
            remaining_key,
            label,
            Some(remaining.to_string()),
        );
        push_usage_detail(
            &mut details,
            reset_key,
            label,
            reset.map(|time| time.to_string()),
        );
    }
    Ok(CodexModelProviderUsageSummary {
        mode: Some("token_plan".into()),
        is_valid: Some(true),
        plan_name: Some("OpenCode Go".into()),
        unit: Some("%".into()),
        quota_limit: Some(100.0),
        quota_used: Some(100.0 - min_remaining),
        quota_remaining: Some(min_remaining),
        latency_ms,
        details,
        ..Default::default()
    })
}

pub(super) fn is_codex_proxy_rs_usage(body: &Value) -> bool {
    body["unit"] == "USD"
        && ["daily", "weekly"].into_iter().all(|key| {
            ["total", "used", "remaining", "resetsAt"]
                .into_iter()
                .all(|field| body[key].get(field).is_some())
        })
}

pub(super) fn summarize_codex_proxy_rs(
    body: &Value,
    latency_ms: u64,
) -> Result<CodexModelProviderUsageSummary, String> {
    let mut details = Vec::new();
    let mut tightest_window: Option<(f64, f64, f64)> = None;
    for (window_key, limit_key, remaining_key, reset_key) in [
        ("daily", "dailyLimit", "dailyRemaining", "dailyExpiresAt"),
        (
            "weekly",
            "weeklyLimit",
            "weeklyRemaining",
            "weeklyExpiresAt",
        ),
    ] {
        let window = &body[window_key];
        let limit = json_f64_field(window, &["total"]);
        let remaining = json_f64_field(window, &["remaining"]);
        if !window["total"].is_null() {
            let amounts = limit
                .zip(json_f64_field(window, &["used"]))
                .zip(remaining)
                .map(|((limit, used), remaining)| (limit, used, remaining))
                .filter(|(limit, used, remaining)| {
                    [limit, used, remaining]
                        .into_iter()
                        .all(|value| value.is_finite() && *value >= 0.0)
                })
                .ok_or("PROVIDER_USAGE_PARSE_FAILED: codex-proxy-rs quota")?;
            if tightest_window.is_none_or(|(_, _, available)| amounts.2 < available) {
                tightest_window = Some(amounts);
            }
        }
        for (field, key) in [("total", limit_key), ("remaining", remaining_key)] {
            push_usage_detail(
                &mut details,
                key,
                key,
                window[field].as_str().map(str::to_owned),
            );
        }
        let reset = json_timestamp_field(window, &["resetsAt"]);
        push_usage_detail(
            &mut details,
            reset_key,
            reset_key,
            reset.map(|time| time.to_string()),
        );
    }
    Ok(CodexModelProviderUsageSummary {
        mode: Some("token_plan".into()),
        plan_name: Some("codex-proxy-rs".into()),
        is_valid: Some(true),
        unit: Some("USD".into()),
        quota_unlimited: Some(tightest_window.is_none()),
        quota_limit: tightest_window.map(|amounts| amounts.0),
        quota_used: tightest_window.map(|amounts| amounts.1),
        quota_remaining: tightest_window.map(|amounts| amounts.2),
        latency_ms,
        details,
        ..Default::default()
    })
}

fn summarize_kimi_code(body: &Value, latency_ms: u64) -> Result<CodexModelProviderUsageSummary, String> {
    let mut details = Vec::new();
    let mut remaining: f64 = 100.0;
    for (field, prefix, label) in [
        ("limit_5h", "interval", "5h"),
        ("limit_7d", "weekly", "Weekly"),
        ("limit_month_total", "monthly", "Monthly"),
        ("limit_month_code", "codeMonthly", "Code monthly"),
    ] {
        let Some(window) = body["usages"].get(field).filter(|v| !v.is_null()) else {
            continue;
        };
        let used = json_f64_field(window, &["used_ratio"])
            .filter(|ratio| (0.0..=1.0).contains(ratio))
            .ok_or("PROVIDER_USAGE_PARSE_FAILED: Kimi Code ratio")?;
        let percent = 100.0 - 100.0 * used;
        remaining = remaining.min(percent);
        push_usage_detail(&mut details, &format!("{prefix}RemainingPercent"), label,
            Some(percent.to_string()));
        push_usage_detail(&mut details, &format!("{prefix}ExpiresAt"), &format!("{label} reset"),
            json_timestamp_field(window, &["reset_time"]).map(|time| time.to_string()));
    }
    if details.is_empty() {
        return Err("PROVIDER_USAGE_PARSE_FAILED: Kimi Code windows missing".into());
    }
    Ok(CodexModelProviderUsageSummary {
        mode: Some("token_plan".into()),
        is_valid: Some(true),
        plan_name: Some("Kimi Code".into()),
        unit: Some("%".into()),
        quota_limit: Some(100.0),
        quota_used: Some(100.0 - remaining),
        quota_remaining: Some(remaining),
        latency_ms,
        details,
        ..Default::default()
    })
}

#[test]
fn kimi_code_usage_stays_on_the_configured_origin() {
    for host in ["api.kimi.ai", "api.kimi.com"] {
        let base = format!("https://{host}/coding");
        assert_eq!(kimi_code_endpoint(&format!("{base}/v1/")), Some(format!("{base}/v1/usages").as_str()));
    }
    for base in ["http://api.kimi.ai/coding", "https://api.kimi.ai.example.org/coding",
        "https://api.kimi.com:8443/coding", "https://api.moonshot.cn/v1", "https://api.kimi.ai/v1"] {
        assert!(kimi_code_endpoint(base).is_none());
    }
}

#[test]
fn kimi_code_usage_preserves_distinct_windows_and_rejects_missing_data() {
    use serde_json::json;
    let summary = summarize_kimi_code(&json!({"usages":{
        "limit_5h":{"used_ratio":0.25,"reset_time":"2026-01-01T00:00:00Z"},
        "limit_month_total":{"used_ratio":0.5},
        "limit_month_code":{"used_ratio":1.0}
    }}), 1).unwrap();
    assert_eq!(summary.quota_remaining, Some(0.0));
    let detail = |key: &str| summary.details.iter().find(|row| row.key == key).map(|row| row.value.as_str());
    assert_eq!(detail("intervalRemainingPercent"), Some("75"));
    assert_eq!(detail("intervalExpiresAt"), Some("1767225600"));
    assert_eq!(detail("monthlyRemainingPercent"), Some("50"));
    assert_eq!(detail("codeMonthlyRemainingPercent"), Some("0"));
    assert_eq!(detail("weeklyRemainingPercent"), None);
    assert!(summarize_kimi_code(&json!({}), 0).is_err());
    assert!(summarize_kimi_code(&json!({"usages":{"limit_5h":{"used_ratio":2}}}), 0).is_err());
}
