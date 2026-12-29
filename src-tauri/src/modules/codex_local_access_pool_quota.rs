// Current allowance reported by the gateway. These observations do not
// mark a bound account verified, trigger refreshes, or change stored quota.
#[derive(Default, Clone)]
struct PoolQuotaObservation {
    floors: CodexLocalAccessQuotaFloors,
    primary: Option<ObservedQuotaWindow>,
    secondary: Option<ObservedQuotaWindow>,
    refreshed: [Option<Instant>; 2],
}

impl PoolQuotaObservation {
    fn current(window: &ObservedQuotaWindow, now: i64) -> bool {
        match window.value.as_ref().and_then(|value| value.resets_at) {
            Some(reset) => reset.saturating_mul(1000) > now,
            None => fresh_observed_quota_window(Some(window)).is_some(),
        }
    }

    fn observe(&mut self, snapshot: QuotaSnapshot, started: Instant) {
        let now = now_ms();
        for (index, (slot, value)) in [
            (&mut self.primary, snapshot.primary),
            (&mut self.secondary, snapshot.secondary),
        ]
        .into_iter()
        .enumerate()
        {
            if self.refreshed[index].is_some_and(|cutoff| started < cutoff) {
                continue;
            }
            let Some(mut value) = value else { continue };
            if value
                .resets_at
                .is_some_and(|reset| reset.saturating_mul(1000) <= now)
            {
                continue;
            }
            if let Some(previous) = slot.as_ref() {
                if !Self::current(previous, now) {
                    if started < previous.request_started {
                        continue;
                    }
                    *slot = None;
                } else if value.resets_at.is_none() {
                    // A partial update must not lose the known reset instant.
                    value.resets_at = previous.value.as_ref().and_then(|v| v.resets_at);
                }
            }
            merge_observed_window(slot, Some(value), false, started, false);
        }
    }

    fn confirm_refresh(&mut self, quota: &CodexQuota, started: Instant) {
        for (index, (slot, primary)) in [(&mut self.primary, true), (&mut self.secondary, false)]
            .into_iter()
            .enumerate()
        {
            let (value, absent) = quota_refresh_window_evidence(quota, primary);
            if slot.as_ref().is_some_and(|old| old.observed_at > started)
                || self.refreshed[index].is_some_and(|cutoff| started < cutoff)
                || (!absent && value.is_none())
            {
                continue;
            }
            self.refreshed[index] = Some(started);
            if absent {
                *slot = None;
            } else if value.is_some() {
                merge_observed_window(slot, value, false, started, true);
            }
        }
    }

    // Return only currently blocking windows. Both windows must recover
    // before one account can serve another request.
    fn blocked(
        &self,
        floors: CodexLocalAccessQuotaFloors,
        now: i64,
    ) -> Option<AccountQuotaCooldown> {
        let mut result: Option<AccountQuotaCooldown> = None;
        for (slot, floor) in [
            (&self.primary, floors.hourly_percent),
            (&self.secondary, floors.weekly_percent),
        ] {
            let (Some(window), Some(floor)) = (slot, floor.filter(|v| *v > 0)) else {
                continue;
            };
            let Some(value) = window.value.as_ref() else {
                continue;
            };
            if !Self::current(window, now) || value.remaining_percent > f64::from(floor) {
                continue;
            }
            let reset = value.resets_at.map(|sec| sec.saturating_mul(1000));
            let updated = now.saturating_sub(window.observed_at.elapsed().as_millis() as i64);
            if let Some(block) = &mut result {
                block.reset_at_ms = block.reset_at_ms.zip(reset).map(|(a, b)| a.max(b));
                block.updated_at_ms = block.updated_at_ms.max(updated);
            } else {
                result = Some(AccountQuotaCooldown {
                    exhausted: true,
                    reset_at_ms: reset,
                    updated_at_ms: updated,
                });
            }
        }
        result
    }
}

impl QuotaReserveCoordinator {
    fn sync_pool_floors(&mut self, collection: &CodexLocalAccessCollection) {
        // Only explicitly configured accounts consume space. Removing a floor
        // or switching the member to an official binding forgets its evidence.
        let tracked = |id: &str| {
            collection
                .account_quota_floors
                .get(id)
                .filter(|f| !f.is_empty() && !collection.official_account_bindings.contains_key(id))
        };
        self.pool_floors.retain(|id, _| tracked(id).is_some());
        for id in collection.account_quota_floors.keys() {
            if let Some(floors) = tracked(id) {
                self.pool_floors.entry(id.clone()).or_default().floors = *floors;
            }
        }
    }
}

fn observed_pool_floor(
    account: &str,
    floors: CodexLocalAccessQuotaFloors,
    now: i64,
) -> Option<AccountQuotaCooldown> {
    if ![floors.hourly_percent, floors.weekly_percent]
        .into_iter()
        .flatten()
        .any(|floor| floor > 0)
    {
        return None;
    }
    let runtime = quota_reserve_coordinator().lock().ok()?;
    runtime.pool_floors.get(account)?.blocked(floors, now)
}

fn live_pool_admission(
    account: &str,
) -> Option<(CodexLocalAccessQuotaFloors, AccountQuotaCooldown, i64)> {
    let now = now_ms();
    let runtime = quota_reserve_coordinator().lock().ok()?;
    let entry = runtime.pool_floors.get(account)?;
    Some((entry.floors, entry.blocked(entry.floors, now)?, now))
}
