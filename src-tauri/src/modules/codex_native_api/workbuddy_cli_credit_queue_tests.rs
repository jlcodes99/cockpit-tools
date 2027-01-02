//! Queue regressions use local semaphores, virtual time and no credentials.
use super::*;

fn profile(id: &str) -> Profile {
    Profile {
        member_id: format!("workbuddy-oauth:{id}"),
        profile_home: Default::default(),
        personal: None,
        details: Default::default(),
        activity: Default::default(),
        credits: Default::default(),
    }
}

#[tokio::test]
async fn recycling_blocks_queued_and_late_credit_results_until_restored() {
    let p = profile("removed");
    p.credits.lock().error = Some("quota_denied");
    let slots = Semaphore::new(1);
    let queued = Refresh::claim(&p, false).unwrap();
    p.credits.recycled();
    assert_eq!(queued.admit(&slots).await.unwrap_err(), "inactive");
    assert_eq!(queued.finish(Err("inactive")).credits.error, Some("quota_denied"));
    let running = Refresh::claim(&p, false).unwrap();
    let permit = running.admit(&slots).await.unwrap();
    p.credits.recycled();
    assert_eq!(running.finish(Err("identity_mismatch")).credits.error, Some("quota_denied"));
    drop(permit);
    assert_eq!(p.credits.lock().phase, Phase::Idle);
    assert!(Refresh::claim(&p, false).is_some());
}

#[tokio::test(start_paused = true)]
async fn third_profile_waits_then_runs_in_order_and_repeated_clicks_join() {
    let slots = Semaphore::new(2);
    let [a, b, c, d] = ["a", "b", "c", "d"].map(profile);
    let first = Refresh::claim(&a, false).unwrap();
    let second = Refresh::claim(&b, false).unwrap();
    let running_a = first.admit(&slots).await.unwrap();
    let running_b = second.admit(&slots).await.unwrap();
    let third = Refresh::claim(&c, false).unwrap();
    let fourth = Refresh::claim(&d, false).unwrap();
    let mut wait_c = Box::pin(third.admit(&slots));
    let mut wait_d = Box::pin(fourth.admit(&slots));
    assert!(futures_util::poll!(&mut wait_c).is_pending());
    assert!(futures_util::poll!(&mut wait_d).is_pending());
    let queued = row(&c).credits;
    assert!(queued.queued && queued.refreshing && queued.error.is_none());
    assert_eq!(queued.revision, row(&c).credits.revision);
    assert!(c.credits.lock().last_started.is_none());
    assert!(Refresh::claim(&c, true).is_none());
    let mut duplicate = Box::pin(refresh(&c, false));
    assert!(futures_util::poll!(&mut duplicate).is_pending());
    drop(running_a);
    let running_c = wait_c.await.unwrap();
    assert!(futures_util::poll!(&mut wait_d).is_pending());
    let active = row(&c).credits;
    assert!(active.refreshing && !active.queued && active.revision > queued.revision);
    assert_eq!(slots.available_permits(), 0);
    drop(running_c);
    let finished = third.finish(Err("inactive")).credits;
    assert!(!finished.refreshing && !finished.queued && finished.revision > active.revision);
    assert_eq!(duplicate.await.credits, finished);
    let running_d = wait_d.await.unwrap();
    assert_eq!(
        (c.credits.lock().start_count, d.credits.lock().start_count),
        (1, 1)
    );
    drop((running_b, running_d));
    assert_eq!(slots.available_permits(), 2);
}

#[tokio::test(start_paused = true)]
async fn queue_deadline_is_not_an_attempt_and_allows_immediate_retry() {
    let slots = Semaphore::new(1);
    let block = slots.acquire().await.unwrap();
    let p = profile("blocked");
    let ticket = Refresh::claim(&p, false).unwrap();
    let error = ticket.admit(&slots).await.unwrap_err();
    assert_eq!(error, "queue_timeout");
    let status = ticket.finish(Err(error)).credits;
    assert!(!status.queued && !status.refreshing);
    assert_eq!(status.error, Some("queue_timeout"));
    assert!(p.credits.lock().last_started.is_none());
    drop(block);
    let retry = Refresh::claim(&p, false).unwrap();
    let permit = retry.admit(&slots).await.unwrap();
    assert!(row(&p).credits.error.is_none());
    assert_eq!(p.credits.lock().start_count, 1);
    drop((permit, retry));
    assert!(!row(&p).credits.refreshing);
    assert_eq!(row(&p).credits.error, Some("quota_unavailable"));
    assert_eq!(slots.available_permits(), 1);
}

#[tokio::test(start_paused = true)]
async fn cancelling_queued_work_removes_the_waiter_and_wakes_a_coalesced_click() {
    let p = profile("wait");
    let slots = Semaphore::new(0);
    let mut queued = Box::pin(async {
        let ticket = Refresh::claim(&p, false).unwrap();
        let _permit = ticket.admit(&slots).await.unwrap();
    });
    assert!(futures_util::poll!(&mut queued).is_pending());
    let mut second = Box::pin(refresh(&p, false));
    assert!(futures_util::poll!(&mut second).is_pending());
    drop(queued);
    let stale = tokio::time::timeout(Duration::from_secs(1), second)
        .await
        .unwrap()
        .credits;
    assert!(!stale.refreshing && !stale.queued && stale.error.is_none());
    assert_eq!(p.credits.lock().start_count, 0);
    slots.add_permits(1);
    let ticket = Refresh::claim(&p, false).unwrap();
    let _permit = ticket.admit(&slots).await.unwrap();
    assert_eq!(p.credits.lock().start_count, 1);
}

#[test]
fn a_local_delay_keeps_fresh_balances_and_revisions_order_same_timestamp_updates() {
    let mut state = State {
        last: Some(Observation {
            generation: "private".into(),
            updated_at: 100,
            valid_for: 1_000,
            data: CreditSnapshot {
                groups: vec![],
                plan_type: Some("PRO".into()),
                remaining: 12.25,
                expirations: vec![(900, 4.0)],
                expiry_complete: true,
            },
        }),
        ..Default::default()
    };
    let before = state.projection(Some("private"), 101, None);
    assert_eq!(before.plan_type.as_deref(), Some("PRO"));
    assert!(state.view(Some("another"), 101).plan_type.is_none());
    state.phase = Phase::Queued;
    let queued = state.projection(Some("private"), 102, None);
    state.phase = Phase::Idle;
    state.error = Some("queue_timeout");
    let after = state.projection(Some("private"), 103, None);
    assert!(before.revision < queued.revision && queued.revision < after.revision);
    assert!(!after.stale && !after.queued && !after.refreshing);
    assert_eq!(after.remaining, before.remaining);
    assert_eq!(after.updated_at, before.updated_at);
    let expired = state.projection(Some("private"), 900, None);
    assert!(expired.stale && expired.next_expiry_at.is_none() && expired.revision > after.revision);
    let mismatch = state.projection(Some("private"), 901, Some(Hold::Mismatch));
    assert!(mismatch.remaining.is_none() && mismatch.revision > expired.revision);
}

#[test]
fn slow_identity_read_cannot_make_a_newly_refreshed_balance_stale() {
    let p = profile("slow-read");
    let old_at = now() - 1000;
    let sample = |at, remaining| Observation {
        generation: "same".to_owned(),
        updated_at: at,
        valid_for: 60_000,
        data: CreditSnapshot {
            groups: vec![],
            plan_type: Some("PRO".into()),
            remaining,
            expirations: vec![],
            expiry_complete: true,
        },
    };
    p.credits.lock().last = Some(sample(old_at, 3.0));
    let mut reads = 0;
    let result = p.credits.observe(&p, old_at, || {
        reads += 1;
        if reads == 1 {
            let mut state = p.credits.lock();
            state.last = Some(sample(now(), 2.0));
            state.projection(Some("same"), now(), None);
        }
        Some("same".to_string())
    });
    assert_eq!(reads, 2);
    assert_eq!(result.remaining, Some(2.0));
    assert_eq!(result.revision, 1);
    assert!(!result.stale);
}

#[test]
fn variable_startup_times_do_not_skip_the_next_ten_minute_tick() {
    let now = Instant::now();
    // The second account took 5s to reach on the last pass, but only 2s
    // today: a per-account ten-minute cooldown used to reject this tick.
    let mut state = State {
        last_started: Some(now + Duration::from_secs(5)),
        ..Default::default()
    };
    assert_eq!(sweep_delay(None, now), Duration::ZERO);
    assert_eq!(
        sweep_delay(Some(now), now + Duration::from_secs(600)),
        Duration::ZERO
    );
    assert_eq!(
        sweep_delay(Some(now), now + Duration::from_secs(299)),
        Duration::from_secs(1)
    );
    assert!(state.claim(true, now + Duration::from_secs(602)));
}

#[tokio::test]
#[ignore = "requires explicit approval: one read-only balance query per configured personal profile"]
async fn cli_credit_queue_live_three_personal_profiles() -> Result<(), &'static str> {
    if std::env::var("COCKPIT_WB_CLI_LIVE").as_deref() != Ok("1")
        || std::env::var("COCKPIT_WB_CLI_BILLING").as_deref() != Ok("three-personal-balances-once")
    {
        return Err("missing three-profile authorization");
    }
    let installation = installation()
        .and_then(Result::ok)
        .ok_or("missing configuration")?;
    let profiles = &installation.config.profiles;
    if profiles.len() != 3 || METADATA_SLOTS.available_permits() != 2 {
        return Err("expected exactly three configured members and two empty metadata slots");
    }
    let bindings = super::super::test_profiles().map_err(|e| e.code)?;
    if bindings
        .iter()
        .map(|b| &b.subject)
        .collect::<std::collections::HashSet<_>>()
        .len()
        != 3
    {
        return Err("expected three different personal identities");
    }
    let verify = |index: usize| async move {
        let profile = &profiles[index];
        let result = manual(profile.member_id.clone())
            .await
            .map_err(|_| "command failed")?;
        let credits = result.credits;
        if let Some(error) = credits.error {
            return Err(error);
        }
        if result.member_id != profile.member_id
            || credits.stale
            || credits.refreshing
            || credits.queued
            || credits.updated_at.is_none()
            || credits.revision == 0
        {
            return Err("not a fresh completed balance");
        }
        let balance = credits.remaining.ok_or("missing balance")?;
        let state = profile.credits.lock();
        if state.start_count != 1 {
            return Err("request count mismatch");
        }
        eprintln!(
            "QUEUE_PROBE slot={} queued={} starts={} remaining={:.2}",
            index + 1,
            state.queue_count,
            state.start_count,
            balance
        );
        Ok(balance)
    };
    // Poll all three in one task: on the first error, drop any outstanding
    // admission immediately; never make a replacement or retry.
    let (a, b, c) = super::super::super::workbuddy_delegate_runtime::cli_billing::STOP_PROBE
        .scope(std::cell::Cell::new(false), async {
            tokio::try_join!(biased; verify(0), verify(1), verify(2))
        })
        .await?;
    if profiles[2].credits.lock().queue_count != 1 || METADATA_SLOTS.available_permits() != 2 {
        return Err("third profile did not wait exactly once, or a permit leaked");
    }
    let projection = rows();
    if projection.len() != 3
        || projection.iter().any(|r| {
            r.credits.error.is_some() || r.credits.stale || r.credits.queued || r.credits.refreshing
        })
        || projection
            .iter()
            .map(|r| r.credits.remaining)
            .sum::<Option<f64>>()
            != Some(a + b + c)
    {
        return Err("inconsistent display snapshot");
    }
    eprintln!(
        "QUEUE_PROBE completed=3 total={:.2} free_slots=2",
        a + b + c
    );
    Ok(())
}

#[test]
fn reauthorization_discards_a_late_401_without_blocking_the_next_credit_request() {
    let p = profile("renew");
    let previous = Refresh::claim(&p, false).unwrap();
    p.credits.reauthorized();
    let current = Refresh::claim(&p, false).unwrap();
    let late = previous.finish(Err("auth_required"));
    assert!(late.credits.queued && late.credits.error.is_none());
    let newest = current.finish(Err("inactive"));
    assert!(!newest.credits.queued && !newest.credits.login_unavailable);
}
