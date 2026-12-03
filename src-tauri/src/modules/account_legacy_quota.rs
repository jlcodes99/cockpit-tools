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
    proxy_url: Option<&str>,
) -> crate::error::AppResult<QuotaData> {
    use crate::error::AppError;
    use crate::modules::oauth;

    let mut expected_token = account.token.clone();
    let token = match oauth::ensure_fresh_token_with_proxy(&expected_token, proxy_url).await {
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
            merge_quota_refresh_state(account, &expected_token).await?;
            return Err(AppError::OAuth(e));
        }
    };

    if !same_oauth_credentials(&token, &expected_token) {
        account.token = token;
        merge_quota_refresh_state(account, &expected_token).await?;
        expected_token = account.token.clone();
    }

    let client =
        crate::utils::http::create_platform_client_with_proxy("antigravity", 15, proxy_url)
            .map_err(AppError::Account)?;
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

            merge_quota_refresh_state(account, &expected_token).await?;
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
            merge_quota_refresh_state(account, &expected_token).await?;
            Err(err)
        }
    }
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
}
