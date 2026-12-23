use crate::modules::config;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use uuid::Uuid;

const REPEAT_INTERVAL_SECONDS: i64 = 60;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ResumeTarget {
    #[default]
    RecentActivity,
    LastCreated,
    PreviousDesktopSession,
    Specific,
    AllRunning,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct ResumeSettings {
    pub on_quota_reset: bool,
    pub enabled: bool,
    pub target: ResumeTarget,
    pub thread_id: Option<Uuid>,
    pub prompt: String,
    pub wait_seconds: u64,
}

const DEFAULT_WAIT_SECONDS: u64 = 25;

impl Default for ResumeSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            on_quota_reset: false,
            target: ResumeTarget::default(),
            thread_id: None,
            prompt: String::new(),
            wait_seconds: DEFAULT_WAIT_SECONDS,
        }
    }
}

impl ResumeSettings {
    pub(crate) fn preparation_timeout(&self) -> Duration {
        // Bound the wait even when settings were edited outside the app.
        Duration::from_secs(match self.wait_seconds {
            60 | 120 => self.wait_seconds,
            _ => DEFAULT_WAIT_SECONDS,
        })
    }

    pub(crate) fn uses_all_running(&self) -> bool {
        self.enabled && self.target == ResumeTarget::AllRunning
    }

    pub(crate) fn needs_desktop_snapshot(&self) -> bool {
        self.uses_previous_desktop_session() || self.uses_all_running()
    }

    pub(crate) fn uses_previous_desktop_session(&self) -> bool {
        self.enabled && self.target == ResumeTarget::PreviousDesktopSession
    }

    pub(crate) fn validate(&self) -> Result<(), String> {
        if !matches!(self.wait_seconds, DEFAULT_WAIT_SECONDS | 60 | 120) {
            return Err("CODEX_SESSION_RESUME_INVALID_WAIT".into());
        }
        if (self.enabled || self.on_quota_reset) && self.prompt.trim().is_empty() {
            return Err("CODEX_SESSION_RESUME_PROMPT_REQUIRED".into());
        }
        if self.enabled && self.target == ResumeTarget::Specific && self.thread_id.is_none() {
            return Err("CODEX_SESSION_RESUME_THREAD_REQUIRED".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ActiveDesktopThread {
    pub thread_id: Uuid,
    #[serde(default)]
    pub parent_thread_id: Option<Uuid>,
    pub name: Option<String>,
    pub turn: Option<String>,
    pub waiting: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub(crate) struct StopWindow {
    pub start: i64,
    pub end: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct ActiveDesktopRecovery {
    pub threads: Vec<ActiveDesktopThread>,
    pub stop: StopWindow,
    // The prompt lives only in resume_settings. Reload and verify it on consumption.
    #[serde(skip)]
    pub settings: ResumeSettings,
}

fn open() -> Result<Connection, String> {
    let db = Connection::open(database_path()?).map_err(|error| error.to_string())?;
    db.busy_timeout(Duration::from_secs(2))
        .map_err(|error| error.to_string())?;
    initialize(&db).map_err(|error| error.to_string())?;
    Ok(db)
}

fn database_path() -> Result<std::path::PathBuf, String> {
    Ok(config::get_data_dir()?.join("codex_session_resume.sqlite"))
}

fn initialize(db: &Connection) -> rusqlite::Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS resume_settings (
            instance_id TEXT PRIMARY KEY NOT NULL,
            settings_json TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS resume_stopped_threads (
            instance_id TEXT PRIMARY KEY NOT NULL,
            thread_id TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS resume_stopped_turns (
            instance_id TEXT PRIMARY KEY NOT NULL,
            snapshot_json TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS resume_attempts (
            instance_id TEXT NOT NULL,
            thread_id TEXT NOT NULL,
            launch_key TEXT NOT NULL,
            claimed_at INTEGER NOT NULL,
            outcome TEXT NOT NULL,
            PRIMARY KEY(instance_id, thread_id)
        );",
    )
}

fn read_settings(db: &Connection, instance: &str) -> Result<ResumeSettings, String> {
    let json: Option<String> = db
        .query_row(
            "SELECT settings_json FROM resume_settings WHERE instance_id = ?1",
            [instance],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    json.map(|value| serde_json::from_str(&value).map_err(|error| error.to_string()))
        .transpose()
        .map(|settings| settings.unwrap_or_default())
}

pub(crate) fn get(instance: &str) -> Result<ResumeSettings, String> {
    if !database_path()?
        .try_exists()
        .map_err(|error| error.to_string())?
    {
        return Ok(ResumeSettings::default());
    }
    read_settings(&open()?, instance)
}

pub(crate) fn save(instance: &str, settings: &ResumeSettings) -> Result<(), String> {
    settings.validate()?;
    save_in_db(&mut open()?, instance, settings)
}

fn save_in_db(
    db: &mut Connection,
    instance: &str,
    settings: &ResumeSettings,
) -> Result<(), String> {
    let settings_json = serde_json::to_string(settings).map_err(|error| error.to_string())?;
    let transaction = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|error| error.to_string())?;
    if read_settings(&transaction, instance)? != *settings {
        transaction
            .execute(
                "DELETE FROM resume_stopped_turns WHERE instance_id = ?1",
                [instance],
            )
            .map_err(|error| error.to_string())?;
    }
    transaction
        .execute(
            "INSERT INTO resume_settings(instance_id, settings_json) VALUES (?1, ?2)
         ON CONFLICT(instance_id) DO UPDATE SET settings_json = excluded.settings_json",
            params![instance, settings_json],
        )
        .map_err(|error| error.to_string())?;
    if !settings.uses_previous_desktop_session() {
        transaction
            .execute(
                "DELETE FROM resume_stopped_threads WHERE instance_id = ?1",
                [instance],
            )
            .map_err(|error| error.to_string())?;
    }
    transaction.commit().map_err(|error| error.to_string())
}

/// A confirmed previous runtime with no identifiable selection replaces any
/// older selection. A stop with no previous process does not call this function.
pub(crate) fn record_stopped_thread(instance: &str, thread: Option<Uuid>) -> Result<(), String> {
    record_stopped_thread_in_db(&mut open()?, instance, thread)
}

fn record_stopped_thread_in_db(
    db: &mut Connection,
    instance: &str,
    thread: Option<Uuid>,
) -> Result<(), String> {
    let transaction = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|error| error.to_string())?;
    if !read_settings(&transaction, instance)?.uses_previous_desktop_session() {
        return Ok(());
    }
    if let Some(thread) = thread {
        transaction
            .execute(
                "INSERT INTO resume_stopped_threads(instance_id, thread_id) VALUES (?1, ?2)
             ON CONFLICT(instance_id) DO UPDATE SET thread_id = excluded.thread_id",
                params![instance, thread.to_string()],
            )
            .map_err(|error| error.to_string())?;
    } else {
        transaction
            .execute(
                "DELETE FROM resume_stopped_threads WHERE instance_id = ?1",
                [instance],
            )
            .map_err(|error| error.to_string())?;
    }
    transaction.commit().map_err(|error| error.to_string())
}

/// Consume only after the replacement desktop starts. A UI restart or repeated
/// startup callback must not replay a previously consumed selection.
pub(crate) fn take_stopped_thread(
    instance: &str,
    expected: &ResumeSettings,
) -> Result<Option<Uuid>, String> {
    take_stopped_thread_in_db(&mut open()?, instance, expected)
}

fn take_stopped_thread_in_db(
    db: &mut Connection,
    instance: &str,
    expected: &ResumeSettings,
) -> Result<Option<Uuid>, String> {
    let transaction = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|error| error.to_string())?;
    if !expected.uses_previous_desktop_session()
        || read_settings(&transaction, instance)? != *expected
    {
        return Ok(None);
    }
    let saved: Option<String> = transaction
        .query_row(
            "DELETE FROM resume_stopped_threads WHERE instance_id = ?1 RETURNING thread_id",
            [instance],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    transaction.commit().map_err(|error| error.to_string())?;
    saved
        .map(|raw| Uuid::parse_str(&raw).map_err(|error| error.to_string()))
        .transpose()
}

pub(crate) fn record_stopped_turns(
    instance: &str,
    batch: Option<ActiveDesktopRecovery>,
) -> Result<(), String> {
    record_stopped_turns_in_db(&mut open()?, instance, batch)
}

fn record_stopped_turns_in_db(
    db: &mut Connection,
    instance: &str,
    batch: Option<ActiveDesktopRecovery>,
) -> Result<(), String> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|error| error.to_string())?;
    let saved = read_settings(&tx, instance)?;
    if !saved.uses_all_running() {
        return Ok(());
    }
    let snapshot = batch.filter(|batch| batch.settings == saved);
    // An unavailable snapshot replaces an older stop and can never replay it.
    tx.execute(
        "INSERT OR REPLACE INTO resume_stopped_turns VALUES (?1, ?2)",
        params![
            instance,
            serde_json::to_string(&snapshot).map_err(|e| e.to_string())?
        ],
    )
    .map_err(|error| error.to_string())?;
    tx.commit().map_err(|error| error.to_string())
}

pub(crate) fn take_stopped_turns(
    instance: &str,
    settings: &ResumeSettings,
) -> Result<Option<ActiveDesktopRecovery>, String> {
    take_stopped_turns_in_db(&mut open()?, instance, settings)
}

fn take_stopped_turns_in_db(
    db: &mut Connection,
    instance: &str,
    settings: &ResumeSettings,
) -> Result<Option<ActiveDesktopRecovery>, String> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|error| error.to_string())?;
    if !settings.uses_all_running() || read_settings(&tx, instance)? != *settings {
        return Ok(None);
    }
    let json: Option<String> = tx
        .query_row(
            "DELETE FROM resume_stopped_turns WHERE instance_id = ?1 RETURNING snapshot_json",
            [instance],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    tx.commit().map_err(|error| error.to_string())?;
    let Some(json) = json else { return Ok(None) };
    let mut batch = serde_json::from_str::<Option<ActiveDesktopRecovery>>(&json)
        .map_err(|e| e.to_string())?
        .ok_or("CODEX_SESSION_RESUME_SNAPSHOT_UNAVAILABLE")?;
    batch.settings = settings.clone();
    Ok(Some(batch))
}

pub(crate) fn claim(
    instance: &str,
    thread: Uuid,
    launch: &str,
    expected: &ResumeSettings,
) -> Result<bool, String> {
    if !expected.enabled {
        return Ok(false);
    }
    claim_checked(instance, thread, launch, expected, false)
}

pub(crate) fn claim_stopped_turn(
    instance: &str,
    thread: Uuid,
    launch: &str,
    expected: &ResumeSettings,
) -> Result<bool, String> {
    if !expected.uses_all_running() && !config::get_user_config().allows_codex_active_switch() {
        return Ok(false);
    }
    claim_checked(instance, thread, launch, expected, true)
}

fn claim_checked(
    instance: &str,
    thread: Uuid,
    launch: &str,
    expected: &ResumeSettings,
    stopped_turn: bool,
) -> Result<bool, String> {
    claim_in_db(
        &mut open()?,
        instance,
        thread,
        launch,
        expected,
        chrono::Utc::now().timestamp(),
        stopped_turn,
    )
}

fn claim_in_db(
    db: &mut Connection,
    instance: &str,
    thread: Uuid,
    launch: &str,
    expected: &ResumeSettings,
    now: i64,
    stopped_turn: bool,
) -> Result<bool, String> {
    let transaction = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|error| error.to_string())?;
    let saved = read_settings(&transaction, instance)?;
    if &saved != expected {
        return Ok(false);
    }
    // A timed-out send may have reached turn/start. Commit the claim before
    // crossing that boundary and keep the same-launch claim even after a timeout.
    // A second restart can interrupt a genuinely new, confirmed turn within 60s.
    let claimed = transaction
        .execute(
            "INSERT INTO resume_attempts(instance_id, thread_id, launch_key, claimed_at, outcome)
             SELECT ?1, ?2, ?3, ?4, 'uncertain'
             WHERE NOT EXISTS (
                 SELECT 1 FROM resume_attempts WHERE instance_id = ?1 AND launch_key = ?3
             )
             ON CONFLICT(instance_id, thread_id) DO UPDATE SET
                launch_key = excluded.launch_key, claimed_at = excluded.claimed_at,
                outcome = excluded.outcome
             WHERE resume_attempts.launch_key <> excluded.launch_key
                AND (resume_attempts.outcome NOT IN ('started', 'submitted', 'uncertain')
                     OR (?6 AND resume_attempts.outcome = 'started')
                     OR resume_attempts.claimed_at <= ?5)",
            params![
                instance,
                thread.to_string(),
                launch,
                now,
                now.saturating_sub(REPEAT_INTERVAL_SECONDS),
                stopped_turn
            ],
        )
        .map_err(|error| error.to_string())?;
    transaction.commit().map_err(|error| error.to_string())?;
    Ok(claimed != 0)
}

pub(crate) fn settle(
    instance: &str,
    thread: Uuid,
    launch: &str,
    outcome: &str,
) -> Result<(), String> {
    settle_in_db(&open()?, instance, thread, launch, outcome)
}

pub(crate) fn can_retry(outcome: &str) -> bool {
    matches!(outcome, "notReady" | "clientNotReady" | "turnNotReady")
}

fn settle_in_db(
    db: &Connection,
    instance: &str,
    thread: Uuid,
    launch: &str,
    outcome: &str,
) -> Result<(), String> {
    if can_retry(outcome) {
        db.execute(
            "DELETE FROM resume_attempts WHERE instance_id = ?1 AND thread_id = ?2 AND launch_key = ?3",
            params![instance, thread.to_string(), launch],
        ).map_err(|error| error.to_string())?;
        return Ok(());
    }
    db.execute(
            "UPDATE resume_attempts SET outcome = ?4
             WHERE instance_id = ?1 AND thread_id = ?2 AND launch_key = ?3",
            params![instance, thread.to_string(), launch, outcome],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[test]
fn preparation_wait_defaults_to_25_and_is_scoped_to_each_instance() {
    let mut db = Connection::open_in_memory().unwrap();
    initialize(&db).unwrap();
    db.execute(
        "INSERT INTO resume_settings VALUES ('legacy', ?1)",
        [r#"{"enabled":true,"prompt":"resume"}"#],
    )
    .unwrap();
    let legacy = read_settings(&db, "legacy").unwrap();
    assert_eq!(legacy.preparation_timeout(), Duration::from_secs(25));
    assert_eq!(ResumeSettings::default().wait_seconds, 25);
    for seconds in [25, 60, 120] {
        let settings = ResumeSettings {
            wait_seconds: seconds,
            ..legacy.clone()
        };
        settings.validate().unwrap();
        assert_eq!(
            serde_json::to_value(&settings).unwrap()["waitSeconds"],
            seconds
        );
        save_in_db(&mut db, "other", &settings).unwrap();
        let saved = read_settings(&db, "other").unwrap();
        assert_eq!(saved.preparation_timeout(), Duration::from_secs(seconds));
        assert_eq!(read_settings(&db, "legacy").unwrap(), legacy);
    }
    let id = Uuid::new_v4();
    assert!(!claim_in_db(&mut db, "other", id, "start", &legacy, 1, false).unwrap());
    let current = read_settings(&db, "other").unwrap();
    assert!(claim_in_db(&mut db, "other", id, "start", &current, 1, false).unwrap());
    assert!(!claim_in_db(&mut db, "other", id, "start", &current, 121, false).unwrap());
}

#[test]
fn unsupported_preparation_wait_is_rejected_and_never_used_as_a_timeout() {
    for wait_seconds in [0, 30, 121, u64::MAX] {
        let settings = ResumeSettings {
            wait_seconds,
            ..Default::default()
        };
        assert!(settings.validate().is_err());
        assert_eq!(settings.preparation_timeout(), Duration::from_secs(25));
    }
}

#[test]
fn stopped_turns_are_scoped_to_one_instance_and_one_launch() {
    let mut db = Connection::open_in_memory().unwrap();
    initialize(&db).unwrap();
    let settings = ResumeSettings {
        enabled: true,
        target: ResumeTarget::AllRunning,
        prompt: "private prompt".into(),
        ..Default::default()
    };
    let id = Uuid::new_v4();
    let snapshot = || {
        Some(ActiveDesktopRecovery {
            settings: settings.clone(),
            stop: StopWindow { start: 12, end: 14 },
            threads: vec![ActiveDesktopThread {
                thread_id: id,
                parent_thread_id: None,
                name: None,
                turn: Some("t1".into()),
                waiting: false,
            }],
        })
    };
    for instance in ["default", "other"] {
        save_in_db(&mut db, instance, &settings).unwrap();
        record_stopped_turns_in_db(&mut db, instance, snapshot()).unwrap();
    }
    let json: String = db
        .query_row(
            "SELECT snapshot_json FROM resume_stopped_turns LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!json.contains(&settings.prompt));
    let changed = ResumeSettings {
        prompt: "edited".into(),
        ..settings.clone()
    };
    assert!(take_stopped_turns_in_db(&mut db, "default", &changed)
        .unwrap()
        .is_none());
    let batch = take_stopped_turns_in_db(&mut db, "default", &settings)
        .unwrap()
        .unwrap();
    assert_eq!(batch.threads[0].thread_id, id);
    assert_eq!(batch.settings, settings);
    assert_eq!(batch.stop.end, 14);
    assert!(take_stopped_turns_in_db(&mut db, "default", &settings)
        .unwrap()
        .is_none());
    assert!(take_stopped_turns_in_db(&mut db, "other", &settings)
        .unwrap()
        .is_some());

    record_stopped_turns_in_db(&mut db, "default", snapshot()).unwrap();
    save_in_db(&mut db, "default", &changed).unwrap();
    save_in_db(&mut db, "default", &settings).unwrap();
    assert!(take_stopped_turns_in_db(&mut db, "default", &settings)
        .unwrap()
        .is_none());
    record_stopped_turns_in_db(&mut db, "default", snapshot()).unwrap();
    record_stopped_turns_in_db(&mut db, "default", None).unwrap();
    assert!(take_stopped_turns_in_db(&mut db, "default", &settings).is_err());
    assert!(take_stopped_turns_in_db(&mut db, "default", &settings)
        .unwrap()
        .is_none());
}

#[test]
fn legacy_desktop_selection_stays_separate_from_active_turns() {
    let mut db = Connection::open_in_memory().unwrap();
    initialize(&db).unwrap();
    let mut settings: ResumeSettings = serde_json::from_str(
        r#"{"enabled":true,"target":"previousDesktopSession","prompt":"resume"}"#,
    )
    .unwrap();
    let id = Uuid::new_v4();
    save_in_db(&mut db, "default", &settings).unwrap();
    record_stopped_thread_in_db(&mut db, "default", Some(id)).unwrap();
    record_stopped_turns_in_db(&mut db, "default", None).unwrap();
    assert!(take_stopped_turns_in_db(&mut db, "default", &settings)
        .unwrap()
        .is_none());
    assert_eq!(
        take_stopped_thread_in_db(&mut db, "default", &settings).unwrap(),
        Some(id)
    );
    record_stopped_thread_in_db(&mut db, "default", Some(id)).unwrap();
    settings.target = ResumeTarget::AllRunning;
    save_in_db(&mut db, "default", &settings).unwrap();
    settings.target = ResumeTarget::PreviousDesktopSession;
    save_in_db(&mut db, "default", &settings).unwrap();
    assert!(take_stopped_thread_in_db(&mut db, "default", &settings)
        .unwrap()
        .is_none());
}

#[test]
fn rapid_restarts_only_reclaim_a_different_confirmed_turn() {
    let mut db = Connection::open_in_memory().unwrap();
    initialize(&db).unwrap();
    let settings = ResumeSettings {
        enabled: true,
        prompt: "resume".into(),
        target: ResumeTarget::AllRunning,
        ..Default::default()
    };
    save_in_db(&mut db, "test", &settings).unwrap();
    for outcome in ["started", "uncertain", "submitted"] {
        let id = Uuid::new_v4();
        let turn = format!("automatic:{id}:1");
        let next = format!("automatic:{id}:2");
        assert!(claim_in_db(&mut db, "test", id, &turn, &settings, 10, true).unwrap());
        settle_in_db(&db, "test", id, &turn, outcome).unwrap();
        assert!(!claim_in_db(&mut db, "test", id, &turn, &settings, 80, true).unwrap());
        assert!(!claim_in_db(&mut db, "test", id, &next, &settings, 11, false).unwrap());
        assert_eq!(
            claim_in_db(&mut db, "test", id, &next, &settings, 11, true).unwrap(),
            outcome == "started"
        );
    }
}

#[test]
fn only_failures_before_turn_start_release_the_resume_claim() {
    let mut db = Connection::open_in_memory().unwrap();
    initialize(&db).unwrap();
    let settings = ResumeSettings { enabled: true, prompt: "resume".into(), ..Default::default() };
    db.execute("INSERT INTO resume_settings VALUES ('default', ?1)",
        [serde_json::to_string(&settings).unwrap()]).unwrap();
    for (index, outcome) in ["notReady", "clientNotReady", "turnNotReady", "uncertain", "submitted", "started"]
        .into_iter().enumerate() {
        let thread = Uuid::new_v4();
        let launch = index.to_string();
        assert!(claim_in_db(&mut db, "default", thread, &launch, &settings, 100, false).unwrap());
        settle_in_db(&db, "default", thread, &launch, outcome).unwrap();
        assert_eq!(claim_in_db(&mut db, "default", thread, &launch, &settings, 101, false).unwrap(),
            index < 3, "{outcome}");
    }
}
