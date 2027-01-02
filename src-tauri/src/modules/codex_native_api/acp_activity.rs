//! Ephemeral desktop-only status. This never enters the Responses stream,
//! model input, checkpoint, request log or quota/first-token accounting.
use super::acp_local_history::LocalProfile;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, LazyLock, Mutex, Weak,
    },
};
use tokio::sync::watch;
use uuid::Uuid;

type Feed = watch::Sender<HashMap<Uuid, Row>>;
static FEEDS: LazyLock<Mutex<HashMap<String, Weak<Feed>>>> = LazyLock::new(Default::default);
static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    Platform,
    Starting,
    Connecting,
    Reconnecting,
    Resuming,
    Rebuilding,
    Reading,
    Waiting,
    Switching,
    Quota,
    Auth,
    Unavailable,
    ReviewQuota(Option<chrono::NaiveTime>),
    ReviewFailed,
}

impl Phase {
    fn key(self) -> &'static str {
        match self {
            Self::Platform => "platform",
            Self::Starting => "starting",
            Self::Connecting => "connecting",
            Self::Reconnecting => "reconnecting",
            Self::Resuming => "resuming",
            Self::Rebuilding => "rebuilding",
            Self::Reading => "reading",
            Self::Waiting => "waiting",
            Self::Switching => "switching",
            Self::Quota => "quota",
            Self::Auth => "auth",
            Self::Unavailable => "unavailable",
            Self::ReviewQuota(_) => "reviewQuota",
            Self::ReviewFailed => "reviewFailed",
        }
    }
}

impl Phase {
    fn review(self) -> bool {
        matches!(self, Self::ReviewFailed | Self::ReviewQuota(_))
    }

    // Codex reports a reviewer outage in the rejected tool receipt. Do not
    // confuse a normal denial, or quota text printed by a command, with it.
    fn from_receipt(output: &Value) -> Option<Self> {
        let text = output.as_str().or_else(|| output[0]["text"].as_str())?;
        let (prefix, reason) = text.split_once("Automatic approval review failed: ")?;
        if !prefix.contains("Rejected(")
            || prefix.contains('\n')
            || !reason.contains("automatic approval review could not be completed")
        {
            return None;
        }
        let reason = reason.split("The action was not executed").next()?;
        let lower = reason.to_lowercase();
        if ![
            "usage limit",
            "quota exceeded",
            "insufficient_quota",
            "rate limit",
        ]
        .iter()
        .any(|s| lower.contains(s))
        {
            return Some(Self::ReviewFailed);
        }
        let time = reason.split_once("Try again at ").and_then(|(_, after)| {
            let raw = after.split(['.', '\n', '\\']).next()?.trim();
            chrono::NaiveTime::parse_from_str(raw, "%I:%M %p")
                .or_else(|_| chrono::NaiveTime::parse_from_str(raw, "%H:%M"))
                .ok()
        });
        Some(Self::ReviewQuota(time))
    }
}

struct Row {
    id: u64,
    started: i64,
    platform: &'static str,
    model: String,
    phase: Phase,
    change: Option<Phase>,
    warm: bool,
}

pub(crate) struct Subscription {
    _feed: Arc<Feed>,
    updates: watch::Receiver<HashMap<Uuid, Row>>,
}
impl Subscription {
    pub(crate) fn new(profile: &Path) -> Self {
        let scope = LocalProfile::scope_for(profile);
        let mut feeds = FEEDS.lock().unwrap_or_else(|e| e.into_inner());
        feeds.retain(|_, f| f.strong_count() > 0);
        let feed = feeds.entry(scope).or_default();
        let current = feed.upgrade().unwrap_or_else(|| {
            let new = Arc::new(watch::Sender::new(HashMap::new()));
            *feed = Arc::downgrade(&new);
            new
        });
        Self {
            updates: current.subscribe(),
            _feed: current,
        }
    }

    pub(crate) async fn changed(&mut self) {
        let _ = self.updates.changed().await;
    }

    // The renderer can request help only for a failed turn in its own profile.
    // Neither the executable nor the platform comes from a page-supplied path.
    pub(crate) fn open_help(&self, thread: &str) {
        use crate::modules::codex_local_access::AcpLaunchPlatform;
        let Ok(id) = Uuid::parse_str(thread) else {
            return;
        };
        let platform = {
            let rows = self.updates.borrow();
            let Some(row) = rows.get(&id).filter(|r| r.phase == Phase::Unavailable) else {
                return;
            };
            match row.platform {
                "WorkBuddy" => AcpLaunchPlatform::Workbuddy,
                "Antigravity" => AcpLaunchPlatform::Antigravity,
                _ => return,
            }
        };
        super::acp_runtime::open_help(platform, true);
    }

    pub(crate) fn snapshot(&mut self) -> Value {
        let rows = self.updates.borrow_and_update();
        let mut result = json!({});
        for (thread, row) in rows.iter() {
            let retry = match row.phase {
                Phase::ReviewQuota(Some(at)) => Some(at.format("%H:%M").to_string()),
                _ => None,
            };
            result[thread.to_string()] = json!({
                "retryAt":retry,
                "change":row.change.map(Phase::key),"started":row.started,
                "platform":row.platform,"model":row.model,"phase":row.phase.key(),"warm":row.warm
            });
        }
        result
    }
}

pub(super) fn clear_unavailable(platform: &str) {
    let feeds: Vec<_> = FEEDS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .values()
        .filter_map(Weak::upgrade)
        .collect();
    for feed in feeds {
        feed.send_if_modified(|rows| {
            let count = rows.len();
            rows.retain(|_, row| row.phase != Phase::Unavailable || row.platform != platform);
            rows.len() != count
        });
    }
}

// One owner per request. A late cancellation cannot clear a newer turn.
pub(super) struct Activity {
    feed: Arc<Feed>,
    thread: Uuid,
    id: u64,
    started: i64,
    platform: &'static str,
    model: String,
}

impl Activity {
    pub fn new(
        profile: &LocalProfile,
        thread: &str,
        platform: &'static str,
        model: &str,
    ) -> Option<Self> {
        let thread = profile.client_thread(thread)?;
        let feed = FEEDS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(profile.scope())?
            .upgrade()?;
        // A turn can switch to a non-ACP model without any startup phases.
        feed.send_if_modified(|rows| {
            if rows.get(&thread).is_some_and(|r| {
                r.phase.review() || matches!(r.phase, Phase::Unavailable | Phase::Reading)
            }) {
                rows.remove(&thread);
                return true;
            }
            false
        });
        Some(Self {
            feed,
            thread,
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            started: chrono::Utc::now().timestamp_millis(),
            platform,
            model: model.rsplit('/').next().unwrap_or_default().to_string(),
        })
    }

    pub fn show(&self, phase: Phase) {
        self.show_since(phase, self.started);
    }

    // A native request can spend minutes retrying the original account before
    // its first switch. Keep the first switch timestamp across further attempts.
    pub(super) fn show_switch(&self, phase: Phase) {
        self.show_since(phase, chrono::Utc::now().timestamp_millis());
    }

    pub(super) fn show_reconnecting(&self) {
        self.show_since(Phase::Reconnecting, chrono::Utc::now().timestamp_millis());
    }

    pub fn waiting_since(&self, last_output: i64) {
        self.show_since(Phase::Waiting, last_output);
    }

    fn show_since(&self, phase: Phase, started: i64) {
        // Startup can follow a switch faster than the renderer polls.
        // Keep its reason alongside the current phase until first output.
        let change = matches!(
            phase,
            Phase::Platform | Phase::Switching | Phase::Quota | Phase::Auth | Phase::Rebuilding
        )
        .then_some(phase);
        self.feed.send_if_modified(|rows| {
            // Keep at most one unresolved installation prompt per platform.
            if phase == Phase::Unavailable {
                rows.retain(|_, row| {
                    row.phase != Phase::Unavailable
                        || row.platform != self.platform
                        || row.id >= self.id
                });
            }
            if let Some(row) = rows.get_mut(&self.thread) {
                if row.id > self.id {
                    return false;
                }
                if row.id == self.id {
                    if row.phase == phase || row.phase.review() {
                        return false;
                    }
                    row.phase = phase;
                    if row.change.is_none() && change.is_some() {
                        row.started = started;
                    }
                    row.change = if phase == Phase::Rebuilding {
                        row.change.or(change)
                    } else {
                        change.or(row.change)
                    };
                    return true;
                }
            }
            rows.insert(
                self.thread,
                Row {
                    id: self.id,
                    started,
                    change,
                    platform: self.platform,
                    model: self.model.clone(),
                    phase,
                    warm: phase == Phase::Waiting,
                },
            );
            true
        });
    }
    pub(super) fn review_receipt(&self, output: &Value) {
        let Some(phase) = Phase::from_receipt(output) else {
            return;
        };
        self.show(phase);
        // Keep the notice readable after the model starts replying, then
        // restore quota. A late cleanup must never clear the next request.
        let (feed, thread, id) = (Arc::downgrade(&self.feed), self.thread, self.id);
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(15)).await;
            if let Some(feed) = feed.upgrade() {
                feed.send_if_modified(|rows| {
                    if rows
                        .get(&thread)
                        .is_some_and(|r| r.id == id && r.phase.review())
                    {
                        rows.remove(&thread);
                        return true;
                    }
                    false
                });
            }
        });
    }
    pub fn clear(&self) {
        self.feed.send_if_modified(|rows| {
            if rows.get(&self.thread).is_some_and(|r| {
                r.id == self.id && r.phase != Phase::Unavailable && !r.phase.review()
            }) {
                rows.remove(&self.thread);
                return true;
            }
            false
        });
    }
}

impl Drop for Activity {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_switch_excludes_time_spent_on_the_original_account() {
        let temp = tempfile::tempdir().unwrap();
        let id = Uuid::new_v4().to_string();
        let profile = LocalProfile::fixture(temp.path().into(), temp.path().into(), &id);
        let mut ui = Subscription::new(temp.path());
        for phase in [Phase::Switching, Phase::Auth, Phase::Quota] {
            let mut activity = Activity::new(&profile, &id, "Codex", "").unwrap();
            activity.started = 1;
            assert_eq!(ui.snapshot(), json!({}));
            activity.show_switch(phase);
            let first = ui.snapshot();
            assert!(first[&id]["started"].as_i64().unwrap() > activity.started);
            assert_eq!(first[&id]["phase"], phase.key());
            // Later attempts must not restart the visible timer.
            activity.show_since(phase, i64::MAX);
            assert_eq!(ui.snapshot(), first);
        }
        assert_eq!(ui.snapshot(), json!({}));
    }

    #[test]
    fn reconnecting_is_distinct_and_first_switch_resets_timer_once() {
        let temp = tempfile::tempdir().unwrap();
        let id = Uuid::new_v4().to_string();
        let profile = LocalProfile::fixture(temp.path().into(), temp.path().into(), &id);
        let mut ui = Subscription::new(temp.path());
        let mut activity = Activity::new(&profile, &id, "Codex", "").unwrap();
        activity.started = 1;
        activity.show_since(Phase::Reconnecting, 100);
        let first_reconnect = ui.snapshot();
        assert_eq!(first_reconnect[&id]["phase"], "reconnecting");
        assert!(first_reconnect[&id]["change"].is_null());
        assert_eq!(first_reconnect[&id]["started"], 100);
        // Repeated reconnect retries retain the original reconnect timestamp.
        activity.show_since(Phase::Reconnecting, 200);
        assert_eq!(ui.snapshot(), first_reconnect);
        // The first real account switch resets the timer to the switch instant.
        activity.show_since(Phase::Switching, 500);
        let first_switch = ui.snapshot();
        assert_eq!(first_switch[&id]["phase"], "switching");
        assert_eq!(first_switch[&id]["change"], "switching");
        assert_eq!(first_switch[&id]["started"], 500);
        // Further switches or reconnects after a switch keep the first switch timestamp.
        activity.show_since(Phase::Quota, 900);
        let second_switch = ui.snapshot();
        assert_eq!(second_switch[&id]["phase"], "quota");
        assert_eq!(second_switch[&id]["change"], "quota");
        assert_eq!(second_switch[&id]["started"], 500);
        activity.show_since(Phase::Reconnecting, 1200);
        let reconnect_after_switch = ui.snapshot();
        assert_eq!(reconnect_after_switch[&id]["phase"], "reconnecting");
        assert_eq!(reconnect_after_switch[&id]["change"], "quota");
        assert_eq!(reconnect_after_switch[&id]["started"], 500);
    }

    #[tokio::test]
    async fn acp_activity_tracks_one_turn_and_clears_on_cancel() {
        let temp = tempfile::tempdir().unwrap();
        let id = Uuid::new_v4().to_string();
        let home = temp.path().join("a");
        let profile = LocalProfile::fixture(home.clone(), temp.path().into(), &id);
        let mut ui = Subscription::new(&home);
        let mut other = Subscription::new(&temp.path().join("b"));
        let first = Activity::new(&profile, &id, "Antigravity", "antigravity/model").unwrap();
        assert!(Activity::new(
            &profile,
            &Uuid::new_v4().to_string(),
            "Antigravity",
            "model"
        )
        .is_none());
        for phase in [
            Phase::Platform,
            Phase::Starting,
            Phase::Connecting,
            Phase::Resuming,
            Phase::Waiting,
        ] {
            first.show(phase);
            tokio::time::timeout(std::time::Duration::from_secs(1), ui.changed())
                .await
                .unwrap();
            let state = ui.snapshot();
            assert_eq!(state[&id]["phase"], phase.key());
            assert_eq!(state[&id]["warm"], false);
            assert_eq!(state[&id]["change"], "platform");
            assert_eq!(other.snapshot(), json!({}));
        }
        first.clear();
        first.waiting_since(12345);
        let waiting = ui.snapshot();
        assert_eq!(waiting[&id]["started"], 12345);
        assert_eq!(waiting[&id]["phase"], "waiting");
        assert!(waiting[&id]["change"].is_null());
        let second = Activity::new(&profile, &id, "WorkBuddy", "test").unwrap();
        second.show(Phase::Waiting);
        drop(first);
        assert_eq!(ui.snapshot()[&id]["warm"], true);
        second.show(Phase::Quota);
        second.show(Phase::Starting);
        assert_eq!(ui.snapshot()[&id]["change"], "quota");
        drop(second);
        assert_eq!(ui.snapshot(), json!({}));
        let failed = Activity::new(&profile, &id, "WorkBuddy", "test").unwrap();
        failed.show(Phase::Unavailable);
        drop(failed);
        assert_eq!(ui.snapshot()[&id]["phase"], "unavailable");
        clear_unavailable("Antigravity");
        assert_eq!(ui.snapshot()[&id]["platform"], "WorkBuddy");
        let next = Activity::new(&profile, &id, "Codex", "").unwrap();
        assert_eq!(ui.snapshot(), json!({}));
        drop(next);
        let failed = Activity::new(&profile, &id, "WorkBuddy", "test").unwrap();
        failed.show(Phase::Unavailable);
        clear_unavailable("WorkBuddy");
        assert_eq!(ui.snapshot(), json!({}));
    }
}

#[cfg(test)]
#[tokio::test]
async fn acp_reviewer_failure_is_scoped_to_the_failed_receipt_and_not_a_denial() {
    let temp = tempfile::tempdir().unwrap();
    let thread = Uuid::new_v4().to_string();
    let profile = LocalProfile::fixture(temp.path().into(), temp.path().into(), &thread);
    let mut feed = Subscription::new(temp.path());
    let current = || Activity::new(&profile, &thread, "Antigravity", "fixture").unwrap();
    let a = current();
    let receipt = |reason: &str| {
        json!(format!(
        "exec_command failed: CreateProcess {{ message: \"Rejected(\\\"Automatic approval review failed: {reason}\\nThe action was not executed because automatic approval review could not be completed.\\\")\" }}"
    ))
    };
    a.review_receipt(&json!(
        "exec_command failed: Rejected(\"rejected by user\")"
    ));
    a.review_receipt(&json!(
        "Process exited with code 0\nOutput:\nAutomatic approval review failed: quota exceeded"
    ));
    assert_eq!(feed.snapshot(), json!({}));
    a.review_receipt(&receipt(
        "You’ve hit your usage limit. Try again at 10:23 PM.",
    ));
    a.show(Phase::Waiting);
    drop(a);
    let row = &feed.snapshot()[&thread];
    assert_eq!(row["phase"], "reviewQuota");
    assert_eq!(row["retryAt"], "22:23");
    let b = current();
    assert_eq!(feed.snapshot(), json!({}));
    b.review_receipt(&receipt("private error"));
    let state = feed.snapshot();
    assert_eq!(state[&thread]["phase"], "reviewFailed");
    assert!(!state.to_string().contains("private error"));
}
