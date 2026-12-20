use super::*;

fn cached_legacy_quota(account: &Account, now: i64) -> Option<QuotaData> {
    if account.quota_error.is_some() {
        return None;
    }
    account
        .quota
        .as_ref()
        .filter(|quota| {
            quota.queried_with_agy == Some(false)
                && (0..60).contains(&(now - quota.last_updated))
                && !quota.quota_data_stale
                && !quota.is_forbidden
        })
        .cloned()
}

pub(super) async fn fetch(
    account: &mut Account,
    skip_cache: bool,
    mut agy_check: AgyQuotaCheck,
) -> crate::error::AppResult<QuotaData> {
    use crate::error::AppError;
    use crate::modules::oauth;

    let mut expected_token = account.token.clone();
    let client = match modules::antigravity_proxy::http_client(&account.id, 15).await {
        Ok(client) => client,
        Err(error) => {
            account.quota_error = Some(QuotaErrorInfo {
                code: None,
                message: error.clone(),
                reason: None,
                validation_url: None,
                timestamp: chrono::Utc::now().timestamp(),
            });
            merge_quota_refresh_state(account, &expected_token, Some(agy_check)).await?;
            return Err(AppError::Account(error));
        }
    };
    let launch_proxy = if expected_token.is_unified_oauth() {
        match modules::antigravity_proxy::launch_proxy(&account.id).await {
            Ok(proxy) => Some(proxy),
            Err(error) => {
                account.quota_error = Some(QuotaErrorInfo {
                    code: None,
                    message: error.clone(),
                    reason: None,
                    validation_url: None,
                    timestamp: chrono::Utc::now().timestamp(),
                });
                merge_quota_refresh_state(account, &expected_token, Some(agy_check)).await?;
                return Err(AppError::Account(error));
            }
        }
    } else {
        None
    };
    let token = match oauth::ensure_fresh_token_with_http_client_and_proxy(
        &expected_token,
        &client,
        launch_proxy.as_ref(),
    )
    .await
    {
        Ok(t) => t,
        Err(e) => {
            if e.contains("invalid_grant") {
                account.disabled = true;
                account.disabled_at = Some(chrono::Utc::now().timestamp());
                account.disabled_reason = Some(format!("invalid_grant: {}", e));
            }
            account.quota_error = Some(QuotaErrorInfo {
                code: None,
                message: format!("OAuth error: {}", e),
                reason: if e.contains("invalid_grant") {
                    Some("invalid_grant".to_string())
                } else {
                    None
                },
                validation_url: None,
                timestamp: chrono::Utc::now().timestamp(),
            });
            merge_quota_refresh_state(account, &expected_token, Some(agy_check)).await?;
            return Err(AppError::OAuth(e));
        }
    };

    if !same_oauth_credentials(&token, &expected_token) {
        account.token = token;
        merge_quota_refresh_state(account, &expected_token, None).await?;
        expected_token = account.token.clone();
    }

    let cached_quota = (!skip_cache)
        .then(|| cached_legacy_quota(account, chrono::Utc::now().timestamp()))
        .flatten();
    let (metadata, result) = modules::quota::legacy::fetch_quota_for_token(
        &client,
        &account.token,
        &account.email,
        cached_quota,
    )
    .await;
    // loadCodeAssist and the quota endpoints are separate requests. Persist any
    // project data it returned even if fetching model quotas subsequently failed.
    apply_project_metadata(&mut account.token, &metadata);
    match result {
        Ok(mut payload) => {
            payload.quota.queried_with_agy = Some(false);
            agy_check.fallback_succeeded = legacy_returned_quota(&payload.quota);
            // 配额获取成功，Token 有效
            // 只解除 invalid_grant 类禁用，其他（verification_required / tos_violation / unknown）不解除
            if account.is_invalid_grant_disabled()
                && !payload.quota.is_forbidden
                && (payload.error.is_none() || !payload.quota.models.is_empty())
            {
                modules::logger::log_info(&format!(
                    "账号配额获取成功，自动解除禁用状态: {}",
                    account.email
                ));
                account.clear_disabled();
            }
            let is_stale = payload.quota.quota_summary_stale;
            if let Some(ref err) = payload.error {
                account.quota_error = Some(QuotaErrorInfo {
                    code: err.code,
                    message: err.message.clone(),
                    reason: err.reason.clone(),
                    validation_url: err.validation_url.clone(),
                    timestamp: chrono::Utc::now().timestamp(),
                });

                if err.reason.as_deref() == Some("VALIDATION_REQUIRED")
                    || err.message.contains("Verify your account")
                {
                    modules::logger::log_warn(&format!(
                        "账号需要重新授权/验证 (VALIDATION_REQUIRED): {}",
                        account.email
                    ));
                    account.disabled_reason = Some("verification_required".to_string());
                } else if err.reason.as_deref() == Some("SUBSCRIPTION_REQUIRED") {
                    modules::logger::log_warn(&format!(
                        "账号需要有效订阅 (SUBSCRIPTION_REQUIRED): {}",
                        account.email
                    ));
                    account.disabled_reason = Some("subscription_required".to_string());
                }
            } else if !agy_check.fallback_succeeded {
                account.quota_error = Some(QuotaErrorInfo {
                    code: None,
                    message: "ANTIGRAVITY_QUOTA_LEGACY_EMPTY".to_owned(),
                    reason: Some("ANTIGRAVITY_QUOTA_LEGACY_EMPTY".to_owned()),
                    validation_url: None,
                    timestamp: chrono::Utc::now().timestamp(),
                });
            } else if !is_stale {
                account.quota_error = None;
                // 配额获取成功且无部分错误，且非历史缓存兜底，如果之前是 verification_required / subscription_required，自动解除
                if account.disabled_reason.as_deref() == Some("verification_required")
                    || account.disabled_reason.as_deref() == Some("subscription_required")
                {
                    modules::logger::log_info(&format!(
                        "账号配额获取成功，自动解除状态: email={}, reason={:?}",
                        account.email, account.disabled_reason
                    ));
                    account.disabled_reason = None;
                    if account.disabled {
                        account.disabled = false;
                        account.disabled_at = None;
                    }
                }
            }

            let failure = account
                .quota_error
                .as_ref()
                .filter(|_| !agy_check.fallback_succeeded)
                .map(|error| error.message.clone());
            merge_quota_refresh_state(account, &expected_token, Some(agy_check)).await?;
            if let Some(error) = failure {
                return Err(AppError::Account(error));
            }
            Ok(payload.quota)
        }
        Err(err) => {
            let err_msg = err.to_string();
            let mut reason: Option<String> = None;
            if err_msg.contains("Verify your account") {
                reason = Some("VALIDATION_REQUIRED".to_string());
                account.disabled_reason = Some("verification_required".to_string());
            } else if err_msg.contains("invalid_grant") {
                reason = Some("invalid_grant".to_string());
            }
            account.quota_error = Some(QuotaErrorInfo {
                code: None,
                message: err_msg,
                reason,
                validation_url: None,
                timestamp: chrono::Utc::now().timestamp(),
            });
            merge_quota_refresh_state(account, &expected_token, Some(agy_check)).await?;
            Err(err)
        }
    }
}

fn legacy_returned_quota(quota: &QuotaData) -> bool {
    !quota.is_forbidden
        && !quota.quota_data_stale
        && (!quota.models.is_empty() || quota.quota_summary_updated_at.is_some())
}

#[cfg(test)]
mod antigravity_quota_query_tests {
    use super::*;

    #[test]
    fn legacy_refresh_reuses_only_fresh_legacy_quota() {
        let mut account = Account::new(
            "test-account".to_owned(),
            "quota@example.invalid".to_owned(),
            TokenData::new("access".into(), "refresh".into(), 3600, None, None, None),
        );
        let now = 100;
        let mut quota = QuotaData::new();
        quota.last_updated = now;

        for source in [None, Some(true)] {
            quota.queried_with_agy = source;
            account.quota = Some(quota.clone());
            assert!(cached_legacy_quota(&account, now).is_none());
        }

        quota.queried_with_agy = Some(false);
        account.quota = Some(quota);
        assert!(cached_legacy_quota(&account, now).is_some());
        assert!(cached_legacy_quota(&account, now + 60).is_none());
    }

    #[test]
    fn legacy_denial_does_not_replace_the_previous_quota() {
        let mut quota = QuotaData::new();
        assert!(!legacy_returned_quota(&quota));
        quota.quota_summary_updated_at = Some(100);
        assert!(legacy_returned_quota(&quota));
        quota.is_forbidden = true;
        assert!(!legacy_returned_quota(&quota));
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
}
