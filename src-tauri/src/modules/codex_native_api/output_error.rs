//! Public error envelopes shared by the native protocol adapters.
use axum::{body::Bytes, http::HeaderMap};
use serde_json::{json, Value};
use std::sync::LazyLock;

use super::contract::ServiceError;

pub(super) fn error_type(status: u16) -> &'static str {
    match status {
        401 => "authentication_error",
        403 => "permission_error",
        429 => "rate_limit_error",
        500..=599 => "server_error",
        _ => "invalid_request_error",
    }
}

pub(super) fn json_error(error: &ServiceError) -> Value {
    json!({"error": details(error, false)})
}

fn details(error: &ServiceError, stream: bool) -> Value {
    let parsed = serde_json::from_str::<Value>(&error.message).ok();
    let source = error.response_error.as_ref().or_else(|| {
        parsed.as_ref().and_then(|value| {
            value
                .pointer("/response/error")
                .or_else(|| value.get("error"))
        })
    });
    let mut result = source
        .filter(|value| value.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));
    let kind = if stream {
        if error.status >= 500 || error.status == 408 {
            "server_error"
        } else {
            "invalid_request_error"
        }
    } else {
        error_type(error.status)
    };
    let object = result.as_object_mut().unwrap();
    object.entry("type").or_insert_with(|| json!(kind));
    // Native codes carry continuation/isolation semantics and must remain available.
    object.entry("code").or_insert_with(|| json!(error.code));
    object
        .entry("message")
        .or_insert_with(|| json!(error.message));
    if stream {
        object.entry("param").or_insert(Value::Null);
    }
    sanitize(&mut result, 0);
    result
}

fn sensitive_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase().replace('-', "_");
    matches!(
        key.as_str(),
        "authorization" | "secret" | "password" | "passwd" | "apikey" | "token" | "client_key"
    ) || ["_secret", "_password", "api_key", "_token"]
        .iter()
        .any(|suffix| key.ends_with(suffix))
}

fn public_text(text: &str) -> String {
    // Include bare token assignments, which the narrower diagnostic URL/auth
    // sanitizer does not recognize, matching Go's public stream-error boundary.
    static ASSIGNMENT: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
        r#"(?i)((?:"?(?:api[_-]?key|access[_-]?token|token|authorization|secret)"?)\s*[=:]\s*"?)([^\s"&,;}]+)"#
    ).unwrap()
    });
    let text = ASSIGNMENT.replace_all(text, "${1}[REDACTED]");
    super::diagnostics::sanitize_error_text(&text)
        .replace("[redacted credential]", "[REDACTED]")
        .chars()
        .take(2048)
        .collect()
}

fn sanitize(value: &mut Value, depth: usize) {
    if depth > 32 {
        *value = Value::String("[redacted]".into());
        return;
    }
    match value {
        Value::Object(object) => {
            for (key, value) in object {
                if sensitive_key(key) {
                    *value = Value::String("[REDACTED]".into());
                } else {
                    sanitize(value, depth + 1);
                }
            }
        }
        Value::Array(array) => {
            for value in array {
                sanitize(value, depth + 1);
            }
        }
        Value::String(text) => *text = public_text(text),
        _ => {}
    }
}

pub(super) fn is_codex_client(headers: &HeaderMap) -> bool {
    let ua = headers
        .get("user-agent")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    if super::multi_agent_compat::is_codex_client(ua) {
        return true;
    }
    let originator = headers
        .get("originator")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    ["codex desktop", "codex-tui", "codex_cli_rs"]
        .iter()
        .any(|prefix| originator == *prefix || originator.starts_with(&format!("{prefix}/")))
}

pub(super) fn responses_event(error: &ServiceError, codex: bool, sequence: u64) -> Value {
    let detail = details(error, true);
    let mut event = if codex {
        json!({"type":"response.failed", "sequence_number":sequence, "response":{
            "id":format!("resp_{}",uuid::Uuid::now_v7()), "object":"response",
            "created_at":chrono::Utc::now().timestamp(), "status":"failed", "output":[], "error":detail}})
    } else {
        json!({"type":"error", "sequence_number":sequence, "error":detail})
    };
    // Preserve native retry metadata used by existing clients and protocol adapters.
    event["status"] = json!(error.status);
    if let Some(delay) = error.retry_after {
        event["retry_after"] = json!(delay.as_secs_f64());
    }
    event
}

pub(super) fn event_sse(event: &Value) -> Bytes {
    Bytes::from(format!(
        "event: {}\ndata: {}\n\n",
        event["type"].as_str().unwrap_or("error"),
        event
    ))
}

pub(super) fn responses_sse(error: &ServiceError, codex: bool, sequence: u64) -> Bytes {
    event_sse(&responses_event(error, codex, sequence))
}

pub(super) fn event_failure(event: &Value, fallback: u16) -> ServiceError {
    let error = super::upstream_errors::chat_failure(event, fallback).unwrap_or_else(|| {
        ServiceError::new(
            fallback,
            "upstream_error",
            "Upstream returned a failed response",
        )
        .with_error_details(super::upstream_errors::flat_error_details(event))
    });
    error.with_retry_after(super::events::retry_after_event(event))
}
