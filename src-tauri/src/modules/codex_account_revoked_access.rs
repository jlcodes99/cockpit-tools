// Specific upstream revocation or deactivation is terminal for this credential.
// Generic 401/403, proxy errors and refresh-token ownership conflicts are not revocation.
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

pub(crate) fn account_has_known_access_token_revocation(account: &CodexAccount) -> bool {
    if account.is_api_key_auth()
        || account.is_agent_identity_auth()
        || account.is_web_session_auth()
    {
        return false;
    }
    let Some(error) = account.quota_error.as_ref() else {
        return false;
    };
    let code = error
        .code
        .as_deref()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let message = error.message.to_ascii_lowercase();
    if is_refresh_failure_message(&message) || is_non_auth_http_error_message(&message) {
        return false;
    }
    is_terminal_auth_error_code(&code)
        || (!matches!(
            code.as_str(),
            "refresh_token_reused" | "refresh_token_expired"
        ) && extract_terminal_auth_error_code(&message).is_some())
}

pub(crate) fn observe_known_access_token_revocation(account: &mut CodexAccount) {
    if account_has_known_access_token_revocation(account) {
        let code = account.quota_error.as_ref().and_then(|error| {
            error
                .code
                .as_deref()
                .filter(|code| is_terminal_auth_error_code(code))
                .or_else(|| extract_terminal_auth_error_code(&error.message))
        });
        account.requires_reauth = true;
        account.reauth_reason = Some(terminal_auth_reauth_reason(code));
    }
}

fn reject_known_access_token_revocation(account: &CodexAccount) -> Result<(), String> {
    if account_has_known_access_token_revocation(account) {
        let code = account.quota_error.as_ref().and_then(|error| {
            error
                .code
                .as_deref()
                .filter(|code| is_terminal_auth_error_code(code))
                .or_else(|| extract_terminal_auth_error_code(&error.message))
        });
        return Err(terminal_auth_reauth_reason(code));
    }
    Ok(())
}
