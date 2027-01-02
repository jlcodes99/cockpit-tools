use crate::modules::codex_native_api::rate_limits::QuotaSnapshot as GatewayQuotaSnapshot;

// Null windows can become active. Leave non-object metadata intact.
fn gateway_raw_window<'a>(
    raw: &'a mut serde_json::Value,
    key: &str,
) -> Option<&'a mut serde_json::Map<String, serde_json::Value>> {
    let mut value = raw;
    for field in ["rate_limit", key] {
        value = value
            .as_object_mut()?
            .entry(field)
            .or_insert(serde_json::Value::Null);
        if value.is_null() {
            *value = serde_json::json!({});
        }
    }
    value.as_object_mut()
}

// Headers describe only the windows they contain. Keep any other allowance,
// credits, plan, error and raw usage metadata from the last complete query.
fn merge_gateway_quota_at(
    quota: &mut crate::models::codex::CodexQuota,
    snapshot: GatewayQuotaSnapshot,
    now: i64,
    sampled: [Option<i64>; 2],
) -> bool {
    let mut changed = false;
    let legacy = quota.hourly_window_present.is_none() && quota.weekly_window_present.is_none();
    for (window, key, percent, reset, minutes, present, observed, at) in [
        (
            snapshot.primary,
            "primary_window",
            &mut quota.hourly_percentage,
            &mut quota.hourly_reset_time,
            &mut quota.hourly_window_minutes,
            &mut quota.hourly_window_present,
            &mut quota.hourly_sampled_at_ms,
            sampled[0],
        ),
        (
            snapshot.secondary,
            "secondary_window",
            &mut quota.weekly_percentage,
            &mut quota.weekly_reset_time,
            &mut quota.weekly_window_minutes,
            &mut quota.weekly_window_present,
            &mut quota.weekly_sampled_at_ms,
            sampled[1],
        ),
    ] {
        let Some(window) = window else { continue };
        let Some(deadline) = window.resets_at.or(*reset).filter(|at| *at > now) else {
            // Persisting an exhausted window without a deadline could block
            // the account forever after the in-memory observation expires.
            continue;
        };
        let remaining = window.remaining_percent;
        if !(0.0..=100.0).contains(&remaining)
            || reset.is_some_and(|old| old > deadline.saturating_add(120))
        {
            continue;
        }
        let duration = window.window_minutes.or(*minutes);
        let display = remaining.ceil() as i32;
        let used = 100.0 - remaining;
        let raw = quota.raw_data.get_or_insert_with(|| serde_json::json!({}));
        let Some(raw_window) = gateway_raw_window(raw, key) else {
            continue;
        };
        if *percent == display
            && *reset == Some(deadline)
            && *minutes == duration
            && *present == Some(true)
            && raw_window.get("used_percent").and_then(|v| v.as_f64()) == Some(used)
        {
            continue;
        }
        *observed = at;
        *percent = display;
        *reset = Some(deadline);
        *minutes = duration;
        *present = Some(true);
        raw_window.insert("used_percent".into(), used.into());
        raw_window.insert("reset_at".into(), deadline.into());
        raw_window.remove("reset_after_seconds");
        if let Some(seconds) = duration.and_then(|m| m.checked_mul(60)) {
            raw_window.insert("limit_window_seconds".into(), seconds.into());
        }
        changed = true;
    }
    if legacy && changed {
        quota.hourly_window_present.get_or_insert(true);
        quota.weekly_window_present.get_or_insert(true);
    }
    changed
}

pub(crate) fn save_gateway_quota(
    id: &str,
    take: impl FnOnce(Option<Instant>) -> Option<(GatewayQuotaSnapshot, [Option<i64>; 2])>,
) -> Result<(), String> {
    let _guard = CODEX_ACCOUNT_MUTATION_LOCK
        .lock()
        .map_err(|_| "CODEX_QUOTA_WRITE_LOCK_POISONED".to_string())?;
    let cutoff = QUOTA_QUERY_COMMITS
        .lock()
        .map_err(|_| "CODEX_QUOTA_WRITE_LOCK_POISONED".to_string())?
        .get(id)
        .copied();
    let Some((snapshot, sampled)) = take(cutoff) else {
        return Ok(());
    };
    if !is_quota_refresh_enabled_for_account(id) {
        return Ok(());
    }
    let Some(mut current) = load_account_checked(id)? else {
        return Ok(());
    };
    let observed_at = chrono::Utc::now().timestamp_millis();
    let now = observed_at / 1000;
    if current.id != id
        || current.is_api_key_auth()
        || current.is_web_session_auth()
        || current.is_agent_identity_auth()
        || current.official_registration_id.is_some()
        || is_pending_oauth_account(&current)
        || current.usage_updated_at.is_some_and(|at| at > now)
    {
        return Ok(());
    }
    let mut quota = current.quota.clone().unwrap_or_else(empty_usage_quota);
    if quota.hourly_sampled_at_ms.is_none() && quota.weekly_sampled_at_ms.is_none()
        && current.quota_error.is_none() {
        // Before per-window samples, usage_updated_at belonged to the last
        // full reading. Preserve it before a partial update advances the clock.
        let previous = current.usage_updated_at.and_then(|at| at.checked_mul(1000));
        quota.hourly_sampled_at_ms = previous.filter(|_| quota.hourly_window_present != Some(false));
        quota.weekly_sampled_at_ms = previous.filter(|_| quota.weekly_window_present != Some(false));
    }
    if !merge_gateway_quota_at(&mut quota, snapshot, now, sampled) {
        return Ok(());
    }
    current.replace_quota_preserving_team_history(quota, now);
    save_account_with_tombstone_guard(&current)?;
    // A partial observation must never supersede a full usage query, mark
    // reserve checks verified, or trigger another network request.
    crate::modules::codex_quota_sync::emit_snapshot(&current);
    crate::modules::codex_quota_history::record(&current, observed_at);
    Ok(())
}

#[cfg(test)]
mod gateway_quota_merge_tests {
    use super::*;
    use crate::modules::codex_native_api::rate_limits::QuotaWindow;
    use serde_json::json;

    fn merge_gateway_quota(quota: &mut crate::models::codex::CodexQuota,
        snapshot: GatewayQuotaSnapshot, now: i64) -> bool {
        merge_gateway_quota_at(quota, snapshot, now, [Some(now * 1000); 2])
    }

    fn snapshot(remaining: f64, reset: Option<i64>) -> GatewayQuotaSnapshot {
        GatewayQuotaSnapshot {
            primary: Some(QuotaWindow {
                remaining_percent: remaining,
                resets_at: reset,
                window_minutes: Some(300),
            }),
            secondary: None,
        }
    }

    #[test]
    fn partial_gateway_update_preserves_weekly_credits_and_precision() {
        let mut quota = empty_usage_quota();
        quota.hourly_percentage = 83;
        quota.hourly_window_present = Some(true);
        quota.hourly_reset_time = Some(500);
        quota.weekly_percentage = 74;
        quota.weekly_window_present = Some(true);
        quota.weekly_reset_time = Some(900);
        quota.reset_credits_available = Some(2);
        quota.raw_data = Some(json!({
            "credits": {"balance": 42},
            "rate_limit": {
                "primary_window": {"used_percent": 17, "reset_after_seconds": 13, "extra": true},
                "secondary_window": {"used_percent": 26}
            }
        }));
        quota.weekly_sampled_at_ms = Some(73000);
        let latest = snapshot(10.125, None);
        assert!(merge_gateway_quota(&mut quota, latest.clone(), 100));
        assert_eq!(quota.hourly_percentage, 11);
        assert_eq!(quota.hourly_reset_time, Some(500));
        assert_eq!(quota.weekly_percentage, 74);
        assert_eq!(quota.weekly_reset_time, Some(900));
        assert_eq!(quota.reset_credits_available, Some(2));
        let raw = quota.raw_data.as_ref().unwrap();
        assert_eq!(raw["credits"]["balance"], 42);
        assert_eq!(raw["rate_limit"]["secondary_window"]["used_percent"], 26);
        let primary = &raw["rate_limit"]["primary_window"];
        assert_eq!(primary["used_percent"], 89.875);
        assert_eq!(primary["extra"], true);
        assert_eq!(primary["reset_at"], 500);
        assert_eq!(primary["limit_window_seconds"], 18000);
        assert!(primary.get("reset_after_seconds").is_none());
        assert!(!merge_gateway_quota(&mut quota, latest, 101));
        assert_eq!(quota.hourly_sampled_at_ms, Some(100000));
        assert_eq!(quota.weekly_sampled_at_ms, Some(73000));
    }

    #[test]
    fn gateway_rejects_invalid_expired_or_superseded_windows() {
        let mut quota = empty_usage_quota();
        for input in [
            snapshot(0.0, None),
            snapshot(0.0, Some(100)),
            snapshot(f64::NAN, Some(150)),
            snapshot(-1.0, Some(150)),
        ] {
            assert!(!merge_gateway_quota(&mut quota, input, 100));
        }
        assert!(merge_gateway_quota(
            &mut quota,
            snapshot(10.0, Some(800)),
            100
        ));
        assert!(!merge_gateway_quota(
            &mut quota,
            snapshot(1.0, Some(400)),
            100
        ));
        assert_eq!(quota.hourly_percentage, 10);
        assert_eq!(quota.weekly_window_present, Some(false));
        assert!(merge_gateway_quota(
            &mut quota,
            snapshot(98.0, Some(1500)),
            800
        ));
        assert_eq!(quota.hourly_percentage, 98);
    }

    #[test]
    fn gateway_weekly_only_keeps_the_other_legacy_window_visible() {
        let mut quota = empty_usage_quota();
        quota.hourly_percentage = 75;
        quota.hourly_window_present = None;
        quota.weekly_window_present = None;
        let mut update = GatewayQuotaSnapshot::default();
        update.secondary = Some(QuotaWindow {
            remaining_percent: 3.0,
            resets_at: Some(700),
            window_minutes: Some(10080),
        });
        assert!(merge_gateway_quota(&mut quota, update, 100));
        assert_eq!(quota.hourly_percentage, 75);
        assert_eq!(quota.hourly_window_present, Some(true));
        assert_eq!(quota.weekly_percentage, 3);
        assert_eq!(quota.weekly_window_present, Some(true));
        assert_eq!(quota.weekly_window_minutes, Some(10080));
    }
}
