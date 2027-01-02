//! Opt-in scheduled reasoning and fingerprint checks. The scheduler never starts a manual batch,
//! switches accounts, or stores prompts, raw replies or authentication errors.
use super::{cache, fingerprint, now, store, valid_account_id};
use crate::modules::{codex_account, codex_local_access, codex_wakeup, config, i18n, logger};
use rusqlite::{params, Connection, OptionalExtension, Result as SqlResult, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Once;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::{watch, Notify};

static START: Once = Once::new();
static CHANGED: Notify = Notify::const_new();
// Serialize only commits and manual changes. Never hold this across model requests.
pub(super) static COMMIT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
const PAGE: usize = 40;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Mode {
    #[default]
    Reasoning,
    Fingerprint,
    Both,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
struct Options {
    mode: Mode,
    minimum_confidence: u8,
    consecutive: u8,
    notify: bool,
    exclude_auto_switch: bool,
    pause_api: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            mode: Mode::Reasoning,
            minimum_confidence: 75,
            consecutive: 3,
            notify: true,
            exclude_auto_switch: false,
            pause_api: false,
        }
    }
}

impl Options {
    fn valid(&self) -> bool {
        (1..=100).contains(&self.minimum_confidence) && (3..=100).contains(&self.consecutive)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FingerprintCheck {
    // Decode the number directly. Flattening through serde's intermediate
    // representation loses floating-point values with arbitrary_precision.
    verdict: String,
    prediction: Option<String>,
    probability: Option<f64>,
    status: String,
    streak: u8,
    limit: u8,
    with_reasoning: bool,
    auto_excluded: bool,
    api_action: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    account_id: String,
    enabled: bool,
    interval_minutes: u32,
    model: String,
    effort: String,
    #[serde(default)]
    options: Options,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    #[serde(flatten)]
    settings: Settings,
    next_at: i64,
    #[serde(skip)]
    revision: String,
    last_normal: Option<i64>,
    first_wrong: Option<i64>,
    confirmed: bool,
    checked_at: Option<i64>,
    status: Option<String>,
    fingerprint_streak: u8,
    #[serde(skip)]
    fingerprint_identity: Option<String>,
    auto_excluded: bool,
    api_action: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    id: i64,
    checked_at: i64,
    model: String,
    effort: String,
    status: String,
    score: Option<u8>,
    window_from: Option<i64>,
    window_to: Option<i64>,
    fingerprint: Option<FingerprintCheck>,
    #[serde(skip)]
    reasoning_changed: bool,
    #[serde(skip)]
    fingerprint_changed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct History {
    items: Vec<Check>,
    has_more: bool,
}

pub(super) fn initialize(db: &Connection) -> SqlResult<()> {
    let tx = db.unchecked_transaction()?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS monitor_schedules(
           account_id TEXT PRIMARY KEY, enabled INTEGER NOT NULL, interval_minutes INTEGER NOT NULL,
           model TEXT NOT NULL, effort TEXT NOT NULL, next_at INTEGER NOT NULL,
           revision TEXT NOT NULL, changed_at INTEGER NOT NULL,
           last_normal INTEGER, first_wrong INTEGER, confirmed INTEGER NOT NULL DEFAULT 0,
           checked_at INTEGER, status TEXT
         );
         CREATE INDEX IF NOT EXISTS monitor_due ON monitor_schedules(enabled, next_at);
         CREATE TABLE IF NOT EXISTS monitor_checks(
           id INTEGER PRIMARY KEY AUTOINCREMENT, account_id TEXT NOT NULL, checked_at INTEGER NOT NULL,
           model TEXT NOT NULL, effort TEXT NOT NULL, status TEXT NOT NULL,
           score INTEGER, window_from INTEGER, window_to INTEGER
         );
         CREATE INDEX IF NOT EXISTS monitor_account ON monitor_checks(account_id, id DESC);
         CREATE INDEX IF NOT EXISTS monitor_expiry ON monitor_checks(checked_at);"
    )?;
    // In-place, restart-safe upgrade. Old schedules stay reasoning-only.
    for (table, field, definition) in [
        ("monitor_schedules", "options", "TEXT NOT NULL DEFAULT '{}'"),
        (
            "monitor_schedules",
            "fp_streak",
            "INTEGER NOT NULL DEFAULT 0",
        ),
        ("monitor_schedules", "fp_identity", "TEXT"),
        (
            "monitor_schedules",
            "auto_excluded",
            "INTEGER NOT NULL DEFAULT 0",
        ),
        ("monitor_schedules", "api_action", "TEXT"),
        ("monitor_checks", "fingerprint", "TEXT"),
    ] {
        let present: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name=?2)",
            params![table, field],
            |row| row.get(0),
        )?;
        if !present {
            tx.execute_batch(&format!(
                "ALTER TABLE {table} ADD COLUMN {field} {definition}"
            ))?;
        }
    }
    tx.execute_batch("CREATE INDEX IF NOT EXISTS monitor_actions ON monitor_schedules(account_id,auto_excluded,api_action)
        WHERE auto_excluded=1 OR api_action='paused'")?;
    tx.commit()
}

fn encode<T: Serialize>(value: &T) -> SqlResult<String> {
    serde_json::to_string(value).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
}

fn decode<T: serde::de::DeserializeOwned>(index: usize, value: String) -> SqlResult<T> {
    serde_json::from_str(&value).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(index, rusqlite::types::Type::Text, Box::new(e))
    })
}

// These are selection filters only. Pool configuration and saved authorizations
// stay intact. The scheduler publishes after an atomic schedule/history write;
// the dispatch and switch paths do not open the monitor database.
#[derive(Default)]
struct Exclusions {
    automatic: std::sync::Arc<HashSet<String>>,
    api: HashSet<String>,
}
static EXCLUSIONS: std::sync::LazyLock<std::sync::RwLock<std::sync::Arc<Exclusions>>> =
    std::sync::LazyLock::new(Default::default);

fn read_actions(db: &Connection) -> SqlResult<Exclusions> {
    let mut query = db.prepare("SELECT account_id,auto_excluded,api_action FROM monitor_schedules
        WHERE auto_excluded=1 OR api_action='paused'")?;
    let mut result = Exclusions::default();
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        if row.get::<_, bool>(1)? { std::sync::Arc::make_mut(&mut result.automatic).insert(id.clone()); }
        if row.get::<_, Option<String>>(2)?.as_deref() == Some("paused") { result.api.insert(id); }
    }
    Ok(result)
}

fn publish_actions(db: &Connection) -> SqlResult<()> {
    let next = std::sync::Arc::new(read_actions(db)?);
    *EXCLUSIONS.write().unwrap_or_else(|lock| lock.into_inner()) = next;
    Ok(())
}

pub(crate) fn api_excluded(id: &str) -> bool {
    EXCLUSIONS.read().unwrap_or_else(|lock| lock.into_inner()).api.contains(id)
}

pub(crate) fn auto_switch_exclusions() -> std::sync::Arc<HashSet<String>> {
    EXCLUSIONS.read().unwrap_or_else(|lock| lock.into_inner()).automatic.clone()
}

#[cfg(test)]
fn read_exclusions(db: &Connection) -> SqlResult<HashSet<String>> {
    Ok(read_actions(db)?.automatic.as_ref().clone())
}

async fn database<T: Send + 'static>(
    work: impl FnOnce(&mut Connection) -> SqlResult<T> + Send + 'static,
) -> Result<T, String> {
    store::blocking(move |root| work(&mut store::open(&root)?).map_err(store::storage_error)).await
}

pub(super) fn expire(db: &Connection, cutoff: i64) -> SqlResult<usize> {
    // Prune a bounded page per pass. Reads also apply the cutoff while draining a backlog.
    db.execute(
        "DELETE FROM monitor_checks WHERE id IN
        (SELECT id FROM monitor_checks WHERE checked_at < ?1 ORDER BY checked_at LIMIT 512)",
        [cutoff],
    )
}

pub(super) fn clear_history(db: &Connection) -> SqlResult<()> {
    let tx = db.unchecked_transaction()?;
    tx.execute("DELETE FROM monitor_checks", [])?;
    tx.execute(
        "UPDATE monitor_schedules SET last_normal=NULL, first_wrong=NULL, confirmed=0,
        checked_at=NULL, status=NULL, fp_streak=0, fp_identity=NULL, revision=hex(randomblob(16))",
        [],
    )?;
    tx.commit()?;
    CHANGED.notify_one();
    Ok(())
}

const FIELDS: &str = "account_id,enabled,interval_minutes,model,effort,next_at,revision,
    last_normal,first_wrong,confirmed,checked_at,status,options,fp_streak,fp_identity,auto_excluded,api_action";

fn schedule(row: &rusqlite::Row<'_>) -> SqlResult<Schedule> {
    Ok(Schedule {
        settings: Settings {
            account_id: row.get(0)?,
            enabled: row.get(1)?,
            interval_minutes: row.get(2)?,
            model: row.get(3)?,
            effort: row.get(4)?,
            options: decode(12, row.get(12)?)?,
        },
        next_at: row.get(5)?,
        revision: row.get(6)?,
        last_normal: row.get(7)?,
        first_wrong: row.get(8)?,
        confirmed: row.get(9)?,
        checked_at: row.get(10)?,
        status: row.get(11)?,
        fingerprint_streak: row.get(13)?,
        fingerprint_identity: row.get(14)?,
        auto_excluded: row.get(15)?,
        api_action: row.get(16)?,
    })
}

pub async fn list() -> Result<Vec<Schedule>, String> {
    database(|db| {
        let mut query = db.prepare(&format!("SELECT {FIELDS} FROM monitor_schedules"))?;
        let rows = query.query_map([], schedule)?;
        rows.collect()
    })
    .await
}

fn find(db: &Connection, id: &str) -> SqlResult<Option<Schedule>> {
    db.query_row(
        &format!("SELECT {FIELDS} FROM monitor_schedules WHERE account_id=?1"),
        [id],
        schedule,
    )
    .optional()
}

fn write_schedule(tx: &Connection, settings: &Settings, at: i64) -> SqlResult<Schedule> {
    let id = &settings.account_id;
    let previous = find(tx, id)?;
    // Disabling never copies a bulk editor's draft over per-account settings.
    let mut stored;
    let settings = if settings.enabled {
        settings
    } else {
        stored = previous
            .as_ref()
            .ok_or(rusqlite::Error::QueryReturnedNoRows)?
            .settings
            .clone();
        stored.enabled = false;
        &stored
    };
    if let Some(same) = previous.as_ref().filter(|s| s.settings == *settings) {
        return Ok(same.clone());
    }
    // A new model or a new monitoring period needs its own baseline. Interval edits keep it.
    let keep = previous.as_ref().filter(|s| {
        s.settings.enabled
            && settings.enabled
            && s.settings.model == settings.model
            && s.settings.effort == settings.effort
    });
    let keep_fp = keep.filter(|s| {
        let old = &s.settings.options;
        let new = &settings.options;
        old.mode != Mode::Reasoning
            && new.mode != Mode::Reasoning
            && old.minimum_confidence == new.minimum_confidence
            && old.consecutive == new.consecutive
            && old.exclude_auto_switch == new.exclude_auto_switch
            && old.pause_api == new.pause_api
    });
    let keep = keep.filter(|s| {
        s.settings.options.mode != Mode::Fingerprint && settings.options.mode != Mode::Fingerprint
    });
    let next = if previous.as_ref().is_some_and(|s| s.settings.enabled) && settings.enabled {
        at + i64::from(settings.interval_minutes) * 60_000
    } else {
        at
    };
    tx.query_row(
        &format!(
            "INSERT OR REPLACE INTO monitor_schedules
        ({FIELDS},changed_at) VALUES(?1,?2,?3,?4,?5,?6,hex(randomblob(16)),?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)
        RETURNING {FIELDS}"
        ),
        params![
            id,
            settings.enabled,
            settings.interval_minutes,
            settings.model,
            settings.effort,
            next,
            keep.and_then(|s| s.last_normal),
            keep.and_then(|s| s.first_wrong),
            keep.is_some_and(|s| s.confirmed),
            keep.or(keep_fp).and_then(|s| s.checked_at),
            keep.or(keep_fp).and_then(|s| s.status.as_deref()),
            encode(&settings.options)?,
            keep_fp.map_or(0, |s| s.fingerprint_streak),
            keep_fp.and_then(|s| s.fingerprint_identity.as_deref()),
            previous.as_ref().is_some_and(|s| s.auto_excluded),
            previous.as_ref().and_then(|s| s.api_action.as_deref()),
            at
        ],
        schedule,
    )
}

fn set_many_at(db: &mut Connection, settings: &[Settings], at: i64) -> SqlResult<Vec<Schedule>> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let saved = settings
        .iter()
        .map(|item| write_schedule(&tx, item, at))
        .collect::<SqlResult<_>>()?;
    tx.commit()?;
    Ok(saved)
}

#[cfg(test)]
fn set_at(db: &mut Connection, settings: &Settings, at: i64) -> SqlResult<Schedule> {
    Ok(set_many_at(db, std::slice::from_ref(settings), at)?.remove(0))
}

fn preset_models() -> Result<HashSet<String>, String> {
    Ok(codex_wakeup::load_state_for_scheduler()?
        .model_presets
        .into_iter()
        .map(|p| p.model.trim().to_owned())
        .collect())
}

pub(super) async fn model_is_available(model: &str) -> bool {
    tokio::task::spawn_blocking(preset_models)
        .await
        .is_ok_and(|result| result.is_ok_and(|models| models.contains(model)))
}

pub async fn configure(settings: Settings) -> Result<Schedule, String> {
    Ok(configure_many(vec![settings]).await?.remove(0))
}

pub async fn configure_many(mut settings: Vec<Settings>) -> Result<Vec<Schedule>, String> {
    if settings.is_empty() {
        return Err("pelican.error.invalidRequest".into());
    }
    let mut seen = HashSet::new();
    for item in &mut settings {
        item.model = item.model.trim().to_owned();
        if !valid_account_id(&item.account_id)
            || !seen.insert(item.account_id.clone())
            || (item.enabled
                && (item.interval_minutes == 0
                    || item.model.is_empty()
                    || item.model.len() > 200
                    || !item.options.valid()
                    || !matches!(
                        item.effort.as_str(),
                        "none" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max" | "ultra"
                    )))
        {
            return Err("pelican.error.invalidRequest".into());
        }
    }
    let needs_reference = |s: &Settings| s.enabled && s.options.mode != Mode::Reasoning;
    if settings.iter().any(needs_reference) {
        let data = cache::pin(false).await?;
        if !data.detector.has_calibration() {
            return Err("pelican.error.fingerprintDataUnavailable".into());
        }
        if settings
            .iter()
            .any(|s| needs_reference(s) && data.detector.match_model(&s.model).is_none())
        {
            return Err("pelican.error.fingerprintModelUnavailable".into());
        }
    }
    // Credential reads can be slow. Keep them outside the serialized schedule write.
    let settings = store::blocking(move |_| {
        if settings.iter().any(needs_reference) {
            let models = preset_models().map_err(|_| "pelican.error.modelUnavailable")?;
            if settings
                .iter()
                .any(|s| needs_reference(s) && !models.contains(&s.model))
            {
                return Err("pelican.error.modelUnavailable".into());
            }
        }
        for item in settings.iter().filter(|s| s.enabled) {
            let account = codex_account::load_account(&item.account_id)
                .ok_or_else(|| "pelican.error.accountUnavailable".to_string())?;
            if account.id != item.account_id
                || account.is_api_key_auth()
                || account.is_web_session_auth()
            {
                return Err("pelican.error.accountUnavailable".into());
            }
        }
        Ok(settings)
    }).await?;
    let _commit = COMMIT.lock().await;
    let result = database(move |db| set_many_at(db, &settings, now())).await?;
    CHANGED.notify_one();
    Ok(result)
}

fn release_at(db: &mut Connection, id: &str) -> SqlResult<Schedule> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "UPDATE monitor_schedules SET auto_excluded=0,api_action=NULL,fp_streak=0,fp_identity=NULL,
         revision=hex(randomblob(16)) WHERE account_id=?1 AND (auto_excluded=1 OR api_action='paused')",
        [id],
    )?;
    let saved = find(&tx, id)?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
    tx.commit()?;
    Ok(saved)
}

pub async fn release(account_id: String) -> Result<Schedule, String> {
    if !valid_account_id(&account_id) {
        return Err("pelican.error.invalidRequest".into());
    }
    let _commit = COMMIT.lock().await;
    let saved = database(move |db| {
        let saved = release_at(db, &account_id)?;
        publish_actions(db)?;
        Ok(saved)
    }).await?;
    CHANGED.notify_one();
    Ok(saved)
}

pub(crate) fn retire_accounts(ids: Vec<String>) {
    let at = now();
    tauri::async_runtime::spawn(async move {
        for chunk in ids.chunks(100) {
            let commit = COMMIT.lock().await;
            let batch = chunk.to_vec();
            let result = database(move |db| {
                let tx = db.transaction()?;
                for id in batch {
                    tx.execute(
                        "DELETE FROM monitor_schedules WHERE account_id=?1 AND changed_at<=?2",
                        params![id, at],
                    )?;
                }
                tx.commit()?;
                publish_actions(db)
            })
            .await;
            if let Err(err) = result {
                logger::log_warn(&format!("[Pelican] Retire schedules: {err}"));
            }
            CHANGED.notify_one();
            drop(commit);
            tokio::task::yield_now().await;
        }
    });
}

fn read_history(db: &Connection, id: &str, before: Option<i64>, cutoff: i64) -> SqlResult<History> {
    let mut query = db.prepare("SELECT id,checked_at,model,effort,status,score,window_from,window_to,fingerprint
        FROM monitor_checks WHERE account_id=?1 AND id<?2 AND checked_at>=?3 ORDER BY id DESC LIMIT ?4")?;
    let mut items = query
        .query_map(
            params![id, before.unwrap_or(i64::MAX), cutoff, PAGE + 1],
            |row| {
                Ok(Check {
                    id: row.get(0)?,
                    checked_at: row.get(1)?,
                    model: row.get(2)?,
                    effort: row.get(3)?,
                    status: row.get(4)?,
                    score: row.get(5)?,
                    window_from: row.get(6)?,
                    window_to: row.get(7)?,
                    fingerprint: row
                        .get::<_, Option<String>>(8)?
                        .map(|v| decode(8, v))
                        .transpose()?,
                    reasoning_changed: false,
                    fingerprint_changed: false,
                })
            },
        )?
        .collect::<SqlResult<Vec<_>>>()?;
    let has_more = items.len() > PAGE;
    items.truncate(PAGE);
    Ok(History { items, has_more })
}

pub async fn history(account_id: String, before: Option<i64>) -> Result<History, String> {
    let cutoff = now() - i64::from(store::retention_days().await?) * 86_400_000;
    database(move |db| read_history(db, &account_id, before, cutoff)).await
}

// Test data, not UI copy. Vary the input without changing the operations or format.
// Only a completed, gradable answer can change the last known reasoning state.
fn challenge(at: i64) -> (String, [i64; 3]) {
    let shift = at.rem_euclid(11);
    let numbers = [7, 18, 11, 24, 13, 6, 19, 22].map(|n| n + shift);
    let transformed = numbers.map(|n| if n % 3 == 0 { n / 3 } else { 2 * n + 1 });
    let sum = transformed.iter().sum();
    let odd_positions = transformed.iter().step_by(2).sum();
    let count = transformed.iter().filter(|&&n| n > 25).count() as i64;
    let prompt = format!("Given {numbers:?}, replace each multiple of 3 by its quotient by 3, and every other number n by 2*n+1. Keep the order. For the resulting list return only a JSON array of three integers: [sum of all values, sum of values at positions 1, 3, 5 and 7 (1-based), number of values strictly greater than 25].");
    (prompt, [sum, odd_positions, count])
}

#[derive(Debug, PartialEq)]
enum Observation {
    Scored(u8),
    Unscored,
    Failed,
}

fn grade(reply: &str, expected: [i64; 3]) -> Observation {
    let text = reply.trim();
    let answer = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
        .and_then(|s| s.strip_suffix("```"))
        .unwrap_or(text)
        .trim();
    let Ok(values) = serde_json::from_str::<[i64; 3]>(answer) else {
        return Observation::Unscored;
    };
    Observation::Scored(
        values
            .into_iter()
            .zip(expected)
            .filter(|(a, b)| a == b)
            .count() as u8,
    )
}

impl Schedule {
    fn record(&mut self, observation: Observation, at: i64) -> Check {
        let was_confirmed = self.confirmed;
        let mut from = self.last_normal;
        let mut to = self.first_wrong;
        let status = match observation {
            Observation::Scored(3) => {
                let recovered = self.confirmed;
                self.last_normal = Some(at);
                self.first_wrong = None;
                self.confirmed = false;
                if recovered {
                    "recovered"
                } else {
                    from = None;
                    to = None;
                    "normal"
                }
            }
            Observation::Scored(_) => {
                self.confirmed = self.first_wrong.is_some();
                to = Some(*self.first_wrong.get_or_insert(at));
                if self.confirmed {
                    "suspect"
                } else {
                    "pending"
                }
            }
            Observation::Unscored | Observation::Failed => {
                from = None;
                to = None;
                if observation == Observation::Failed {
                    "failed"
                } else {
                    "unscored"
                }
            }
        };
        self.status = Some(status.into());
        self.checked_at = Some(at);
        Check {
            id: 0,
            checked_at: at,
            model: self.settings.model.clone(),
            effort: self.settings.effort.clone(),
            status: status.into(),
            score: match observation {
                Observation::Scored(n) => Some(n),
                _ => None,
            },
            window_from: from,
            window_to: to,
            fingerprint: None,
            reasoning_changed: was_confirmed != self.confirmed,
            fingerprint_changed: false,
        }
    }

    fn record_fingerprint(
        &mut self,
        mut reading: fingerprint::Reading,
        identity: Option<String>,
    ) -> FingerprintCheck {
        let options = &self.settings.options;
        let limit = options.consecutive;
        let valid = identity.is_some()
            && options.valid()
            && reading
                .probability
                .is_some_and(|p| (0.0..=1.0).contains(&p))
            && reading.prediction.as_ref().is_some_and(|s| !s.is_empty());
        let mut api_action = None;
        let mut auto_excluded = false;
        let mut status = "unscored";
        if valid
            && matches!(
                reading.verdict.as_str(),
                "match" | "same_family" | "mismatch" | "low_confidence"
            )
        {
            if self.fingerprint_identity != identity {
                self.fingerprint_streak = 0;
                self.fingerprint_identity = identity;
            }
            let confirmed = self.fingerprint_streak >= limit;
            if reading.verdict == "match" {
                self.fingerprint_streak = 0;
                status = if confirmed { "recovered" } else { "normal" };
            } else {
                self.fingerprint_streak = self.fingerprint_streak.saturating_add(1).min(limit);
                status = if self.fingerprint_streak >= limit {
                    "suspect"
                } else {
                    "pending"
                };
                if status == "suspect" {
                    if !confirmed && options.exclude_auto_switch {
                        self.auto_excluded = true;
                        auto_excluded = true;
                    }
                    if !confirmed && options.pause_api {
                        self.api_action = Some("paused".into());
                        api_action = self.api_action.clone();
                    }
                }
            }
        } else if reading.verdict == "failed" || reading.probability.is_some() {
            reading = fingerprint::Reading::skipped("failed");
            status = "failed";
        }
        FingerprintCheck {
            verdict: reading.verdict,
            prediction: reading.prediction,
            probability: reading.probability,
            status: status.into(),
            streak: self.fingerprint_streak,
            limit,
            with_reasoning: options.mode == Mode::Both,
            auto_excluded,
            api_action,
        }
    }
}

enum Next {
    Idle,
    Wait(Duration),
    Run(Schedule),
}

fn claim(db: &mut Connection, at: i64) -> SqlResult<Next> {
    let Some(mut job) = db
        .query_row(
            &format!(
                "SELECT {FIELDS} FROM monitor_schedules
        WHERE enabled=1 ORDER BY next_at LIMIT 1"
            ),
            [],
            schedule,
        )
        .optional()?
    else {
        return Ok(Next::Idle);
    };
    if job.next_at > at {
        return Ok(Next::Wait(Duration::from_millis(
            (job.next_at - at).min(60_000) as u64,
        )));
    }
    // Persist the next due time before network I/O. Never replay missed slots on restart.
    let next = at + i64::from(job.settings.interval_minutes) * 60_000;
    let changed = db.execute(
        "UPDATE monitor_schedules SET next_at=?1
        WHERE account_id=?2 AND enabled=1 AND revision=?3 AND next_at=?4",
        params![next, job.settings.account_id, job.revision, job.next_at],
    )?;
    if changed == 0 {
        return Ok(Next::Wait(Duration::from_millis(100)));
    }
    job.next_at = next;
    Ok(Next::Run(job))
}

#[cfg(test)]
fn complete(
    db: &mut Connection,
    job: Schedule,
    observed: Observation,
    at: i64,
    finished: i64,
) -> SqlResult<Option<Check>> {
    complete_round(db, job, observed, None, at, finished)
}

fn complete_round(
    db: &mut Connection,
    mut job: Schedule,
    observed: Observation,
    fingerprint: Option<(fingerprint::Reading, Option<String>)>,
    at: i64,
    finished: i64,
) -> SqlResult<Option<Check>> {
    let mut check = job.record(observed, at);
    if let Some((reading, identity)) =
        fingerprint.filter(|_| job.settings.options.mode != Mode::Reasoning)
    {
        let was_confirmed = job.fingerprint_streak >= job.settings.options.consecutive;
        let report = job.record_fingerprint(reading, identity);
        check.fingerprint_changed =
            report.status == "recovered" || (report.status == "suspect" && !was_confirmed);
        if !report.with_reasoning {
            check.status.clone_from(&report.status);
        }
        check.fingerprint = Some(report);
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // The next-at predicate also rejects results from a superseded occurrence.
    let updated = tx.execute(
        "UPDATE monitor_schedules SET last_normal=?1,first_wrong=?2,confirmed=?3,
        checked_at=?4,status=?5,next_at=?6,revision=hex(randomblob(16)),
        fp_streak=?10,fp_identity=?11,auto_excluded=?12,api_action=?13
        WHERE account_id=?7 AND enabled=1 AND revision=?8 AND next_at=?9",
        params![
            job.last_normal,
            job.first_wrong,
            job.confirmed,
            at,
            check.status,
            if finished >= job.next_at {
                finished + i64::from(job.settings.interval_minutes) * 60_000
            } else {
                job.next_at
            },
            job.settings.account_id,
            job.revision,
            job.next_at,
            job.fingerprint_streak,
            job.fingerprint_identity,
            job.auto_excluded,
            job.api_action
        ],
    )?;
    if updated == 0 {
        return Ok(None);
    }
    tx.execute("INSERT INTO monitor_checks(account_id,checked_at,model,effort,status,score,window_from,window_to,fingerprint)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)", params![job.settings.account_id,at,check.model,
        check.effort,check.status,check.score,check.window_from,check.window_to,
        check.fingerprint.as_ref().map(encode).transpose()?])?;
    check.id = tx.last_insert_rowid();
    tx.commit()?;
    let apply_api = check
        .fingerprint
        .as_ref()
        .is_some_and(|fp| fp.api_action.is_some());
    Ok((check.reasoning_changed || check.fingerprint_changed || apply_api).then_some(check))
}

fn reasoning_message(check: &Check, locale: &str) -> String {
    let format_time = |time| {
        chrono::DateTime::from_timestamp_millis(time)
            .map(|t| {
                t.with_timezone(&chrono::Local)
                    .format("%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_default()
    };
    let status = i18n::translate(locale, &format!("pelicanMonitor.{}", check.status), &[]);
    let time = match (check.status.as_str(), check.window_from, check.window_to) {
        ("suspect", Some(start), Some(end)) => {
            format!("{} – {}", format_time(start), format_time(end))
        }
        ("suspect", _, Some(end)) => format_time(end),
        _ => format_time(check.checked_at),
    };
    format!("{status} · {time}")
}

fn should_notify(check: &Check, options: &Options) -> bool {
    (options.mode == Mode::Reasoning || options.notify)
        && (check.reasoning_changed || check.fingerprint_changed)
}

fn message(check: &Check, locale: &str, previous: &Schedule) -> String {
    let mut lines = Vec::new();
    if check.reasoning_changed {
        lines.push(reasoning_message(check, locale));
    }
    if let Some(fp) = check
        .fingerprint
        .as_ref()
        .filter(|_| check.fingerprint_changed)
    {
        let t = |key: &str| i18n::translate(locale, key, &[]);
        let status = t(&format!("pelicanMonitor.{}", fp.status));
        let verdict = t(&format!("pelican.fingerprint.verdict.{}", fp.verdict));
        let prediction = fp.prediction.as_deref().unwrap_or("—");
        let confidence = fp
            .probability
            .map(|v| format!("{:.1}%", v * 100.0))
            .unwrap_or_default();
        lines.push(format!(
            "{status} · {verdict} · {} → {prediction} · {confidence}",
            check.model
        ));
        if fp.auto_excluded || (fp.status == "recovered" && previous.auto_excluded) {
            lines.push(t("pelicanMonitor.excluded"));
        }
        if let Some(action) = &fp.api_action {
            lines.push(t(&format!("pelicanMonitor.api.{action}")));
        }
        if fp.status == "recovered" && previous.api_action.as_deref() == Some("paused") {
            lines.push(t("pelicanMonitor.manualRecovery"));
        }
    }
    lines.join("\n")
}

// Only a stable, exact account identity may contribute evidence. Token refresh
// does not change it. Never store the email, raw identity or any token here.
pub(crate) fn current_identity(id: &str) -> Option<String> {
    use sha2::{Digest, Sha256};
    if !valid_account_id(id) {
        return None;
    }
    let a = codex_account::load_account(id)?;
    if a.id != id || a.is_api_key_auth() || a.is_web_session_auth() {
        return None;
    }
    let value = serde_json::json!([
        a.id,
        a.created_at,
        a.email,
        a.user_id,
        a.account_id,
        a.organization_id
    ]);
    Some(format!(
        "{:x}",
        Sha256::digest(value.to_string().as_bytes())
    ))
}

type RoundResult = (Observation, Option<(fingerprint::Reading, Option<String>)>);

async fn observe(settings: &Settings, at: i64) -> RoundResult {
    let options = &settings.options;
    let reasoning = if options.mode == Mode::Fingerprint {
        Observation::Unscored
    } else {
        reasoning_check(settings, at).await
    };
    if options.mode == Mode::Reasoning {
        return (reasoning, None);
    }
    let id = settings.account_id.clone();
    let identity = tokio::task::spawn_blocking(move || current_identity(&id))
        .await
        .ok()
        .flatten();
    let reading = if identity.is_some() && options.valid() {
        tokio::time::timeout(
            Duration::from_secs(300),
            Box::pin(fingerprint::scheduled(
                &settings.account_id,
                &settings.model,
                &settings.effort,
                options.minimum_confidence,
            )),
        )
        .await
        .ok()
        .and_then(Result::ok)
    } else {
        None
    };
    (
        reasoning,
        Some((
            reading.unwrap_or_else(|| fingerprint::Reading::skipped("failed")),
            identity,
        )),
    )
}

async fn reasoning_check(settings: &Settings, at: i64) -> Observation {
    let (prompt, answer) = challenge(at);
    let (_cancel, receiver) = watch::channel(false);
    match codex_local_access::run_pelican_chat(
        &settings.account_id,
        &settings.model,
        &settings.effort,
        &prompt,
        receiver,
        |_| {},
    )
    .await
    {
        Ok(out) => grade(&out.reply, answer),
        Err(_) => Observation::Failed,
    }
}

async fn commit_observation(
    saved: Schedule,
    observed: RoundResult,
    at: i64,
) -> Result<Option<Check>, String> {
    let (reasoning, mut fp) = observed;
    let _commit = COMMIT.lock().await;
    database(move |db| {
        if let Some((reading, before)) = &mut fp {
            if reading.probability.is_some() && *before != current_identity(&saved.settings.account_id) {
                *reading = fingerprint::Reading::skipped("failed");
            }
        }
        let result = complete_round(db, saved, reasoning, fp, at, now())?;
        if result.as_ref().and_then(|c| c.fingerprint.as_ref()).is_some_and(|fp|
            fp.api_action.is_some() || fp.auto_excluded) {
            publish_actions(db)?;
        }
        Ok(result)
    }).await
}

async fn run(app: &AppHandle, job: Schedule, at: i64) -> Result<(), String> {
    let settings = &job.settings;
    let account_id = settings.account_id.clone();
    let frozen = tokio::task::spawn_blocking(move || codex_account::is_account_frozen(&account_id))
        .await
        .unwrap_or(false);
    if frozen {
        logger::log_info(&format!(
            "[Pelican] 账号已静置，跳过本次定时测智: account_id={}",
            settings.account_id
        ));
        return Ok(());
    }
    let mut request = Box::pin(observe(settings, at));
    let observed = loop {
        tokio::select! {
            biased;
            _ = CHANGED.notified() => {
                let id = settings.account_id.clone();
                let current = database(move |db| find(db, &id)).await?;
                if !current.is_some_and(|s| s.revision==job.revision && s.next_at==job.next_at) {
                    return Ok(());
                }
            }
            result = &mut request => break result,
        }
    };
    drop(request);
    let id = settings.account_id.clone();
    let alert = commit_observation(job.clone(), observed, at).await?;
    let _ = app.emit("codex://pelican-monitor", &id);
    if let Some(check) = alert.filter(|c| should_notify(c, &settings.options)) {
        let app = app.clone();
        tokio::task::spawn_blocking(move || {
            let locale = config::get_user_config().language;
            let title = i18n::translate(&locale, "pelican.title", &[]);
            let owner = codex_account::load_account(&id)
                .filter(|account| account.email.contains('@'))
                .map(|account| logger::mask_email(&account.email));
            let suffix = &id[id.len().saturating_sub(6)..]; // valid_account_id permits only ASCII
            let title = match owner {
                Some(label) => format!("{title} · {label} · #{suffix}"),
                None => format!("{title} · #{suffix}"),
            };
            if let Err(err) = app
                .notification()
                .builder()
                .title(title)
                .body(message(&check, &locale, &job))
                .show()
            {
                logger::log_warn(&format!("[Pelican] Schedule notification: {err}"));
            }
        });
    }
    let cutoff = now() - i64::from(store::retention_days().await?) * 86_400_000;
    database(move |db| expire(db, cutoff)).await?;
    Ok(())
}

pub fn start(app: AppHandle) {
    START.call_once(move || {
        tauri::async_runtime::spawn(async move {
            let mut restored = false;
            loop {
                let at = now();
                // Serialize the initial publication with release and retirement as well.
                let next = if !restored {
                    let _commit = COMMIT.lock().await;
                    let next = database(move |db| {
                        publish_actions(db)?;
                        claim(db, at)
                    }).await;
                    restored = next.is_ok();
                    next
                } else {
                    database(move |db| claim(db, at)).await
                };
                let result = match next {
                    Ok(Next::Idle) => { CHANGED.notified().await; continue; }
                    Ok(Next::Wait(delay)) => {
                        tokio::select! { _=CHANGED.notified()=>{}, _=tokio::time::sleep(delay)=>{} }
                        continue;
                    }
                    Ok(Next::Run(job)) => run(&app, job, at).await,
                    Err(err) => Err(err),
                };
                if let Err(err) = result {
                    logger::log_warn(&format!("[Pelican] Schedule: {err}"));
                    tokio::select! { _=CHANGED.notified()=>{}, _=tokio::time::sleep(Duration::from_secs(60))=>{} }
                } else {
                    tokio::task::yield_now().await;
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings {
            account_id: "a".into(),
            enabled: true,
            interval_minutes: 5,
            model: "fixture".into(),
            effort: "medium".into(),
            options: Options::default(),
        }
    }

    fn fixture() -> Connection {
        let mut db = Connection::open_in_memory().unwrap();
        initialize(&db).unwrap();
        assert!(matches!(claim(&mut db, 0).unwrap(), Next::Idle));
        set_at(&mut db, &settings(), 0).unwrap();
        db
    }

    fn take(db: &mut Connection, at: i64) -> Schedule {
        let Next::Run(job) = claim(db, at).unwrap() else {
            panic!("not due")
        };
        job
    }

    fn fp_settings() -> Settings {
        Settings {
            options: Options {
                mode: Mode::Fingerprint,
                exclude_auto_switch: true,
                pause_api: true,
                ..Options::default()
            },
            ..settings()
        }
    }

    fn reading(verdict: &str) -> fingerprint::Reading {
        if !matches!(
            verdict,
            "match" | "same_family" | "low_confidence" | "mismatch"
        ) {
            return fingerprint::Reading::skipped(verdict);
        }
        fingerprint::Reading {
            verdict: verdict.into(),
            prediction: Some(
                if verdict == "match" {
                    "fixture"
                } else {
                    "other"
                }
                .into(),
            ),
            probability: Some(if verdict == "low_confidence" {
                0.25
            } else {
                0.90
            }),
        }
    }

    fn fp_round(db: &mut Connection, verdict: &str) -> Option<Check> {
        let at = find(db, "a").unwrap().unwrap().next_at;
        let job = take(db, at);
        complete_round(
            db,
            job,
            Observation::Unscored,
            Some((reading(verdict), Some("identity-a".into()))),
            at,
            at + 1,
        )
        .unwrap()
    }

    #[test]
    fn fingerprint_default_is_notify_only_and_does_not_require_a_gateway() {
        let mut db = fixture();
        let mut cfg = settings();
        cfg.options.mode = Mode::Fingerprint;
        set_at(&mut db, &cfg, 0).unwrap();
        for _ in 0..2 { assert!(fp_round(&mut db, "mismatch").is_none()); }
        let alert = fp_round(&mut db, "low_confidence").unwrap();
        assert!(should_notify(&alert, &cfg.options));
        assert!(read_actions(&db).unwrap().api.is_empty());
        assert!(read_actions(&db).unwrap().automatic.is_empty());
    }

    #[test]
    fn fingerprint_third_valid_anomaly_survives_restart_and_recovers_only_manually() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.sqlite3");
        let mut db = Connection::open(&path).unwrap();
        initialize(&db).unwrap();
        set_at(&mut db, &fp_settings(), 0).unwrap();
        assert!(fp_round(&mut db, "mismatch").is_none());
        assert!(fp_round(&mut db, "low_confidence").is_none());
        for why in [
            "failed",
            "unlisted",
            "not_model",
            "unscorable",
            "uncalibrated",
        ] {
            assert!(fp_round(&mut db, why).is_none());
            let state = find(&db, "a").unwrap().unwrap();
            assert_eq!(state.fingerprint_streak, 2);
            assert!(!state.auto_excluded && state.api_action.is_none());
        }
        drop(db);
        let mut db = Connection::open(&path).unwrap();
        initialize(&db).unwrap();
        let mut alert = fp_round(&mut db, "same_family").unwrap();
        assert!(alert.fingerprint_changed && !alert.reasoning_changed);
        let fp = alert.fingerprint.as_mut().unwrap();
        assert_eq!(fp.streak, 3);
        assert!(fp.auto_excluded);
        assert_eq!(fp.api_action.as_deref(), Some("paused"));
        assert!(read_actions(&db).unwrap().api.contains("a"));
        let confirmed = find(&db, "a").unwrap().unwrap();
        let text = message(&alert, "zh-CN", &confirmed);
        assert!(text.contains("fixture → other") && text.contains("90.0%"));
        assert!(text.contains("已暂停 API 派发"));
        assert!(should_notify(&alert, &confirmed.settings.options));
        assert!(!should_notify(
            &alert,
            &Options {
                notify: false,
                mode: Mode::Fingerprint,
                ..Options::default()
            }
        ));
        assert!(fp_round(&mut db, "mismatch").is_none());
        assert!(fp_round(&mut db, "failed").is_none());
        let recovered = fp_round(&mut db, "match").unwrap();
        assert_eq!(recovered.status, "recovered");
        let text = message(&recovered, "zh-CN", &confirmed);
        assert!(text.contains("已排除自动切号") && text.contains("手动解除"));
        let untouched = Schedule {
            auto_excluded: false,
            api_action: None,
            ..confirmed
        };
        let text = message(&recovered, "zh-CN", &untouched);
        assert!(!text.contains("自动切号") && !text.contains("手动解除"));
        assert!(fp_round(&mut db, "match").is_none());
        assert_eq!(read_exclusions(&db).unwrap(), HashSet::from(["a".into()]));
        let history = read_history(&db, "a", None, 0).unwrap();
        assert_eq!(
            history.items[4]
                .fingerprint
                .as_ref()
                .unwrap()
                .api_action
                .as_deref(),
            Some("paused")
        );
        assert!(!encode(&history).unwrap().contains("identity-a"));
        clear_history(&db).unwrap();
        set_at(
            &mut db,
            &Settings {
                enabled: false,
                ..fp_settings()
            },
            80_000_000,
        )
        .unwrap();
        assert!(read_exclusions(&db).unwrap().contains("a"));
        let released = release_at(&mut db, "a").unwrap();
        assert!(!released.auto_excluded && released.fingerprint_streak == 0);
        assert!(released.api_action.is_none());
        assert!(read_actions(&db).unwrap().api.is_empty());
        assert!(read_exclusions(&db).unwrap().is_empty());
    }

    #[test]
    fn fingerprint_normal_resets_and_superseded_or_duplicate_results_cannot_act() {
        let mut db = Connection::open_in_memory().unwrap();
        initialize(&db).unwrap();
        set_at(&mut db, &fp_settings(), 0).unwrap();
        for verdict in [
            "mismatch",
            "low_confidence",
            "match",
            "same_family",
            "mismatch",
        ] {
            assert!(fp_round(&mut db, verdict).is_none());
        }
        let next = find(&db, "a").unwrap().unwrap().next_at;
        let old = take(&mut db, next);
        let changed = set_at(
            &mut db,
            &Settings {
                model: "new".into(),
                ..fp_settings()
            },
            next + 1,
        )
        .unwrap();
        assert_eq!(changed.fingerprint_streak, 0);
        let bad = || Some((reading("mismatch"), Some("identity-a".into())));
        assert!(
            complete_round(&mut db, old, Observation::Unscored, bad(), next, next + 2)
                .unwrap()
                .is_none()
        );
        let first = take(&mut db, changed.next_at);
        for _ in 0..2 {
            assert!(complete_round(
                &mut db,
                first.clone(),
                Observation::Unscored,
                bad(),
                changed.next_at,
                changed.next_at + 1
            )
            .unwrap()
            .is_none());
        }
        assert_eq!(find(&db, "a").unwrap().unwrap().fingerprint_streak, 1);
        assert!(fp_round(&mut db, "low_confidence").is_none());
        let at = find(&db, "a").unwrap().unwrap().next_at;
        let late = take(&mut db, at);
        set_at(
            &mut db,
            &Settings {
                enabled: false,
                ..fp_settings()
            },
            at + 1,
        )
        .unwrap();
        assert!(
            complete_round(&mut db, late, Observation::Unscored, bad(), at, at + 2)
                .unwrap()
                .is_none()
        );
        assert!(read_exclusions(&db).unwrap().is_empty());
        assert!(find(&db, "a").unwrap().unwrap().api_action.is_none());
    }

    #[test]
    fn fingerprint_counters_are_per_identity_and_independent_of_reasoning() {
        let mut db = Connection::open_in_memory().unwrap();
        initialize(&db).unwrap();
        let cfg = Settings {
            options: Options {
                mode: Mode::Both,
                consecutive: 4,
                exclude_auto_switch: true,
                pause_api: true,
                ..Options::default()
            },
            ..settings()
        };
        set_at(&mut db, &cfg, 0).unwrap();
        for (i, identity) in ["one", "one", "one", "two", "two", "two", "two"]
            .into_iter()
            .enumerate()
        {
            let at = i as i64 * 300_000;
            let job = take(&mut db, at);
            let event = complete_round(
                &mut db,
                job,
                Observation::Scored(0),
                Some((reading("mismatch"), Some(identity.into()))),
                at,
                at + 1,
            )
            .unwrap();
            let state = find(&db, "a").unwrap().unwrap();
            assert_eq!(state.confirmed, i >= 1);
            assert_eq!(state.auto_excluded, i == 6);
            assert_eq!(state.api_action.is_some(), i == 6);
            assert_eq!(event.is_some(), i == 1 || i == 6);
        }
        let mut other = cfg;
        other.account_id = "a-other".into();
        let state = set_at(&mut db, &other, 0).unwrap();
        assert_eq!(state.fingerprint_streak, 0);
        assert!(!state.confirmed && !state.auto_excluded && state.api_action.is_none());
    }

    #[test]
    fn fingerprint_policy_and_optional_actions_are_independent() {
        for (switch, api) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut db = Connection::open_in_memory().unwrap();
            initialize(&db).unwrap();
            let mut cfg = fp_settings();
            cfg.options.exclude_auto_switch = switch;
            cfg.options.pause_api = api;
            set_at(&mut db, &cfg, 0).unwrap();
            assert!(fp_round(&mut db, "mismatch").is_none());
            assert!(fp_round(&mut db, "mismatch").is_none());
            cfg.interval_minutes = 7;
            assert_eq!(
                set_at(&mut db, &cfg, 800_000).unwrap().fingerprint_streak,
                2
            );
            cfg.options.minimum_confidence = 85;
            assert_eq!(
                set_at(&mut db, &cfg, 900_000).unwrap().fingerprint_streak,
                0
            );
            for _ in 0..2 {
                assert!(fp_round(&mut db, "mismatch").is_none());
            }
            let mut event = fp_round(&mut db, "mismatch").unwrap();
            let report = event.fingerprint.as_mut().unwrap();
            assert_eq!(report.auto_excluded, switch);
            assert_eq!(report.api_action.is_some(), api);
            let actions = read_actions(&db).unwrap();
            assert_eq!(actions.automatic.contains("a"), switch);
            assert_eq!(actions.api.contains("a"), api);
            assert!(fp_round(&mut db, "failed").is_none());
            assert!(fp_round(&mut db, "mismatch").is_none());
            release_at(&mut db, "a").unwrap();
            assert!(read_actions(&db).unwrap().api.is_empty());
        }
        for (minimum_confidence, consecutive) in [(0, 3), (101, 3), (75, 0), (75, 2), (75, 101)] {
            assert!(!Options {
                minimum_confidence,
                consecutive,
                ..Options::default()
            }
            .valid());
        }
    }

    #[test]
    fn fingerprint_actions_suspend_dispatch_and_restore_without_rewriting_members() {
        let Some(_root) = crate::modules::account_storage_tests::isolated_data(concat!(
            module_path!(), "::fingerprint_actions_suspend_dispatch_and_restore_without_rewriting_members"
        )) else { return };
        let mut db = Connection::open_in_memory().unwrap();
        initialize(&db).unwrap();
        let mut cfg = fp_settings();
        cfg.options.exclude_auto_switch = true;
        cfg.options.pause_api = true;
        set_at(&mut db, &cfg, 0).unwrap();
        let pool = serde_json::from_value(serde_json::json!({
            "enabled":true, "port":0, "apiKey":"", "accountIds":["a","b"],
            "officialAccountBindings":{"a":"oauth"}, "pausedAccountIds":["b"],
            "createdAt":0, "updatedAt":0
        })).unwrap();
        let original = serde_json::to_value(&pool).unwrap();
        let paused = |id| codex_local_access::service_account_paused(&pool, id);
        for _ in 0..3 { fp_round(&mut db, "mismatch"); }
        publish_actions(&db).unwrap();
        let snapshot = auto_switch_exclusions();
        assert!(paused("a") && paused("b") && snapshot.contains("a"));
        assert!(!paused("other"));
        release_at(&mut db, "a").unwrap();
        publish_actions(&db).unwrap();
        assert!(!paused("a") && paused("b") && !auto_switch_exclusions().contains("a"));
        assert!(snapshot.contains("a"));
        assert_eq!(original, serde_json::to_value(&pool).unwrap());
    }

    #[test]
    fn existing_reasoning_schedules_and_history_migrate_without_opt_in() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE monitor_schedules(
            account_id TEXT PRIMARY KEY,enabled INTEGER,interval_minutes INTEGER,model TEXT,effort TEXT,
            next_at INTEGER,revision TEXT,changed_at INTEGER,last_normal INTEGER,first_wrong INTEGER,
            confirmed INTEGER,checked_at INTEGER,status TEXT);
            INSERT INTO monitor_schedules VALUES('a',1,5,'fixture','medium',300000,'old',0,1,2,1,3,'suspect');
            CREATE TABLE monitor_checks(id INTEGER PRIMARY KEY,account_id TEXT,checked_at INTEGER,
            model TEXT,effort TEXT,status TEXT,score INTEGER,window_from INTEGER,window_to INTEGER);
            INSERT INTO monitor_checks VALUES(1,'a',3,'fixture','medium','suspect',1,1,2);").unwrap();
        initialize(&db).unwrap();
        initialize(&db).unwrap();
        let old = find(&db, "a").unwrap().unwrap();
        assert_eq!(old.settings, settings());
        assert!(old.confirmed && !old.auto_excluded);
        assert!(old.api_action.is_none());
        let history = read_history(&db, "a", None, 0).unwrap();
        assert!(history.items[0].fingerprint.is_none());
        assert_eq!(history.items[0].score, Some(1));
    }

    #[test]
    fn objective_check_requires_three_gradable_integers() {
        // [15,6,23,8,27,2,39,45]
        let (_, expected) = challenge(0);
        assert_eq!(expected, [165, 104, 3]);
        assert_eq!(
            grade("```json\n[165,104,3]\n```", expected),
            Observation::Scored(3)
        );
        assert_eq!(grade("[165,104,0]", expected), Observation::Scored(2));
        assert_eq!(grade("[165,104]", expected), Observation::Unscored);
        assert_eq!(grade("upstream failure", expected), Observation::Unscored);
        assert_ne!(challenge(60_000).0, challenge(0).0);
    }

    #[test]
    fn confirmation_keeps_original_window_across_errors_and_only_notifies_on_transitions() {
        let mut db = fixture();
        let mut run = |at, observation| {
            let job = take(&mut db, at);
            complete(&mut db, job, observation, at, at + 100).unwrap()
        };
        assert!(run(0, Observation::Scored(3)).is_none());
        assert!(run(1_800_000, Observation::Scored(2)).is_none());
        let notice = run(2_100_000, Observation::Scored(1)).unwrap();
        assert_eq!(
            (notice.window_from, notice.window_to),
            (Some(0), Some(1_800_000))
        );
        assert_eq!(notice.status, "suspect");
        assert!(run(2_400_000, Observation::Failed).is_none());
        assert!(run(2_700_000, Observation::Unscored).is_none());
        assert!(run(3_000_000, Observation::Scored(2)).is_none());
        let recovery = run(3_300_000, Observation::Scored(3)).unwrap();
        assert_eq!(recovery.status, "recovered");
        assert_eq!(recovery.checked_at, 3_300_000);
        assert!(run(3_600_000, Observation::Scored(3)).is_none());
        let checks = read_history(&db, "a", None, 0).unwrap();
        assert_eq!(checks.items.len(), 8);
        assert_eq!(checks.items[6].status, "pending");
        assert_eq!(checks.items[3].status, "unscored");
        assert_eq!(checks.items[4].status, "failed");
        let saved = find(&db, "a").unwrap().unwrap();
        assert!(!saved.confirmed && saved.first_wrong.is_none());
        assert_eq!(saved.last_normal, Some(3_600_000));
    }

    #[test]
    fn first_failure_without_baseline_and_an_unconfirmed_recovery_do_not_invent_an_interval() {
        let mut db = fixture();
        let mut schedule = take(&mut db, 0);
        let first = schedule.record(Observation::Scored(1), 5);
        assert_eq!(first.window_from, None);
        assert_eq!(first.window_to, Some(5));
        assert_eq!(schedule.record(Observation::Scored(3), 10).status, "normal");
        assert_eq!(
            schedule.record(Observation::Scored(2), 15).window_from,
            Some(10)
        );
        let _ = schedule.record(Observation::Failed, 20);
        assert_eq!(
            schedule.record(Observation::Scored(1), 25).window_to,
            Some(15)
        );
    }

    #[test]
    fn claim_survives_restart_no_catch_up_and_stale_results_cannot_overwrite_newer_settings() {
        let mut db = fixture();
        let first = take(&mut db, 30);
        initialize(&db).unwrap();
        assert!(matches!(claim(&mut db, 60).unwrap(), Next::Wait(_)));
        set_at(&mut db, &settings(), 80).unwrap();
        assert_eq!(find(&db, "a").unwrap().unwrap().next_at, 300_030);
        let next = take(&mut db, 3_000_000);
        assert_eq!(next.next_at, 3_300_000);
        complete(&mut db, first, Observation::Scored(1), 30, 3_000_005).unwrap();
        set_at(
            &mut db,
            &Settings {
                enabled: false,
                ..settings()
            },
            3_000_010,
        )
        .unwrap();
        complete(&mut db, next, Observation::Scored(3), 3_000_000, 3_000_020).unwrap();
        assert!(matches!(claim(&mut db, 60_000_000).unwrap(), Next::Idle));
        assert!(read_history(&db, "a", None, 0).unwrap().items.is_empty());
    }

    #[test]
    fn account_and_model_boundaries_cursor_pagination_retention_and_clear() {
        let mut db = fixture();
        for n in 0..45 {
            let at = n * 300_000;
            let job = take(&mut db, at);
            complete(&mut db, job.clone(), Observation::Scored(3), at, at).unwrap();
            complete(&mut db, job, Observation::Scored(0), at, at).unwrap();
        }
        let first = read_history(&db, "a", None, 0).unwrap();
        assert_eq!(first.items.len(), PAGE);
        assert!(first.has_more);
        let last = read_history(&db, "a", Some(first.items.last().unwrap().id), 0).unwrap();
        assert_eq!(last.items.len(), 5);
        assert!(!last.has_more);
        assert!(read_history(&db, "b", None, 0).unwrap().items.is_empty());
        assert_eq!(expire(&db, 1_500_000).unwrap(), 5);
        let changed = set_at(
            &mut db,
            &Settings {
                model: "new".into(),
                ..settings()
            },
            18_000_000,
        )
        .unwrap();
        assert!(changed.last_normal.is_none());
        let late = take(&mut db, changed.next_at);
        clear_history(&db).unwrap();
        complete(
            &mut db,
            late,
            Observation::Scored(3),
            changed.next_at,
            changed.next_at + 20,
        )
        .unwrap();
        assert!(read_history(&db, "a", None, 0).unwrap().items.is_empty());
        assert!(find(&db, "a").unwrap().unwrap().settings.enabled);
    }
}
