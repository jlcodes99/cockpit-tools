//! Per-profile billing observations. The scheduler only reads this cache:
//! starting a model turn must never wait for CLI startup or a billing request.
use super::{health::Hold, installation, Binding, Profile, PREFIX};
use crate::models::codex_local_access::{WorkbuddyCliCreditRow, WorkbuddyCliCredits};
use crate::modules::{
    automation::workbuddy_credits::CreditSnapshot, codex_local_access, config, workbuddy_account,
};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::Emitter;

const DAY: i64 = 86_400_000;
const MANUAL_GAP: Duration = Duration::from_secs(15);
const MIN_AUTO_MINUTES: i32 = 5;

#[derive(Default)]
pub(super) struct CreditState {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    last: Option<Observation>,
    error: Option<&'static str>,
    refreshing: bool,
    attempted: Option<Instant>,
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
            refreshing: self.refreshing,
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
        view.stale = self.error.is_some() || age < 0 || age >= last.valid_for;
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

    fn claim(&mut self, auto: Option<Duration>, instant: Instant) -> bool {
        if self.refreshing
            || auto.is_some() && self.error.is_some_and(auth_error)
            || self.attempted.is_some_and(|last| {
                instant.saturating_duration_since(last) < auto.unwrap_or(MANUAL_GAP)
            })
        {
            return false;
        }
        self.refreshing = true;
        self.attempted = Some(instant);
        true
    }
}

// Drop must release a reservation even if the request or application closes.
struct Refresh<'a> {
    credit: &'a CreditState,
    armed: bool,
}
impl Drop for Refresh<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let mut state = self.credit.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.refreshing {
            state.refreshing = false;
            state.error = Some("quota_unavailable");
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
    pub(super) fn view(&self, profile: &Profile, at: i64) -> WorkbuddyCliCredits {
        apply_login(self.observation(profile, at), profile.activity.current())
    }

    fn observation(&self, profile: &Profile, at: i64) -> WorkbuddyCliCredits {
        let observed = {
            let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.last.is_none() {
                return state.view(None, at);
            }
            state.last.as_ref().map(|s| s.generation.clone())
        };
        // Recheck against the identity index, not the desktop OAuth file.
        // A removed/replaced account must not see another account's credits.
        let generation = current_generation(profile);
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if generation.is_some()
            && generation != observed
            && state.last.as_ref().map(|s| &s.generation) == observed.as_ref()
        {
            state.last = None;
            state.error = Some("identity_unverified");
        }
        state.view(generation.as_deref(), at)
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
) -> Result<(String, CreditSnapshot), &'static str> {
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
    let data = super::super::workbuddy_delegate_runtime::cli_billing::query(cli, automatic).await?;
    if current_generation(profile).as_deref() != Some(generation.as_str()) {
        return Err("identity_mismatch");
    }
    Ok((generation, data))
}

async fn refresh(profile: &'static Profile, auto: Option<Duration>) -> WorkbuddyCliCreditRow {
    let state = &profile.credits;
    let claimed = state
        .state
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .claim(auto, Instant::now());
    if !claimed {
        return row(profile);
    }
    let mut guard = Refresh {
        credit: state,
        armed: true,
    };
    publish(&row(profile));
    let result = tokio::time::timeout(Duration::from_secs(80), fetch(profile, auto.is_some()))
        .await
        .unwrap_or(Err("timeout"));
    let minutes = config::get_user_config().workbuddy_auto_refresh_minutes;
    let valid_for =
        auto_gap(minutes).map_or(3_600_000, |v| (v.as_millis() as i64 * 2).max(1_800_000));
    {
        let mut s = state.state.lock().unwrap_or_else(|e| e.into_inner());
        match result {
            Ok((generation, data)) => {
                s.last = Some(Observation {
                    generation,
                    updated_at: now(),
                    valid_for,
                    data,
                });
                s.error = None;
            }
            Err("inactive") => {} // automatic refresh was disabled while the CLI was starting
            Err(error) => {
                if error == "identity_mismatch" {
                    s.last = None;
                }
                s.error = Some(error);
            }
        }
        s.refreshing = false;
        guard.armed = false;
    }
    drop(guard);
    let latest = row(profile);
    publish(&latest);
    latest
}

pub(crate) async fn manual(member: String) -> Result<WorkbuddyCliCreditRow, String> {
    let profile = installation()
        .and_then(Result::ok)
        .and_then(|s| s.profile(&member))
        .ok_or("WORKBUDDY_CLI_NOT_BOUND")?;
    Ok(refresh(profile, None).await)
}

/// Triggered by the existing WorkBuddy refresh cycle, not by API requests.
/// Do not wake paused or unshared profiles, or stack multiple batch jobs.
pub(crate) fn schedule() {
    if !cfg!(feature = "workbuddy-cli-preview") || cfg!(test) {
        return;
    }
    let Some(gap) = auto_gap(config::get_user_config().workbuddy_auto_refresh_minutes) else {
        return;
    };
    static BATCH: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let Ok(permit) = BATCH.try_acquire() else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        let _permit = permit;
        let Some(Ok(cli)) = installation() else {
            return;
        };
        for profile in &cli.config.profiles {
            let Ok(Ok(members)) =
                tokio::task::spawn_blocking(codex_local_access::configured_active_pool_member_ids)
                    .await
            else {
                return;
            };
            if !members.contains(&profile.member_id)
                || matches!(
                    profile.activity.current(),
                    Some(Hold::SignedOut | Hold::Mismatch | Hold::Unverified)
                )
                || profile
                    .credits
                    .state
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .error
                    .is_some_and(auth_error)
            {
                continue;
            }
            // Stop this sweep on a new authorization failure. The held
            // profile is skipped in later sweeps until manually repaired.
            if refresh(profile, Some(gap))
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
mod tests {
    use super::*;

    #[test]
    fn cli_credits_bounds_refresh_and_recovers_after_cancellation() {
        let clock = Instant::now();
        assert_eq!(auto_gap(0), None);
        assert_eq!(auto_gap(-1), None);
        assert_eq!(auto_gap(1).unwrap().as_secs(), 300);
        assert_eq!(auto_gap(12).unwrap().as_secs(), 720);
        let credit = CreditState::default();
        assert!(credit.state.lock().unwrap().claim(None, clock));
        let g = Refresh {
            credit: &credit,
            armed: true,
        };
        assert!(!credit
            .state
            .lock()
            .unwrap()
            .claim(None, clock + Duration::from_secs(40)));
        drop(g);
        let mut s = credit.state.lock().unwrap();
        assert!(!s.refreshing);
        assert_eq!(s.error, Some("quota_unavailable"));
        assert!(!s.claim(None, clock + Duration::from_secs(5)));
        s.error = Some("quota_denied");
        assert!(!s.claim(auto_gap(10), clock + Duration::from_secs(900)));
        assert!(s.claim(None, clock + Duration::from_secs(900)));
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
