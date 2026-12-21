use super::*;
use crate::models::codex::CodexQuota;
use codex_local_access::wakeup_quota_exhausted;
use serde_json::json;

fn quota() -> CodexQuota {
    let now = now_ts();
    serde_json::from_value(json!({
        "hourly_percentage": 0, "hourly_window_present": true, "hourly_reset_time": now + 600,
        "weekly_percentage": 50, "weekly_window_present": true, "weekly_reset_time": now + 900,
        "raw_data": {"rate_limit": {
            "primary_window": {"used_percent": 100},
            "secondary_window": {"used_percent": 50}
        }}
    }))
    .unwrap()
}

#[test]
fn either_window_can_skip_but_only_before_its_own_reset() {
    let mut a = quota();
    assert!(wakeup_quota_exhausted(&a));
    a.hourly_reset_time = Some(now_ts());
    assert!(!wakeup_quota_exhausted(&a));
    let q = &mut a;
    q.weekly_percentage = 0;
    q.raw_data.as_mut().unwrap()["rate_limit"]["secondary_window"]["used_percent"] = json!(100);
    assert!(wakeup_quota_exhausted(&a));
    a.weekly_reset_time = None;
    assert!(!wakeup_quota_exhausted(&a));
}

#[test]
fn uncertain_zero_does_not_suppress_wakeups() {
    for present in [None, Some(false)] {
        let mut a = quota();
        a.hourly_window_present = present;
        assert!(!wakeup_quota_exhausted(&a));
    }
    let mut a = quota();
    a.raw_data.as_mut().unwrap()["rate_limit"]["primary_window"]["used_percent"] = json!(99.9);
    assert!(!wakeup_quota_exhausted(&a));
    a.raw_data = None;
    assert!(!wakeup_quota_exhausted(&a));
}

#[test]
fn usable_credits_preserve_scheduled_wakeups() {
    for credits in [
        json!({"balance": "0.1"}),
        json!({"unlimited": true}),
        json!({"has_credits": true}),
    ] {
        let mut a = quota();
        a.raw_data.as_mut().unwrap()["credits"] = credits;
        assert!(!wakeup_quota_exhausted(&a));
    }
    let mut a = quota();
    a.raw_data.as_mut().unwrap()["spend_control"] = json!({"individual_limit": {"remaining": 1}});
    assert!(!wakeup_quota_exhausted(&a));
}

#[test]
fn legacy_quota_switch_is_ignored_and_removed_when_saving() {
    for enabled in [false, true] {
        let schedule: CodexWakeupSchedule =
            serde_json::from_value(json!({"kind":"daily", "skipExhaustedAccounts":enabled}))
                .unwrap();
        let saved = serde_json::to_value(normalize_schedule(&schedule)).unwrap();
        assert!(saved.get("skipExhaustedAccounts").is_none());
    }
}

#[test]
fn quota_skips_are_neither_successes_nor_failures() {
    let mut record: CodexWakeupHistoryItem = serde_json::from_value(json!({
        "id":"r", "runId":"run", "timestamp":1, "triggerType":"scheduled",
        "accountId":"a", "accountEmail":"a@example.invalid", "success":false
    }))
    .unwrap();
    let failure = record.clone();
    record.status = Some(SKIPPED_QUOTA.into());
    let mut records = vec![record];
    assert_eq!(batch_outcome(&records), (SKIPPED_QUOTA, 0, 0));
    let mut success = failure.clone();
    success.success = true;
    records.push(success);
    assert_eq!(batch_outcome(&records), ("success", 1, 0));
    records.push(failure);
    assert_eq!(batch_outcome(&records), ("error", 1, 1));
}
