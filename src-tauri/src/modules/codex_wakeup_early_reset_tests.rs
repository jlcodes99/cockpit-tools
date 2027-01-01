use super::*;
use crate::models::codex::{CodexAccount, CodexAccountIndex, CodexAccountSummary, CodexTokens};
use crate::modules::account_storage_tests::isolated_data;
use codex_wakeup::{CodexWakeupState, CodexWakeupTask};
use futures_util::FutureExt;
use serde_json::json;
use std::time::Instant;

fn quota(used: f64, reset: i64) -> CodexQuota {
    serde_json::from_value(json!({
        "hourly_percentage": (100.0 - used).ceil() as i32,
        "hourly_reset_time": reset, "hourly_window_minutes": 300, "hourly_window_present": true,
        "weekly_percentage": 70, "weekly_window_present": true, "weekly_reset_time": reset + 604800,
        "raw_data": {"rate_limit":{"primary_window":{
            "used_percent":used, "reset_at":reset, "limit_window_seconds":18000
        }}}
    }))
    .unwrap()
}

fn accounts(ids: &[&str], reset: i64) -> Vec<CodexAccount> {
    let mut index = CodexAccountIndex::default();
    let mut accounts = Vec::new();
    for id in ids {
        let mut account = CodexAccount::new(
            id.to_string(),
            format!("{id}@example.invalid"),
            CodexTokens {
                id_token: String::new(),
                access_token: "fixture".into(),
                refresh_token: None,
            },
        );
        account.quota = Some(quota(65.0, reset));
        account.usage_updated_at = Some(reset - 10800);
        codex_account::save_account(&account).unwrap();
        index.accounts.push(CodexAccountSummary {
            id: account.id.clone(),
            email: account.email.clone(),
            plan_type: None,
            subscription_active_until: None,
            created_at: account.created_at,
            last_used: account.last_used,
        });
        accounts.push(account);
    }
    codex_account::save_account_index(&index).unwrap();
    accounts
}

fn task(ids: &[&str], now: i64) -> CodexWakeupTask {
    serde_json::from_value(json!({
        "id":"job","name":"early","enabled":true,"accountIds":ids,
        "schedule":{"kind":"quota_reset","quotaResetWindow":"primary_window"},
        "createdAt":now - 14400,"updatedAt":now - 14400,"lastRunAt":now - 10800
    }))
    .unwrap()
}

fn save_task(task: CodexWakeupTask) {
    codex_wakeup::save_state(&CodexWakeupState {
        enabled: true,
        tasks: vec![task],
        ..Default::default()
    })
    .unwrap();
}

fn refresh(account: &CodexAccount, quota: CodexQuota) -> CodexAccount {
    codex_account::save_refreshed_quota(account, quota, None, Instant::now()).unwrap()
}

#[test]
fn early_reset_is_claimed_once_even_after_refresh_and_reloading_the_task() {
    let Some(_) = isolated_data(concat!(
        module_path!(),
        "::early_reset_is_claimed_once_even_after_refresh_and_reloading_the_task"
    )) else {
        return;
    };
    let now = Local::now().timestamp();
    let old = now + 7200;
    let next = now + 18000;
    let a = &accounts(&["a"], old)[0];
    let task = task(&["a"], now);
    save_task(task.clone());
    assert_eq!(quota_reset_timing(&task, now).next, Some(old));
    let observed = refresh(a, quota(0.0, next)).usage_updated_at.unwrap();
    assert!(EARLY_RESET.notified().now_or_never().is_some());
    refresh(a, quota(0.0, next));
    assert!(EARLY_RESET.notified().now_or_never().is_none());
    assert_eq!(quota_reset_timing(&task, observed).due, Some(observed));
    // The immediate notification can race the regular scheduler tick.
    let gate = std::sync::Arc::new(std::sync::Barrier::new(2));
    let contenders = [0, 1].map(|_| {
        let gate = gate.clone();
        std::thread::spawn(move || {
            gate.wait();
            let _lease = codex_wakeup::try_task_run_lease("job").unwrap()?;
            let (claimed, _) =
                codex_wakeup::claim_task_run("job", Some(observed), true).unwrap()?;
            codex_wakeup::mark_task_run_failed(&claimed, "offline").unwrap();
            Some(())
        })
    });
    assert_eq!(
        contenders
            .into_iter()
            .filter_map(|job| job.join().unwrap())
            .count(),
        1
    );
    refresh(a, quota(0.0, next));
    let _lease = codex_wakeup::try_task_run_lease("job").unwrap().unwrap();
    assert!(codex_wakeup::claim_task_run("job", Some(observed), true)
        .unwrap()
        .is_none());
    let saved = codex_wakeup::get_task("job").unwrap().unwrap();
    assert_eq!(quota_reset_timing(&saved, old).due, None);
    assert_eq!(quota_reset_timing(&saved, next).due, Some(next));
    // A later poll can still echo the deadline of the superseded window.
    refresh(a, quota(65.0, old));
    assert_eq!(quota_reset_timing(&saved, old).due, None);
    refresh(a, quota(0.0, next));
    assert_eq!(quota_reset_timing(&saved, old).due, None);
    assert_eq!(quota_reset_timing(&saved, next).due, Some(next));
}

#[test]
fn only_an_early_reset_of_the_anchor_starts_one_staggered_round() {
    let Some(_) = isolated_data(concat!(
        module_path!(),
        "::only_an_early_reset_of_the_anchor_starts_one_staggered_round"
    )) else {
        return;
    };
    let now = Local::now().timestamp();
    let old = now + 7200;
    let next = now + 18000;
    let accounts = accounts(&["a", "b"], old);
    let mut task = task(&["a", "b"], now);
    task.schedule.quota_reset_window = Some("either".into());
    task.schedule.account_stagger_minutes = Some(10);
    save_task(task);
    let _lease = codex_wakeup::try_task_run_lease("job").unwrap().unwrap();
    assert!(matches!(stagger::tick("job").unwrap(), stagger::Tick::Idle));
    refresh(&accounts[1], quota(0.0, next));
    assert!(matches!(stagger::tick("job").unwrap(), stagger::Tick::Idle));
    let observed = refresh(&accounts[0], quota(0.0, next))
        .usage_updated_at
        .unwrap();
    let stagger::Tick::Dispatch(claimed, claim) = stagger::tick("job").unwrap() else {
        panic!("the anchor's confirmed early reset must open a round");
    };
    assert_eq!(claim.account_id, "a");
    stagger::finish_claim(&claim, true).unwrap();
    codex_wakeup::update_task_after_run(&claimed, &[]).unwrap();
    let current = || {
        codex_wakeup::get_task("job")
            .unwrap()
            .unwrap()
            .stagger_progress
            .unwrap()
    };
    let round = current();
    assert_eq!(round.anchor_reset_at, observed);
    assert_eq!(round.next_account_id.as_deref(), Some("b"));
    assert_eq!(round.next_due_at, Some(observed + 600));
    refresh(&accounts[0], quota(0.0, next + 30));
    assert!(matches!(stagger::tick("job").unwrap(), stagger::Tick::Idle));
    assert_eq!(current(), round);
    codex_wakeup::cancel_stagger_round("job").unwrap();
    assert!(matches!(stagger::tick("job").unwrap(), stagger::Tick::Idle));
}

#[test]
fn early_reset_keeps_the_original_delay_and_discards_the_replaced_deadline() {
    let Some(_) = isolated_data(concat!(
        module_path!(),
        "::early_reset_keeps_the_original_delay_and_discards_the_replaced_deadline"
    )) else {
        return;
    };
    let now = Local::now().timestamp();
    let old = now + 7200;
    let next = now + 18000;
    let accounts = accounts(&["a", "b"], old);
    let mut task = task(&["a", "b"], now);
    task.schedule.quota_reset_delay_minutes = Some(5);
    task.schedule.quota_reset_window = Some("either".into());
    // Persist the old plan. Both accounts may roll over between two ticks.
    save_task(task.clone());
    let original_plan = quota_reset_timing(&task, now).plan;
    codex_wakeup::save_quota_reset_plans(vec![(&task, original_plan)]).unwrap();
    let observed = refresh(&accounts[0], quota(0.0, next))
        .usage_updated_at
        .unwrap();
    refresh(&accounts[1], quota(0.0, next));
    refresh(&accounts[0], quota(0.0, next + 30));
    let saved = codex_wakeup::get_task("job").unwrap().unwrap();
    assert_eq!(saved.next_run_at, Some(observed + 300));
    assert_eq!(quota_reset_timing(&saved, observed + 299).due, None);
    assert_eq!(
        quota_reset_timing(&saved, observed + 300).due,
        Some(observed + 300)
    );
    let mut consumed = saved.clone();
    consumed.last_run_at = Some(observed + 300);
    assert_eq!(quota_reset_timing(&consumed, old + 300).due, None);
    assert_eq!(
        quota_reset_timing(&consumed, old + 300).next,
        Some(next + 300)
    );
    task.schedule.quota_reset_window = Some("secondary_window".into());
    assert_eq!(quota_reset_timing(&task, observed + 300).due, None);
}

#[test]
fn early_reset_requires_a_real_rollover_of_a_previously_used_short_window() {
    let prev = quota(65.0, 10000);
    let full = quota(0.0, 20000);
    let rounded = quota(0.2, 20000);
    assert_eq!(rounded.hourly_percentage, 100);
    assert!(rounded.early_reset_since(&prev, 8000).is_none());
    assert!(quota(0.0, 10000).early_reset_since(&prev, 8000).is_none());
    assert!(quota(0.0, 9000).early_reset_since(&prev, 8000).is_none());
    assert!(full.early_reset_since(&quota(0.0, 10000), 8000).is_none());
    assert!(full.early_reset_since(&prev, 10000).is_none());
    let mut unconfirmed = full.clone();
    unconfirmed.raw_data = None;
    assert!(unconfirmed.early_reset_since(&prev, 8000).is_none());
    let mut weekly = full.clone();
    weekly.hourly_window_minutes = Some(10080);
    assert!(weekly.early_reset_since(&prev, 8000).is_none());
    let mut absent = full.clone();
    absent.hourly_window_present = Some(false);
    assert!(absent.early_reset_since(&prev, 8000).is_none());
    let mut recovered = full.clone();
    recovered.early_primary_reset = full.early_reset_since(&quota(100.0, 10000), 8000);
    let event = recovered.early_primary_reset.unwrap();
    assert_eq!(event.observed_at, 8000);
    assert_eq!(
        quota(0.0, 20100).early_reset_since(&recovered, 8100),
        Some(event)
    );
    let mut active = quota(40.0, 20100);
    active.early_primary_reset = active.early_reset_since(&recovered, 9000);
    let second = quota(0.0, 28000).early_reset_since(&active, 10000).unwrap();
    assert_eq!(second.observed_at, 10000);
    assert_eq!(second.previous_reset_at, 20100);
}

#[test]
fn early_reset_preserves_weekly_exhaustion_and_ignores_stale_refreshes() {
    let Some(_) = isolated_data(concat!(
        module_path!(),
        "::early_reset_preserves_weekly_exhaustion_and_ignores_stale_refreshes"
    )) else {
        return;
    };
    let now = Local::now().timestamp();
    let accounts = accounts(&["a", "b"], now + 7200);
    let mut regular = task(&["a"], now);
    regular.id = "regular".into();
    let mut staggered = task(&["a", "b"], now);
    staggered.schedule.account_stagger_minutes = Some(10);
    codex_wakeup::save_state(&CodexWakeupState {
        enabled: true,
        tasks: vec![regular.clone(), staggered.clone()],
        ..Default::default()
    })
    .unwrap();
    let _lease = codex_wakeup::try_task_run_lease("job").unwrap().unwrap();
    let late = Instant::now();
    let mut blocked = quota(0.0, now + 18000);
    blocked.weekly_percentage = 0;
    let observed = refresh(&accounts[0], blocked).usage_updated_at.unwrap();
    assert!(
        codex_account::save_refreshed_quota(&accounts[0], quota(65.0, now + 7200), None, late)
            .is_err()
    );
    assert_eq!(quota_reset_timing(&regular, observed).due, None);
    assert!(matches!(stagger::tick("job").unwrap(), stagger::Tick::Idle));
    refresh(&accounts[0], quota(0.0, now + 18000));
    assert_eq!(quota_reset_timing(&regular, observed).due, Some(observed));
    assert!(matches!(
        stagger::tick("job").unwrap(),
        stagger::Tick::Dispatch(_, _)
    ));
}

#[test]
fn frozen_accounts_are_skipped_by_quota_reset_and_stagger_wakeup_without_losing_task_ids() {
    let Some(_) = isolated_data(concat!(
        module_path!(),
        "::frozen_accounts_are_skipped_by_quota_reset_and_stagger_wakeup_without_losing_task_ids"
    )) else {
        return;
    };
    let now = Local::now().timestamp();
    let list = accounts(&["a", "b"], now + 7200);
    let mut regular = task(&["a"], now);
    regular.id = "regular".into();
    let mut staggered = task(&["a", "b"], now);
    staggered.schedule.account_stagger_minutes = Some(10);
    codex_wakeup::save_state(&CodexWakeupState {
        enabled: true,
        tasks: vec![regular.clone(), staggered.clone()],
        ..Default::default()
    })
    .unwrap();
    let observed = refresh(&list[0], quota(0.0, now + 18000))
        .usage_updated_at
        .unwrap();
    assert_eq!(quota_reset_timing(&regular, observed).due, Some(observed));

    codex_account::update_account_frozen("a", true).unwrap();
    assert_eq!(quota_reset_timing(&regular, observed).due, None);
    assert!(matches!(stagger::tick("job").unwrap(), stagger::Tick::Idle));
    // Task account list remains completely preserved.
    assert_eq!(
        codex_wakeup::get_task("regular").unwrap().unwrap().account_ids,
        vec!["a".to_string()]
    );
    assert_eq!(
        codex_wakeup::get_task("job").unwrap().unwrap().account_ids,
        vec!["a".to_string(), "b".to_string()]
    );

    codex_account::update_account_frozen("a", false).unwrap();
    assert_eq!(quota_reset_timing(&regular, observed).due, Some(observed));
    assert!(matches!(
        stagger::tick("job").unwrap(),
        stagger::Tick::Dispatch(_, _)
    ));
}
