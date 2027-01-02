mod direct_account_auth_guard_tests {
    use super::*;
    use crate::models::codex::{CodexQuotaErrorInfo, CodexTokens};

    fn oauth_with_exp(exp: i64) -> CodexAccount {
        let payload = serde_json::json!({"exp": exp});
        let token = format!(
            "header.{}.sig",
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload.to_string())
        );
        CodexAccount::new(
            "direct-fixture".into(),
            "direct@example.invalid".into(),
            CodexTokens {
                id_token: token.clone(),
                access_token: token,
                refresh_token: Some("rt-fixture".into()),
            },
        )
    }

    #[test]
    fn direct_codex_account_blocks_revoked_unexpired_at_and_keeps_grant_only_fallback() {
        let future = chrono::Utc::now().timestamp() + 3600;
        let past = 1;

        // Grant-only refresh failure with valid AT remains usable.
        let mut grant_only = oauth_with_exp(future);
        grant_only.requires_reauth = true;
        grant_only.reauth_reason = Some("Token 刷新失败: error_code=invalid_grant".into());
        assert!(reject_direct_codex_account_if_auth_blocked(&grant_only).is_ok());
        assert!(direct_codex_account_allows_unexpired_reauth(&grant_only));

        for message in ["API 返回错误 401 Unauthorized", "API 返回错误 403 Forbidden (WAF)"] {
            let mut retryable = oauth_with_exp(future);
            retryable.quota_error = Some(CodexQuotaErrorInfo {
                code: None, message: message.into(), timestamp: 1,
            });
            assert!(reject_direct_codex_account_if_auth_blocked(&retryable).is_ok());
        }

        // Server-revoked / deactivated unexpired AT must be rejected locally.
        for reason in [
            "token_revoked",
            "token_invalidated",
            "account_deactivated",
            "deactivated_workspace",
            "Token 刷新失败: error_code=account_deactivated",
        ] {
            let mut account = oauth_with_exp(future);
            account.requires_reauth = true;
            account.reauth_reason = Some(reason.into());
            assert!(
                reject_direct_codex_account_if_auth_blocked(&account).is_err(),
                "{reason}"
            );
            assert!(
                !direct_codex_account_allows_unexpired_reauth(&account),
                "{reason}"
            );
        }

        for (code, message) in [
            (
                Some("token_revoked"),
                "API 返回错误 401 Unauthorized [error_code:token_revoked]",
            ),
            (
                Some("account_deactivated"),
                "API 返回错误 403 Forbidden [error_code:account_deactivated]",
            ),
        ] {
            let mut account = oauth_with_exp(future);
            account.quota_error = Some(CodexQuotaErrorInfo {
                code: code.map(str::to_owned),
                message: message.into(),
                timestamp: 1,
            });
            assert!(
                reject_direct_codex_account_if_auth_blocked(&account).is_err(),
                "{message}"
            );
            assert!(
                !direct_codex_account_allows_unexpired_reauth(&account),
                "{message}"
            );
        }

        // Expired AT with terminal revocation is still blocked.
        let mut expired_revoked = oauth_with_exp(past);
        expired_revoked.quota_error = Some(CodexQuotaErrorInfo {
            code: Some("account_deactivated".into()),
            message: "API 返回错误 403 Forbidden [error_code:account_deactivated]".into(),
            timestamp: 1,
        });
        assert!(reject_direct_codex_account_if_auth_blocked(&expired_revoked).is_err());

        // Expired AT with generic non-terminal 401 falls through to normal refresh preparation.
        let mut expired_generic = oauth_with_exp(past);
        expired_generic.quota_error = Some(CodexQuotaErrorInfo {
            code: Some("token_expired".into()),
            message: "API 返回错误 401 Unauthorized [error_code:token_expired]".into(),
            timestamp: 1,
        });
        assert!(reject_direct_codex_account_if_auth_blocked(&expired_generic).is_ok());
    }
}
