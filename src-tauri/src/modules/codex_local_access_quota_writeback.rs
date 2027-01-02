// Pending work lives with the bounded routing entry. Only a local ID and a
// wakeup token cross the async boundary, never an account or its credentials.
#[derive(Clone, Default)]
struct GatewayQuotaWriteback {
    last_attempt: Option<Instant>,
    pending: Option<Arc<Notify>>,
}

impl GatewayQuotaWriteback {
    fn delay(&self, urgent: bool, now: Instant) -> Duration {
        if urgent {
            return Duration::ZERO;
        }
        self.last_attempt.map_or(Duration::ZERO, |last| {
            Duration::from_secs(30).saturating_sub(now.saturating_duration_since(last))
        })
    }

    fn schedule(&mut self, account_id: &str, urgent: bool) {
        if let Some(wake) = &self.pending {
            if urgent {
                wake.notify_one();
            }
            return;
        }
        let delay = self.delay(urgent, Instant::now());
        let wake = Arc::new(Notify::new());
        self.pending = Some(wake.clone());
        let id = account_id.to_owned();
        tauri::async_runtime::spawn(async move {
            if !delay.is_zero() {
                let _ = tokio::time::timeout(delay, wake.notified()).await;
            }
            let result = tokio::task::spawn_blocking(move || {
                codex_account::save_gateway_quota(&id, |cutoff| {
                    // The account lock is already held. Re-read the accepted
                    // windows after coalescing and release this lock before I/O.
                    let mut runtime = quota_reserve_coordinator().lock().ok()?;
                    let watched = runtime.watched_account.as_deref() == Some(&id);
                    let entry = runtime.routing_observations.get_mut(&id)?;
                    let snapshot = entry.take_gateway_snapshot(&wake, cutoff, watched)?;
                    let now = now_ms();
                    let at = |slot: &Option<RoutingObservedWindow>| slot.as_ref().map(|entry|
                        now.saturating_sub(entry.window.observed_at.elapsed().as_millis() as i64));
                    Some((snapshot, [at(&entry.primary), at(&entry.secondary)]))
                })
            })
            .await;
            if !matches!(result, Ok(Ok(()))) {
                logger::log_warn("[Codex Quota Sync] gateway snapshot write failed");
            }
        });
    }
}

impl RoutingQuotaObservation {
    fn gateway_snapshot(&self, cutoff: Option<Instant>, now: i64) -> QuotaSnapshot {
        let live = |slot: &Option<RoutingObservedWindow>, confirmed: Option<Instant>| {
            let entry = slot.as_ref()?;
            if entry.from_refresh
                // During the gap between saving a usage GET and confirming
                // it, an overlapping older dispatch has not been reconciled.
                || cutoff.is_some_and(|at| {
                    entry.window.observed_at < at
                        || (entry.window.request_started < at && confirmed.is_none_or(|t| t < at))
                })
                || !PoolQuotaObservation::current(&entry.window, now)
            {
                return None;
            }
            entry.window.value.clone()
        };
        QuotaSnapshot {
            primary: live(&self.primary, self.refreshed[0]),
            secondary: live(&self.secondary, self.refreshed[1]),
        }
    }

    fn take_gateway_snapshot(
        &mut self,
        wake: &Arc<Notify>,
        cutoff: Option<Instant>,
        watched: bool,
    ) -> Option<QuotaSnapshot> {
        // Reauthorization, deletion, workspace changes and eviction discard
        // the original ticket. A delayed worker cannot consume its successor.
        if !Arc::ptr_eq(self.writeback.pending.as_ref()?, wake) {
            return None;
        }
        self.writeback.pending = None;
        if watched {
            return None;
        }
        self.writeback.last_attempt = Some(Instant::now());
        let snapshot = self.gateway_snapshot(cutoff, now_ms());
        (!snapshot.is_empty()).then_some(snapshot)
    }
}

fn gateway_floor_crossed(
    before: &QuotaSnapshot,
    after: &QuotaSnapshot,
    floors: CodexLocalAccessQuotaFloors,
) -> bool {
    [
        (&before.primary, &after.primary, floors.hourly_percent),
        (&before.secondary, &after.secondary, floors.weekly_percent),
    ]
    .into_iter()
    .any(|(old, new, floor)| {
        let Some(new) = new else { return false };
        let threshold = f64::from(floor.unwrap_or(0));
        let blocked = new.remaining_percent <= threshold;
        old.as_ref().map_or(blocked, |old| {
            (old.remaining_percent <= threshold) != blocked
                || (new.remaining_percent == 0.0 && old.remaining_percent > 0.0)
        })
    })
}

#[cfg(test)]
mod gateway_quota_writeback_tests {
    use super::*;

    fn snapshot(hourly: f64, weekly: f64) -> QuotaSnapshot {
        let window = |remaining_percent, minutes| {
            Some(QuotaWindow {
                remaining_percent,
                resets_at: Some(now_ms() / 1000 + 3600),
                window_minutes: Some(minutes),
            })
        };
        QuotaSnapshot {
            primary: window(hourly, 300),
            secondary: window(weekly, 10080),
        }
    }

    #[test]
    fn gateway_throttle_never_delays_floor_crossings_or_exhaustion() {
        let now = Instant::now();
        let mut state = GatewayQuotaWriteback::default();
        assert!(state.delay(false, now).is_zero());
        state.last_attempt = Some(now);
        let later = now + Duration::from_secs(5);
        assert_eq!(state.delay(false, later), Duration::from_secs(25));
        assert!(state.delay(true, later).is_zero());
        assert!(state.delay(false, now + Duration::from_secs(30)).is_zero());
        let floors = CodexLocalAccessQuotaFloors {
            hourly_percent: Some(10),
            weekly_percent: Some(3),
        };
        let before = snapshot(10.01, 4.0);
        for after in [
            snapshot(10.0, 4.0),
            snapshot(10.01, 3.0),
            snapshot(0.0, 4.0),
        ] {
            assert!(gateway_floor_crossed(&before, &after, floors));
            assert!(gateway_floor_crossed(&after, &before, floors));
        }
        assert!(!gateway_floor_crossed(
            &before,
            &snapshot(10.01, 3.5),
            floors
        ));
        assert!(gateway_floor_crossed(
            &snapshot(7.0, 4.0),
            &snapshot(0.0, 4.0),
            floors
        ));
    }

    #[test]
    fn gateway_pending_write_takes_latest_and_dies_with_its_identity() {
        let mut row = RoutingQuotaObservation::default();
        let old = Arc::new(Notify::new());
        row.writeback.pending = Some(old.clone());
        row.observe(snapshot(10.0, 74.0), Instant::now(), now_ms());
        row.invalidate(Instant::now());
        let current = Arc::new(Notify::new());
        row.writeback.pending = Some(current.clone());
        row.observe(snapshot(83.0, 74.0), Instant::now(), now_ms());
        row.observe(snapshot(7.0, 73.0), Instant::now(), now_ms());
        assert!(row.take_gateway_snapshot(&old, None, false).is_none());
        let snapshot = row.take_gateway_snapshot(&current, None, false).unwrap();
        assert_eq!(snapshot.primary.unwrap().remaining_percent, 7.0);
        assert_eq!(snapshot.secondary.unwrap().remaining_percent, 73.0);
        assert!(row.take_gateway_snapshot(&current, None, false).is_none());
    }

    #[test]
    fn gateway_overlap_does_not_restore_old_allowance_after_manual_refresh() {
        let mut row = RoutingQuotaObservation::default();
        let started = Instant::now() - Duration::from_secs(2);
        let refresh = started + Duration::from_secs(1);
        let deadline = now_ms() / 1000 + 3600;
        let usage: CodexQuota = serde_json::from_value(json!({
            "hourly_percentage": 10, "weekly_percentage": 60,
            "hourly_reset_time": deadline, "weekly_reset_time": deadline,
            "hourly_window_present": true, "weekly_window_present": true
        })).unwrap();
        row.observe(snapshot(83.0, 74.0), started, now_ms());
        // The account save precedes confirmation of the new routing state.
        assert!(row.gateway_snapshot(Some(refresh), now_ms()).is_empty());
        row.confirm_refresh(&usage, refresh);
        assert!(row.gateway_snapshot(Some(refresh), now_ms()).is_empty());
        assert_eq!(row.primary.as_ref().unwrap().window.value.as_ref().unwrap().remaining_percent, 10.0);
        row.observe(snapshot(8.0, 59.0), Instant::now(), now_ms());
        assert_eq!(row.gateway_snapshot(Some(refresh), now_ms()).primary.unwrap().remaining_percent, 8.0);
        let mut next = snapshot(99.0, 57.0);
        next.primary.as_mut().unwrap().resets_at = Some(deadline + 18000);
        row.observe(next, Instant::now(), now_ms());
        assert_eq!(row.gateway_snapshot(Some(refresh), now_ms()).primary.unwrap().remaining_percent, 99.0);
    }

    #[test]
    fn gateway_write_follows_the_same_refresh_barrier_as_routing() {
        let mut row = RoutingQuotaObservation::default();
        let request = Instant::now() - Duration::from_secs(2);
        let refresh = request + Duration::from_secs(1);
        let quota: CodexQuota = serde_json::from_value(json!({
            "hourly_percentage": 83, "weekly_percentage": 74,
            "hourly_reset_time": now_ms() / 1000 + 3600,
            "hourly_window_present": true, "weekly_window_present": true
        }))
        .unwrap();
        row.observe(snapshot(10.0, 73.0), request, now_ms());
        row.confirm_refresh(&quota, refresh);
        let after = row.gateway_snapshot(Some(refresh), now_ms());
        assert_eq!(after.primary.unwrap().remaining_percent, 10.0);
        let later = Instant::now() + Duration::from_secs(1);
        assert!(row.gateway_snapshot(Some(later), now_ms()).is_empty());
        row.confirm_refresh(&quota, later);
        row.observe(snapshot(1.0, 1.0), request, now_ms());
        assert!(row.gateway_snapshot(None, now_ms()).is_empty());
    }
}
