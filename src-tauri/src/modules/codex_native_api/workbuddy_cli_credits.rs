//! Per-profile billing observations. The scheduler only reads this cache:
//! starting a model turn must never wait for CLI startup or a billing request.
use super::super::workbuddy_delegate_runtime::METADATA_SLOTS;
use super::{health::Hold, installation, Binding, Profile, PREFIX};
use crate::models::codex_local_access::{WorkbuddyCliCreditRow, WorkbuddyCliCredits};
use crate::modules::{
    automation::workbuddy_credits::CreditSnapshot, codex_local_access, config, workbuddy_account,
};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::Emitter;
use tokio::sync::{Notify, Semaphore, SemaphorePermit};

const DAY: i64 = 86_400_000;
const MANUAL_GAP: Duration = Duration::from_secs(15);
const QUEUE_LIMIT: Duration = Duration::from_secs(45);
const QUERY_LIMIT: Duration = Duration::from_secs(80);
const MIN_AUTO_MINUTES: i32 = 5;

#[derive(Default)]
pub(super) struct CreditState {
    state: Mutex<State>,
    finished: Notify,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Queued,
    Running,
}

#[derive(Default)]
struct State {
    last: Option<Observation>,
    error: Option<&'static str>,
    phase: Phase,
    last_started: Option<Instant>,
    previous_view: Option<WorkbuddyCliCredits>,
    #[cfg(test)]
    queue_count: usize,
    #[cfg(test)]
    start_count: usize,
}

struct Observation {
    generation: String,
    updated_at: i64,
    valid_for: i64,
    data: CreditSnapshot,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn auto_gap(minutes: i32) -> Option<Duration> {
    (minutes > 0).then(|| Duration::from_secs(minutes.max(MIN_AUTO_MINUTES) as u64 * 60))
}

fn auth_error(code: &str) -> bool {
    matches!(
        code,
        "auth_required" | "identity_mismatch" | "identity_unverified" | "quota_denied"
    )
}

impl State {
    fn view(&self, generation: Option<&str>, at: i64) -> WorkbuddyCliCredits {
        let mut view = WorkbuddyCliCredits {
            refreshing: self.phase != Phase::Idle,
            queued: self.phase == Phase::Queued,
            error: self.error,
            ..Default::default()
        };
        let Some(last) = &self.last else { return view };
        if generation != Some(&last.generation) {
            view.error = Some("identity_unverified");
            return view;
        }
        view.remaining = Some(last.data.remaining);
        view.updated_at = Some(last.updated_at);
        let age = at.saturating_sub(last.updated_at);
        view.stale = self.error.is_some_and(|code| code != "queue_timeout")
            || age < 0
            || age >= last.valid_for;
        let mut soon = 0.0;
        for &(expiry, amount) in &last.data.expirations {
            if expiry <= at {
                // The saved total predates a lot expiring. Do not use it as
                // a current balance or silently subtract an estimated spend.
                view.stale = true;
                continue;
            }
            view.next_expiry_at = Some(
                view.next_expiry_at
                    .map_or(expiry, |prior| prior.min(expiry)),
            );
            if expiry <= at.saturating_add(DAY) {
                soon += amount;
            }
        }
        view.expiring_24h = last
            .data
            .expiry_complete
            .then_some(soon.min(last.data.remaining));
        view
    }

    fn projection(
        &mut self,
        generation: Option<&str>,
        at: i64,
        hold: Option<Hold>,
    ) -> WorkbuddyCliCredits {
        let mut next = apply_login(self.view(generation, at), hold);
        // Last-success time alone cannot order waiting, started and failed
        // notifications. Do not advance the sequence on unchanged polls.
        if let Some(previous) = &self.previous_view {
            next.revision = previous.revision;
            if next == *previous {
                return next;
            }
        }
        next.revision = next.revision.saturating_add(1);
        self.previous_view = Some(next.clone());
        next
    }

    fn claim(&mut self, automatic: bool, instant: Instant) -> bool {
        if self.phase != Phase::Idle
            || automatic && self.error.is_some_and(auth_error)
            || self
                .last_started
                .is_some_and(|last| instant.saturating_duration_since(last) < MANUAL_GAP)
        {
            return false;
        }
        self.phase = Phase::Queued;
        if self.error == Some("queue_timeout") {
            self.error = None;
        }
        true
    }
}

struct Refresh<'a> {
    profile: &'a Profile,
    armed: bool,
}

impl<'a> Refresh<'a> {
    fn claim(profile: &'a Profile, automatic: bool) -> Option<Self> {
        let claimed = profile.credits.lock().claim(automatic, Instant::now());
        claimed.then(|| Self {
            profile,
            armed: true,
        })
    }

    async fn admit<'s>(&self, slots: &'s Semaphore) -> Result<SemaphorePermit<'s>, &'static str> {
        // Tokio queues acquire() in FIFO order. There is at most one pending
        // ticket per configured profile, and no CLI or credential while waiting.
        let permit = match slots.try_acquire() {
            Ok(permit) => permit,
            Err(_) => {
                #[cfg(test)]
                {
                    self.profile.credits.lock().queue_count += 1;
                }
                publish(&row(self.profile));
                tokio::time::timeout(QUEUE_LIMIT, slots.acquire())
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .ok_or("queue_timeout")?
            }
        };
        {
            let mut state = self.profile.credits.lock();
            state.phase = Phase::Running;
            state.last_started = Some(Instant::now());
            #[cfg(test)]
            {
                state.start_count += 1;
            }
        }
        publish(&row(self.profile));
        Ok(permit)
    }

    fn finish(mut self, result: Result<Observation, &'static str>) -> WorkbuddyCliCreditRow {
        {
            let mut state = self.profile.credits.lock();
            match result {
                Ok(observation) => {
                    state.last = Some(observation);
                    state.error = None;
                }
                Err("inactive") => {}
                Err("queue_timeout") => {
                    // No upstream attempt: keep a valid balance usable, and
                    // do not clear a previous billing/authorization error.
                    state.error.get_or_insert("queue_timeout");
                }
                Err(error) => {
                    if error == "identity_mismatch" {
                        state.last = None;
                    }
                    state.error = Some(error);
                }
            }
            state.phase = Phase::Idle;
            self.armed = false;
            self.profile.credits.finished.notify_waiters();
        }
        let latest = row(self.profile);
        publish(&latest);
        latest
    }
}

impl Drop for Refresh<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        {
            let mut state = self.profile.credits.lock();
            if state.phase == Phase::Running {
                state.error = Some("quota_unavailable");
            }
            state.phase = Phase::Idle;
            self.profile.credits.finished.notify_waiters();
        }
        if crate::get_app_handle().is_some() {
            publish(&row(self.profile));
        }
    }
}

fn apply_login(mut view: WorkbuddyCliCredits, hold: Option<Hold>) -> WorkbuddyCliCredits {
    if let Some(block @ (Hold::SignedOut | Hold::Mismatch | Hold::Unverified)) = hold {
        view.error = Some(block.label());
    }
    if matches!(
        view.error,
        Some("identity_mismatch" | "identity_unverified" | "auth_required")
    ) {
        view.login_unavailable = true;
        view.stale = true;
        if view.error == Some("identity_mismatch") {
            view.remaining = None;
            view.expiring_24h = None;
            view.next_expiry_at = None;
            view.updated_at = None;
        }
    }
    view
}

impl CreditState {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn view(&self, profile: &Profile, at: i64) -> WorkbuddyCliCredits {
        self.observe(profile, at, || current_generation(profile))
    }

    fn observe(
        &self,
        profile: &Profile,
        at: i64,
        mut read_generation: impl FnMut() -> Option<String>,
    ) -> WorkbuddyCliCredits {
        let mut state = self.lock();
        // Never hold the credit lock during index I/O. A refresh can commit
        // in between: pair its new balance with a new identity/time sample
        // rather than publishing a higher-revision stale observation.
        for _ in 0..2 {
            let Some(last) = &state.last else {
                return state.projection(None, at, profile.activity.current());
            };
            let observed = (last.generation.clone(), last.updated_at);
            drop(state);
            let generation = read_generation();
            state = self.lock();
            if !state
                .last
                .as_ref()
                .is_some_and(|s| s.generation == observed.0 && s.updated_at == observed.1)
            {
                continue;
            }
            if generation
                .as_ref()
                .is_some_and(|current| current != &observed.0)
            {
                state.last = None;
                state.error = Some("identity_unverified");
            }
            return state.projection(
                generation.as_deref(),
                at.max(now()),
                profile.activity.current(),
            );
        }
        // If identity is still changing, never reveal an unverified balance.
        state.projection(None, at, profile.activity.current())
    }
}

fn current_generation(profile: &Profile) -> Option<String> {
    let id = profile.member_id.strip_prefix(PREFIX)?;
    workbuddy_account::cli_personal_subject(id).map(|subject| profile.generation(&subject))
}

pub(crate) fn credit_status(member: &str, at: i64) -> Option<WorkbuddyCliCredits> {
    let profile = installation()?.ok()?.profile(member)?;
    Some(profile.credits.view(profile, at))
}

pub(crate) struct RoutingSnapshot {
    pub generation: String,
    pub plan_type: Option<String>,
    pub credits: WorkbuddyCliCredits,
}

pub(crate) fn desktop_generation(member: &str, uid: &str) -> Option<String> {
    let profile = installation()?.ok()?.profile(member)?;
    Some(profile.generation(&uid.trim().to_lowercase()))
}

pub(crate) fn routing_snapshot(member: &str, at: i64) -> Option<RoutingSnapshot> {
    let profile = installation()?.ok()?.profile(member)?;
    let id = member.strip_prefix(PREFIX)?;
    routing_snapshot_for(profile, at, || workbuddy_account::cli_personal_summary(id))
}

fn routing_snapshot_for(
    profile: &Profile,
    at: i64,
    mut lookup: impl FnMut() -> Option<workbuddy_account::CliPersonalSummary>,
) -> Option<RoutingSnapshot> {
    // Sample the plan and the validated identity together. If a refresh
    // commits during the lookup, observe repeats both against its new balance.
    let mut read = || {
        let row = lookup()?;
        Some((profile.generation(&row.subject), row.plan_type))
    };
    let mut indexed = None;
    let credits = profile.credits.observe(profile, at, || {
        indexed = read();
        indexed.as_ref().map(|(generation, _)| generation.clone())
    });
    let (generation, plan_type) = match indexed {
        Some(row) => row,
        // With no prior observation, observe skips the identity lookup.
        None if !credits.login_unavailable => read()?,
        None => return None,
    };
    Some(RoutingSnapshot {
        generation,
        plan_type,
        credits,
    })
}

fn row(profile: &Profile) -> WorkbuddyCliCreditRow {
    WorkbuddyCliCreditRow {
        member_id: profile.member_id.clone(),
        credits: profile.credits.view(profile, now()),
    }
}

pub(crate) fn rows() -> Vec<WorkbuddyCliCreditRow> {
    let Some(Ok(cli)) = installation() else {
        return Vec::new();
    };
    cli.config.profiles.iter().map(row).collect()
}

fn publish(row: &WorkbuddyCliCreditRow) {
    if let Some(app) = crate::get_app_handle() {
        let _ = app.emit_to("main", "workbuddy-cli-credits-updated", row);
    }
}

// The account page may be open when a conversation detects a logout.
// Publish the revised display immediately, without performing another query.
pub(crate) fn notify_login_change(member: &str) {
    if crate::get_app_handle().is_none() {
        return;
    }
    if let Some(profile) = installation()
        .and_then(Result::ok)
        .and_then(|cli| cli.profile(member))
    {
        publish(&row(profile));
    }
}

async fn fetch(
    profile: &Profile,
    automatic: bool,
    permit: SemaphorePermit<'_>,
    requested: Option<&str>,
) -> Result<Observation, &'static str> {
    // An automatic refresh can outlive a pause or opt-out while queued.
    if automatic && (!auto_enabled() || !active_member(profile).await) {
        return Err("inactive");
    }
    let member = profile.member_id.clone();
    let cli: Arc<Binding> = tokio::task::spawn_blocking(move || super::catalog_binding(&member))
        .await
        .map_err(|_| "quota_unavailable")?
        .map_err(|e| match e.code {
            "workbuddy_cli_account_unavailable" => "identity_unverified",
            _ => "profile_unavailable",
        })?
        .ok_or("profile_unavailable")?;
    let generation = cli.generation.clone();
    if requested != Some(generation.as_str()) {
        return Err("identity_mismatch");
    }
    let data = super::super::workbuddy_delegate_runtime::cli_billing::query(cli, automatic, permit)
        .await?;
    if current_generation(profile).as_deref() != Some(generation.as_str()) {
        return Err("identity_mismatch");
    }
    let minutes = config::get_user_config().workbuddy_auto_refresh_minutes;
    let valid_for =
        auto_gap(minutes).map_or(3_600_000, |v| (v.as_millis() as i64 * 2).max(1_800_000));
    Ok(Observation {
        generation,
        updated_at: now(),
        valid_for,
        data,
    })
}

async fn refresh(profile: &Profile, automatic: bool) -> WorkbuddyCliCreditRow {
    let finished = profile.credits.finished.notified();
    let Some(ticket) = Refresh::claim(profile, automatic) else {
        if !automatic && profile.credits.lock().phase != Phase::Idle {
            // Manual clicks from another window share the running result.
            let _ = tokio::time::timeout(QUEUE_LIMIT + QUERY_LIMIT, finished).await;
        }
        return row(profile);
    };
    let requested = current_generation(profile);
    let result = match ticket.admit(&METADATA_SLOTS).await {
        Ok(permit) => tokio::time::timeout(
            QUERY_LIMIT,
            fetch(profile, automatic, permit, requested.as_deref()),
        )
        .await
        .unwrap_or(Err("timeout")),
        Err(error) => Err(error),
    };
    ticket.finish(result)
}

pub(crate) async fn manual(member: String) -> Result<WorkbuddyCliCreditRow, String> {
    let profile = installation()
        .and_then(Result::ok)
        .and_then(|s| s.profile(&member))
        .ok_or("WORKBUDDY_CLI_NOT_BOUND")?;
    Ok(refresh(profile, false).await)
}

fn auto_enabled() -> bool {
    config::get_user_config().workbuddy_auto_refresh_minutes > 0
}

async fn active_member(profile: &Profile) -> bool {
    tokio::task::spawn_blocking(codex_local_access::configured_active_pool_member_ids)
        .await
        .ok()
        .and_then(Result::ok)
        .is_some_and(|ids| ids.contains(&profile.member_id))
}

// The application already owns the configured interval. Throttling each
// account by that full period a second time loses an entire cycle when the
// preceding members complete a little sooner. Limit only the batch frequency.
fn sweep_delay(last: Option<Instant>, at: Instant) -> Duration {
    let floor = Duration::from_secs(MIN_AUTO_MINUTES as u64 * 60);
    last.map_or(Duration::ZERO, |t| {
        floor.saturating_sub(at.saturating_duration_since(t))
    })
}

pub(crate) fn schedule() {
    if !cfg!(feature = "workbuddy-cli-preview") || cfg!(test) || !auto_enabled() {
        return;
    }
    // Coalesce concurrent ticks, including an early tick waiting for the
    // minimum interval. No timer is registered outside the existing sweep.
    static BATCH: tokio::sync::Mutex<Option<Instant>> = tokio::sync::Mutex::const_new(None);
    let Ok(mut last) = BATCH.try_lock() else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        let Some(Ok(cli)) = installation() else {
            return;
        };
        let delay = sweep_delay(*last, Instant::now());
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        if !auto_enabled() {
            return;
        }
        *last = Some(Instant::now());
        for profile in &cli.config.profiles {
            if !auto_enabled() {
                break;
            }
            let blocked = matches!(
                profile.activity.current(),
                Some(Hold::SignedOut | Hold::Mismatch | Hold::Unverified)
            ) || profile.credits.lock().error.is_some_and(auth_error);
            if blocked || !active_member(profile).await {
                continue;
            }
            if refresh(profile, true)
                .await
                .credits
                .error
                .is_some_and(auth_error)
            {
                break;
            }
        }
    });
}

#[cfg(test)]
#[path = "workbuddy_cli_credit_queue_tests.rs"]
mod queue_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_routing_rechecks_the_indexed_identity_before_using_a_balance() {
        let at = now();
        let profile = Profile {
            member_id: "workbuddy-oauth:member".into(),
            profile_home: Default::default(),
            activity: Default::default(),
            credits: Default::default(),
        };
        let read = |subject: &str| {
            let mut reads = 0;
            let snapshot = routing_snapshot_for(&profile, at, || {
                reads += 1;
                Some(workbuddy_account::CliPersonalSummary {
                    subject: subject.into(),
                    plan_type: Some("Pro".into()),
                })
            })
            .unwrap();
            assert_eq!(reads, 1);
            snapshot
        };
        let cold = read("first");
        assert_eq!(cold.plan_type.as_deref(), Some("Pro"));
        assert!(cold.credits.remaining.is_none());
        profile.credits.lock().last = Some(Observation {
            generation: cold.generation,
            updated_at: at,
            valid_for: 60_000,
            data: CreditSnapshot {
                remaining: 4.5,
                expiry_complete: true,
                expirations: vec![(at + 30_000, 4.5)],
            },
        });
        assert_eq!(read("first").credits.remaining, Some(4.5));
        assert!(routing_snapshot_for(&profile, at, || None).is_none());
        let changed = read("second");
        assert!(changed.credits.login_unavailable);
        assert!(changed.credits.remaining.is_none());
        assert!(profile.credits.lock().last.is_none());
    }

    #[test]
    fn cli_credits_bounds_refresh_and_respects_auth_holds() {
        let clock = Instant::now();
        assert_eq!(auto_gap(0), None);
        assert_eq!(auto_gap(-1), None);
        assert_eq!(auto_gap(1).unwrap().as_secs(), 300);
        assert_eq!(auto_gap(12).unwrap().as_secs(), 720);
        let mut s = State {
            last_started: Some(clock),
            ..Default::default()
        };
        assert!(!s.claim(false, clock + Duration::from_secs(5)));
        s.error = Some("quota_denied");
        assert!(!s.claim(true, clock + Duration::from_secs(900)));
        assert!(s.claim(false, clock + Duration::from_secs(900)));
    }

    #[test]
    fn cli_credits_preserve_last_good_for_same_identity_only() {
        let mut state = State {
            last: Some(Observation {
                generation: "first".into(),
                updated_at: 100,
                valid_for: 10_000,
                data: CreditSnapshot {
                    remaining: 123.75,
                    expiry_complete: true,
                    expirations: vec![(4000, 3.5), (DAY + 3000, 2.25)],
                },
            }),
            ..Default::default()
        };
        let current = state.view(Some("first"), 150);
        assert!(!current.stale);
        assert_eq!(current.next_expiry_at, Some(4000));
        assert_eq!(current.expiring_24h, Some(3.5));
        let mismatch = apply_login(current.clone(), Some(Hold::Mismatch));
        assert!(mismatch.login_unavailable && mismatch.remaining.is_none());
        let logged_out = apply_login(current.clone(), Some(Hold::SignedOut));
        assert!(logged_out.stale && logged_out.login_unavailable);
        assert_eq!(logged_out.remaining, current.remaining);
        let mut denied = current.clone();
        denied.error = Some("quota_denied");
        assert!(!apply_login(denied, None).login_unavailable);
        assert_eq!(state.view(Some("first"), 3000).expiring_24h, Some(5.75));
        let expired = state.view(Some("first"), 4000);
        assert!(expired.stale);
        assert_eq!(expired.next_expiry_at, Some(DAY + 3000));
        assert_eq!(expired.expiring_24h, Some(2.25));
        state.error = Some("timeout");
        let stale = state.view(Some("first"), 200);
        assert!(stale.stale);
        assert_eq!(stale.updated_at, Some(100));
        assert_eq!(stale.remaining, Some(123.75));
        state.last.as_mut().unwrap().data.expiry_complete = false;
        assert_eq!(state.view(Some("first"), 200).expiring_24h, None);
        let wire = serde_json::to_value(&stale).unwrap();
        assert_eq!(wire["expiring24h"], 3.5);
        assert!(wire.get("generation").is_none());
        assert_eq!(state.view(Some("second"), 200).remaining, None);
        assert_eq!(state.view(None, 200).updated_at, None);
    }

    #[tokio::test]
    #[ignore = "requires separate permission for one identity-checked, read-only Tencent billing request"]
    async fn cli_credits_live_one_account_only() -> Result<(), &'static str> {
        if std::env::var("COCKPIT_WB_CLI_BILLING").as_deref() != Ok("verify-one-personal-profile")
            || std::env::var("COCKPIT_WB_CLI_LIVE").as_deref() != Ok("1")
        {
            return Err("no approval");
        }
        let cli = super::super::binding()
            .map_err(|e| e.code)?
            .ok_or("expected exactly one profile")?;
        let status = manual(cli.member_id.clone())
            .await
            .map_err(|_| "manual refresh failed")?;
        if let Some(error) = status.credits.error {
            return Err(error);
        }
        let snapshot = credit_status(&cli.member_id, now()).ok_or("missing projected balance")?;
        if snapshot.stale
            || snapshot.refreshing
            || snapshot.remaining.is_none()
            || snapshot.updated_at != status.credits.updated_at
            || snapshot.remaining != status.credits.remaining
        {
            return Err("invalid or inconsistent projection");
        }
        let wire =
            serde_json::to_value(&snapshot).map_err(|_| "failed to serialize credit card")?;
        if wire["remaining"].as_f64() != snapshot.remaining
            || wire["expiring24h"].as_f64() != snapshot.expiring_24h
            || wire["nextExpiryAt"].as_i64() != snapshot.next_expiry_at
        {
            return Err("incorrect UI projection");
        }
        eprintln!(
            "CLI_BALANCE fresh=true remaining={:.2} expiring_24h={:?} deadline_ms={:?}",
            snapshot.remaining.unwrap(),
            snapshot.expiring_24h,
            snapshot.next_expiry_at
        );
        Ok(())
    }
}
