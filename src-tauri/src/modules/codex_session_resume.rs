use crate::modules::config;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use uuid::Uuid;

const REPEAT_INTERVAL_SECONDS: i64 = 60;

// All blocking windows on one account must clear. Unknown reset times
// cannot authorize a timed refresh. Ordinary quota commits still work.
pub(crate) fn recovery_reset(blocked: impl Iterator<Item = Option<i64>>, now: i64) -> Option<i64> {
    let mut latest = None;
    for reset in blocked {
        let at = reset?;
        latest = Some(at.max(latest.unwrap_or(at)));
    }
    latest.filter(|at| *at > now && *at <= now.saturating_add(86_400))
}

#[test]
fn reset_uses_last_blocked_window_and_ignores_unknown_or_stale_hints() {
    let plan = |times: &[Option<i64>]| recovery_reset(times.iter().copied(), 100);
    assert_eq!(plan(&[Some(130), Some(120)]), Some(130));
    assert_eq!(plan(&[Some(110)]), Some(110));
    assert_eq!(plan(&[Some(110), None]), None);
    assert_eq!(plan(&[Some(100)]), None);
    assert_eq!(plan(&[Some(86_501)]), None);
    assert_eq!(plan(&[]), None);
}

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
    pub resume_after_quota_reset: bool,
    pub resume_after_quota_switch: bool,
    pub wait_seconds: u64,
}

const DEFAULT_WAIT_SECONDS: u64 = 25;

impl Default for ResumeSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            on_quota_reset: false,
            resume_after_quota_reset: false,
            resume_after_quota_switch: false,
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
        if self.resume_after_quota_switch && !self.resume_after_quota_reset {
            return Err("CODEX_SESSION_RESUME_QUOTA_REQUIRES_SPECIFIC_THREAD".into());
        }
        if self.resume_after_quota_reset && (self.on_quota_reset || !self.enabled || self.target != ResumeTarget::Specific)
        {
            return Err("CODEX_SESSION_RESUME_QUOTA_REQUIRES_SPECIFIC_THREAD".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct QuotaRecoveryTurn {
    pub turn: String,
    pub account: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct QuotaRecovery {
    pub enabled_at: i64,
    pub generation: Uuid,
    pub observed: Option<QuotaRecoveryTurn>,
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
    #[serde(default, rename = "quotaSince", skip_serializing_if = "Option::is_none")]
    pub quota_since: Option<i64>,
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
        CREATE TABLE IF NOT EXISTS resume_quota_recovery (
            instance_id TEXT PRIMARY KEY NOT NULL,
            enabled_at INTEGER NOT NULL,
            generation TEXT NOT NULL,
            observed_turn TEXT
        );
        CREATE TABLE IF NOT EXISTS resume_quota_attempts (
            instance_id TEXT NOT NULL,
            thread_id TEXT NOT NULL,
            turn_id TEXT NOT NULL,
            client_message_id TEXT NOT NULL,
            owner_id TEXT,
            outcome TEXT NOT NULL,
            PRIMARY KEY(instance_id, thread_id, turn_id)
        );
        CREATE TABLE IF NOT EXISTS resume_attempts (
            instance_id TEXT NOT NULL,
            thread_id TEXT NOT NULL,
            launch_key TEXT NOT NULL,
            claimed_at INTEGER NOT NULL,
            outcome TEXT NOT NULL,
            PRIMARY KEY(instance_id, thread_id)
        );",
    )?;
    // The first draft identified settings by a seconds-resolution timestamp.
    // Keep the opt-in but require a fresh observation after the schema upgrade.
    let needs_generation = || {
        db.query_row(
            "SELECT NOT EXISTS (SELECT 1 FROM pragma_table_info('resume_quota_recovery')
             WHERE name = 'generation')",
            [],
            |row| row.get::<_, bool>(0),
        )
    };
    if needs_generation()? {
        let tx = rusqlite::Transaction::new_unchecked(db, TransactionBehavior::Immediate)?;
        if needs_generation()? {
            tx.execute_batch(
                "ALTER TABLE resume_quota_recovery ADD COLUMN generation TEXT;
                 UPDATE resume_quota_recovery SET generation = lower(hex(randomblob(16))),
                     observed_turn = NULL;",
            )?;
        }
        tx.commit()?;
    }
    Ok(())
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
        transaction
            .execute(
                "DELETE FROM resume_quota_recovery WHERE instance_id = ?1",
                [instance],
            )
            .map_err(|error| error.to_string())?;
        if settings.resume_after_quota_reset {
            transaction
                .execute(
                    "INSERT INTO resume_quota_recovery(instance_id, enabled_at, generation)
                     VALUES (?1, ?2, ?3)",
                    params![
                        instance,
                        chrono::Utc::now().timestamp(),
                        Uuid::new_v4().to_string()
                    ],
                )
                .map_err(|error| error.to_string())?;
        }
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

pub(crate) fn quota_recovery_state(
    instance: &str,
) -> Result<Option<(ResumeSettings, QuotaRecovery)>, String> {
    if !database_path()?.try_exists().map_err(|e| e.to_string())? {
        return Ok(None);
    }
    let mut db = open()?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    let settings = read_settings(&tx, instance)?;
    if !settings.resume_after_quota_reset
        || !settings.enabled
        || settings.target != ResumeTarget::Specific
    {
        return Ok(None);
    }
    Ok(read_quota_recovery_state(&tx, instance)?.map(|recovery| (settings, recovery)))
}

fn read_quota_recovery_state(
    db: &Connection,
    instance: &str,
) -> Result<Option<QuotaRecovery>, String> {
    let row: Option<(i64, String, Option<String>)> = db
        .query_row(
            "SELECT enabled_at, generation, observed_turn FROM resume_quota_recovery WHERE instance_id = ?1",
            [instance],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    row.map(|(enabled_at, generation, value)| {
        let observed = value
            .map(|json| serde_json::from_str(&json))
            .transpose()
            .map_err(|error| error.to_string())?;
        Ok(QuotaRecovery {
            enabled_at,
            generation: Uuid::parse_str(&generation).map_err(|e| e.to_string())?,
            observed,
        })
    })
    .transpose()
}

pub(crate) fn record_quota_turn(
    instance: &str,
    expected: &ResumeSettings,
    recovery: &QuotaRecovery,
    turn: &QuotaRecoveryTurn,
) -> Result<(), String> {
    record_quota_turn_in_db(&mut open()?, instance, expected, recovery, turn)
}

fn record_quota_turn_in_db(
    db: &mut Connection,
    instance: &str,
    expected: &ResumeSettings,
    recovery: &QuotaRecovery,
    turn: &QuotaRecoveryTurn,
) -> Result<(), String> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|error| error.to_string())?;
    if read_settings(&tx, instance)? == *expected
        && read_quota_recovery_state(&tx, instance)?.as_ref() == Some(recovery)
        && recovery
            .observed
            .as_ref()
            .is_none_or(|previous| previous.turn != turn.turn)
    {
        let json = serde_json::to_string(turn).map_err(|error| error.to_string())?;
        tx.execute(
            "UPDATE resume_quota_recovery SET observed_turn = ?2 WHERE instance_id = ?1",
            params![instance, json],
        )
        .map_err(|error| error.to_string())?;
    }
    tx.commit().map_err(|error| error.to_string())
}

#[cfg(test)]
fn quota_fixture() -> (Connection, ResumeSettings, QuotaRecovery) {
    let mut db = Connection::open_in_memory().unwrap();
    initialize(&db).unwrap();
    let settings = ResumeSettings {
        enabled: true,
        target: ResumeTarget::Specific,
        thread_id: Some(Uuid::new_v4()),
        prompt: "continue".into(),
        resume_after_quota_reset: true,
        ..Default::default()
    };
    save_in_db(&mut db, "default", &settings).unwrap();
    let recovery = read_quota_recovery_state(&db, "default").unwrap().unwrap();
    assert!(recovery.observed.is_none());
    let first = QuotaRecoveryTurn {
        turn: "failed".into(),
        account: "account-one".into(),
    };
    record_quota_turn_in_db(&mut db, "default", &settings, &recovery, &first).unwrap();
    let recovery = read_quota_recovery_state(&db, "default").unwrap().unwrap();
    assert_eq!(recovery.observed.as_ref(), Some(&first));
    (db, settings, recovery)
}

#[test]
fn quota_recovery_keeps_the_first_account_for_a_turn_and_resets_on_config_change() {
    let (mut db, settings, recovery) = quota_fixture();
    let other_account = QuotaRecoveryTurn {
        turn: "failed".into(),
        account: "account-two".into(),
    };
    record_quota_turn_in_db(&mut db, "default", &settings, &recovery, &other_account).unwrap();
    assert_eq!(
        read_quota_recovery_state(&db, "default").unwrap().as_ref(),
        Some(&recovery)
    );
    save_in_db(&mut db, "default", &ResumeSettings::default()).unwrap();
    record_quota_turn_in_db(&mut db, "default", &settings, &recovery, &other_account).unwrap();
    assert!(read_quota_recovery_state(&db, "default").unwrap().is_none());
}

#[cfg(test)]
fn claim_failure(
    db: &mut Connection,
    settings: &ResumeSettings,
    recovery: Option<&QuotaRecovery>,
    now: i64,
) -> Option<DesktopResumeClaim> {
    let thread = settings.thread_id.unwrap();
    claim_desktop_turn_in_db(
        db,
        "default",
        thread,
        &format!("automatic:{thread}:failed"),
        settings,
        Some("failed"),
        recovery,
        false,
        true,
        now,
    )
    .unwrap()
}

#[cfg(test)]
fn claim_startup(
    db: &mut Connection,
    settings: &ResumeSettings,
    turn: &str,
    now: i64,
) -> Option<DesktopResumeClaim> {
    claim_desktop_turn_in_db(
        db,
        "default",
        settings.thread_id.unwrap(),
        "42:8901",
        settings,
        Some(turn),
        None,
        false,
        turn == "failed",
        now,
    )
    .unwrap()
}

#[test]
fn auto_switch_quota_failure_cannot_replay_on_another_launch_or_steal_a_pinned_recovery() {
    for outcome in ["started", "submitted", "uncertain"] {
        let (mut db, settings, _) = quota_fixture();
        let claim = |db: &mut Connection, turn: &str, launch: &str, now| {
            claim_desktop_turn_in_db(
                db, "default", settings.thread_id.unwrap(), launch, &settings, Some(turn), None,
                true, true, now,
            ).unwrap()
        };
        assert!(claim(&mut db, "failed", "previous-owner", 10).is_none());
        let first = claim(&mut db, "exhausted", "switch", 10).unwrap();
        assert!(claim(&mut db, "exhausted", "racing", 10).is_none());
        settle_desktop_turn_in_db(&mut db, &first, "notReady").unwrap();
        let retry = claim(&mut db, "exhausted", "switch", 11).unwrap();
        assert_eq!(first.client_user_message_id, retry.client_user_message_id);
        settle_desktop_turn_in_db(&mut db, &retry, outcome).unwrap();
        assert!(claim(&mut db, "exhausted", "relaunch", 120).is_none());
        assert!(claim_startup(&mut db, &settings, "exhausted", 121).is_none());
        assert!(claim(&mut db, "next", "another", 122).is_some());
    }
}

#[test]
fn quota_claim_survives_a_restart_after_the_legacy_cooldown() {
    for outcome in ["started", "submitted", "uncertain"] {
        let (mut db, settings, recovery) = quota_fixture();
        let claim = claim_failure(&mut db, &settings, Some(&recovery), 10).unwrap();
        settle_desktop_turn_in_db(&mut db, &claim, outcome).unwrap();
        assert!(claim_startup(&mut db, &settings, "failed", 71).is_none());

        // Overwrite the reusable launch slot with a different turn and then
        // release it. Even a disabled recovery option must retain the old receipt.
        let next = claim_startup(&mut db, &settings, "new", 71).unwrap();
        settle_desktop_turn_in_db(&mut db, &next, "notReady").unwrap();
        assert!(claim_failure(&mut db, &settings, Some(&recovery), 72).is_none());
        let off = ResumeSettings {
            resume_after_quota_reset: false,
            ..settings
        };
        save_in_db(&mut db, "default", &off).unwrap();
        assert!(claim_startup(&mut db, &off, "failed", 73).is_none());
    }
}

#[test]
fn reenable_in_the_same_second_invalidates_outstanding_quota_observations() {
    let (mut db, settings, recovery) = quota_fixture();
    let claim = claim_failure(&mut db, &settings, Some(&recovery), 10).unwrap();
    assert!(quota_claim_is_current_in_db(&mut db, &claim).unwrap());
    save_in_db(&mut db, "default", &ResumeSettings::default()).unwrap();
    assert!(!quota_claim_is_current_in_db(&mut db, &claim).unwrap());
    settle_desktop_turn_in_db(&mut db, &claim, "cancelled").unwrap();
    save_in_db(&mut db, "default", &settings).unwrap();
    db.execute(
        "UPDATE resume_quota_recovery SET enabled_at = ?1",
        [recovery.enabled_at],
    )
    .unwrap();
    let stale = QuotaRecoveryTurn {
        turn: "old".into(),
        account: "first".into(),
    };
    record_quota_turn_in_db(&mut db, "default", &settings, &recovery, &stale).unwrap();
    let fresh = read_quota_recovery_state(&db, "default").unwrap().unwrap();
    assert!(fresh.observed.is_none());
    assert_ne!(recovery.generation, fresh.generation);
    // Compare the generations even when every other field matches.
    record_quota_turn_in_db(
        &mut db,
        "default",
        &settings,
        &fresh,
        recovery.observed.as_ref().unwrap(),
    )
    .unwrap();
    assert!(claim_failure(&mut db, &settings, Some(&recovery), 71).is_none());
}

#[test]
fn only_matching_turn_and_account_can_claim_and_preflight_failure_allows_retry() {
    let (mut db, settings, recovery) = quota_fixture();
    let thread = settings.thread_id.unwrap();
    let mut wrong = recovery.clone();
    wrong.observed.as_mut().unwrap().account = "other".into();
    assert!(claim_failure(&mut db, &settings, Some(&wrong), 10).is_none());
    for (turn, failed) in [("other", true), ("failed", false)] {
        assert!(claim_desktop_turn_in_db(
            &mut db,
            "default",
            thread,
            &format!("automatic:{thread}:{turn}"),
            &settings,
            Some(turn),
            Some(&recovery),
            false,
            failed,
            10,
        )
        .unwrap()
        .is_none());
    }
    let claim = claim_failure(&mut db, &settings, Some(&recovery), 10).unwrap();
    settle_desktop_turn_in_db(&mut db, &claim, "turnNotReady").unwrap();
    let retry = claim_failure(&mut db, &settings, Some(&recovery), 11).unwrap();
    assert_eq!(claim.client_user_message_id, retry.client_user_message_id);
    assert!(quota_claim_is_current_in_db(&mut db, &retry).unwrap());
    assert!(!quota_claim_is_current_in_db(&mut db, &claim).unwrap());
    settle_desktop_turn_in_db(&mut db, &claim, "notReady").unwrap();
    assert!(quota_claim_is_current_in_db(&mut db, &retry).unwrap());
    settle_desktop_turn_in_db(&mut db, &retry, "uncertain").unwrap();
    assert!(!quota_claim_is_current_in_db(&mut db, &retry).unwrap());
}

#[test]
fn observed_quota_failure_waits_for_the_original_account_even_across_switches() {
    let (mut db, settings, recovery) = quota_fixture();
    assert!(claim_startup(&mut db, &settings, "failed", 10).is_none());
    assert!(claim_failure(&mut db, &settings, None, 11).is_none());
    let original = claim_failure(&mut db, &settings, Some(&recovery), 12).unwrap();
    settle_desktop_turn_in_db(&mut db, &original, "submitted").unwrap();
    assert!(claim_failure(&mut db, &settings, None, 80).is_none());
    assert!(claim_failure(&mut db, &settings, Some(&recovery), 81).is_none());
}

#[test]
fn switching_requires_consent_and_shares_the_original_turn_receipt() {
    let (mut db, mut settings, previous) = quota_fixture();
    settings.resume_after_quota_switch = true;
    settings.resume_after_quota_reset = false;
    assert!(settings.validate().is_err());
    settings.resume_after_quota_reset = true;
    assert!(settings.validate().is_ok());
    save_in_db(&mut db, "default", &settings).unwrap();
    let fresh = read_quota_recovery_state(&db, "default").unwrap().unwrap();
    assert_ne!(fresh.generation, previous.generation);
    assert!(fresh.observed.is_none());
    let turn = previous.observed.clone().unwrap();
    record_quota_turn_in_db(&mut db, "default", &settings, &fresh, &turn).unwrap();
    let current = read_quota_recovery_state(&db, "default").unwrap().unwrap();
    assert!(claim_failure(&mut db, &settings, Some(&previous), 10).is_none());
    let claim = claim_failure(&mut db, &settings, Some(&current), 11).unwrap();
    assert!(claim_startup(&mut db, &settings, "failed", 90).is_none());
    settle_desktop_turn_in_db(&mut db, &claim, "uncertain").unwrap();
    assert!(claim_failure(&mut db, &settings, Some(&current), 100).is_none());
    settings.resume_after_quota_switch = false;
    save_in_db(&mut db, "default", &settings).unwrap();
    assert!(claim_startup(&mut db, &settings, "failed", 200).is_none());
}

#[test]
fn unrelated_legacy_launch_does_not_consume_a_pending_recovery() {
    let (mut db, settings, recovery) = quota_fixture();
    let previous = claim_startup(&mut db, &settings, "previous", 10).unwrap();
    settle_desktop_turn_in_db(&mut db, &previous, "started").unwrap();
    // Both writes must roll back when a different launch is still cooling down.
    assert!(claim_failure(&mut db, &settings, Some(&recovery), 11).is_none());
    assert!(claim_failure(&mut db, &settings, Some(&recovery), 70).is_some());
}

#[test]
fn legacy_settings_keep_restart_and_switch_behavior_without_quota_records() {
    let mut db = Connection::open_in_memory().unwrap();
    initialize(&db).unwrap();
    let settings: ResumeSettings = serde_json::from_str(
        r#"{"enabled":true,"target":"specific","prompt":"resume",
           "threadId":"cc978683-8195-4dbe-8d82-17ab3b0fa901"}"#,
    )
    .unwrap();
    assert!(!settings.resume_after_quota_reset);
    assert!(!settings.resume_after_quota_switch);
    save_in_db(&mut db, "default", &settings).unwrap();
    let startup = claim_startup(&mut db, &settings, "failed", 10).unwrap();
    settle_desktop_turn_in_db(&mut db, &startup, "started").unwrap();
    assert!(claim_failure(&mut db, &settings, None, 11).is_none());
    let switched = claim_failure(&mut db, &settings, None, 70).unwrap();
    settle_desktop_turn_in_db(&mut db, &switched, "submitted").unwrap();
    let count: i64 = db
        .query_row("SELECT count(*) FROM resume_quota_attempts", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn upgrade_preserves_the_opt_in_but_invalidates_unversioned_observations() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(
        "CREATE TABLE resume_quota_recovery (
             instance_id TEXT PRIMARY KEY, enabled_at INTEGER NOT NULL, observed_turn TEXT
         );
         INSERT INTO resume_quota_recovery VALUES ('default', 123, 'stale');",
    )
    .unwrap();
    initialize(&db).unwrap();
    let recovery = read_quota_recovery_state(&db, "default").unwrap().unwrap();
    assert_eq!(recovery.enabled_at, 123);
    assert!(recovery.observed.is_none());
    initialize(&db).unwrap();
    assert_eq!(
        read_quota_recovery_state(&db, "default").unwrap().unwrap(),
        recovery
    );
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
    claim_in_db(
        &mut open()?,
        instance,
        thread,
        launch,
        expected,
        chrono::Utc::now().timestamp(),
        false,
    )
}

#[derive(Clone)]
pub(crate) struct DesktopResumeClaim {
    instance: String,
    thread: Uuid,
    launch: String,
    quota: Option<QuotaRecovery>,
    protected_turn: Option<String>,
    owner: Uuid,
    pub client_user_message_id: Uuid,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn claim_desktop_turn(
    instance: &str,
    thread: Uuid,
    launch: &str,
    expected: &ResumeSettings,
    last_turn: Option<&str>,
    quota: Option<&QuotaRecovery>,
    stopped_turn: bool,
    quota_failed: bool,
) -> Result<Option<DesktopResumeClaim>, String> {
    if stopped_turn {
        if !expected.uses_all_running() && !config::get_user_config().allows_codex_active_switch() {
            return Ok(None);
        }
    } else if !expected.enabled {
        return Ok(None);
    }
    claim_desktop_turn_in_db(
        &mut open()?,
        instance,
        thread,
        launch,
        expected,
        last_turn,
        quota,
        stopped_turn,
        quota_failed,
        chrono::Utc::now().timestamp(),
    )
}

#[allow(clippy::too_many_arguments)]
fn claim_desktop_turn_in_db(
    db: &mut Connection,
    instance: &str,
    thread: Uuid,
    launch: &str,
    expected: &ResumeSettings,
    last_turn: Option<&str>,
    quota: Option<&QuotaRecovery>,
    stopped_turn: bool,
    quota_failed: bool,
    now: i64,
) -> Result<Option<DesktopResumeClaim>, String> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    if read_settings(&tx, instance)? != *expected {
        return Ok(None);
    }
    let recovery = if expected.resume_after_quota_reset && expected.thread_id == Some(thread) {
        read_quota_recovery_state(&tx, instance)?
    } else {
        None
    };
    let observed = recovery.as_ref().and_then(|state| state.observed.as_ref());
    let protected_turn =
        last_turn.filter(|id| quota_failed && observed.is_some_and(|turn| turn.turn == *id));
    if let Some(snapshot) = quota {
        // Equality includes the configuration generation and the pinned turn/account.
        if protected_turn.is_none() || recovery.as_ref() != Some(snapshot) {
            return Ok(None);
        }
    } else if protected_turn.is_some() {
        // Only the verified original account and workspace may resume this observed
        // quota failure. The switch itself and unrelated launches still proceed.
        return Ok(None);
    }

    // The launch slot is reusable after a cooldown. The quota ledger isn't:
    // a missing acknowledgement must survive PID, settings and account changes.
    // Preflight retries keep the outgoing message ID but acquire a new owner.
    // A late callback from a cancelled attempt must not settle its replacement.
    let owner = Uuid::new_v4();
    let mut client_user_message_id = owner;
    // A quota failure caught by an automatic restart needs the same durable
    // one-send receipt as original-account recovery, even across another PID.
    let protected_turn = protected_turn.or(last_turn.filter(|_| stopped_turn && quota_failed));
    if let Some(turn) = protected_turn {
        let id: Option<String> = tx
            .query_row(
                "INSERT INTO resume_quota_attempts
                    (instance_id, thread_id, turn_id, client_message_id, owner_id, outcome)
                 VALUES (?1, ?2, ?3, ?4, ?4, 'uncertain')
                 ON CONFLICT(instance_id, thread_id, turn_id) DO UPDATE SET
                    outcome = 'uncertain', owner_id = excluded.owner_id
                 WHERE resume_quota_attempts.outcome = 'notReady'
                 RETURNING client_message_id",
                params![instance, thread.to_string(), turn, owner.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let Some(id) = id else { return Ok(None) };
        client_user_message_id = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    } else if let Some(turn) = last_turn {
        let reserved: bool = tx
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM resume_quota_attempts
                 WHERE instance_id = ?1 AND thread_id = ?2 AND turn_id = ?3 AND outcome <> 'notReady')",
                params![instance, thread.to_string(), turn],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if reserved {
            return Ok(None);
        }
    }
    if !claim_launch(&tx, instance, thread, launch, now, stopped_turn)? {
        return Ok(None);
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(Some(DesktopResumeClaim {
        instance: instance.to_owned(),
        thread,
        launch: launch.to_owned(),
        quota: quota.cloned(),
        protected_turn: protected_turn.map(str::to_owned),
        owner,
        client_user_message_id,
    }))
}

pub(crate) fn quota_claim_is_current(claim: &DesktopResumeClaim) -> Result<bool, String> {
    quota_claim_is_current_in_db(&mut open()?, claim)
}

fn quota_claim_is_current_in_db(
    db: &mut Connection,
    claim: &DesktopResumeClaim,
) -> Result<bool, String> {
    let Some(snapshot) = &claim.quota else {
        return Ok(false);
    };
    let tx = db.transaction().map_err(|e| e.to_string())?;
    if read_quota_recovery_state(&tx, &claim.instance)?.as_ref() != Some(snapshot) {
        return Ok(false);
    }
    tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM resume_quota_attempts
         JOIN resume_attempts USING (instance_id, thread_id)
         WHERE instance_id = ?1 AND thread_id = ?2 AND turn_id = ?3
         AND owner_id = ?4 AND launch_key = ?5)",
        params![
            claim.instance,
            claim.thread.to_string(),
            claim.protected_turn,
            claim.owner.to_string(),
            claim.launch
        ],
        |row| row.get(0),
    )
    .map_err(|e| e.to_string())
}

pub(crate) fn settle_desktop_turn(claim: &DesktopResumeClaim, outcome: &str) -> Result<(), String> {
    settle_desktop_turn_in_db(&mut open()?, claim, outcome)
}

fn settle_desktop_turn_in_db(
    db: &mut Connection,
    claim: &DesktopResumeClaim,
    outcome: &str,
) -> Result<(), String> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let mut recorded = outcome;
    if let Some(turn) = &claim.protected_turn {
        if can_retry(outcome) || matches!(outcome, "exited" | "cancelled") {
            recorded = "notReady";
        }
        let updated = tx
            .execute(
                "UPDATE resume_quota_attempts SET outcome = ?5, owner_id = NULL
                 WHERE instance_id = ?1 AND thread_id = ?2 AND turn_id = ?3
                 AND owner_id = ?4",
                params![
                    claim.instance,
                    claim.thread.to_string(),
                    turn,
                    claim.owner.to_string(),
                    recorded
                ],
            )
            .map_err(|e| e.to_string())?;
        if updated == 0 {
            return Ok(());
        }
    }
    settle_in_db(&tx, &claim.instance, claim.thread, &claim.launch, recorded)?;
    tx.commit().map_err(|e| e.to_string())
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
    let claimed = claim_launch(&transaction, instance, thread, launch, now, stopped_turn)?;
    transaction.commit().map_err(|error| error.to_string())?;
    Ok(claimed)
}

fn claim_launch(
    transaction: &Connection,
    instance: &str,
    thread: Uuid,
    launch: &str,
    now: i64,
    stopped_turn: bool,
) -> Result<bool, String> {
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
            stop: StopWindow { start: 12, end: 14, quota_since: None },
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
