const CLIENT_ID: &str = "1071006060591-tmhssin2h21lcre235vtolojh4g403ep.apps.googleusercontent.com";
const CLIENT_SECRET: &str = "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";
pub(crate) const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
pub(super) const DEFAULT_OAUTH_CLIENT_KEY: &str = "antigravity_enterprise";
const TOKEN_REFRESH_SKEW_SECONDS: i64 = 900;
pub const AICODE_SCOPE: &str = "https://www.googleapis.com/auth/aicode";
pub const FLEXIBLE_API_SCOPE: &str = "https://www.googleapis.com/auth/flexible-api";
pub const UNIFIED_OAUTH_CLIENT_KEY: &str = "antigravity_unified";
pub fn scope_has_flexible_api(scope: Option<&str>) -> bool {
    scope.is_some_and(|raw| {
        raw.split_whitespace()
            .any(|item| item.eq_ignore_ascii_case(FLEXIBLE_API_SCOPE))
    })
}

pub fn id_token_uses_unified_client(id_token: Option<&str>) -> bool {
    super::antigravity_credential::uses_cloud_client(id_token)
}

pub fn is_unified_oauth_metadata(
    oauth_client_key: Option<&str>,
    granted_scopes: Option<&str>,
    id_token: Option<&str>,
) -> bool {
    oauth_client_key
        .map(normalize_oauth_client_key)
        .is_some_and(|key| key == UNIFIED_OAUTH_CLIENT_KEY)
        || scope_has_flexible_api(granted_scopes)
        || id_token_uses_unified_client(id_token)
}

pub fn scope_lacks_aicode(scope: Option<&str>) -> bool {
    if scope_has_flexible_api(scope) {
        return false;
    }
    let Some(scope) = scope.map(str::trim).filter(|value| !value.is_empty()) else {
        return false;
    };
    !scope
        .split_whitespace()
        .any(|item| item.eq_ignore_ascii_case(AICODE_SCOPE))
}

fn normalize_oauth_client_key(value: &str) -> String {
    value.trim().to_ascii_lowercase()
}

fn resolve_oauth_client_key(preferred: Option<&str>) -> Result<String, String> {
    match preferred.map(normalize_oauth_client_key) {
        Some(key) if key == DEFAULT_OAUTH_CLIENT_KEY => Ok(key),
        Some(key) if key == UNIFIED_OAUTH_CLIENT_KEY => {
            Err("统一授权 OAuth Token 需通过 agy 刷新，不支持旧版 client_secret 通道".to_string())
        }
        Some(key) if key.is_empty() => Ok(DEFAULT_OAUTH_CLIENT_KEY.to_string()),
        Some(key) => Err(format!(
            "未知 OAuth client: {}，当前版本仅支持 {}",
            key, DEFAULT_OAUTH_CLIENT_KEY
        )),
        None => Ok(DEFAULT_OAUTH_CLIENT_KEY.to_string()),
    }
}

pub(crate) fn oauth_client_config(
    preferred: Option<&str>,
) -> Result<(&'static str, &'static str, String), String> {
    let key = resolve_oauth_client_key(preferred)?;
    Ok((CLIENT_ID, CLIENT_SECRET, key))
}

const REFRESH_TRANSPORT_ERROR_PREFIX: &str = "[transient_transport]";

pub(crate) fn format_refresh_transport_error(context: &str, error: reqwest::Error) -> String {
    if error.is_timeout() || error.is_connect() || error.is_body() || error.is_request() {
        format!("{}: {} {}", context, REFRESH_TRANSPORT_ERROR_PREFIX, error)
    } else {
        format!("{}: {}", context, error)
    }
}

pub(crate) fn is_transient_http_status(status: u16) -> bool {
    matches!(status, 408 | 429 | 500..=599)
}

pub(crate) fn is_transient_http_error(error: &str) -> bool {
    error.match_indices("status=").any(|(index, prefix)| {
        error[index + prefix.len()..]
            .split(|ch: char| !ch.is_ascii_digit())
            .next()
            .and_then(|code| code.parse().ok())
            .is_some_and(is_transient_http_status)
    })
}

pub(crate) fn is_transient_refresh_transport_error(error: &str) -> bool {
    error
        .split_once(": ")
        .is_some_and(|(_, error)| error.starts_with(REFRESH_TRANSPORT_ERROR_PREFIX))
}

pub(crate) fn is_transient_network_message(error: &str) -> bool {
    [
        "error sending request",
        "error decoding response body",
        "timed out",
        "timeout",
        "connection reset",
        "connection refused",
        "connection closed",
        "broken pipe",
        "dns error",
        "超时",
        "连接重置",
    ]
    .iter()
    .any(|marker| error.contains(marker))
}

/// A usable login takes the local path. Missing access or expiry is never a cache hit.
pub(crate) fn needs_renewal(token: &crate::models::TokenData, now: i64) -> bool {
    token.access_token.trim().is_empty()
        || token.expiry_timestamp <= now + TOKEN_REFRESH_SKEW_SECONDS
}

#[cfg(test)]
mod antigravity_cli_tests {
    use super::*;
    #[test]
    fn fresh_known_login_needs_no_cli_query() {
        let mut token =
            crate::models::TokenData::new("valid".into(), "r".into(), 3600, None, None, None);
        let now = token.expiry_timestamp - 3600;
        assert!(!needs_renewal(&token, now));
        token.expiry_timestamp = now + 120;
        assert!(needs_renewal(&token, now));
        token.expiry_timestamp = 0;
        assert!(needs_renewal(&token, now));
        token.expiry_timestamp = now + 3600;
        token.access_token.clear();
        assert!(needs_renewal(&token, now));
    }
}
