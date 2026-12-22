use super::*;
use crate::error::{AppError, AppResult};
use crate::models::account::AgyQuotaError;
use crate::modules::antigravity_cli_quota::QuotaSnapshot;

pub(super) async fn finish(
    account: &mut Account,
    started_at: i64,
    result: Result<QuotaSnapshot, AgyQuotaError>,
    persist: impl AsyncFnOnce(&mut Account, &TokenData, Option<AgyQuotaCheck>) -> AppResult<()>,
) -> AppResult<QuotaData> {
    let snapshot = match result {
        Ok(snapshot) => snapshot,
        Err(error) => {
            modules::logger::log_warn(&format!(
                "Antigravity CLI quota refresh failed: account_id={}, reason={}",
                account.id, error.reason
            ));
            if error.reason == "ANTIGRAVITY_QUOTA_UNSUPPORTED" {
                account.quota_error = None;
                let check = AgyQuotaCheck {
                    started_at,
                    error: Some(error),
                    fallback_succeeded: false,
                };
                let expected_token = account.token.clone();
                persist(account, &expected_token, Some(check)).await?;
                let mut quota = QuotaData::new();
                quota.queried_with_agy = Some(true);
                quota.quota_unsupported = Some(true);
                merge_preserved_quota_metadata(&mut quota, account.quota.as_ref());
                quota.project_id = account.token.project_id.clone().or(quota.project_id);
                quota.is_gcp_tos = account.token.is_gcp_tos.or(quota.is_gcp_tos);
                return Ok(quota);
            }
            let reason = error.reason.clone();
            let check = AgyQuotaCheck {
                started_at,
                error: Some(error),
                fallback_succeeded: false,
            };
            account.quota_error = Some(QuotaErrorInfo {
                code: None,
                message: reason.clone(),
                reason: Some(reason.clone()),
                validation_url: None,
                timestamp: chrono::Utc::now().timestamp(),
            });
            let expected_token = account.token.clone();
            persist(account, &expected_token, Some(check)).await?;
            return Err(AppError::Account(reason));
        }
    };

    let expected_token = account.token.clone();
    if let Some(token) = snapshot.renewed_token {
        account.token = token;
    }
    if account.is_invalid_grant_disabled()
        || matches!(
            account.disabled_reason.as_deref(),
            Some("verification_required" | "subscription_required")
        )
    {
        account.clear_disabled();
    }
    account.quota_error = None;
    let check = AgyQuotaCheck {
        started_at,
        error: None,
        fallback_succeeded: false,
    };
    persist(account, &expected_token, Some(check)).await?;
    let mut quota = snapshot.quota;
    let credits = std::mem::take(&mut quota.credits);
    merge_preserved_quota_metadata(&mut quota, account.quota.as_ref());
    quota.credits = credits;
    quota.project_id = account.token.project_id.clone().or(quota.project_id);
    quota.is_gcp_tos = account.token.is_gcp_tos.or(quota.is_gcp_tos);
    Ok(quota)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    fn account() -> Account {
        Account::new(
            "policy-test".into(),
            "policy@example.invalid".into(),
            TokenData::new("access".into(), "refresh".into(), 3600, None, None, None),
        )
    }

    fn snapshot() -> QuotaSnapshot {
        QuotaSnapshot {
            quota: QuotaData::new(),
            renewed_token: None,
        }
    }

    #[tokio::test]
    async fn agy_only_failure_does_not_call_legacy_or_tier() {
        let mut account = account();
        let persist_calls = Arc::new(AtomicUsize::new(0));
        let persist_count = persist_calls.clone();
        let error = AgyQuotaError {
            reason: "ANTIGRAVITY_QUOTA_CLI_TIMEOUT".into(),
            detail: None,
            validation_url: None,
            appeal_url: None,
            exit_code: None,
            cli: None,
        };
        let result = finish(&mut account, 7, Err(error), async move |_, _, _| {
            persist_count.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
        .await;
        assert!(result.is_err());
        assert_eq!(persist_calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn agy_only_keeps_known_plan_without_subscription_lookup() {
        let mut account = account();
        let mut previous = QuotaData::new();
        previous.subscription_tier = Some("PRO".into());
        previous.tier_id = Some("g1-pro-tier".into());
        account.quota = Some(previous);
        let result = finish(&mut account, 8, Ok(snapshot()), async |_, _, _| Ok(()))
            .await
            .unwrap();
        assert_eq!(result.subscription_tier.as_deref(), Some("PRO"));
        assert_eq!(result.tier_id.as_deref(), Some("g1-pro-tier"));
    }

    #[tokio::test]
    async fn agy_only_prefers_fresh_plan_and_leaves_missing_history_unknown() {
        let mut account = account();
        for plan in [None, Some("PRO"), Some("FREE")] {
            let mut fresh = snapshot();
            fresh.quota.subscription_tier = plan.map(str::to_owned);
            fresh.quota.tier_id = plan.map(str::to_owned);
            let result = finish(&mut account, 9, Ok(fresh), async |_, _, _| Ok(()))
                .await
                .unwrap();
            assert_eq!(result.subscription_tier.as_deref(), plan);
            assert_eq!(result.tier_id.as_deref(), plan);
            account.quota = Some(result);
        }
    }

    #[test]
    fn later_agy_success_supersedes_an_older_failure() {
        let mut account = Account::new(
            "test-account".to_owned(),
            "quota@example.invalid".to_owned(),
            TokenData::new("access".into(), "refresh".into(), 3600, None, None, None),
        );
        let old_failure = AgyQuotaCheck {
            started_at: 10,
            error: Some(modules::antigravity_cli_quota::QuotaError::RegionIneligible.into()),
            fallback_succeeded: true,
        };
        let success = AgyQuotaCheck {
            started_at: 11,
            error: None,
            fallback_succeeded: false,
        };
        account.agy_quota_check = Some(success.clone());
        assert!(quota_check_is_newer(&account, Some(&old_failure)));
        assert!(!quota_check_is_newer(&account, Some(&success)));
    }

    #[tokio::test]
    async fn quota_unsupported_succeeds_without_error_or_fallback() {
        let mut account = account();
        account.token.oauth_client_key =
            Some(crate::modules::oauth::UNIFIED_OAUTH_CLIENT_KEY.into());
        let mut previous = QuotaData::new();
        previous.subscription_tier = Some("TEAM".into());
        account.quota = Some(previous);
        let error = AgyQuotaError {
            reason: "ANTIGRAVITY_QUOTA_UNSUPPORTED".into(),
            detail: None,
            validation_url: None,
            appeal_url: None,
            exit_code: None,
            cli: None,
        };
        let result = finish(
            &mut account,
            10,
            Err(error),
            async |_, _, _| Ok(()),
        )
        .await
        .unwrap();
        assert_eq!(result.quota_unsupported, Some(true));
        assert_eq!(result.queried_with_agy, Some(true));
        assert_eq!(result.subscription_tier.as_deref(), Some("TEAM"));
        assert!(account.quota_error.is_none());
    }
}
