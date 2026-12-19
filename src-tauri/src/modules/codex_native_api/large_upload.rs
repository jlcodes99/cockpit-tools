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
const MAX_WAITERS: usize = 48;
const MAX_PENDING_BYTES: u64 = 4096 * MIB;
// An uncommitted stream can retain the source, mapped wire body, bridge and
// history. Use one quarter of the queue budget as a soft decoded watermark.
// Existing readers may cross it. Never stop a sender or retry behind it.
const PRE_OUTPUT_WATERMARK: u64 = MAX_PENDING_BYTES / 4;
const NAME: &str = "codex_large_upload_queue_v1.json";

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
            enabled: true,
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
            || !(1..=6).contains(&self.max_parallel)
            || !(30..=900).contains(&self.wait_seconds)
            || !(30..=120).contains(&self.recovery_seconds)
        {
            return Err("Large upload settings out of range".into());
        }
        Ok(self)
    }

    fn load() -> Self {
        let loaded = crate::modules::account::get_data_dir()
            .ok()
            .and_then(|dir| std::fs::read(dir.join(NAME)).ok())
            .and_then(|raw| serde_json::from_slice::<Self>(&raw).ok())
            .and_then(|v| v.validate().ok());
        loaded.unwrap_or_default()
    }
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Status {
    settings: Settings,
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
    settings: Settings,
    pending: VecDeque<u64>,
    ready: VecDeque<u64>,
    preparing: usize,
    bytes: u64,
    pre_output: u64,
    next: u64,
    active: usize,
    limit: usize,
    good: usize,
    admitted: u64,
    rejected: u64,
    timed_out: u64,
    generation: u64,
}

pub(super) struct Queue {
    state: Mutex<State>,
    wake: watch::Sender<()>,
}
impl Queue {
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

    fn new(settings: Settings) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                settings,
                pending: VecDeque::new(),
                ready: VecDeque::new(),
                preparing: 0,
                bytes: 0,
                pre_output: 0,
                next: 0,
                active: 0,
                limit: settings.max_parallel.min(2),
                good: 0,
                admitted: 0,
                rejected: 0,
                timed_out: 0,
                generation: 0,
            }),
            wake: watch::channel(()).0,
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
        s.settings = settings;
        s.generation = s.generation.wrapping_add(1);
        s.good = 0;
        s.limit = s.limit.min(settings.max_parallel).max(1);
        drop(s);
        self.wake.send_replace(());
    }

    fn enabled_settings(&self) -> Option<Settings> {
        let settings = self.lock().settings;
        settings.enabled.then_some(settings)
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
            {
                let mut s = self.lock();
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
            }
            tokio::select! {
                biased;
                _ = stop.wait() => return Err(stopping_error()),
                _ = tokio::time::sleep_until(deadline) => {},
                changed = changes.changed() => if changed.is_err() { return Err(stopping_error()); },
            }
        }
    }

    fn grant(self: &Arc<Self>, s: &mut State, stage: Stage, remaining: Duration) -> Lease {
        if stage == Stage::Prepare {
            s.preparing += 1;
        } else {
            s.active += 1;
        }
        if stage != Stage::FirstSend {
            s.admitted += 1;
        }
        Lease {
            queue: self.clone(),
            started: Instant::now(),
            generation: s.generation,
            stage,
            remaining,
            feedback: Feedback::Neutral,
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
    fn line(&mut self, stage: Stage) -> &mut VecDeque<u64> {
        if stage == Stage::Prepare {
            &mut self.pending
        } else {
            &mut self.ready
        }
    }

    fn can_grant(&self, stage: Stage) -> bool {
        if stage == Stage::Prepare {
            self.ready.is_empty()
                && self.pre_output < PRE_OUTPUT_WATERMARK
                && self.preparing + self.active < self.limit
        } else {
            // A prepared sender has obtained its account. Only actual sends
            // can block it, never a request still waiting for an account.
            self.active < self.limit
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
    settings: Settings,
    policy: Option<ExecutionPolicy>,
    lease: Option<Lease>,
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
        let lease = Self::prepare(
            &state.large_uploads,
            retained_bytes,
            settings,
            state.stop.clone(),
            total,
        )
        .await?;
        tracker
            .network_recovery
            .set_large_window(Duration::from_secs(settings.recovery_seconds));
        tracker.large_upload = Some(Box::new(Self {
            bytes: retained_bytes,
            retained_by: None,
            settings,
            policy: Some(policy),
            lease: Some(lease),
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
        let timeout = || super::retry::total_timeout().with_upstream_not_sent(true);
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
        queue.lock().pre_output += bytes;
    }

    pub(super) fn release_input(&mut self) {
        if let Some(q) = self.retained_by.take() {
            q.lock().pre_output -= self.bytes;
            q.wake.send_replace(());
        }
    }

    // Convert the original preparation reservation into a wire slot. A retry
    // joins only the ready FIFO. Both paths respect the same live wire limit.
    pub(super) async fn open(
        &mut self,
        queue: &Arc<Queue>,
        stop: StopSignal,
        total: Deadline,
    ) -> Result<Duration, ServiceError> {
        let (stage, wait) = match &self.lease {
            Some(lease) => (Stage::FirstSend, lease.remaining),
            None => (Stage::Retry, self.settings.wait()),
        };
        let timeout =
            || super::retry::total_timeout().with_upstream_not_sent(stage == Stage::FirstSend);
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
        self.lease = Some(lease);
        Ok(waited)
    }

    pub(super) fn finish(&mut self, success: bool, transport_failed: bool) {
        if let Some(lease) = self.lease.take() {
            lease.finish(success, transport_failed);
        }
    }
}

impl Drop for Upload {
    fn drop(&mut self) {
        self.release_input();
    }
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
    Congested,
}
pub(super) struct Lease {
    queue: Arc<Queue>,
    started: Instant,
    generation: u64,
    stage: Stage,
    remaining: Duration,
    feedback: Feedback,
}
impl Lease {
    pub(super) fn finish(mut self, success: bool, transport_failed: bool) {
        let elapsed = self.started.elapsed();
        self.feedback = if transport_failed || (success && elapsed >= Duration::from_secs(90)) {
            Feedback::Congested
        } else if success && elapsed <= Duration::from_secs(30) {
            Feedback::Healthy
        } else {
            Feedback::Neutral
        };
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        let mut s = self.queue.lock();
        if self.stage == Stage::Prepare {
            s.preparing -= 1;
        } else {
            s.active -= 1;
        }
        if self.generation == s.generation {
            match self.feedback {
                Feedback::Congested => {
                    s.limit = (s.limit / 2).max(1);
                    s.good = 0;
                    // Simultaneous failures from an old batch count only once.
                    s.generation = s.generation.wrapping_add(1);
                }
                Feedback::Healthy => {
                    s.good += 1;
                    if s.good >= 4 {
                        s.limit = (s.limit + 1).min(s.settings.max_parallel);
                        s.good = 0;
                    }
                }
                Feedback::Neutral => {}
            }
        }
        drop(s);
        self.queue.wake.send_replace(());
    }
}

fn shared() -> &'static Arc<Queue> {
    static QUEUE: OnceLock<Arc<Queue>> = OnceLock::new();
    QUEUE.get_or_init(|| Queue::new(Settings::load()))
}

pub(super) fn for_listener() -> Arc<Queue> {
    #[cfg(test)]
    {
        Queue::new(Settings::default())
    }
    #[cfg(not(test))]
    {
        shared().clone()
    }
}

#[tauri::command]
pub(crate) fn codex_large_upload_status() -> Status {
    shared().status()
}

#[tauri::command]
pub(crate) fn codex_large_upload_update(settings: Settings) -> Result<Status, String> {
    static SAVE: Mutex<()> = Mutex::new(());
    let _save = SAVE
        .lock()
        .map_err(|_| "Settings lock unavailable".to_string())?;
    let next = settings.validate()?;
    let queue = shared();
    let path = crate::modules::account::get_data_dir()?.join(NAME);
    let text = serde_json::to_string_pretty(&next).map_err(|err| err.to_string())?;
    crate::modules::atomic_write::write_string_atomic(&path, &text)?;
    queue.configure(next);
    Ok(queue.status())
}

#[cfg(test)]
#[path = "large_upload_tests.rs"]
mod tests;
