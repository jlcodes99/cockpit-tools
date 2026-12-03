use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CdpQuotaSyncOutcome {
    NoActiveAccount,
    SkippedIdentityMismatch,
    Unchanged { account_id: String },
    Updated { account_id: String },
}

pub(crate) fn active_antigravity_desktop_account() -> Result<Option<Account>, String> {
    let bound_id = modules::antigravity_legacy_instance::load_default_settings()
        .ok()
        .and_then(|settings| settings.bind_account_id)
        .filter(|id| !id.trim().is_empty());
    let target_id = match bound_id.or_else(|| get_current_account_id().ok().flatten()) {
        Some(id) => id,
        None => return Ok(None),
    };
    match load_account_if_present(&target_id) {
        Ok(Some(account)) => Ok(Some(account)),
        Ok(None) => match get_current_account_id()? {
            Some(fallback_id) if fallback_id != target_id => load_account_if_present(&fallback_id),
            _ => Ok(None),
        },
        Err(error) => Err(error),
    }
}

pub(crate) fn merge_preserved_quota_metadata(
    incoming: &mut QuotaData,
    previous: Option<&QuotaData>,
) {
    let Some(previous) = previous else {
        return;
    };
    if incoming.credits.is_empty() && !previous.credits.is_empty() {
        incoming.credits.clone_from(&previous.credits);
    }
    if incoming.tier_id.is_none() {
        incoming.tier_id.clone_from(&previous.tier_id);
    }
    if incoming.subscription_tier.is_none() {
        incoming
            .subscription_tier
            .clone_from(&previous.subscription_tier);
    }
    if incoming.is_gcp_tos.is_none() {
        incoming.is_gcp_tos = previous.is_gcp_tos;
    }
    if incoming.project_id.is_none() {
        incoming.project_id.clone_from(&previous.project_id);
    }
}

pub(crate) fn quota_snapshot_changed(existing: Option<&QuotaData>, incoming: &QuotaData) -> bool {
    let Some(existing) = existing else {
        return true;
    };
    if existing.is_forbidden != incoming.is_forbidden
        || (existing.quota_data_stale && !incoming.quota_data_stale)
        || (existing.quota_summary_stale && !incoming.quota_summary_stale)
    {
        return true;
    }
    if existing.models.len() != incoming.models.len() {
        return true;
    }
    let models_equal = existing.models.iter().zip(&incoming.models).all(|(a, b)| {
        a.name == b.name
            && a.percentage == b.percentage
            && a.reset_time == b.reset_time
            && a.summary_exhausted == b.summary_exhausted
    });
    if !models_equal {
        return true;
    }
    match (&existing.quota_summary_groups, &incoming.quota_summary_groups) {
        (None, None) => false,
        (Some(left), Some(right)) if left.len() == right.len() => !left
            .iter()
            .zip(right)
            .all(|(lg, rg)| {
                lg.id == rg.id
                    && lg.windows.len() == rg.windows.len()
                    && lg.windows.iter().zip(&rg.windows).all(|(lw, rw)| {
                        lw.id == rw.id
                            && lw.period == rw.period
                            && lw.percentage == rw.percentage
                            && lw.reset_time == rw.reset_time
                            && lw.summary_exhausted == rw.summary_exhausted
                    })
            }),
        _ => true,
    }
}

pub(crate) fn sync_antigravity_quota_from_cdp(
    cdp_email: Option<&str>,
    attached_account_id: Option<&str>,
    mut quota: QuotaData,
) -> Result<CdpQuotaSyncOutcome, String> {
    let _lock = lock_account_index()?;
    let Some(account) = active_antigravity_desktop_account()? else {
        return Ok(CdpQuotaSyncOutcome::NoActiveAccount);
    };
    let normalized_cdp_email = cdp_email.map(str::trim).filter(|value| !value.is_empty());
    let identity_matches = match normalized_cdp_email {
        Some(email) => email.eq_ignore_ascii_case(account.email.trim()),
        None => attached_account_id == Some(account.id.as_str()),
    };
    if !identity_matches {
        return Ok(CdpQuotaSyncOutcome::SkippedIdentityMismatch);
    }
    merge_preserved_quota_metadata(&mut quota, account.quota.as_ref());
    if !quota_snapshot_changed(account.quota.as_ref(), &quota) {
        return Ok(CdpQuotaSyncOutcome::Unchanged {
            account_id: account.id,
        });
    }
    let account_id = account.id.clone();
    save_account_quota(account, quota)?;
    Ok(CdpQuotaSyncOutcome::Updated { account_id })
}

pub(crate) fn any_antigravity_candidate_reset_crossed(since_ms: i64, now_ms: i64) -> bool {
    if now_ms <= since_ms {
        return false;
    }
    let Ok(accounts) = list_accounts() else {
        return false;
    };
    let crossed = |raw: &str| {
        chrono::DateTime::parse_from_rfc3339(raw.trim())
            .ok()
            .map(|dt| dt.timestamp_millis())
            .is_some_and(|reset_ms| reset_ms > since_ms && reset_ms <= now_ms)
    };
    accounts.iter().any(|account| {
        if account.disabled {
            return false;
        }
        let Some(quota) = account.quota.as_ref() else {
            return false;
        };
        if quota.is_forbidden || quota.quota_data_stale {
            return false;
        }
        quota.models.iter().any(|model| crossed(&model.reset_time))
            || quota
                .quota_summary_groups
                .iter()
                .flatten()
                .flat_map(|group| &group.windows)
                .any(|window| crossed(&window.reset_time))
    })
}
