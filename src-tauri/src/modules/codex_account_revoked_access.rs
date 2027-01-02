// Specific upstream revocation or deactivation is terminal for this credential.
// Generic 401/403, proxy errors and refresh-token ownership conflicts are not revocation.
pub(crate) fn is_terminal_deactivation_code(code: &str) -> bool {
    matches!(
        code.trim().to_ascii_lowercase().as_str(),
        "account_deactivated"
            | "account_disabled"
            | "account_suspended"
            | "deactivated_workspace"
            | "organization_deactivated"
    )
}

pub(crate) fn is_terminal_revocation_or_deactivation_code(code: &str) -> bool {
    let normalized = code.trim().to_ascii_lowercase();
    matches!(
        normalized.as_str(),
        "token_revoked" | "token_invalidated" | "refresh_token_invalidated"
    ) || is_terminal_deactivation_code(&normalized)
}

fn is_terminal_auth_error_code(code: &str) -> bool {
    matches!(
        code.trim().to_ascii_lowercase().as_str(),
        "token_revoked"
            | "token_invalidated"
            | "account_deactivated"
            | "deactivated_workspace"
    )
}

fn is_refresh_failure_message(lower: &str) -> bool {
    lower.contains("refresh_token")
        || lower.contains("refresh token")
        || lower.contains("刷新 token")
        || lower.contains("token 刷新")
}

fn is_non_auth_http_error_message(lower: &str) -> bool {
    static NON_AUTH_HTTP: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"返回错误\s+(?:400|429|5\d\d)\b").expect("valid HTTP status pattern")
    });
    NON_AUTH_HTTP.is_match(lower)
}

fn is_auth_http_error_message(lower: &str) -> bool {
    static AUTH_HTTP: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"返回错误\s+(?:401|403)\b").expect("valid auth HTTP status pattern")
    });
    AUTH_HTTP.is_match(lower)
}

fn extract_terminal_auth_error_code(message: &str) -> Option<&'static str> {
    static ACCOUNT_DEACTIVATED: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| {
            regex::Regex::new(r"(?i)\baccount_deactivated\b").expect("valid error code pattern")
        });
    static DEACTIVATED_WORKSPACE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| {
            regex::Regex::new(r"(?i)\bdeactivated_workspace\b").expect("valid error code pattern")
        });
    static TOKEN_REVOKED: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)\btoken_revoked\b").expect("valid error code pattern")
    });
    static TOKEN_INVALIDATED: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)\btoken_invalidated\b").expect("valid error code pattern")
    });
    if ACCOUNT_DEACTIVATED.is_match(message) {
        return Some("account_deactivated");
    }
    if DEACTIVATED_WORKSPACE.is_match(message) {
        return Some("deactivated_workspace");
    }
    if TOKEN_REVOKED.is_match(message) {
        return Some("token_revoked");
    }
    if TOKEN_INVALIDATED.is_match(message)
        || message
            .to_ascii_lowercase()
            .contains("authentication token has been invalidated")
    {
        return Some("token_invalidated");
    }
    None
}

fn terminal_auth_reauth_reason(code: Option<&str>) -> String {
    let base = crate::modules::i18n::translate(
        &crate::modules::config::get_user_config().language,
        "codex.authError.refreshTokenInvalidated",
        &[],
    );
    match code
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| is_terminal_auth_error_code(value))
    {
        Some(code) => format!("{base} [error_code:{code}]"),
        None => base,
    }
}

pub(crate) fn is_terminal_subscription_auth_error(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    is_auth_http_error_message(&lower)
        && !is_refresh_failure_message(&lower)
        && extract_terminal_auth_error_code(&lower).is_some()
}

pub(crate) fn observe_subscription_auth_error(account: &mut CodexAccount, error: &str) -> bool {
    if account.is_api_key_auth()
        || account.is_agent_identity_auth()
        || account.is_web_session_auth()
        || !is_terminal_subscription_auth_error(error)
    {
        return false;
    }
    account.requires_reauth = true;
    account.reauth_reason = Some(terminal_auth_reauth_reason(
        extract_terminal_auth_error_code(error),
    ));
    true
}

fn known_access_token_revocation_code(account: &CodexAccount) -> Option<&str> {
    if account.is_api_key_auth()
        || account.is_agent_identity_auth()
        || account.is_web_session_auth()
    {
        return None;
    }
    let error = account.quota_error.as_ref()?;
    let message = error.message.to_ascii_lowercase();
    if is_refresh_failure_message(&message) || is_non_auth_http_error_message(&message) {
        return None;
    }
    let code = error.code.as_deref().unwrap_or_default().trim();
    if is_terminal_auth_error_code(code) {
        return Some(code);
    }
    if code.eq_ignore_ascii_case("refresh_token_reused")
        || code.eq_ignore_ascii_case("refresh_token_expired")
    {
        return None;
    }
    extract_terminal_auth_error_code(&message)
}

pub(crate) fn account_has_known_access_token_revocation(account: &CodexAccount) -> bool {
    known_access_token_revocation_code(account).is_some()
}

pub(crate) fn account_has_terminal_deactivation(account: &CodexAccount) -> bool {
    if account.is_api_key_auth()
        || account.is_agent_identity_auth()
        || account.is_web_session_auth()
    {
        return false;
    }
    if let Some(error) = account.quota_error.as_ref() {
        if error
            .code
            .as_deref()
            .is_some_and(is_terminal_deactivation_code)
        {
            return true;
        }
        let lower = error.message.to_ascii_lowercase();
        if [
            "account_deactivated",
            "account_disabled",
            "account_suspended",
            "deactivated_workspace",
            "organization_deactivated",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
        {
            return true;
        }
    }
    if let Some(reason) = account.reauth_reason.as_deref() {
        let lower = reason.to_ascii_lowercase();
        if [
            "account_deactivated",
            "account_disabled",
            "account_suspended",
            "deactivated_workspace",
            "organization_deactivated",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
        {
            return true;
        }
    }
    false
}

/// Returns `true` only when a local OAuth account is confirmed to be in a
/// terminal revoked/deactivated/reauth-required state that cannot serve API
/// routes. Transient 5xx, timeouts, 429 rate limits, proxy errors, generic
/// 401/403, and `refresh_token_reused` races always return `false`.
pub(crate) fn is_local_oauth_account_terminal_reauth(account: &CodexAccount) -> bool {
    if account.is_api_key_auth()
        || account.is_agent_identity_auth()
        || account.is_web_session_auth()
        || is_chatgpt_plan_account(account)
        || is_pending_oauth_account(account)
    {
        return false;
    }
    if account
        .reauth_reason
        .as_deref()
        .is_some_and(is_refresh_token_reused_error)
        || account.quota_error.as_ref().is_some_and(|error| {
            error
                .code
                .as_deref()
                .is_some_and(is_refresh_token_reused_error)
                || is_refresh_token_reused_error(&error.message)
        })
    {
        return false;
    }
    if account_has_known_access_token_revocation(account)
        || account_has_terminal_deactivation(account)
    {
        return true;
    }
    if account.quota_error.as_ref().is_some_and(|error| {
        error
            .code
            .as_deref()
            .is_some_and(is_terminal_revocation_or_deactivation_code)
    }) {
        return true;
    }
    account.requires_reauth && !api_account_auth_allows_routing(account)
}

pub(crate) fn observe_known_access_token_revocation(account: &mut CodexAccount) {
    if let Some(code) = known_access_token_revocation_code(account) {
        account.reauth_reason = Some(terminal_auth_reauth_reason(Some(code)));
        account.requires_reauth = true;
    } else if account_has_terminal_deactivation(account) {
        account.requires_reauth = true;
        if account
            .reauth_reason
            .as_deref()
            .map(str::trim)
            .unwrap_or_default()
            .is_empty()
        {
            account.reauth_reason = account
                .quota_error
                .as_ref()
                .map(|error| error.message.clone())
                .filter(|msg| !msg.trim().is_empty());
        }
    }
}

fn reject_known_access_token_revocation(account: &CodexAccount) -> Result<(), String> {
    if let Some(code) = known_access_token_revocation_code(account) {
        return Err(terminal_auth_reauth_reason(Some(code)));
    }
    Ok(())
}
