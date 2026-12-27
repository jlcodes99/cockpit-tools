//! Opt-in scheduled reasoning checks. The scheduler never starts a manual batch,
//! switches accounts, or stores prompts, raw replies or authentication errors.
use super::{now, store, valid_account_id};
use crate::modules::{codex_account, codex_local_access, config, i18n, logger};
use rusqlite::{params, Connection, OptionalExtension, Result as SqlResult, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::sync::Once;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::{watch, Notify};

static START: Once = Once::new();
static CHANGED: Notify = Notify::const_new();
const PAGE: usize = 40;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    account_id: String,
    enabled: bool,
    interval_minutes: u32,
    model: String,
    effort: String,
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
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct History {
    items: Vec<Check>,
    has_more: bool,
}

pub(super) fn initialize(db: &Connection) -> SqlResult<()> {
    db.execute_batch(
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
    )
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
        checked_at=NULL, status=NULL, revision=hex(randomblob(16))",
        [],
    )?;
    tx.commit()?;
    CHANGED.notify_one();
    Ok(())
}

const FIELDS: &str = "account_id,enabled,interval_minutes,model,effort,next_at,revision,
    last_normal,first_wrong,confirmed,checked_at,status";

fn schedule(row: &rusqlite::Row<'_>) -> SqlResult<Schedule> {
    Ok(Schedule {
        settings: Settings {
            account_id: row.get(0)?,
            enabled: row.get(1)?,
            interval_minutes: row.get(2)?,
            model: row.get(3)?,
            effort: row.get(4)?,
        },
        next_at: row.get(5)?,
        revision: row.get(6)?,
        last_normal: row.get(7)?,
        first_wrong: row.get(8)?,
        confirmed: row.get(9)?,
        checked_at: row.get(10)?,
        status: row.get(11)?,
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

fn set_at(db: &mut Connection, settings: &Settings, at: i64) -> SqlResult<Schedule> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let id = &settings.account_id;
    let previous = find(&tx, id)?;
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
    let next = if previous.as_ref().is_some_and(|s| s.settings.enabled) && settings.enabled {
        at + i64::from(settings.interval_minutes) * 60_000
    } else {
        at
    };
    let saved = tx.query_row(
        &format!(
            "INSERT OR REPLACE INTO monitor_schedules
        ({FIELDS},changed_at) VALUES(?1,?2,?3,?4,?5,?6,hex(randomblob(16)),?7,?8,?9,?10,?11,?12)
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
            keep.and_then(|s| s.checked_at),
            keep.and_then(|s| s.status.as_deref()),
            at
        ],
        schedule,
    )?;
    tx.commit()?;
    Ok(saved)
}

pub async fn configure(mut settings: Settings) -> Result<Schedule, String> {
    settings.model = settings.model.trim().to_string();
    if !valid_account_id(&settings.account_id)
        || settings.interval_minutes == 0
        || settings.model.is_empty()
        || settings.model.len() > 200
        || !matches!(
            settings.effort.as_str(),
            "none" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max" | "ultra"
        )
    {
        return Err("pelican.error.invalidRequest".into());
    }
    let result = store::blocking(move |root| {
        if settings.enabled {
            let account = codex_account::load_account(&settings.account_id)
                .ok_or_else(|| "pelican.error.accountUnavailable".to_string())?;
            if account.is_api_key_auth() || account.is_web_session_auth() {
                return Err("pelican.error.accountUnavailable".into());
            }
        }
        set_at(&mut store::open(&root)?, &settings, now()).map_err(store::storage_error)
    })
    .await?;
    CHANGED.notify_one();
    Ok(result)
}

pub(crate) fn retire_accounts(ids: Vec<String>) {
    let at = now();
    tauri::async_runtime::spawn(async move {
        for chunk in ids.chunks(100) {
            let batch = chunk.to_vec();
            let result = database(move |db| {
                let tx = db.transaction()?;
                for id in batch {
                    tx.execute(
                        "DELETE FROM monitor_schedules WHERE account_id=?1 AND changed_at<=?2",
                        params![id, at],
                    )?;
                }
                tx.commit()
            })
            .await;
            if let Err(err) = result {
                logger::log_warn(&format!("[Pelican] Retire schedules: {err}"));
            }
            CHANGED.notify_one();
            tokio::task::yield_now().await;
        }
    });
}

fn read_history(db: &Connection, id: &str, before: Option<i64>, cutoff: i64) -> SqlResult<History> {
    let mut query = db.prepare("SELECT id,checked_at,model,effort,status,score,window_from,window_to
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

fn complete(
    db: &mut Connection,
    mut job: Schedule,
    observed: Observation,
    at: i64,
    finished: i64,
) -> SqlResult<Option<Check>> {
    let confirmed_before = job.confirmed;
    let check = job.record(observed, at);
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // The next-at predicate also rejects results from a superseded occurrence.
    let updated = tx.execute(
        "UPDATE monitor_schedules SET last_normal=?1,first_wrong=?2,confirmed=?3,
        checked_at=?4,status=?5,next_at=?6,revision=hex(randomblob(16))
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
            job.next_at
        ],
    )?;
    if updated == 0 {
        return Ok(None);
    }
    tx.execute("INSERT INTO monitor_checks(account_id,checked_at,model,effort,status,score,window_from,window_to)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8)", params![job.settings.account_id,at,check.model,
        check.effort,check.status,check.score,check.window_from,check.window_to])?;
    tx.commit()?;
    Ok((confirmed_before != job.confirmed).then_some(check))
}

fn message(check: &Check, locale: &str) -> String {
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

async fn run(app: &AppHandle, job: Schedule, at: i64) -> Result<(), String> {
    let (prompt, answer) = challenge(at);
    let (_cancel, receiver) = watch::channel(false);
    let settings = &job.settings;
    let request = codex_local_access::run_pelican_chat(
        &settings.account_id,
        &settings.model,
        &settings.effort,
        &prompt,
        receiver,
        |_| {},
    );
    tokio::pin!(request);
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
            result = &mut request => break match result {
                Ok(out) => grade(&out.reply,answer),
                Err(_) => Observation::Failed,
            },
        }
    };
    let id = settings.account_id.clone();
    let saved = job.clone();
    let alert = database(move |db| complete(db, saved, observed, at, now())).await?;
    let _ = app.emit("codex://pelican-monitor", &id);
    if let Some(check) = alert {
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
                .body(message(&check, &locale))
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
            loop {
                let at = now();
                let result = match database(move |db| claim(db, at)).await {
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
