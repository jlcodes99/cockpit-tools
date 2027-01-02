// Specific upstream revocation is terminal for this credential. Generic
// 401/403, proxy errors and refresh-token ownership conflicts are not revocation.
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
    matches!(code.as_str(), "token_revoked" | "token_invalidated")
        && !message.contains("refresh_token")
        && !message.contains("refresh token")
        && !message.contains("刷新 token")
        && !message.contains("token 刷新")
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
    if account_has_known_access_token_revocation(account) {
        account.requires_reauth = true;
        account.reauth_reason = Some(crate::modules::i18n::translate(
            &crate::modules::config::get_user_config().language,
            "codex.authError.refreshTokenInvalidated",
            &[],
        ));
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
    if account_has_known_access_token_revocation(account) {
        return Err(crate::modules::i18n::translate(
            &crate::modules::config::get_user_config().language,
            "codex.authError.refreshTokenInvalidated",
            &[],
        ));
    }
    Ok(())
}
