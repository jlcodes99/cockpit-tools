//! xAI returns invalid OAuth tokens as 403 and free quota as a rolling 24h 429.
//! These adjustments are applied only after selecting a Grok route.
use serde_json::{json, Value};
use std::time::Duration;

pub(super) fn applies(route: &super::contract::Route) -> bool {
    route.headers.contains_key("x-xai-token-auth")
        || (route.wire_api == super::contract::WireApi::Responses && official_api(&route.base_url))
}

fn official_api(base_url: &str) -> bool {
    reqwest::Url::parse(base_url)
        .is_ok_and(|url| url.scheme() == "https" && url.host_str() == Some("api.x.ai"))
}

fn text(value: &Value) -> String {
    value
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| value.to_string())
        .to_ascii_lowercase()
}
fn bad_credentials(value: &Value) -> bool {
    let text = text(value);
    text.contains("bad-credentials") || text.contains("access token could not be validated")
}
fn free_usage(value: &Value) -> bool {
    let text = text(value);
    text.contains("free-usage-exhausted") || text.contains("included free usage")
}

pub(super) fn classify(status: u16, value: &Value) -> (u16, Option<Duration>) {
    if status == 403 && bad_credentials(value) {
        (401, None)
    } else if status == 429 && free_usage(value) {
        (429, Some(Duration::from_secs(24 * 60 * 60)))
    } else {
        (status, None)
    }
}

pub(super) fn rejection(event: &Value) -> Option<(u16, Value)> {
    if !matches!(
        event.get("type").and_then(Value::as_str),
        Some("error" | "response.error" | "response.failed")
    ) || event
        .pointer("/response/output")
        .and_then(Value::as_array)
        .is_some_and(|output| !output.is_empty())
    {
        return None;
    }
    let explicit = super::upstream_errors::chat_failure(event, 0)
        .map(|error| error.status)
        .unwrap_or(0);
    if super::upstream_errors::request_fault(explicit, event) {
        return None;
    }
    let status = if matches!(explicit, 0 | 401 | 403) && bad_credentials(event) {
        401
    } else if matches!(explicit, 0 | 429) && free_usage(event) {
        429
    } else {
        return None;
    };
    let mut body = json!({"error":super::diagnostics::error_object(event)});
    if status == 429 {
        body["retry_after"] = json!(super::events::retry_after_event(event)
            .unwrap_or_default()
            .max(Duration::from_secs(24 * 60 * 60))
            .as_secs_f64());
    }
    Some((status, body))
}

pub(super) fn normalize_event(event: &mut Value) {
    // xAI also returns the ordinary JSON error envelope on a live socket,
    // without the Responses event discriminator (e.g. an invalid model).
    if event.get("type").is_none()
        && event
            .pointer("/error/message")
            .and_then(Value::as_str)
            .is_some_and(|message| !message.is_empty())
    {
        event["type"] = json!("error");
    }
    if let Some((status, body)) = rejection(event) {
        event["status"] = json!(status);
        if let Some(wait) = body.get("retry_after") {
            event["retry_after"] = wait.clone();
        }
    }
}
