use super::*;
use crate::error::{AppError, AppResult};
use crate::models::account::AgyQuotaError;
use crate::modules::antigravity_cli_quota::QuotaSnapshot;

// An unsupported response is a status, not a new quota observation. Keep the
// last successful timestamp and source and never record a duplicate sample.
pub(super) fn retain_unsupported_snapshot(
    previous: Option<&mut QuotaData>,
    next: &QuotaData,
) -> bool {
    let Some(previous) = previous else {
        return false;
    };
    if next.quota_unsupported != Some(true)
        || previous.is_forbidden
        || next.is_forbidden
        || previous.project_id != next.project_id
        || previous.subscription_tier != next.subscription_tier
        || (previous.models.is_empty()
            && !previous
                .quota_summary_groups
                .iter()
                .flatten()
                .any(|group| !group.windows.is_empty()))
    {
        return false;
    }
    previous.quota_unsupported = Some(true);
    previous.quota_data_stale = true;
    previous.quota_summary_stale = true;
    true
}

pub(super) fn login_required(account: &Account) -> bool {
    matches!(
        account.quota_error.as_ref().and_then(|error| error.reason.as_deref()),
        Some("invalid_grant" | "invalid_token" | "ANTIGRAVITY_QUOTA_AUTH_REQUIRED")
    )
}

pub(super) async fn persist_failure(
    account: &mut Account,
    started_at: i64,
    error: AgyQuotaError,
    persist: impl AsyncFnOnce(&mut Account, &TokenData, Option<AgyQuotaCheck>) -> AppResult<()>,
) -> AppResult<()> {
    account.quota_error = Some(QuotaErrorInfo {
        code: None,
        message: error.reason.clone(),
        reason: Some(error.reason.clone()),
        validation_url: None,
        timestamp: chrono::Utc::now().timestamp(),
    });
    let check = AgyQuotaCheck {
        started_at,
        error: Some(error),
        fallback_succeeded: false,
    };
    let expected_token = account.token.clone();
    persist(account, &expected_token, Some(check)).await
}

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
                "Antigravity quota refresh failed: account_id={}, direct={}, reason={}",
                account.id, account.direct_quota, error.reason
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
            persist_failure(account, started_at, error, persist).await?;
            return Err(AppError::Account(reason));
        }
    };

    let expected_token = account.token.clone();
    if let Some(token) = snapshot.renewed_token {
        account.token = token;
    }
    if !account.direct_quota
        && (account.is_invalid_grant_disabled()
            || matches!(
                account.disabled_reason.as_deref(),
                Some("verification_required" | "subscription_required")
            ))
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
    if !account.direct_quota {
        quota.credits = credits;
    }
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
    async fn rejected_login_keeps_history_until_newer_refresh_or_reauthorization() {
        use crate::modules::antigravity_cli_quota::QuotaError;
        let Some(_root) = modules::account_storage_tests::isolated_data(concat!(
            module_path!(), "::rejected_login_keeps_history_until_newer_refresh_or_reauthorization"
        )) else { return };
        let seed = account();
        let mut cached = upsert_account(seed.email, None, seed.token).unwrap();
        let mut quota = QuotaData::new();
        quota.add_model("gemini-weekly".into(), None, 100, String::new());
        cached.quota = Some(quota);
        save_account(&cached).unwrap();
        let mut old = load_account(&cached.id).unwrap();
        let mut failed = old.clone();
        persist_failure(&mut failed, 10, QuotaError::AuthRequired.into(), merge_quota_refresh_state)
            .await.unwrap();
        let mut stored = load_account(&cached.id).unwrap();
        assert!(login_required(&stored));
        assert!(QuotaRefreshTrigger::Auto.skip_failed_login(&stored));
        assert!(!QuotaRefreshTrigger::ManualBatch.skip_failed_login(&stored));
        assert!(!stored.disabled);
        assert_eq!(stored.quota.as_ref().unwrap().models[0].percentage, 100);
        assert_eq!(
            stored.agy_quota_check.as_ref().unwrap().error.as_ref().unwrap().reason,
            "ANTIGRAVITY_QUOTA_AUTH_REQUIRED"
        );

        finish(&mut stored, 12, Ok(snapshot()), merge_quota_refresh_state).await.unwrap();
        assert!(!QuotaRefreshTrigger::Auto.skip_failed_login(&stored));
        assert!(persist_failure(
            &mut failed, 11, QuotaError::InvalidGrant.into(), merge_quota_refresh_state
        ).await.is_err());
        assert!(!login_required(&load_account(&cached.id).unwrap()));

        persist_failure(&mut stored, 13, QuotaError::InvalidGrant.into(), merge_quota_refresh_state)
            .await.unwrap();
        let mut renewed = stored.token.clone();
        renewed.refresh_token = "new-grant".into();
        let authorized = upsert_account(stored.email, None, renewed).unwrap();
        assert_eq!(authorized.id, cached.id);
        assert!(authorized.agy_quota_check.is_none());
        assert!(!login_required(&authorized));
        assert!(persist_failure(
            &mut old, 14, QuotaError::AuthRequired.into(), merge_quota_refresh_state
        ).await.is_err());
        let latest = load_account(&cached.id).unwrap();
        assert!(!login_required(&latest));
        assert_eq!(latest.token.refresh_token, "new-grant");
    }

    #[tokio::test]
    async fn direct_result_does_not_clear_service_restrictions_or_fabricate_a_plan() {
        let mut account = account();
        account.direct_quota = true;
        account.disabled = true;
        account.disabled_reason = Some("verification_required".into());
        let mut fresh = snapshot();
        fresh.quota.queried_with_agy = Some(false);
        let result = finish(&mut account, 10, Ok(fresh), async |_, _, _| Ok(())).await.unwrap();
        assert_eq!(result.queried_with_agy, Some(false));
        assert!(result.subscription_tier.is_none());
        assert!(account.disabled);
        assert_eq!(account.disabled_reason.as_deref(), Some("verification_required"));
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
    async fn verification_after_legacy_login_keeps_the_saved_grant_and_action() {
        let mut account = account();
        let url = "https://accounts.google.com/check?flow=fixture";
        let error = AgyQuotaError {
            reason: "VALIDATION_REQUIRED".into(),
            detail: Some("Verify your account".into()),
            validation_url: Some(url.into()),
            appeal_url: None,
            exit_code: Some(1),
            cli: None,
        };
        let mut stored = None;
        let result = finish(
            &mut account,
            8,
            Err(error),
            async |saved, expected, check| {
                assert_eq!(expected.refresh_token, "refresh");
                assert_eq!(saved.token.refresh_token, expected.refresh_token);
                assert!(!saved.token.is_unified_oauth());
                stored = check;
                Ok(())
            },
        )
        .await;
        assert!(result.is_err());
        assert_eq!(
            stored.unwrap().error.unwrap().validation_url.as_deref(),
            Some(url)
        );
        assert_eq!(
            account.quota_error.unwrap().reason.as_deref(),
            Some("VALIDATION_REQUIRED")
        );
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
        let result = finish(&mut account, 10, Err(error), async |_, _, _| Ok(()))
            .await
            .unwrap();
        assert_eq!(result.quota_unsupported, Some(true));
        assert_eq!(result.queried_with_agy, Some(true));
        assert_eq!(result.subscription_tier.as_deref(), Some("TEAM"));
        assert!(account.quota_error.is_none());
    }

    #[test]
    fn unsupported_does_not_redate_last_success_or_carry_data_across_projects() {
        let mut old = QuotaData::new();
        old.last_updated = 123;
        old.queried_with_agy = Some(false);
        old.add_model("gemini".into(), None, 0, String::new());
        let mut next = QuotaData::new();
        assert!(!retain_unsupported_snapshot(Some(&mut old), &next));
        next.quota_unsupported = Some(true);
        next.project_id = Some("other".into());
        assert!(!retain_unsupported_snapshot(Some(&mut old), &next));
        assert!(!old.quota_data_stale);
        next.project_id = None;
        assert!(retain_unsupported_snapshot(Some(&mut old), &next));
        assert!(old.quota_data_stale && old.quota_summary_stale);
        assert_eq!(old.last_updated, 123);
        assert_eq!(old.queried_with_agy, Some(false));
        assert_eq!(old.models[0].percentage, 0);
        assert_eq!(old.quota_unsupported, Some(true));
    }
}
