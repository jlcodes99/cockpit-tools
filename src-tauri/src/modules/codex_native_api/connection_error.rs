//! Explain local connection failures using the attempted route, without probing
//! the network or treating a transport failure as an account authorization error.
use super::contract::{Route, ServiceError, TransportFailureKind};
use crate::modules::{config, i18n};
use std::error::Error;

pub(super) const LARGE_REQUEST_BYTES: u64 = 20 * 1024 * 1024;

pub(super) fn format_request_size_mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
}

pub(super) fn payload_too_large(request_bytes: u64) -> ServiceError {
    let size = format_request_size_mb(request_bytes);
    let message = i18n::translate(
        &config::get_user_config().language,
        "common.networkErrors.upstreamPayloadTooLarge",
        &[("size", &size)],
    );
    ServiceError::new(413, super::upstream_errors::REQUEST_SCOPED, message).with_error_details(
        serde_json::json!({"code": "request_too_large", "request_bytes": request_bytes}),
    )
}

#[derive(Clone, Copy)]
enum Cause {
    Connection,
    Timeout,
    ProxyAuth,
    LocalProxyUnavailable,
}

pub(super) fn request(route: &Route, source: &reqwest::Error) -> ServiceError {
    request_with_request_bytes(route, source, 0)
}

pub(super) fn request_with_request_bytes(
    route: &Route,
    source: &reqwest::Error,
    request_bytes: u64,
) -> ServiceError {
    let mut error = super::diagnostics::transport_failure(
        502,
        "upstream_unavailable",
        "Unable to connect to the selected upstream",
        source,
    );
    // Invalid URLs/builders are configuration failures, not network evidence.
    if source.is_builder() {
        return error;
    }
    // Reqwest can report a pre-header dispatch failure (such as an H2
    // stream reset) without the I/O classifications recognized above.
    // Count it against the large-request cap without granting replay safety.
    if request_bytes >= LARGE_REQUEST_BYTES
        && source.is_request()
        && error.transport_failure.is_none()
    {
        error.transport_failure = Some(TransportFailureKind::Network);
    }
    let cause = if source.is_timeout() {
        Cause::Timeout
    } else {
        classify(route, source)
    };
    explain_with_request_bytes(
        route,
        error,
        cause,
        &config::get_user_config().language,
        request_bytes,
    )
}

pub(super) fn timeout(route: &Route) -> ServiceError {
    timeout_with_request_bytes(route, 0)
}

pub(super) fn timeout_with_request_bytes(route: &Route, request_bytes: u64) -> ServiceError {
    explain_with_request_bytes(
        route,
        ServiceError::new(504, "upstream_connect_timeout", ""),
        Cause::Timeout,
        &config::get_user_config().language,
        request_bytes,
    )
}

fn classify(route: &Route, source: &(dyn Error + 'static)) -> Cause {
    let proxy = route
        .proxy_url
        .as_deref()
        .and_then(|url| url::Url::parse(url).ok());
    let local_proxy = proxy
        .as_ref()
        .and_then(url::Url::host_str)
        .is_some_and(|host| {
            host.eq_ignore_ascii_case("localhost")
                || host
                    .trim_matches(['[', ']'])
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback())
        });
    let mut current = Some(source);
    for _ in 0..32 {
        let Some(error) = current else { break };
        // These are CONNECT/SOCKS transport errors, never upstream response text.
        let detail = error.to_string().to_ascii_lowercase();
        if proxy.is_some()
            && (detail.contains("proxy authorization required")
                || detail.contains("socks error: credentials not accepted"))
        {
            return Cause::ProxyAuth;
        }
        if local_proxy
            && error
                .downcast_ref::<std::io::Error>()
                .is_some_and(|error| error.kind() == std::io::ErrorKind::ConnectionRefused)
        {
            return Cause::LocalProxyUnavailable;
        }
        current = error.source();
    }
    Cause::Connection
}

fn proxy_name(route: &Route) -> Option<String> {
    // proxy_url is the transport actually selected for this attempt; a stale
    // diagnostic label alone must not turn a direct request into a proxy error.
    let proxy = url::Url::parse(route.proxy_url.as_deref()?).ok()?;
    let name = route
        .proxy_route
        .as_ref()
        .filter(|value| value["kind"] == "proxy")
        .and_then(|value| value["name"].as_str())
        .map(str::trim)
        .filter(|name| !name.is_empty());
    // Endpoint-style labels omit userinfo, paths and queries. Never expose the
    // original proxy URL or a credential-bearing URL stored as a display name.
    if let Some(name) = name.filter(|name| !name.contains("://")) {
        return Some(
            super::diagnostics::sanitize_error_text(name)
                .chars()
                .take(160)
                .collect(),
        );
    }
    Some(format!(
        "{}:{}",
        proxy.host_str()?,
        proxy.port_or_known_default()?
    ))
}

#[cfg_attr(not(test), allow(dead_code))]
fn explain(route: &Route, error: ServiceError, cause: Cause, locale: &str) -> ServiceError {
    explain_with_request_bytes(route, error, cause, locale, 0)
}

fn explain_with_request_bytes(
    route: &Route,
    mut error: ServiceError,
    cause: Cause,
    locale: &str,
    request_bytes: u64,
) -> ServiceError {
    let target = if url::Url::parse(&route.base_url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .is_some_and(|host| host == "chatgpt.com" || host.ends_with(".chatgpt.com"))
    {
        "ChatGPT".to_owned()
    } else {
        i18n::translate(locale, "common.networkErrors.upstream", &[])
    };
    let proxy = proxy_name(route);
    let large_timeout = matches!(cause, Cause::Timeout) && request_bytes >= LARGE_REQUEST_BYTES;
    let key = match (proxy.is_some(), cause, large_timeout) {
        (true, Cause::ProxyAuth, _) => "common.networkErrors.proxyAuth",
        (true, Cause::LocalProxyUnavailable, _) => "common.networkErrors.localProxyUnavailable",
        (true, Cause::Timeout, true) => "common.networkErrors.proxyLargeRequestTimeout",
        (true, Cause::Timeout, false) => "common.networkErrors.proxyTimeout",
        (true, Cause::Connection, _) => "common.networkErrors.proxyConnection",
        (false, Cause::Timeout, true) => "common.networkErrors.directLargeRequestTimeout",
        (false, Cause::Timeout, false) => "common.networkErrors.directTimeout",
        (false, _, _) => "common.networkErrors.directConnection",
    };
    let size = if large_timeout {
        format_request_size_mb(request_bytes)
    } else {
        String::new()
    };
    error.message = i18n::translate(
        locale,
        key,
        &[
            ("proxy", proxy.as_deref().unwrap_or_default()),
            ("target", &target),
            ("size", &size),
        ],
    );
    error
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_rejection_includes_the_attempt_size_and_is_request_scoped() {
        let bytes = 34_707_866;
        let error = payload_too_large(bytes);
        assert_eq!(error.status, 413);
        assert_eq!(error.code, super::super::upstream_errors::REQUEST_SCOPED);
        assert!(error.message.contains("33.1 MB"), "{error}");
        assert!(error.transport_failure_kind().is_none());
        assert!(!error.credential_scope);
        assert_eq!(error.response_error.unwrap()["request_bytes"], bytes);
    }
}
