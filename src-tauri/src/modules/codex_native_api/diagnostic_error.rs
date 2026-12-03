//! Bounded local failure details. Never retain URLs, credentials or authorization values.
use super::super::contract::{ServiceError, TransportFailureKind};
use axum::http::{header, HeaderMap, StatusCode};
use regex::Regex;
use serde_json::Value;
use std::{error::Error, sync::LazyLock};

pub(crate) fn is_cloudflare_challenge(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("challenge-platform")
        || lower.contains("cf-mitigated")
        || lower.contains("cloudflare challenge")
        || (lower.contains("cloudflare") && lower.contains("<html")
            && (lower.contains("just a moment") || lower.contains("attention required")))
}

pub(crate) fn cloudflare_gateway_message(status: StatusCode, headers: &HeaderMap) -> Option<String> {
    if !matches!(status, StatusCode::BAD_GATEWAY | StatusCode::GATEWAY_TIMEOUT)
        || !headers.get(header::CONTENT_TYPE).and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.split(';').next().is_some_and(|mime| mime.trim().eq_ignore_ascii_case("text/html")))
    {
        return None;
    }
    let ray = headers.get("cf-ray")?.to_str().ok()?.trim();
    if ray.is_empty() || ray.len() > 64 || !ray.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-') {
        return None;
    }
    Some(crate::modules::i18n::translate(
        &crate::modules::config::get_user_config().language,
        "codex.requestDiagnostics.cloudflareGatewayError",
        &[("status", status.as_str()), ("ray", ray)],
    ))
}

pub(crate) fn sanitize_error_text(message: &str) -> String {
    static URL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)\b[a-z][a-z0-9+.-]*://[^\s"'<>]+"#).unwrap());
    static AUTH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)\b(?:bearer|basic)\s+[^\s,;]+|\b(?:authorization|api[-_]?key|access[-_]?token|refresh[-_]?token|id[-_]?token|token|password|passwd|secret)\s*["']?\s*[:=]\s*(?:"[^"]*"|'[^']*'|(?:(?:bearer|basic)\s+)?[^\s,;}]+)|\bsk-[A-Za-z0-9_-]+"# ).unwrap()
    });
    let bounded: String = message
        .chars()
        .take(8192)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let without_urls = URL.replace_all(&bounded, "[redacted URL]");
    AUTH.replace_all(&without_urls, "[redacted credential]")
        .chars()
        .take(4096)
        .collect()
}

pub(crate) fn transport_failure(
    status: u16,
    code: &'static str,
    context: &str,
    error: &(dyn Error + 'static),
) -> ServiceError {
    let mut details = Vec::new();
    let mut current = Some(error);
    let mut timed_out = false;
    let mut tls_decrypt = false;
    let mut http2_decrypt = false;
    let mut network_failure = false;
    // Bootstrap can rewrap a reqwest body before canonical adaptation. Its
    // real TLS cause sits deeper than eight wrappers; still bound traversal
    // so a malformed/cyclic Error implementation cannot block the request.
    for _ in 0..32 {
        let Some(error) = current else {
            break;
        };
        // Canonical stream adapters wrap this error in io::Error. Keep its
        // classification instead of stringifying it into an untyped 502.
        if let Some(error) = error.downcast_ref::<ServiceError>() {
            return error.clone();
        }
        tls_decrypt |= matches!(
            error.downcast_ref::<rustls::Error>(),
            Some(rustls::Error::DecryptError)
        );
        // h2 stores IO causes as (kind, string), and its Error::source is empty.
        // Only recognize this exact local IO signature, never upstream JSON/text.
        http2_decrypt |= error.downcast_ref::<h2::Error>()
            .and_then(h2::Error::get_io)
            .is_some_and(|io| io.kind() == std::io::ErrorKind::InvalidData
                && io.to_string() == "cannot decrypt peer's message");
        network_failure |= error.downcast_ref::<std::io::Error>().is_some_and(|error| {
            matches!(error.kind(), std::io::ErrorKind::ConnectionReset
                | std::io::ErrorKind::ConnectionAborted | std::io::ErrorKind::ConnectionRefused
                | std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::NotConnected
                | std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::TimedOut)
        }) || error.downcast_ref::<reqwest::Error>()
            .is_some_and(|error| error.is_connect() || error.is_timeout())
            || error.downcast_ref::<hyper::Error>()
                .is_some_and(|error| error.is_closed() || error.is_incomplete_message() || error.is_timeout());
        let detail = sanitize_error_text(&error.to_string());
        timed_out |= error
            .downcast_ref::<std::io::Error>()
            .is_some_and(|error| error.kind() == std::io::ErrorKind::TimedOut)
            || error
                .downcast_ref::<reqwest::Error>()
                .is_some_and(reqwest::Error::is_timeout);
        if !detail.is_empty() && details.len() < 8 && !details.contains(&detail) {
            details.push(detail);
        }
        current = error
            .downcast_ref::<std::io::Error>()
            .and_then(std::io::Error::get_ref)
            .map(|inner| inner as &(dyn Error + 'static))
            .or_else(|| error.downcast_ref::<h2::Error>().and_then(h2::Error::get_io)
                .map(|inner| inner as &(dyn Error + 'static)))
            .or_else(|| error.source());
    }
    // A transport deadline is different from EOF or a missing terminal event.
    // Classify only typed evidence; an upstream message mentioning timeouts is
    // not proof that our read timed out.
    let (status, code) = if code == "upstream_stream_error" && timed_out {
        (504, "upstream_timeout")
    } else {
        (status, code)
    };
    // Display implementations often include their source already, and io::Error
    // can expose it again through get_ref. Keep each cause once, omitting only
    // generic transport layers when a more specific cause is available.
    let message = concise_transport_details(&details);
    let mut error = ServiceError::new(status, code, format!("{context}: {message}"));
    error.transport_failure = if http2_decrypt {
        Some(TransportFailureKind::TlsDecryptHttp2)
    } else if tls_decrypt {
        Some(TransportFailureKind::TlsDecrypt)
    } else {
        network_failure.then_some(TransportFailureKind::Network)
    };
    error
}

fn concise_transport_details(details: &[String]) -> String {
    let is_layer = |text: &str| {
        matches!(
            text,
            "error decoding response body"
                | "request or response body error"
                | "error reading a body from connection"
                | "client error (Connect)"
                | "http2 error"
        )
    };
    let specific: Vec<_> = details
        .iter()
        .filter(|text| !is_layer(text))
        // A parent display may already contain its source verbatim.
        .filter(|text| {
            !details
                .iter()
                .any(|other| other.len() > text.len() && other.ends_with(&format!(": {text}")))
        })
        .map(String::as_str)
        .collect();
    if specific.is_empty() {
        details
            .last()
            .map(String::as_str)
            .unwrap_or("unknown transport error")
            .to_owned()
    } else {
        specific.join(": ")
    }
}

pub(crate) fn upstream_error_metadata(value: &Value) -> (Option<String>, bool) {
    upstream_error_metadata_status(0, value)
}

/// WebSocket errors can wrap the HTTP error envelope under `body`.
pub(crate) fn error_object(value: &Value) -> &Value {
    let has_detail = |error: &&Value| super::super::upstream_errors::error_value(error);
    value
        .pointer("/response/error")
        .filter(has_detail)
        .or_else(|| value.get("error").filter(has_detail))
        .or_else(|| {
            // A named non-error event can carry provider metadata under body.
            // Only infer an error there when the wire event permits it.
            super::super::upstream_errors::can_infer_wrapped_error(value, None)
                .then(|| value.pointer("/body/error").filter(has_detail))
                .flatten()
        })
        .or_else(|| value.get("detail").filter(has_detail))
        .unwrap_or(value)
}

pub(crate) fn upstream_error_metadata_status(status: u16, value: &Value) -> (Option<String>, bool) {
    let error = error_object(value);
    let code = error
        .get("code")
        .or_else(|| error.get("type"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let scope = (status == 401
        && [
            "/error/type",
            "/type",
            "/response/error/type",
            "/body/error/type",
            "/original_error_type",
        ]
        .iter()
        .any(|path| {
            value
                .pointer(path)
                .and_then(Value::as_str)
                .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("authentication_error"))
        }))
        || matches!(
            code,
            "usage_limit_reached"
                | "subscription_sharing_usage_limit_exceeded"
                | "subscription_sharing_invalid_user"
                | "subscription_sharing_user_not_eligible"
                | "chatpass_v2_scope_not_authorized"
                | "chatpass_v2_invalid_authorization_context"
                | "insufficient_quota"
                | "invalid_grant"
                | "reauthorization_required"
                | "account_deactivated"
                | "account_disabled"
                | "account_suspended"
                | "organization_deactivated"
                | "quota_exceeded"
        );
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .or_else(|| error.as_str())
        .map(sanitize_error_text);
    (message, scope)
}

pub(crate) fn failure_phase(code: &str) -> &'static str {
    match code {
        "upstream_unavailable"
        | "upstream_connect_timeout"
        | "websocket_connect_failed"
        | "websocket_connect_timeout" => "dial",
        "upstream_stream_error" | "incomplete_upstream_stream" | "upstream_timeout" => {
            "stream_read"
        }
        "upstream_idle_timeout" => "stream_idle",
        "image_output_missing" => "upstream_response",
        "upstream_total_timeout" => "total_timeout",
        "network_recovery_exhausted" => "network_recovery",
        "client_cancelled" | "client_disconnected" | "client_interrupted" => "client_cancelled",
        "identity_store_unavailable" | "identity_store_full" | "unknown_upstream_state" => {
            "identity"
        }
        _ => "upstream",
    }
}
