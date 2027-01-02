// Pool floor evidence is independent of account display updates. It never
// marks a bound account verified or triggers a refresh.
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
        // Track only active pool members with an effective floor (explicit,
        // named-pool default, or global default). Removing a floor, leaving the
        // pool, or switching to an official binding forgets its evidence.
        let tracked = |id: &str| {
            (!collection.official_account_bindings.contains_key(id))
                .then(|| resolve_account_quota_floors(collection, id))
                .flatten()
        };
        self.pool_floors.retain(|id, _| tracked(id).is_some());
        let candidate_ids = collection
            .account_ids
            .iter()
            .chain(
                collection
                    .account_pools
                    .iter()
                    .flat_map(|pool| pool.account_ids.iter()),
            );
        for id in candidate_ids {
            if let Some(floors) = tracked(id) {
                self.pool_floors.entry(id.clone()).or_default().floors = floors;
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

const ROUTING_OBSERVATION_MAX_ENTRIES: usize = 4096;
const ROUTING_INVALIDATION_RETENTION_SECS: u64 = 300;

#[derive(Clone)]
struct RoutingObservedWindow {
    window: ObservedQuotaWindow,
    from_refresh: bool,
}

// Lightweight, ordinary-model-only routing quota cache decoupled from
// pool_floors and bound-account reserve admission policies.
#[derive(Clone)]
struct RoutingQuotaObservation {
    primary: Option<RoutingObservedWindow>,
    secondary: Option<RoutingObservedWindow>,
    refreshed: [Option<Instant>; 2],
    invalidated_at: Option<Instant>,
    writeback: GatewayQuotaWriteback,
    last_touched: Instant,
}

impl Default for RoutingQuotaObservation {
    fn default() -> Self {
        Self {
            primary: None,
            secondary: None,
            refreshed: [None, None],
            invalidated_at: None,
            writeback: GatewayQuotaWriteback::default(),
            last_touched: Instant::now(),
        }
    }
}

impl RoutingQuotaObservation {
    fn has_live_state(&self, now_ms: i64) -> bool {
        let active_window = |slot: &Option<RoutingObservedWindow>| {
            slot.as_ref().is_some_and(|entry| {
                PoolQuotaObservation::current(&entry.window, now_ms)
            })
        };
        active_window(&self.primary)
            || active_window(&self.secondary)
            || self
                .invalidated_at
                .is_some_and(|at| at.elapsed().as_secs() < ROUTING_INVALIDATION_RETENTION_SECS)
    }

    fn invalidate(&mut self, at: Instant) {
        self.writeback = GatewayQuotaWriteback::default();
        self.primary = None;
        self.secondary = None;
        self.refreshed = [Some(at), Some(at)];
        self.invalidated_at = Some(self.invalidated_at.map_or(at, |old| old.max(at)));
        self.last_touched = at;
    }

    fn observe(&mut self, snapshot: QuotaSnapshot, started: Instant, now_ms: i64) {
        if self.invalidated_at.is_some_and(|cutoff| started < cutoff) {
            return;
        }
        self.last_touched = Instant::now();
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
            if !value.remaining_percent.is_finite() {
                continue;
            }
            if value
                .resets_at
                .is_some_and(|reset| reset.saturating_mul(1000) <= now_ms)
            {
                continue;
            }
            if let Some(previous) = slot.as_ref() {
                if !previous.window.absent && !PoolQuotaObservation::current(&previous.window, now_ms)
                {
                    if started < previous.window.request_started {
                        continue;
                    }
                    *slot = None;
                } else if value.resets_at.is_none() {
                    value.resets_at = previous.window.value.as_ref().and_then(|v| v.resets_at);
                }
            }
            if let Some(previous) = slot.as_ref() {
                if let Some(old) = previous.window.value.as_ref() {
                    let reset_delta = old
                        .resets_at
                        .zip(value.resets_at)
                        .map(|(old_reset, new_reset)| new_reset.saturating_sub(old_reset));
                    let older_window =
                        reset_delta.is_some_and(|delta| delta < -QUOTA_RESET_DRIFT_TOLERANCE_SECONDS);
                    let newer_window =
                        reset_delta.is_some_and(|delta| delta > QUOTA_RESET_DRIFT_TOLERANCE_SECONDS);
                    let same_window = old.resets_at == value.resets_at
                        || reset_delta.is_some_and(|_| !older_window && !newer_window);
                    if older_window
                        || (!newer_window && value.remaining_percent > old.remaining_percent)
                        || (previous.window.request_started > started && !same_window)
                    {
                        continue;
                    }
                }
            }
            *slot = Some(RoutingObservedWindow {
                window: ObservedQuotaWindow {
                    value: Some(value),
                    absent: false,
                    observed_at: Instant::now(),
                    request_started: started,
                },
                from_refresh: false,
            });
        }
    }

    fn confirm_refresh(&mut self, quota: &CodexQuota, started: Instant) {
        if self.invalidated_at.is_some_and(|cutoff| started < cutoff) {
            return;
        }
        self.last_touched = Instant::now();
        for (index, (slot, primary)) in [(&mut self.primary, true), (&mut self.secondary, false)]
            .into_iter()
            .enumerate()
        {
            let (value, absent) = quota_refresh_window_evidence(quota, primary);
            // Omitted keys (value=None, absent=false) leave existing window evidence untouched.
            if !absent && value.is_none() {
                continue;
            }
            if self.refreshed[index].is_some_and(|cutoff| started < cutoff) {
                continue;
            }
            // Advance the old-request barrier independently from value replacement
            // so even earlier requests cannot overwrite later state.
            self.refreshed[index] = Some(self.refreshed[index].map_or(started, |prev| prev.max(started)));
            let blocked_by_newer = slot.as_ref().is_some_and(|old| {
                if old.from_refresh {
                    old.window.request_started > started
                } else {
                    // An older request may finish during the usage GET. Its
                    // arrival alone cannot raise the allowance of that window.
                    old.window.request_started >= started
                        || (old.window.observed_at > started
                            && old.window.value.as_ref().zip(value.as_ref()).is_some_and(|(live, usage)| {
                                let same_reset = live.resets_at == usage.resets_at
                                    || live.resets_at.zip(usage.resets_at).is_some_and(|(a, b)|
                                        a.abs_diff(b) <= QUOTA_RESET_DRIFT_TOLERANCE_SECONDS as u64);
                                same_reset && live.remaining_percent < usage.remaining_percent
                            }))
                }
            });
            if blocked_by_newer {
                continue;
            }
            *slot = Some(RoutingObservedWindow {
                window: ObservedQuotaWindow {
                    value,
                    absent,
                    observed_at: Instant::now(),
                    request_started: started,
                },
                from_refresh: true,
            });
        }
    }
}

fn ensure_routing_observation_capacity(
    map: &mut HashMap<String, RoutingQuotaObservation>,
    account_id: &str,
    now_ms: i64,
) {
    if map.contains_key(account_id) || map.len() < ROUTING_OBSERVATION_MAX_ENTRIES {
        return;
    }
    map.retain(|_, entry| entry.has_live_state(now_ms));
    if map.len() >= ROUTING_OBSERVATION_MAX_ENTRIES {
        if let Some(oldest_key) = map
            .iter()
            .min_by_key(|(_, entry)| entry.last_touched)
            .map(|(key, _)| key.clone())
        {
            map.remove(&oldest_key);
        }
    }
}

fn observe_routing_quota(account_id: &str, snapshot: QuotaSnapshot, request_started: Instant) {
    if let Ok(mut runtime) = quota_reserve_coordinator().lock() {
        let now = now_ms();
        ensure_routing_observation_capacity(&mut runtime.routing_observations, account_id, now);
        let floors = runtime
            .pool_floors
            .get(account_id)
            .map(|entry| entry.floors);
        let sync = runtime.watched_account.as_deref() != Some(account_id)
            && crate::get_app_handle().is_some();
        let entry = runtime
            .routing_observations
            .entry(account_id.to_string())
            .or_default();
        let before = sync.then(|| entry.gateway_snapshot(None, now));
        entry.observe(snapshot, request_started, now);
        if let Some(before) = before {
            let latest = entry.gateway_snapshot(None, now);
            // Retry an unchanged snapshot after the throttle interval too:
            // the previous write may have failed or the group was disabled.
            if !latest.is_empty()
                && (latest != before || entry.writeback.delay(false, Instant::now()).is_zero())
            {
                let urgent = gateway_floor_crossed(&before, &latest, floors.unwrap_or_default());
                entry.writeback.schedule(account_id, urgent);
            }
        }
    }
}

pub(crate) fn confirm_routing_quota_refresh(
    account_id: &str,
    quota: &CodexQuota,
    started: Instant,
) {
    if let Ok(mut runtime) = quota_reserve_coordinator().lock() {
        let now = now_ms();
        ensure_routing_observation_capacity(&mut runtime.routing_observations, account_id, now);
        let sync = runtime.watched_account.as_deref() != Some(account_id)
            && crate::get_app_handle().is_some();
        let entry = runtime
            .routing_observations
            .entry(account_id.to_string())
            .or_default();
        entry.confirm_refresh(quota, started);
        // A slower usage GET can finish after a newer gateway write. Reconcile
        // only windows that actually survived the refresh barrier.
        if sync && !entry.gateway_snapshot(Some(started), now).is_empty() {
            entry.writeback.schedule(account_id, true);
        }
    }
}

pub(crate) fn invalidate_routing_quota_observation(account_id: &str) {
    if let Ok(mut runtime) = quota_reserve_coordinator().lock() {
        let now = now_ms();
        ensure_routing_observation_capacity(&mut runtime.routing_observations, account_id, now);
        runtime
            .routing_observations
            .entry(account_id.to_string())
            .or_default()
            .invalidate(Instant::now());
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct EffectiveAccountQuota {
    hourly: Option<f64>,
    weekly: Option<f64>,
    has_usable_credits: bool,
}

impl EffectiveAccountQuota {
    fn remaining_percent_i32(&self) -> Option<i32> {
        let min_value = [self.hourly, self.weekly]
            .into_iter()
            .flatten()
            .reduce(f64::min);
        let remaining = min_value.map(|value| value.clamp(0.0, 100.0).ceil() as i32);
        if remaining == Some(0) && self.has_usable_credits {
            return Some(1);
        }
        remaining
    }
}

fn snapshot_routing_observations(ids: &[&str]) -> HashMap<String, RoutingQuotaObservation> {
    if ids.is_empty() {
        return HashMap::new();
    }
    let Ok(runtime) = quota_reserve_coordinator().lock() else {
        return HashMap::new();
    };
    let mut snapshot = HashMap::with_capacity(ids.len());
    for &id in ids {
        if let Some(entry) = runtime.routing_observations.get(id) {
            snapshot.insert(id.to_owned(), entry.clone());
        }
    }
    snapshot
}

fn resolve_effective_window_quota(
    use_live: bool,
    obs_slot: Option<&RoutingObservedWindow>,
    stored_present: Option<bool>,
    stored_precise: Option<f64>,
    stored_pct: Option<i32>,
    stored_reset: Option<i64>,
    now_secs: i64,
    now_ms: i64,
) -> Option<f64> {
    if use_live {
        if let Some(slot) = obs_slot {
            if PoolQuotaObservation::current(&slot.window, now_ms) {
                if slot.window.absent {
                    return None;
                }
                if let Some(value) = slot
                    .window
                    .value
                    .as_ref()
                    .filter(|v| v.remaining_percent.is_finite())
                {
                    return Some(value.remaining_percent.clamp(0.0, 100.0));
                }
            } else if slot
                .window
                .value
                .as_ref()
                .and_then(|v| v.resets_at)
                .is_some_and(|reset| reset > 0 && reset <= now_secs)
                && stored_reset.is_none_or(|reset| reset <= now_secs)
            {
                return Some(100.0);
            }
        }
    }
    let pct = stored_pct?;
    if !stored_present.unwrap_or(true) {
        return None;
    }
    if stored_reset.is_some_and(|reset| reset > 0 && reset <= now_secs) {
        return Some(100.0);
    }
    Some(
        stored_precise
            .unwrap_or_else(|| f64::from(pct.clamp(0, 100)))
            .clamp(0.0, 100.0),
    )
}

fn resolve_effective_account_quota(
    account: &CodexAccount,
    obs: Option<&RoutingQuotaObservation>,
    now_secs: i64,
    now_ms: i64,
) -> EffectiveAccountQuota {
    let use_live = !account.is_api_key_auth()
        && !account.is_agent_identity_auth()
        && !account.is_web_session_auth();
    let quota = account.quota.as_ref();
    let hourly = resolve_effective_window_quota(
        use_live,
        obs.and_then(|entry| entry.primary.as_ref()),
        quota.and_then(|q| q.hourly_window_present),
        quota.and_then(|q| precise_quota_remaining(q, true)),
        quota.map(|q| q.hourly_percentage),
        quota.and_then(|q| q.hourly_reset_time),
        now_secs,
        now_ms,
    );
    let weekly = resolve_effective_window_quota(
        use_live,
        obs.and_then(|entry| entry.secondary.as_ref()),
        quota.and_then(|q| q.weekly_window_present),
        quota.and_then(|q| precise_quota_remaining(q, false)),
        quota.map(|q| q.weekly_percentage),
        quota.and_then(|q| q.weekly_reset_time),
        now_secs,
        now_ms,
    );
    EffectiveAccountQuota {
        hourly,
        weekly,
        has_usable_credits: quota.is_some_and(quota_has_usable_credits),
    }
}

fn snapshot_effective_account_quotas(
    accounts: &[CodexAccount],
    now_secs: i64,
    now_ms: i64,
) -> HashMap<String, EffectiveAccountQuota> {
    snapshot_effective_account_quotas_with_filter(accounts, |_| true, now_secs, now_ms)
}

fn snapshot_effective_account_quotas_with_filter(
    accounts: &[CodexAccount],
    allow_live: impl Fn(&CodexAccount) -> bool,
    now_secs: i64,
    now_ms: i64,
) -> HashMap<String, EffectiveAccountQuota> {
    let ids: Vec<&str> = accounts
        .iter()
        .filter(|account| allow_live(account))
        .map(|account| account.id.as_str())
        .collect();
    let observations = snapshot_routing_observations(&ids);
    accounts
        .iter()
        .map(|account| {
            let obs = allow_live(account)
                .then(|| observations.get(&account.id))
                .flatten();
            let effective = resolve_effective_account_quota(account, obs, now_secs, now_ms);
            (account.id.clone(), effective)
        })
        .collect()
}

fn live_pool_admission(
    account: &str,
) -> Option<(CodexLocalAccessQuotaFloors, AccountQuotaCooldown, i64)> {
    let now = now_ms();
    let runtime = quota_reserve_coordinator().lock().ok()?;
    let entry = runtime.pool_floors.get(account)?;
    Some((entry.floors, entry.blocked(entry.floors, now)?, now))
}
