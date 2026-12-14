use super::*;
use crate::models::{QuotaData, TokenData};

const COOLDOWN_MS: i64 = 600_000;
const FIRST_WINDOW: &str = "2026-12-07T11:00:00Z";
const NEXT_WINDOW: &str = "2026-12-07T16:00:00Z";

fn now() -> i64 {
    DateTime::parse_from_rfc3339("2026-12-07T12:00:00Z")
        .unwrap()
        .timestamp_millis()
}

fn account(id: &str, models: &[(&str, i32, &str)]) -> Account {
    let mut account = Account::new(
        id.to_owned(),
        format!("{id}@example.invalid"),
        TokenData::new(String::new(), String::new(), 0, None, None, None),
    );
    let mut quota = QuotaData::new();
    for &(model, remaining, reset_time) in models {
        quota.add_model(model.to_owned(), None, remaining, reset_time.to_owned());
    }
    account.quota = Some(quota);
    account
}

fn plan(accounts: &[&Account], state: ResetState, now: i64) -> ResetPlan {
    plan_quota_reset(
        accounts,
        &["flash".into(), "pro".into()],
        state,
        now,
        COOLDOWN_MS,
    )
}

#[test]
fn quota_reset_uses_five_hour_buckets_but_sends_to_selected_models() {
    let claude = "claude-sonnet-5-5-low";
    let gemini = "gemini-4-neon-medium";
    let models = [claude.to_owned(), gemini.to_owned()];
    let first = account(
        "first",
        &[
            ("3p-5h", 100, ""),
            ("gemini-5h", 99, NEXT_WINDOW),
            ("gemini-weekly", 100, NEXT_WINDOW),
            (gemini, 100, NEXT_WINDOW),
        ],
    );
    let second = account("second", &[("gemini-5h", 100, NEXT_WINDOW)]);
    let plan = plan_quota_reset(
        &[&first, &second],
        &models,
        ResetState::default(),
        now(),
        COOLDOWN_MS,
    );
    let mut pairs: Vec<_> = plan.pairs.values().cloned().collect();
    pairs.sort();
    assert_eq!(
        pairs,
        [
            ("first".into(), claude.into()),
            ("second".into(), gemini.into())
        ]
    );
    for (key, (id, _)) in &plan.pairs {
        assert!(plan.target_is_current(key, if id == "first" { &first } else { &second }));
        assert!(!plan.target_is_current(
            key,
            &account(id, &[("3p-5h", 99, ""), ("gemini-5h", 99, NEXT_WINDOW)])
        ));
    }
}

#[test]
fn quota_reset_handles_successive_full_buckets_without_a_reset_time() {
    let models = ["claude-sonnet-5-5-low".to_owned()];
    let check = |state, at: i64| {
        let mut full = account("first", &[("3p-5h", 100, "")]);
        full.quota.as_mut().unwrap().last_updated = at / 1000;
        plan_quota_reset(&[&full], &models, state, at, COOLDOWN_MS)
    };
    let first = check(ResetState::default(), now());
    assert_eq!(first.pairs.len(), 1);
    let restarted = serde_json::from_str(&serde_json::to_string(&first.state).unwrap()).unwrap();
    let later = check(restarted, now() + COOLDOWN_MS);
    assert!(later.pairs.is_empty());
    let populated = account("first", &[("3p-5h", 100, NEXT_WINDOW)]);
    assert!(plan_quota_reset(
        &[&populated],
        &models,
        later.state.clone(),
        now() + COOLDOWN_MS,
        COOLDOWN_MS
    )
    .pairs
    .is_empty());
    let next = check(later.state, now() + 5 * 3_600_000 + RESET_SAFETY_MARGIN_MS);
    assert_eq!(next.pairs.len(), 1);
}

#[test]
fn quota_reset_uses_only_fresh_quota_sources() {
    let model = "gemini-4-neon-medium";
    let mut a = account(
        "first",
        &[("gemini:5h", 100, NEXT_WINDOW), (model, 30, FIRST_WINDOW)],
    );
    let ready = |a: &Account| {
        !plan_quota_reset(
            &[a],
            &[model.into()],
            ResetState::default(),
            now(),
            COOLDOWN_MS,
        )
        .pairs
        .is_empty()
    };
    assert!(ready(&a));
    a.quota.as_mut().unwrap().quota_data_stale = true;
    assert!(!ready(&a));
    a.quota.as_mut().unwrap().quota_summary_stale = true;
    assert!(!ready(&a));
    let quota = a.quota.as_mut().unwrap();
    quota.quota_data_stale = false;
    quota.models[1].percentage = 100;
    assert!(ready(&a));
    a.quota.as_mut().unwrap().is_forbidden = true;
    assert!(!ready(&a));
}

#[test]
fn quota_reset_targets_only_matching_account_models() {
    let first = account(
        "first",
        &[("flash", 100, NEXT_WINDOW), ("pro", 40, NEXT_WINDOW)],
    );
    let second = account(
        "second",
        &[("flash", 70, NEXT_WINDOW), ("pro", 100, NEXT_WINDOW)],
    );
    let mut stale = account("stale", &[("flash", 100, NEXT_WINDOW)]);
    stale.quota.as_mut().unwrap().quota_data_stale = true;
    let plan = plan(&[&first, &second, &stale], ResetState::default(), now());
    let targets = WakeupTargets::Reset(plan);
    let WakeupTargets::Reset(plan) = &targets else {
        unreachable!();
    };
    let mut pairs: Vec<_> = plan.pairs.values().cloned().collect();
    pairs.sort();
    assert_eq!(
        pairs,
        [
            ("first".into(), "flash".into()),
            ("second".into(), "pro".into())
        ]
    );

    for (key, (account, model)) in &plan.pairs {
        let other = if account == "first" {
            "second"
        } else {
            "first"
        };
        assert_eq!(
            targets.model_for_account(key, account),
            Some(model.as_str())
        );
        assert_eq!(targets.model_for_account(key, other), None);
    }

    let first_key = plan
        .pairs
        .iter()
        .find(|(_, (account, _))| account == "first")
        .unwrap()
        .0;
    assert!(plan.target_is_current(first_key, &first));
    assert!(!plan.target_is_current(
        first_key,
        &account("first", &[("flash", 100, FIRST_WINDOW)])
    ));
    assert!(!plan.target_is_current(first_key, &account("first", &[("flash", 40, NEXT_WINDOW)])));
}

#[test]
fn quota_reset_cooldown_and_legacy_markers_survive_restart() {
    let first = account("first", &[("flash", 100, NEXT_WINDOW)]);
    let second = account("second", &[("flash", 100, FIRST_WINDOW)]);
    let legacy = serde_json::json!({
        "last_reset_trigger_timestamps": {"flash": FIRST_WINDOW},
        "last_reset_trigger_at": {"flash": now() - COOLDOWN_MS},
        "last_reset_remaining": {"flash": 100}
    });
    let state: ResetState = serde_json::from_value(legacy).unwrap();
    assert!(plan(&[&first], state.clone(), now() - 1).pairs.is_empty());
    let first_plan = plan(&[&first, &second], state, now());
    assert_eq!(
        first_plan.pairs.values().cloned().collect::<Vec<_>>(),
        [("first".into(), "flash".into())]
    );

    let restarted =
        serde_json::from_str(&serde_json::to_string(&first_plan.state).unwrap()).unwrap();
    let second = account("second", &[("flash", 100, NEXT_WINDOW)]);
    let next_plan = plan(&[&first, &second], restarted, now() + 1);
    assert_eq!(
        next_plan.pairs.values().cloned().collect::<Vec<_>>(),
        [("second".into(), "flash".into())]
    );
}

#[test]
fn quota_reset_claim_retries_only_when_the_transaction_did_not_commit() {
    let dir = tempfile::tempdir().unwrap();
    let store = store::WakeupStore::new(dir.path().join(WAKEUP_TASKS_FILE));
    store.load().unwrap();
    let database =
        rusqlite::Connection::open(dir.path().join("antigravity_wakeup_state.sqlite")).unwrap();
    database
        .execute_batch(
            "CREATE TRIGGER fail_claim BEFORE INSERT ON task_runtime
         BEGIN SELECT RAISE(ABORT, 'fixture failure'); END;",
        )
        .unwrap();
    let first = account("first", &[("flash", 100, FIRST_WINDOW)]);
    let first_plan = plan(&[&first], ResetState::default(), now());
    let mut candidate = plan(&[&first], ResetState::default(), now());
    let mut keys = candidate.pairs.keys().cloned().collect();
    assert!(store
        .claim("task", None, None, now(), Some(&mut candidate), &mut keys)
        .is_err());
    database.execute_batch("DROP TRIGGER fail_claim;").unwrap();

    let mut candidate = first_plan;
    assert!(store
        .claim("task", None, None, now(), Some(&mut candidate), &mut keys)
        .unwrap());
    // Simulate a transport failure after claiming, then reopen the store.
    let reopened = store::WakeupStore::new(dir.path().join(WAKEUP_TASKS_FILE));
    let mut stale = plan(&[&first], ResetState::default(), now() + 1);
    let mut duplicate = stale.pairs.keys().cloned().collect();
    assert!(!reopened
        .claim(
            "task",
            None,
            None,
            now() + 1,
            Some(&mut stale),
            &mut duplicate
        )
        .unwrap());
    assert!(duplicate.is_empty());

    let refreshed = account("first", &[("flash", 100, NEXT_WINDOW)]);
    let mut stale = plan(&[&refreshed], ResetState::default(), now() + COOLDOWN_MS);
    let mut next_keys = stale.pairs.keys().cloned().collect::<Vec<_>>();
    let mut too_soon = next_keys.clone();
    // Claim rechecks persisted cooldown even when the planning snapshot is stale.
    assert!(!reopened
        .claim(
            "task",
            None,
            None,
            now() + COOLDOWN_MS - 1,
            Some(&mut stale),
            &mut too_soon
        )
        .unwrap());
    assert!(reopened
        .claim(
            "task",
            None,
            None,
            now() + COOLDOWN_MS,
            Some(&mut stale),
            &mut next_keys
        )
        .unwrap());
}

#[test]
fn quota_reset_cooldown_applies_only_to_ordinary_reset_tasks() {
    for (wake_on_reset, weekly_only, input, minutes) in [
        (true, false, None, 10),
        (true, false, Some(9), 10),
        (true, false, Some(30), 30),
        (true, true, Some(30), 10),
        (false, false, Some(30), 10),
    ] {
        let mut schedule = serde_json::json!({
            "repeatMode": "daily",
            "selectedModels": ["flash"],
            "selectedAccounts": ["first@example.invalid"],
            "wakeOnReset": wake_on_reset,
            "weeklyResetOnly": weekly_only
        });
        if let Some(input) = input {
            schedule["quotaResetCooldownMinutes"] = input.into();
        }
        let schedule = normalize_schedule(serde_json::from_value(schedule).unwrap());
        assert_eq!(schedule.quota_reset_cooldown_minutes, minutes);
    }
}

#[test]
fn weekly_reset_uses_the_shared_gemini_window_for_neon() {
    let model = "gemini-4-neon-medium";
    let schedule = normalize_schedule(
        serde_json::from_value(serde_json::json!({
            "repeatMode": "daily",
            "selectedAccounts": ["one@example.invalid", "two@example.invalid"],
            "selectedModels": [model],
            "wakeOnReset": true,
            "weeklyResetOnly": true
        }))
        .unwrap(),
    );
    let mut state = ResetState::default();
    let old = "2026-12-13T01:36:12Z";
    let next = "2026-12-20T01:36:12Z";
    let at = DateTime::parse_from_rfc3339(old)
        .unwrap()
        .timestamp_millis();
    let snapshot = |id: &str, remaining: i32, reset: &str, updated: i64| {
        let mut account = account(id, &[("gemini-weekly", remaining, reset)]);
        account.quota.as_mut().unwrap().quota_summary_updated_at = Some(updated / 1000);
        account
    };
    let before = [
        snapshot("one", 0, old, at - 60_000),
        snapshot("two", 45, next, at - 60_000),
    ];
    assert!(observe_weekly_resets(&before, &schedule, &mut state, at - 60_000).is_empty());
    let after = [
        snapshot("one", 100, next, at + 1000),
        snapshot("two", 45, next, at + 1000),
    ];
    let targets = observe_weekly_resets(&after, &schedule, &mut state, at + 1000);
    assert_eq!(
        targets.len(),
        1,
        "only one account crossed its weekly reset"
    );
    let target = targets.values().next().unwrap();
    assert_eq!(target.account_id, "one");
    assert_eq!(target.model, model);
    assert_eq!(target.completed_boundary, at);
}
