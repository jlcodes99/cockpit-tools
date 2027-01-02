//! Automatic quota synchronization. No API gateway, subscription or WebSocket is
//! needed: runtime activity schedules authoritative usage GETs through the common
//! account refresh queue. Only committed quota snapshots are sent to webviews.
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};

use futures_util::FutureExt;
use serde::Serialize;
use tauri::Emitter;

use crate::models::codex::{CodexAccount, CodexQuota};
use crate::modules::sqlite_file_stamp::{SqliteFileStamp, SQLITE_METADATA_RECHECK};
use crate::modules::{codex_account, config, logger};

const EVENT: &str = "codex:quota-updated";
const MIN_INTERVAL: Duration = Duration::from_secs(5);
const DISCOVERY_INTERVAL: Duration = Duration::from_secs(15);
const ACTIVITY_INTERVAL: Duration = Duration::from_secs(2);
pub(crate) const ACTIVE_WINDOW: Duration = Duration::from_secs(120);
const MAX_PENDING: usize = 4;
const MAX_PROBES_PER_TICK: usize = 8;
static STARTED: AtomicBool = AtomicBool::new(false);
static DISCOVERY_RUNNING: AtomicBool = AtomicBool::new(false);
static SEQUENCE: AtomicU64 = AtomicU64::new(0);
static COMMITTED_QUOTA_CHECK: tokio::sync::Notify = tokio::sync::Notify::const_new();

// Notify coalesces wakeups. Retain the matching local account IDs until one
// check consumes them, without holding a lock across a switch or desktop RPC.
#[derive(Default)]
struct CommittedAccounts(Mutex<HashSet<String>>);

impl CommittedAccounts {
    fn record(&self, id: &str) {
        self.0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(id.to_owned());
    }

    fn take(&self) -> Vec<String> {
        let mut ids = self.0.lock().unwrap_or_else(|error| error.into_inner());
        ids.drain().collect()
    }
}

static COMMITTED_ACCOUNTS: LazyLock<CommittedAccounts> = LazyLock::new(Default::default);

pub(crate) fn notify_committed_quota(id: &str) {
    if STARTED.load(Ordering::Acquire) && crate::get_app_handle().is_some() {
        COMMITTED_ACCOUNTS.record(id);
    }
    COMMITTED_QUOTA_CHECK.notify_one();
}

pub(crate) fn take_committed_accounts() -> Vec<String> {
    COMMITTED_ACCOUNTS.take()
}

#[test]
fn quota_recovery_consumes_each_committed_account_once_per_check() {
    let pending = CommittedAccounts::default();
    assert!(pending.take().is_empty());
    pending.record("a");
    pending.record("b");
    pending.record("a");
    let mut ids = pending.take();
    ids.sort();
    assert_eq!(ids, ["a", "b"]);
    assert!(pending.take().is_empty());
    pending.record("a");
    assert_eq!(pending.take(), ["a"]);
}

// Store timing only, never credentials, transcript text or full quota responses.
static OBSERVED: LazyLock<Mutex<HashMap<String, (Instant, Duration)>>> =
    LazyLock::new(Default::default);
// Per-email overrides live in the existing frontend settings store. Wait for
// its initial handshake rather than briefly overriding a disabled account.
static DISABLED_EMAILS: LazyLock<Mutex<Option<HashSet<String>>>> = LazyLock::new(Default::default);

#[tauri::command]
pub fn set_codex_quota_sync_disabled_emails(emails: Vec<String>) -> Result<(), String> {
    let mut policy = DISABLED_EMAILS
        .lock()
        .map_err(|_| "CODEX_QUOTA_SYNC_POLICY_LOCK".to_string())?;
    *policy = Some(emails.into_iter().collect());
    Ok(())
}

#[derive(Clone, Serialize)]
pub(crate) struct QuotaUpdated {
    account_id: String,
    remote_account_id: Option<String>,
    organization_id: Option<String>,
    token_generation: u64,
    quota: CodexQuota,
    plan_type: Option<String>,
    usage_updated_at: i64,
    sequence: u64,
    preserve_quota_error: bool,
}

pub(crate) fn publish(account: &CodexAccount) {
    let (Some(quota), Some(_)) = (&account.quota, account.usage_updated_at) else {
        return;
    };
    if let Ok(mut observed) = OBSERVED.lock() {
        observed.retain(|_, (at, _)| at.elapsed() < Duration::from_secs(600));
        observed.insert(
            account.id.clone(),
            (Instant::now(), dynamic_interval(Some(quota))),
        );
    }
    emit_snapshot(account);
}

// Passive gateway observations must not count as completed usage GETs or
// postpone the activity worker's next authoritative refresh.
pub(crate) fn emit_snapshot(account: &CodexAccount) {
    let (Some(app), Some(quota), Some(updated_at)) = (
        crate::get_app_handle(),
        &account.quota,
        account.usage_updated_at,
    ) else {
        return;
    };
    let payload = QuotaUpdated {
        account_id: account.id.clone(),
        remote_account_id: account.account_id.clone(),
        organization_id: account.organization_id.clone(),
        token_generation: account.token_generation,
        quota: quota.clone(),
        plan_type: account.plan_type.clone(),
        usage_updated_at: updated_at,
        sequence: SEQUENCE.fetch_add(1, Ordering::Relaxed) + 1,
        preserve_quota_error: account.quota_error.is_some(),
    };
    if let Err(error) = app.emit(EVENT, payload) {
        logger::log_warn(&format!("[Codex Quota Sync] quota event failed: {error}"));
    }
}

pub(crate) fn observed_since(account_id: &str, since: Instant) -> bool {
    OBSERVED
        .lock()
        .ok()
        .is_some_and(|observed| observed.get(account_id).is_some_and(|(at, _)| *at >= since))
}

fn dynamic_interval(quota: Option<&CodexQuota>) -> Duration {
    let Some(quota) = quota else {
        return MIN_INTERVAL;
    };
    let remaining = [
        (quota.hourly_window_present, quota.hourly_percentage),
        (quota.weekly_window_present, quota.weekly_percentage),
    ]
    .into_iter()
    .filter(|(present, _)| *present != Some(false))
    .map(|(_, value)| value.clamp(0, 100))
    .min()
    .unwrap_or(100);
    Duration::from_secs(((remaining as u64 * 30) / 100).clamp(5, 30))
}

fn failure_backoff(failures: u32, error: &str) -> Duration {
    let hinted = error
        .split("[retry_after_seconds:")
        .nth(1)
        .and_then(|tail| tail.split(']').next())
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    Duration::from_secs((5_u64 << failures.min(6)).min(300).max(hinted.min(3600)))
}

fn plan_key(plan: Option<&str>) -> &'static str {
    let lower = plan.unwrap_or("").to_ascii_lowercase();
    let words: HashSet<_> = lower.split(|c: char| !c.is_ascii_alphanumeric()).collect();
    for key in ["enterprise", "business", "team"] {
        if words.contains(key) {
            return key;
        }
    }
    if ["edu", "education", "k12"]
        .iter()
        .any(|key| words.contains(key))
    {
        return "edu_k12";
    }
    for key in ["go", "plus"] {
        if words.contains(key) {
            return key;
        }
    }
    if ["pro", "prolite", "promax"]
        .iter()
        .any(|key| words.contains(key))
    {
        return "pro";
    }
    if words.contains("free") {
        "free"
    } else {
        "unknown"
    }
}

fn policy_allows(id: &str, policy: &(bool, HashSet<String>, HashSet<String>)) -> bool {
    !policy.2.contains(id) && (policy.0 || policy.1.contains(id))
}

pub(super) fn eligible(
    account: &CodexAccount,
    settings: &config::UserConfig,
    policy: &(bool, HashSet<String>, HashSet<String>),
) -> bool {
    !account.frozen
        && !account.is_api_key_auth()
        && !account.is_agent_identity_auth()
        && !account.is_web_session_auth()
        && !codex_account::is_pending_oauth_account(account)
        && !codex_account::is_account_background_auth_blocked(account)
        && policy_allows(&account.id, policy)
        && DISABLED_EMAILS.lock().ok().is_some_and(|overrides| {
            overrides.as_ref().is_some_and(|emails| {
                policy.1.contains(&account.id) || !emails.contains(&account.email)
            })
        })
        && settings
            .codex_auto_refresh_plan_types
            .iter()
            .any(|key| key == plan_key(account.plan_type.as_deref()))
}

pub(crate) fn is_eligible(id: &str) -> bool {
    let settings = config::get_user_config();
    let policy =
        codex_account::quota_sync_refresh_allowed_ids(settings.codex_auto_refresh_minutes > 0);
    codex_account::load_account(id).is_some_and(|account| eligible(&account, &settings, &policy))
}

#[derive(Default)]
struct RefreshState {
    next_due: Option<Instant>,
    last_started: Option<Instant>,
    last_observed: Option<Instant>,
    failures: u32,
    activity_pending: bool,
    in_flight: bool,
    last_activity: Option<Instant>,
}

impl RefreshState {
    fn observe(&mut self, at: Instant, interval: Duration) {
        if self.last_observed.is_none_or(|previous| at > previous) {
            self.last_observed = Some(at);
            self.failures = 0;
            self.next_due = Some(at + interval);
        }
    }
    fn due(&self, now: Instant) -> bool {
        if self.in_flight {
            return false;
        }
        if self
            .last_activity
            .is_some_and(|at| now.saturating_duration_since(at) > ACTIVE_WINDOW)
        {
            return false;
        }
        if self
            .last_started
            .is_some_and(|at| now.saturating_duration_since(at) < MIN_INTERVAL)
        {
            return false;
        }
        if self
            .last_observed
            .is_some_and(|at| now.saturating_duration_since(at) < MIN_INTERVAL)
        {
            return false;
        }
        // Activity cannot bypass Retry-After or exponential backoff.
        (self.activity_pending && self.failures == 0) || self.next_due.is_none_or(|at| now >= at)
    }
    fn finish(&mut self, now: Instant, result: &Result<CodexQuota, String>) {
        self.in_flight = false;
        match result {
            Ok(quota) => {
                self.failures = 0;
                self.next_due = Some(now + dynamic_interval(Some(quota)));
            }
            Err(error) => {
                self.failures = self.failures.saturating_add(1);
                self.next_due = Some(now + failure_backoff(self.failures, error));
            }
        }
    }
}

// Inspect only recent session-file metadata. No transcript content is read and
// historical cached token_count/rate_limits records cannot become quota evidence.
// Bounded scanning runs on the blocking pool, outside startup/UI and state locks.
#[derive(Default)]
struct ActivityProbe {
    previous: HashMap<PathBuf, (u64, Option<SystemTime>)>,
    initialized: bool,
    rollout_index: Option<([SqliteFileStamp; 2], Instant, Vec<PathBuf>)>,
}

/// The official indexes make this a bounded read even for a large history.
/// This also finds resumed rollouts still stored under an old creation date.
/// Missing/busy/unsupported databases fall back to recent directory metadata.
fn recent_rollout_paths(home: &Path, databases: &[PathBuf; 2]) -> (Vec<PathBuf>, bool) {
    let mut paths = Vec::new();
    let mut cacheable = true;
    for db in databases {
        if !db.is_file() {
            continue;
        }
        let Ok(connection) =
            rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        else {
            cacheable = false;
            continue;
        };
        let _ = connection.busy_timeout(Duration::from_millis(20));
        for (index, column) in [
            ("idx_threads_updated_at_ms", "updated_at_ms"),
            ("idx_threads_updated_at", "updated_at"),
        ] {
            let query = format!("SELECT rollout_path FROM threads INDEXED BY {index} ORDER BY {column} DESC LIMIT 16");
            let mut stmt = match connection.prepare(&query) {
                Ok(stmt) => stmt,
                Err(error) => {
                    // A missing index is handled by the alternate query, but
                    // contention must not replace a recent list with a cache miss.
                    if matches!(
                        error.sqlite_error_code(),
                        Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)
                    ) {
                        cacheable = false;
                    }
                    continue;
                }
            };
            let rows = match stmt.query_map([], |row| row.get::<_, String>(0)) {
                Ok(rows) => rows,
                Err(_) => {
                    cacheable = false;
                    continue;
                }
            };
            for path in rows {
                let Ok(path) = path else {
                    cacheable = false;
                    continue;
                };
                let path = PathBuf::from(path);
                let path = if path.is_absolute() {
                    path
                } else {
                    home.join(path)
                };
                // Only inspect session metadata in this profile, never follow
                // a malformed database reference to arbitrary user files.
                if path.starts_with(home.join("sessions"))
                    && !path
                        .components()
                        .any(|c| c == std::path::Component::ParentDir)
                {
                    paths.push(path);
                }
            }
            break;
        }
    }
    (paths, cacheable)
}

impl ActivityProbe {
    fn indexed_rollouts(&mut self, home: &Path, now: Instant) -> Vec<PathBuf> {
        let databases = [home.join("sqlite/state_5.sqlite"), home.join("state_5.sqlite")];
        let stamps = SqliteFileStamp::read(&databases[0])
            .and_then(|first| SqliteFileStamp::read(&databases[1]).map(|second| [first, second]))
            .ok();
        if let Some((previous, checked_at, paths)) = &self.rollout_index {
            if stamps.as_ref() == Some(previous)
                && now.duration_since(*checked_at) < SQLITE_METADATA_RECHECK
            {
                return paths.clone();
            }
        }
        let (paths, cacheable) = recent_rollout_paths(home, &databases);
        if !cacheable {
            return self.rollout_index
                .iter()
                .flat_map(|(_, _, paths)| paths.iter().cloned())
                .chain(paths)
                .collect();
        }
        self.rollout_index = stamps.map(|stamps| (stamps, now, paths.clone()));
        paths
    }

    fn scan(&mut self, home: &Path, now: chrono::DateTime<chrono::Utc>) -> bool {
        let mut current = HashMap::new();
        let local_day = now.with_timezone(&chrono::Local).date_naive();
        let dates = HashSet::from([
            now.date_naive(),
            (now - chrono::Duration::days(1)).date_naive(),
            local_day,
            local_day - chrono::Duration::days(1),
        ]);
        let mut candidates = self.indexed_rollouts(home, Instant::now());
        candidates.extend(
            self.previous
                .iter()
                .filter(|(_, (_, modified))| {
                    modified.is_some_and(|at| {
                        at.duration_since(SystemTime::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs()
                            >= now
                                .timestamp()
                                .saturating_sub(ACTIVE_WINDOW.as_secs() as i64)
                                .max(0) as u64
                    })
                })
                .map(|(path, _)| path.clone()),
        );
        for day in dates {
            let dir = home
                .join("sessions")
                .join(day.format("%Y/%m/%d").to_string());
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            // A pathological session directory cannot monopolize the worker.
            candidates.extend(entries.take(256).flatten().map(|entry| entry.path()));
        }
        for path in candidates {
            if path.extension().is_none_or(|ext| ext != "jsonl") {
                continue;
            }
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            current.insert(path, (meta.len(), meta.modified().ok()));
        }
        let changed = self.initialized
            && current.iter().any(|(path, stamp)| {
                self.previous.get(path) != Some(stamp)
                    && stamp.1.is_some_and(|at| {
                        at.duration_since(SystemTime::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs()
                            >= now.timestamp().saturating_sub(30).max(0) as u64
                    })
            });
        self.previous = current;
        self.initialized = true;
        changed
    }
}

#[cfg(test)]
mod activity_probe_tests {
    use super::*;

    #[test]
    fn quota_activity_reuses_idle_rollout_index_and_observes_wal_commits() {
        let home = tempfile::tempdir().unwrap();
        let db = rusqlite::Connection::open(home.path().join("state_5.sqlite")).unwrap();
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE threads(rollout_path TEXT, updated_at_ms INTEGER);
             CREATE INDEX idx_threads_updated_at_ms ON threads(updated_at_ms);
             INSERT INTO threads VALUES('sessions/2025/01/01/first.jsonl', 1);",
        )
        .unwrap();
        let mut probe = ActivityProbe::default();
        let now = Instant::now();
        let first = home.path().join("sessions/2025/01/01/first.jsonl");
        let second = home.path().join("sessions/2025/01/02/second.jsonl");
        assert_eq!(probe.indexed_rollouts(home.path(), now), vec![first.clone()]);
        assert_eq!(
            probe.indexed_rollouts(home.path(), now + Duration::from_secs(2)),
            vec![first.clone()],
        );
        assert_eq!(probe.rollout_index.as_ref().unwrap().1, now);

        db.execute(
            "INSERT INTO threads VALUES('sessions/2025/01/02/second.jsonl', 2)",
            [],
        )
        .unwrap();
        assert_eq!(
            probe.indexed_rollouts(home.path(), now + Duration::from_secs(4)),
            vec![second.clone(), first.clone()],
        );
        let later = now + SQLITE_METADATA_RECHECK + Duration::from_secs(4);
        assert_eq!(probe.indexed_rollouts(home.path(), later), vec![second, first]);
        assert_eq!(probe.rollout_index.as_ref().unwrap().1, later);
    }

    #[test]
    fn frozen_account_is_ineligible_for_background_quota_sync() {
        let mut settings = config::UserConfig::default();
        settings.codex_auto_refresh_plan_types = vec!["plus".into()];
        let mut account = CodexAccount::new(
            "freeze-sync".into(),
            "freeze-sync@example.invalid".into(),
            crate::models::codex::CodexTokens {
                id_token: String::new(),
                access_token: "fixture".into(),
                refresh_token: None,
            },
        );
        account.plan_type = Some("plus".into());
        let mut allowed = HashSet::new();
        allowed.insert(account.id.clone());
        let policy = (true, allowed, HashSet::new());
        if let Ok(mut overrides) = DISABLED_EMAILS.lock() {
            *overrides = Some(HashSet::new());
        }
        assert!(eligible(&account, &settings, &policy));
        account.frozen = true;
        assert!(!eligible(&account, &settings, &policy));
        account.frozen = false;
        assert!(eligible(&account, &settings, &policy));
    }

    #[test]
    fn eligible_skips_auth_blocked_accounts_and_recovers() {
        use crate::models::codex::{CodexQuotaErrorInfo, CodexTokens};

        let mut overrides = DISABLED_EMAILS.lock().unwrap();
        let previous = overrides.replace(HashSet::new());
        drop(overrides);

        let settings = config::UserConfig {
            codex_auto_refresh_minutes: 5,
            codex_auto_refresh_plan_types: vec!["plus".into()],
            ..config::UserConfig::default()
        };
        let policy = (true, HashSet::new(), HashSet::new());
        let make = |id: &str| {
            let mut account = CodexAccount::new(
                id.into(),
                format!("{id}@example.invalid"),
                CodexTokens {
                    id_token: "fixture-id".into(),
                    access_token: "fixture-access".into(),
                    refresh_token: Some("fixture-refresh".into()),
                },
            );
            account.plan_type = Some("plus".into());
            account
        };

        let healthy = make("healthy");
        let mut reauth = make("reauth");
        reauth.requires_reauth = true;
        let mut deactivated = make("deactivated");
        deactivated.quota_error = Some(CodexQuotaErrorInfo {
            code: Some("account_deactivated".into()),
            message: "API 返回错误 403 Forbidden [error_code:account_deactivated]".into(),
            timestamp: 1,
        });

        assert!(eligible(&healthy, &settings, &policy));
        assert!(!eligible(&reauth, &settings, &policy));
        assert!(!eligible(&deactivated, &settings, &policy));

        reauth.requires_reauth = false;
        deactivated.quota_error = None;
        assert!(eligible(&reauth, &settings, &policy));
        assert!(eligible(&deactivated, &settings, &policy));

        let mut overrides = DISABLED_EMAILS.lock().unwrap();
        *overrides = previous;
    }
}

#[derive(Default)]
struct Discovery {
    profiles: Vec<(PathBuf, String)>,
    probes: HashMap<(PathBuf, String), ActivityProbe>,
    running: HashSet<String>,
    runtime: Option<std::sync::Arc<codex_account::CodexQuotaRuntimeSnapshot>>,
    probe_cursor: usize,
}

struct DiscoveryFlight;
impl Drop for DiscoveryFlight {
    fn drop(&mut self) {
        DISCOVERY_RUNNING.store(false, Ordering::Release);
    }
}

async fn discover() -> Result<Discovery, String> {
    // Platform Layout "disabled" is documented to stop background automatic
    // activity (token keep-alive, account scans, and similar). Quota discovery
    // must not call list_accounts() while Codex is disabled, or an empty store
    // re-enters index repair on every DISCOVERY_INTERVAL tick.
    if !crate::modules::tray_layout::is_platform_enabled("codex") {
        return Ok(Discovery::default());
    }
    if DISCOVERY_RUNNING.swap(true, Ordering::AcqRel) {
        return Err("CODEX_QUOTA_DISCOVERY_BUSY".into());
    }
    // Keep the flight guard inside blocking work: a timed-out OS probe must
    // finish before another probe can start, even after its awaiter is dropped.
    let task = tokio::task::spawn_blocking(move || {
        let _flight = DiscoveryFlight;
        let runtime = codex_account::CodexQuotaRuntimeSnapshot::capture_blocking();
        let settings = config::get_user_config();
        let policy =
            codex_account::quota_sync_refresh_allowed_ids(settings.codex_auto_refresh_minutes > 0);
        let accounts = codex_account::list_accounts();
        let mut profiles = runtime.quota_activity_profiles(&accounts);
        profiles.sort();
        let running = runtime
            .running_oauth_account_ids()
            .map(|ids| ids.clone())
            .unwrap_or_default();
        let allowed: HashMap<_, _> = accounts
            .iter()
            .filter(|a| eligible(a, &settings, &policy))
            .map(|a| (a.id.clone(), dynamic_interval(a.quota.as_ref())))
            .collect();
        Ok(Discovery {
            profiles: profiles
                .into_iter()
                .filter(|(_, id)| allowed.contains_key(id))
                .collect(),
            probes: HashMap::new(),
            running,
            runtime: Some(std::sync::Arc::new(runtime)),
            probe_cursor: 0,
        })
    });
    tokio::time::timeout(Duration::from_secs(10), task)
        .await
        .map_err(|_| "CODEX_QUOTA_DISCOVERY_TIMEOUT".to_string())?
        .map_err(|e| e.to_string())?
}

fn finish_active_refresh(
    account_id: &str,
    state: Option<&mut RefreshState>,
    result: Result<CodexQuota, String>,
) {
    let failures = state.map_or(1, |state| {
        state.finish(Instant::now(), &result);
        state.failures
    });
    if let Err(error) = result {
        logger::log_warn(&format!(
            "[Codex Quota Sync] refresh deferred/failed: account_id={account_id}, retry_in={}s",
            failure_backoff(failures, &error).as_secs()
        ));
    }
}

pub(crate) fn ensure_started() {
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    // Quotas can be refreshed by another scheduler while runtime discovery
    // has no eligible profile. A committed quota wakes this independent task.
    tauri::async_runtime::spawn(async {
        loop {
            COMMITTED_QUOTA_CHECK.notified().await;
            let settings = config::get_user_config();
            let Some(app) = crate::get_app_handle() else {
                take_committed_accounts();
                continue;
            };
            if settings.codex_auto_switch_enabled || settings.codex_quota_alert_enabled {
                crate::commands::codex::run_codex_post_refresh_checks(app).await;
            } else {
                // Desktop resume has its own opt-in, independent of switch and alert.
                let refreshed = take_committed_accounts();
                if !refreshed.is_empty() {
                    crate::modules::codex_app_injection::schedule_desktop_quota_recovery(refreshed);
                }
            }
        }
    });
    tauri::async_runtime::spawn(async {
        let mut discovery = Discovery::default();
        let mut states: HashMap<String, RefreshState> = HashMap::new();
        let mut discovery_due = Instant::now();
        let mut jobs = tokio::task::JoinSet::<(String, Result<CodexQuota, String>)>::new();
        let mut tick = tokio::time::interval(ACTIVITY_INTERVAL);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                Some(completed) = jobs.join_next(), if !jobs.is_empty() => {
                    if let Ok((id, result)) = completed {
                        finish_active_refresh(&id, states.get_mut(&id), result);
                    }
                }
                _ = tick.tick() => {
                    if Instant::now() >= discovery_due {
                        match discover().await {
                            Ok(mut next) => {
                                next.probe_cursor = discovery.probe_cursor;
                                for profile in &next.profiles {
                                    if let Some(probe) = discovery.probes.remove(profile) { next.probes.insert(profile.clone(), probe); }
                                }
                                discovery = next;
                            }
                            Err(error) => {
                                logger::log_warn(&format!("[Codex Quota Sync] runtime discovery failed: {error}"));
                                // Retain quota cache, but never schedule on an unverified runtime.
                                discovery = Discovery::default();
                            }
                        }
                        discovery_due = Instant::now() + DISCOVERY_INTERVAL;
                    }
                    let active: HashSet<_> = discovery.profiles.iter().map(|(_, id)| id.clone()).collect();
                    states.retain(|id, state| active.contains(id) || state.in_flight);
                    // Move probes into one bounded blocking job, never hold a global
                    // lock while touching files. A switch starts a fresh baseline.
                    let mut moved = std::mem::take(&mut discovery);
                    discovery = match tokio::task::spawn_blocking(move || {
                        let mut changed = HashSet::new();
                        let total = moved.profiles.len();
                        for offset in 0..total.min(MAX_PROBES_PER_TICK) {
                            let (home, id) = &moved.profiles[(moved.probe_cursor + offset) % total];
                            if moved.probes.entry((home.clone(), id.clone())).or_default().scan(home, chrono::Utc::now()) {
                                changed.insert(id.clone());
                            }
                        }
                        moved.probe_cursor = if total == 0 { 0 } else { (moved.probe_cursor + MAX_PROBES_PER_TICK) % total };
                        (moved, changed)
                    }).await {
                        Ok((next, changed)) => {
                            for id in changed {
                                let state = states.entry(id).or_default();
                                state.activity_pending = true;
                                state.last_activity = Some(Instant::now());
                            }
                            next
                        }
                        Err(_) => Discovery::default(),
                    };
                    let now = Instant::now();
                    let observed = OBSERVED.lock().map(|map| map.clone()).unwrap_or_default();
                    for id in active {
                        let state = states.entry(id.clone()).or_insert_with(|| RefreshState {
                            last_activity: Some(if discovery.running.contains(&id) { now } else {
                                now.checked_sub(ACTIVE_WINDOW + Duration::from_secs(1)).unwrap_or(now)
                            }),
                            ..Default::default()
                        });
                        if let Some((at, interval)) = observed.get(&id) { state.observe(*at, *interval); }
                        if jobs.len() >= MAX_PENDING || !state.due(now) { continue; }
                        state.in_flight = true;
                        state.last_started = Some(now);
                        state.activity_pending = false;
                        let runtime = discovery.runtime.clone();
                        jobs.spawn(async move {
                            let result = std::panic::AssertUnwindSafe(
                                crate::modules::codex_quota_refresh_scheduler::refresh_active_account(&id, runtime)
                            ).catch_unwind().await.unwrap_or_else(|_| Err("CODEX_QUOTA_SYNC_INTERRUPTED".into()));
                            (id, result)
                        });
                    }
                }
            }
        }
    });
}
