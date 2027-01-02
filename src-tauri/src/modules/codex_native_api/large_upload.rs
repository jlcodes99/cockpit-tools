//! Machine-local FIFO admission at the decoded Responses threshold. Waiters
//! retain only their prefix and decoder, without buffering the rest on disk.
//! Separate preparation and ready-to-send FIFOs prevent a retry with an account
//! permit from waiting behind preparation that needs the same permit.
use super::{
    contract::{ExecutionPolicy, ServiceError},
    deadline::{self, Deadline},
    lifecycle::{stopping_error, StopSignal},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard, OnceLock},
    time::Duration,
};
use tokio::{sync::watch, time::Instant};

#[path = "large_upload_ingress.rs"]
mod ingress;
pub(super) use ingress::read;

const MIB: u64 = 1024 * 1024;
const MAX_PARALLEL: usize = 15;
// Previously shipped operating range, not a cap. A newly exposed lane
// above this range must demonstrate its first successful response.
const PREVIOUSLY_TESTED_WIDTH: usize = 6;
const MAX_WAITERS: usize = 48;
const MAX_PENDING_BYTES: u64 = 4096 * MIB;
// An uncommitted stream can retain the source, mapped wire body, bridge and
// history. Use one quarter of the queue budget as a soft decoded watermark.
// Existing readers may cross it. Never stop a sender or retry behind it.
const PRE_OUTPUT_WATERMARK: u64 = MAX_PENDING_BYTES / 4;
// Amounts below are per-listener scheduling signals, not account policy,
// timeouts or retry permissions. Changes affect new reservations only.
const SLOW_PREPARATION: Duration = Duration::from_secs(3);
const RATE_CLUSTER: Duration = Duration::from_secs(10);
const PRESSURE_HOLD: Duration = Duration::from_secs(60);
const COLD_BODY_ESTIMATE: u64 = 128 * MIB;
const STEADY_SUCCESSES: usize = 3;
const PROBE_COOLDOWN: Duration = Duration::from_secs(600);
const NAME: &str = "codex_large_upload_queue_v1.json";
const INVALID: &str = "large_upload_settings_invalid";
const UNAVAILABLE: &str = "large_upload_settings_unavailable";
const CHANGED: &str = "large_upload_settings_changed";

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Settings {
    enabled: bool,
    threshold_mib: u32,
    max_parallel: usize,
    wait_seconds: u64,
    recovery_seconds: u64,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold_mib: 20,
            max_parallel: 3,
            wait_seconds: 300,
            recovery_seconds: 60,
        }
    }
}
impl Settings {
    fn validate(self) -> Result<Self, String> {
        if !(8..=128).contains(&self.threshold_mib)
            || !(1..=MAX_PARALLEL).contains(&self.max_parallel)
            || !(30..=900).contains(&self.wait_seconds)
            || !(30..=120).contains(&self.recovery_seconds)
        {
            return Err(INVALID.into());
        }
        Ok(self)
    }

    fn read(path: &std::path::Path) -> Result<Option<Vec<u8>>, String> {
        match std::fs::read(path) {
            Ok(raw) => Ok(Some(raw)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(UNAVAILABLE.into()),
        }
    }

    fn decode(raw: Option<&[u8]>) -> Result<Self, String> {
        let Some(raw) = raw else {
            return Ok(Self::default());
        };
        serde_json::from_slice::<Self>(raw)
            .map_err(|_| INVALID.to_owned())?
            .validate()
    }

    fn load(path: &std::path::Path) -> Result<Self, String> {
        Self::decode(Self::read(path)?.as_deref())
    }
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Status {
    settings: Option<Settings>,
    active: usize,
    preparing: usize,
    waiting: usize,
    waiting_bytes: u64,
    waiting_limit_bytes: u64,
    waiting_limit: usize,
    pre_output_bytes: u64,
    pre_output_watermark: u64,
    rejected: u64,
    limit: usize,
    admitted: u64,
    timed_out: u64,
}

struct State {
    settings: Option<Settings>,
    pending: VecDeque<u64>,
    ready: VecDeque<u64>,
    preparing: usize,
    bytes: u64,
    pre_output: u64,
    reading: usize,
    body_estimate: u64,
    last_slow_prepare: Option<Instant>,
    preparation_hold: Option<Instant>,
    last_rate_limit: Option<Instant>,
    rate_run: u8,
    rejected_widths: [Option<(Instant, u8)>; MAX_PARALLEL + 1],
    pressure_strikes: u32,
    last_fast_header: Option<Instant>,
    pressure_ceiling: Option<(usize, Instant)>,
    next: u64,
    active: usize,
    limit: usize,
    good: usize,
    steady: usize,
    probe: bool,
    test_next_width: bool,
    testing_width: bool,
    probe_after: Option<Instant>,
    admitted: u64,
    rejected: u64,
    timed_out: u64,
    generation: u64,
}

pub(super) struct Queue {
    state: Mutex<State>,
    wake: watch::Sender<()>,
    #[cfg(test)]
    pub(super) measured_preparation: Mutex<Vec<u64>>,
}
impl Queue {
    #[cfg(test)]
    pub(super) async fn warm_width_for_test(self: &Arc<Self>, cap: usize) {
        self.set_cap_for_test(cap);
        let (_tx, rx) = watch::channel(false);
        let held = adaptive_limit_tests::warm(self, StopSignal(rx), cap).await;
        drop(held);
        assert_eq!(self.status().active, 0);
    }

    #[cfg(test)]
    pub(super) fn set_cap_for_test(&self, cap: usize) {
        self.configure(
            Settings {
                enabled: true,
                max_parallel: cap,
                ..Settings::default()
            }
            .validate()
            .unwrap(),
        );
    }

    #[cfg(test)]
    pub(super) fn enable_for_test(&self) {
        self.configure(Settings {
            enabled: true,
            ..Settings::default()
        });
    }

    #[cfg(test)]
    pub(super) fn minimum_wait_for_test(&self) {
        self.configure(Settings {
            enabled: true,
            wait_seconds: 30,
            ..Settings::default()
        });
    }

    #[cfg(test)]
    pub(super) async fn reserve_test_retry(self: &Arc<Self>, bytes: u64) -> Lease {
        let (_tx, rx) = watch::channel(false);
        self.reserve(bytes, StopSignal(rx), Stage::Retry, Duration::from_secs(30))
            .await
            .unwrap()
    }

    #[cfg(test)]
    pub(super) fn waiting_bytes(&self) -> u64 {
        self.lock().bytes
    }

    #[cfg(test)]
    pub(super) fn pre_output_bytes(&self) -> u64 {
        self.lock().pre_output
    }

    #[cfg(test)]
    pub(super) fn counters(&self) -> (usize, usize, u64) {
        let s = self.lock();
        // Tests also check that invalid bodies leave no preparation reservations.
        (
            s.preparing + s.active,
            s.pending.len() + s.ready.len(),
            s.admitted,
        )
    }

    fn new(settings: impl Into<Option<Settings>>) -> Arc<Self> {
        let settings = settings.into();
        Arc::new(Self {
            state: Mutex::new(State {
                settings,
                pending: VecDeque::new(),
                ready: VecDeque::new(),
                preparing: 0,
                bytes: 0,
                pre_output: 0,
                reading: 0,
                body_estimate: COLD_BODY_ESTIMATE,
                last_slow_prepare: None,
                preparation_hold: None,
                last_rate_limit: None,
                rate_run: 0,
                rejected_widths: [None; MAX_PARALLEL + 1],
                pressure_strikes: 0,
                last_fast_header: None,
                pressure_ceiling: None,
                next: 0,
                active: 0,
                limit: settings.map_or(1, |s| s.max_parallel.min(2)),
                good: 0,
                steady: 0,
                probe: false,
                test_next_width: false,
                testing_width: false,
                probe_after: None,
                admitted: 0,
                rejected: 0,
                timed_out: 0,
                generation: 0,
            }),
            wake: watch::channel(()).0,
            #[cfg(test)]
            measured_preparation: Mutex::new(Vec::new()),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn status(&self) -> Status {
        let s = self.lock();
        Status {
            settings: s.settings,
            active: s.active,
            preparing: s.preparing,
            waiting: s.pending.len() + s.ready.len(),
            waiting_bytes: s.bytes,
            waiting_limit_bytes: MAX_PENDING_BYTES,
            waiting_limit: MAX_WAITERS,
            pre_output_bytes: s.pre_output,
            pre_output_watermark: PRE_OUTPUT_WATERMARK,
            rejected: s.rejected,
            limit: s.limit,
            admitted: s.admitted,
            timed_out: s.timed_out,
        }
    }

    fn configure(&self, settings: Settings) {
        let mut s = self.lock();
        if s.settings == Some(settings) {
            return;
        }
        if let Some(old) = s.settings {
            if old.enabled == settings.enabled && s.limit <= settings.max_parallel {
                // Non-restrictive edits must not bypass a trial, erase recent
                // pressure, or invalidate feedback from the current wave.
                s.settings = Some(settings);
                drop(s);
                self.wake.send_replace(());
                return;
            }
        } else {
            s.limit = settings.max_parallel.min(2);
        }
        s.settings = Some(settings);
        s.generation = s.generation.wrapping_add(1);
        s.good = 0;
        s.steady = 0;
        s.probe = false;
        s.test_next_width = false;
        s.testing_width = false;
        s.rejected_widths.fill(None);
        s.rate_run = 0;
        s.limit = s.limit.min(settings.max_parallel).max(1);
        if !settings.enabled {
            s.limit = s.limit.min(2);
        }
        drop(s);
        self.wake.send_replace(());
    }

    fn enabled_settings(&self) -> Option<Settings> {
        // Missing file loads Some(defaults). None only exists before a
        // successful load; avoid silently bypassing admission on bad input.
        Some(self.lock().settings.unwrap_or(Settings {
            enabled: true,
            max_parallel: 1,
            ..Settings::default()
        }))
        .filter(|s| s.enabled)
    }

    #[cfg(test)]
    async fn admit(
        self: &Arc<Self>,
        bytes: u64,
        stop: StopSignal,
    ) -> Result<Option<Lease>, ServiceError> {
        let Some(settings) = self.enabled_settings().filter(|s| bytes >= s.threshold()) else {
            return Ok(None);
        };
        self.reserve(bytes, stop, Stage::Prepare, settings.wait())
            .await
            .map(Some)
    }

    async fn reserve(
        self: &Arc<Self>,
        bytes: u64,
        mut stop: StopSignal,
        stage: Stage,
        wait: Duration,
    ) -> Result<Lease, ServiceError> {
        if stop.stopped() {
            return Err(stopping_error());
        }
        let mut changes = self.wake.subscribe();
        let deadline = Instant::now() + wait;
        let ticket = {
            let mut s = self.lock();
            if s.can_grant(stage) && s.line(stage).is_empty() {
                return Ok(self.grant(&mut s, stage, wait));
            }
            if s.pending.len() + s.ready.len() >= MAX_WAITERS
                || bytes > MAX_PENDING_BYTES.saturating_sub(s.bytes)
            {
                s.rejected = s.rejected.saturating_add(1);
                return Err(stage.rejection(false));
            }
            let id = s.next;
            s.next = s.next.wrapping_add(1);
            s.line(stage).push_back(id);
            s.bytes += bytes;
            Ticket {
                queue: self.clone(),
                id,
                bytes,
                stage,
            }
        };
        loop {
            if stop.stopped() {
                return Err(stopping_error());
            }
            if Instant::now() >= deadline {
                self.lock().timed_out += 1;
                return Err(stage.rejection(true));
            }
            let next_check = {
                let mut s = self.lock();
                // Capture the time before can_grant so expiry during this
                // check cannot strand a preparer until an unrelated event.
                let checked_at = Instant::now();
                if s.can_grant(stage) && s.line(stage).front() == Some(&ticket.id) {
                    s.line(stage).pop_front();
                    s.bytes -= bytes;
                    let lease = self.grant(
                        &mut s,
                        stage,
                        deadline.saturating_duration_since(Instant::now()),
                    );
                    drop(s);
                    self.wake.send_replace(());
                    return Ok(lease);
                }
                s.preparation_hold
                    .filter(|until| stage == Stage::Prepare && *until > checked_at)
                    .map_or(deadline, |until| until.min(deadline))
            };
            tokio::select! {
                biased;
                _ = stop.wait() => return Err(stopping_error()),
                _ = tokio::time::sleep_until(next_check) => {},
                changed = changes.changed() => if changed.is_err() { return Err(stopping_error()); },
            }
        }
    }

    fn grant(self: &Arc<Self>, s: &mut State, stage: Stage, remaining: Duration) -> Lease {
        if stage == Stage::Prepare {
            s.preparing += 1;
            s.reading += 1;
        } else {
            s.active += 1;
        }
        if stage != Stage::FirstSend {
            s.admitted += 1;
        }
        let trial = stage != Stage::Prepare && s.test_next_width && s.active == s.limit;
        if trial {
            s.testing_width = true;
        }
        Lease {
            queue: self.clone(),
            trial,
            started: Instant::now(),
            generation: s.generation,
            stage,
            remaining,
            feedback: Feedback::Neutral,
            unread: stage == Stage::Prepare,
            prepared_for_wire: false,
            width: s.active,
        }
    }
}

impl Settings {
    fn threshold(self) -> u64 {
        u64::from(self.threshold_mib) * MIB
    }

    fn wait(self) -> Duration {
        Duration::from_secs(self.wait_seconds)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Prepare,
    FirstSend,
    Retry,
}

impl State {
    fn hold_width(&mut self, width: usize, now: Instant, sustained: bool) {
        // One failed probe does not mark a resource permanently unavailable.
        // Back off repeated failures at the same operating point. Absent any
        // further signal, expiry permits normal demand-driven probes again.
        self.pressure_strikes = match self.pressure_ceiling {
            Some((prev, until)) if prev == width && now <= until + PROBE_COOLDOWN => {
                (self.pressure_strikes + 1).min(3)
            }
            _ => 0,
        };
        let base = if sustained {
            PROBE_COOLDOWN
        } else {
            PRESSURE_HOLD
        };
        let delay = (base * (1 << self.pressure_strikes)).min(Duration::from_secs(3600));
        self.pressure_ceiling = Some((width, now + delay));
    }

    fn line(&mut self, stage: Stage) -> &mut VecDeque<u64> {
        if stage == Stage::Prepare {
            &mut self.pending
        } else {
            &mut self.ready
        }
    }

    fn can_grant(&self, stage: Stage) -> bool {
        // Until the first request at a newly added width gets its headers,
        // continue using the previous width. Never revoke an existing grant.
        let live = self
            .limit
            .saturating_sub(usize::from(self.testing_width))
            .max(1);
        if stage == Stage::Prepare {
            // Do not charge a retry twice or block a prepared sender on itself.
            // Count only readers whose actual decoded body is not yet charged.
            // This is a soft prefix-based estimate, never an input size limit.
            let estimate = self.body_estimate.max(COLD_BODY_ESTIMATE);
            let projected = self
                .pre_output
                .saturating_add((self.reading as u64 + 1).saturating_mul(estimate));
            let room =
                projected <= PRE_OUTPUT_WATERMARK || (self.pre_output == 0 && self.reading == 0);
            let preparation_ok = self.preparing == 0
                || self
                    .preparation_hold
                    .is_none_or(|until| Instant::now() >= until);
            self.ready.is_empty() && room && preparation_ok && self.preparing + self.active < live
        } else {
            // A prepared sender has obtained its account. Only actual sends
            // can block it, never a request still waiting for an account.
            self.active < live
        }
    }
}

impl Stage {
    fn rejection(self, timeout: bool) -> ServiceError {
        if self == Self::Retry {
            // An earlier attempt might already have been executed. Neither
            // claim it was unsent nor grant any new permission to replay it.
            return ServiceError::new(503, "large_upload_retry_busy",
                "No local upload slot for a retry. A previous attempt may have reached the upstream.");
        }
        if timeout {
            busy(
                "large_upload_queue_timeout",
                "Timed out waiting in the local large upload queue. Request was not sent upstream.",
            )
        } else {
            busy(
                "large_upload_queue_full",
                "Large upload queue full. Request was not sent upstream.",
            )
        }
    }
}

/// Kept only on eligible native HTTP requests. Reading the policy once here
/// lets even the first queue wait respect a shorter total request deadline.
pub(super) struct Upload {
    bytes: u64,
    retained_by: Option<Arc<Queue>>,
    // One waiting budget per logical request, including safe internal retries.
    // Uploading, model time and backoff remain subject to the total deadline.
    remaining_wait: Duration,
    policy: Option<ExecutionPolicy>,
    preparation: Option<Lease>,
}

impl Upload {
    async fn begin(
        state: &super::server::AppState,
        tracker: &mut super::lifecycle::RequestTracker,
        settings: Settings,
        retained_bytes: u64,
    ) -> Result<Deadline, ServiceError> {
        let policy = super::retry::execution_policy(state).await?;
        let total = tracker.deadline(policy.total_timeout);
        if let Some(d) = &mut tracker.delivery {
            let now = state.large_uploads.status();
            d.admission(
                retained_bytes,
                settings.threshold_mib,
                settings.max_parallel,
                now.limit,
                now.waiting,
            );
        }
        let lease = Self::prepare(
            &state.large_uploads,
            retained_bytes,
            settings,
            state.stop.clone(),
            total,
        )
        .await?;
        if let Some(d) = &mut tracker.delivery {
            d.enter(super::delivery::Stage::Reading);
        }
        #[cfg(test)]
        state
            .large_uploads
            .measured_preparation
            .lock()
            .unwrap()
            .push(settings.wait().saturating_sub(lease.remaining).as_millis() as u64);
        tracker
            .network_recovery
            .set_large_window(Duration::from_secs(settings.recovery_seconds));
        tracker.large_upload = Some(Box::new(Self {
            bytes: retained_bytes,
            retained_by: None,
            remaining_wait: lease.remaining,
            policy: Some(policy),
            preparation: Some(lease),
        }));
        Ok(total)
    }

    async fn prepare(
        queue: &Arc<Queue>,
        bytes: u64,
        settings: Settings,
        stop: StopSignal,
        total: Deadline,
    ) -> Result<Lease, ServiceError> {
        let timeout = admission_deadline;
        if Instant::now() >= total {
            return Err(timeout());
        }
        let admission = queue.reserve(bytes, stop, Stage::Prepare, settings.wait());
        let lease = deadline::timeout_at(total, admission)
            .await
            .map_err(|_| timeout())??;
        if Instant::now() >= total {
            return Err(timeout());
        }
        Ok(lease)
    }

    pub(super) fn take_policy(&mut self) -> Option<ExecutionPolicy> {
        self.policy.take()
    }

    // Charge once per request, not once per attempt. The preparation lease
    // already covers the reader. Returning a wire slot at headers must not
    // hide the retained bodies of slow, metadata-only responses.
    fn received(&mut self, queue: &Arc<Queue>, bytes: u64) {
        debug_assert!(self.retained_by.is_none());
        self.bytes = bytes;
        self.retained_by = Some(queue.clone());
        let mut s = queue.lock();
        if let Some(lease) = self.preparation.as_mut() {
            debug_assert!(Arc::ptr_eq(queue, &lease.queue));
            if std::mem::take(&mut lease.unread) {
                s.reading -= 1;
            }
        }
        // Follow upward changes immediately. Decay slowly after smaller bodies.
        s.body_estimate = bytes
            .min(PRE_OUTPUT_WATERMARK)
            .max(s.body_estimate.saturating_sub(s.body_estimate / 8));
        s.pre_output += bytes;
        drop(s);
        queue.wake.send_replace(());
    }

    pub(super) fn release_input(&mut self) {
        if let Some(q) = self.retained_by.take() {
            q.lock().pre_output -= self.bytes;
            q.wake.send_replace(());
        }
    }

    // Convert the original preparation reservation into a wire slot. A retry
    // joins only the ready FIFO. Both paths respect the same live wire limit.
    pub(super) async fn reserve_send(
        &mut self,
        queue: &Arc<Queue>,
        stop: StopSignal,
        total: Deadline,
    ) -> Result<(Lease, Duration), ServiceError> {
        let (stage, wait) = match &self.preparation {
            Some(lease) => (Stage::FirstSend, lease.remaining),
            None => (Stage::Retry, self.remaining_wait),
        };
        let timeout = || match stage {
            Stage::FirstSend => admission_deadline(),
            _ => super::retry::total_timeout(),
        };
        if Instant::now() >= total {
            return Err(timeout());
        }
        let slot = queue.reserve(self.bytes, stop, stage, wait);
        let lease = deadline::timeout_at(total, slot)
            .await
            .map_err(|_| timeout())??;
        if Instant::now() >= total {
            return Err(timeout());
        }
        let waited = wait.saturating_sub(lease.remaining);
        self.remaining_wait = lease.remaining;
        // Keep preparation until the post-wait quota check passes. An unsent
        // local skip must retain its first-send status and remaining budget.
        if let Some(preparation) = &mut self.preparation {
            preparation.remaining = lease.remaining;
        }
        Ok((lease, waited))
    }

    pub(super) fn start_send(&mut self) {
        if let Some(mut lease) = self.preparation.take() {
            lease.prepared_for_wire = true;
        }
    }
}

impl Drop for Upload {
    fn drop(&mut self) {
        self.release_input();
    }
}

// Preserve the total deadline's 504 and identify the local, unsent wait.
// Retry slots after a real dispatch cannot make that guarantee.
fn admission_deadline() -> ServiceError {
    ServiceError::new(
        504,
        "large_upload_queue_timeout",
        "Request deadline reached in the local upload queue before dispatch.",
    )
    .with_upstream_not_sent(true)
}

fn busy(code: &'static str, msg: &'static str) -> ServiceError {
    ServiceError::new(429, code, msg)
        .with_upstream_not_sent(true)
        .with_retry_after(Some(Duration::from_secs(10)))
}

// If the downstream disconnects, dropping the waiter unblocks the next ticket
// without spawning a detached task or replaying a request in the background.
struct Ticket {
    queue: Arc<Queue>,
    id: u64,
    bytes: u64,
    stage: Stage,
}
impl Drop for Ticket {
    fn drop(&mut self) {
        let mut s = self.queue.lock();
        let line = s.line(self.stage);
        if let Some(index) = line.iter().position(|id| *id == self.id) {
            line.remove(index);
            s.bytes -= self.bytes;
            drop(s);
            self.queue.wake.send_replace(());
        }
    }
}

enum Feedback {
    Neutral,
    Healthy,
    Steady,
    Rejected,
    RateLimited,
    Congested,
}
pub(super) struct Lease {
    queue: Arc<Queue>,
    started: Instant,
    generation: u64,
    stage: Stage,
    remaining: Duration,
    feedback: Feedback,
    unread: bool,
    prepared_for_wire: bool,
    trial: bool,
    width: usize,
}
impl Lease {
    // HTTP status is evidence for adjusting future local admission only.
    // Routing, Retry-After and replay eligibility remain with the caller.
    pub(super) fn finish_http(mut self, status: u16) {
        if status == 429 {
            self.feedback = Feedback::RateLimited;
        } else {
            self.finish((200..300).contains(&status), false);
        }
    }

    pub(super) fn finish(mut self, success: bool, transport_failed: bool) {
        let elapsed = self.started.elapsed();
        self.feedback = if transport_failed || (success && elapsed >= Duration::from_secs(90)) {
            Feedback::Congested
        } else if success && elapsed <= Duration::from_secs(30) {
            Feedback::Healthy
        } else if success {
            Feedback::Steady
        } else {
            Feedback::Rejected
        };
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        let mut s = self.queue.lock();
        let now = Instant::now();
        if self.stage == Stage::Prepare {
            s.preparing -= 1;
            if self.unread {
                s.reading -= 1;
            }
        } else {
            s.active -= 1;
        }
        if self.generation == s.generation {
            if self.prepared_for_wire && self.started.elapsed() >= SLOW_PREPARATION {
                // A burst of long pre-send waits can be a congested shared
                // account pool. Limit new preparations, never its holders.
                if s.last_slow_prepare
                    .is_some_and(|t| now.duration_since(t) < PRESSURE_HOLD)
                {
                    s.preparation_hold = Some(now + PRESSURE_HOLD);
                }
                s.last_slow_prepare = Some(now);
            }
            if self.trial {
                s.testing_width = false;
                if matches!(self.feedback, Feedback::Healthy | Feedback::Steady) {
                    s.test_next_width = false;
                }
            }
            let growth_ok = !s.test_next_width
                && s.pressure_ceiling
                    .is_none_or(|(width, until)| now >= until || s.limit < width)
                && s.preparation_hold.is_none_or(|until| now >= until)
                && s.pre_output < PRE_OUTPUT_WATERMARK;
            if matches!(
                self.feedback,
                Feedback::Healthy | Feedback::Steady | Feedback::Congested
            ) {
                s.rate_run = 0;
                if self.width <= MAX_PARALLEL {
                    s.rejected_widths[..=self.width].fill(None);
                }
            }
            match self.feedback {
                Feedback::Congested => {
                    if s.probe {
                        s.probe_after = Some(Instant::now() + PROBE_COOLDOWN);
                        s.probe = false;
                    }
                    // Successful but very slow trial while the preceding width
                    // was healthy: retire just the unproven lane. Retain the
                    // normal multiplicative backoff on general congestion.
                    if self.trial
                        && self.started.elapsed() >= Duration::from_secs(90)
                        && s.last_fast_header
                            .is_some_and(|last| now.duration_since(last) < PRESSURE_HOLD)
                    {
                        s.limit = s.limit.saturating_sub(1).max(1);
                        let cap = s.limit;
                        s.hold_width(cap, now, true);
                    } else {
                        s.limit = (s.limit / 2).max(1);
                    }
                    s.test_next_width = false;
                    s.testing_width = false;
                    s.good = 0;
                    s.steady = 0;
                    // Simultaneous failures from an old batch count only once.
                    s.generation = s.generation.wrapping_add(1);
                }
                Feedback::Healthy => {
                    s.last_fast_header = Some(now);
                    s.steady = 0;
                    if growth_ok {
                        s.good = (s.good + 1).min(4);
                    }
                    if growth_ok && s.good >= 4 {
                        if let Some(settings) = s.settings.filter(|v| v.max_parallel > s.limit) {
                            s.limit = (s.limit + 1).min(settings.max_parallel);
                            s.test_next_width = s.limit > PREVIOUSLY_TESTED_WIDTH;
                        }
                        s.probe = false;
                        s.good = 0;
                    }
                }
                Feedback::Steady => {
                    let demand =
                        !s.pending.is_empty() && s.ready.is_empty() && s.active + 1 >= s.limit;
                    let allowed = s
                        .settings
                        .is_some_and(|v| v.enabled && v.max_parallel > s.limit);
                    let stable = s.limit == 1
                        || s.last_fast_header
                            .is_none_or(|t| now.duration_since(t) >= PROBE_COOLDOWN);
                    if demand
                        && stable
                        && allowed
                        && growth_ok
                        && s.pre_output < PRE_OUTPUT_WATERMARK / 2
                        && s.probe_after.is_none_or(|at| now >= at)
                    {
                        // Beyond the first recovery step require two full
                        // saturated waves of successful responses per probe.
                        s.steady += 1;
                        if s.steady >= STEADY_SUCCESSES.max(s.limit * 2) {
                            s.limit += 1;
                            s.probe = true;
                            s.test_next_width = s.limit > PREVIOUSLY_TESTED_WIDTH;
                            s.good = 0;
                            s.steady = 0;
                        }
                    } else {
                        s.steady = 0;
                    }
                }
                Feedback::RateLimited => {
                    // Never infer shared congestion from an isolated quota error.
                    // A run of three refusals without intervening success under
                    // load backs off one step. Retry policy is entirely separate.
                    let recent = s
                        .last_rate_limit
                        .is_some_and(|t| now.duration_since(t) <= RATE_CLUSTER);
                    s.rate_run = if recent {
                        s.rate_run.saturating_add(1)
                    } else {
                        1
                    };
                    s.last_rate_limit = Some(now);
                    s.steady = 0;
                    let width = self.width.min(MAX_PARALLEL);
                    let count = match s.rejected_widths[width] {
                        Some((t, hits)) if now.duration_since(t) <= PRESSURE_HOLD => {
                            hits.saturating_add(1)
                        }
                        _ => 1,
                    };
                    s.rejected_widths[width] = Some((now, count));
                    let sustained = s.probe || (width > 1 && count >= 3);
                    // A new lane has not proven itself. Its first 429 is
                    // sufficient to retire just that lane, without replay.
                    if s.rate_run >= 3 || sustained || self.trial {
                        let next = if sustained {
                            width.min(s.limit)
                        } else {
                            s.limit
                        };
                        s.limit = next.saturating_sub(1).max(1);
                        let cap = s.limit;
                        let slow_probe =
                            s.probe || (!self.trial && s.rate_run >= 3 && s.pressure_strikes > 0);
                        s.hold_width(cap, now, slow_probe);
                        s.test_next_width = false;
                        s.testing_width = false;
                        s.rejected_widths.fill(None);
                        s.generation = s.generation.wrapping_add(1);
                        s.rate_run = 0;
                        s.good = 0;
                        s.probe = false;
                    }
                }
                Feedback::Rejected => {
                    s.steady = 0;
                    if s.probe {
                        s.limit = s.limit.saturating_sub(1).max(1);
                        s.good = 0;
                        s.probe = false;
                        s.test_next_width = false;
                        s.testing_width = false;
                        s.probe_after = Some(Instant::now() + PROBE_COOLDOWN);
                        s.generation = s.generation.wrapping_add(1);
                    }
                }
                Feedback::Neutral if self.stage != Stage::Prepare => s.steady = 0,
                Feedback::Neutral => {}
            }
        }
        drop(s);
        self.queue.wake.send_replace(());
    }
}

fn shared() -> &'static Arc<Queue> {
    static QUEUE: OnceLock<Arc<Queue>> = OnceLock::new();
    // No on-disk settings means first use. A malformed existing file is
    // different: retain backpressure while reporting the validation error.
    QUEUE.get_or_init(|| Queue::new(None))
}

#[derive(Clone, Copy)]
struct Update {
    settings: Settings,
    expected: Option<Settings>,
    repair_invalid: bool,
}

// All callers run inside the same async I/O gate. The file helper additionally
// checks the snapshot under its per-path lock before replacing any bytes.
fn apply_settings(
    queue: &Queue,
    path: &std::path::Path,
    update: Option<Update>,
) -> Result<Status, String> {
    use crate::modules::atomic_write;
    use sha2::{Digest, Sha256};

    let Some(edit) = update else {
        let settings = Settings::load(path)?;
        queue.configure(settings);
        return Ok(queue.status());
    };
    let next = edit.settings.validate()?;
    let snapshot = Settings::read(path)?;
    let original = Settings::decode(snapshot.as_deref());
    match original {
        Ok(previous) => {
            if edit.repair_invalid || edit.expected.is_some_and(|expected| expected != previous) {
                // A newer valid file wins. Return a conflict, never publish
                // the stale draft as current or retry its write automatically.
                queue.configure(previous);
                return Err(CHANGED.into());
            }
        }
        Err(_) if edit.repair_invalid && edit.expected.is_none() => {}
        Err(_) => return Err(INVALID.into()),
    }
    let text = serde_json::to_string_pretty(&next).map_err(|_| INVALID.to_owned())?;
    let replaced = match snapshot {
        Some(raw) => {
            let hash = Sha256::digest(&raw).into();
            atomic_write::write_string_atomic_if_hash_matches(path, hash, || Ok(text))
        }
        None => atomic_write::write_secret_string_atomic_if_absent(path, &text),
    }
    .map_err(|_| UNAVAILABLE.to_owned())?;
    if !replaced {
        if let Ok(previous) = Settings::load(path) {
            queue.configure(previous);
        }
        return Err(CHANGED.into());
    }
    queue.configure(next);
    Ok(queue.status())
}

async fn settings_io_at(
    queue: &Arc<Queue>,
    gate: &'static tokio::sync::Mutex<()>,
    update: Option<Update>,
    path: impl FnOnce() -> Result<std::path::PathBuf, String> + Send + 'static,
) -> Result<Status, String> {
    let queue = queue.clone();
    let operation = async move {
        let guard = gate.lock().await;
        if update.is_none() && queue.lock().settings.is_some() {
            return Ok(queue.status());
        }
        tokio::task::spawn_blocking(move || {
            // A late write keeps the gate. A status poll cannot overtake it.
            let _guard = guard;
            let path = path().map_err(|_| UNAVAILABLE.to_owned())?;
            apply_settings(&queue, &path, update)
        })
        .await
        .map_err(|_| UNAVAILABLE.to_owned())?
    };
    tokio::time::timeout(Duration::from_secs(3), operation)
        .await
        .map_err(|_| "large_upload_settings_timeout".to_string())?
}

async fn settings_io(update: Option<Update>) -> Result<Status, String> {
    static IO: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    settings_io_at(shared(), &IO, update, || {
        Ok(crate::modules::account::get_data_dir()?.join(NAME))
    })
    .await
}

pub(super) async fn for_listener() -> Arc<Queue> {
    #[cfg(test)]
    {
        Queue::new(Settings::default())
    }
    #[cfg(not(test))]
    {
        if let Err(err) = codex_large_upload_status().await {
            tracing::warn!(target: "codex_api", "Large upload settings unavailable; retaining guarded admission: {err}");
        }
        shared().clone()
    }
}

#[tauri::command]
pub(crate) async fn codex_large_upload_status() -> Result<Status, String> {
    settings_io(None).await
}

#[tauri::command]
pub(crate) async fn codex_large_upload_update(
    settings: Settings,
    expected_settings: Option<Settings>,
    repair_invalid: Option<bool>,
) -> Result<Status, String> {
    settings_io(Some(Update {
        settings,
        expected: expected_settings,
        repair_invalid: repair_invalid.unwrap_or(false),
    }))
    .await
}

#[cfg(test)]
#[path = "adaptive_limit_tests.rs"]
mod adaptive_limit_tests;

#[cfg(test)]
#[path = "large_upload_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "large_upload_recovery_tests.rs"]
mod recovery_tests;

#[cfg(test)]
#[path = "admission_ab_tests.rs"]
mod admission_ab_tests;

#[cfg(test)]
#[path = "admission_safety_tests.rs"]
mod admission_safety_tests;
