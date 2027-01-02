//! One durable queue per reset. Only the task lease owner may recover or claim work.
use super::{
    is_staggered_quota_reset,
    run_store::{error, RunStore},
    CodexWakeupStaggerProgress, CodexWakeupState, CodexWakeupTask,
};
use crate::models::codex::{CodexAccount, CodexQuota};
use crate::modules::{codex_account, codex_wakeup_scheduler};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub(super) const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS stagger_rounds (
        round_id TEXT PRIMARY KEY, task_id TEXT NOT NULL, config_hash TEXT NOT NULL,
        anchor_account_id TEXT NOT NULL, anchor_reset_at INTEGER NOT NULL,
        status TEXT NOT NULL, last_dispatch_at INTEGER,
        UNIQUE(task_id, anchor_account_id, anchor_reset_at)
    );
    CREATE UNIQUE INDEX IF NOT EXISTS stagger_active ON stagger_rounds(task_id)
        WHERE status = 'active';
    CREATE TABLE IF NOT EXISTS stagger_items (
        round_id TEXT NOT NULL REFERENCES stagger_rounds(round_id),
        position INTEGER NOT NULL, account_id TEXT NOT NULL, planned_at INTEGER NOT NULL,
        status TEXT NOT NULL, claim_id TEXT UNIQUE, claimed_at INTEGER,
        dispatched_at INTEGER, result_code TEXT,
        UNIQUE(round_id, position), UNIQUE(round_id, account_id)
    );
    CREATE TABLE IF NOT EXISTS stagger_anchor_state (
        task_id TEXT NOT NULL, anchor_account_id TEXT NOT NULL, config_hash TEXT NOT NULL,
        last_reset_at INTEGER NOT NULL, primary_at INTEGER, secondary_at INTEGER,
        PRIMARY KEY(task_id, anchor_account_id)
    );";

const DRIFT_WAIT_WINDOW_SECS: i64 = 15 * 60;

fn config_hash(task: &CodexWakeupTask) -> String {
    let normalized = super::normalize_task(task);
    let bytes = serde_json::to_vec(&(
        &normalized.account_ids,
        &normalized.schedule,
        &normalized.model,
        &normalized.model_reasoning_effort,
        &normalized.prompt,
        &normalized.execution_mode,
    ))
    .expect("serializable wakeup settings");
    format!("{:x}", Sha256::digest(bytes))
}

fn interval(task: &CodexWakeupTask) -> i64 {
    i64::from(task.schedule.account_stagger_minutes.unwrap_or_default()) * 60
}

// The gateway's credit predicate is private. Use the same raw quota fields,
// including workspace spend controls. Reset coupons are not spendable credits.
fn usable_credits(quota: &CodexQuota) -> bool {
    use serde_json::Value;
    fn field<'a>(v: &'a Value, key: &str) -> &'a Value {
        v.as_object()
            .and_then(|m| m.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)))
            .map_or(&Value::Null, |(_, value)| value)
    }
    fn number(v: &Value) -> Option<f64> {
        v.as_f64()
            .or_else(|| v.as_str()?.trim().parse().ok())
            .filter(|n| n.is_finite())
    }
    fn flag(v: &Value) -> Option<bool> {
        match v {
            Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" => Some(true),
                "0" | "false" | "no" => Some(false),
                _ => None,
            },
            _ => v.as_bool().or_else(|| v.as_i64().map(|n| n != 0)),
        }
    }
    let Some(raw) = quota.raw_data.as_ref() else {
        return false;
    };
    let workspace = matches!(field(raw, "plan_type").as_str(), Some("team" | "business"));
    let spend = field(raw, "spend_control");
    let credits = field(raw, "credits");
    if workspace
        && (flag(field(spend, "reached")) == Some(true)
            || flag(field(credits, "overage_limit_reached")) == Some(true))
    {
        return false;
    }
    let limit = field(spend, "individual_limit");
    let positive = |v, key| number(field(v, key)).is_some_and(|n| n > 0.0);
    flag(field(limit, "unlimited")) == Some(true)
        || positive(limit, "remaining")
        || positive(limit, "remaining_percent")
        || matches!((number(field(limit, "limit")), number(field(limit, "used"))),
            (Some(total), Some(used)) if total > used)
        || flag(field(credits, "unlimited")) == Some(true)
        || positive(credits, "remaining")
        || positive(credits, "balance")
        || (workspace
            && credits.is_object()
            && field(credits, "remaining").is_null()
            && field(credits, "balance").is_null()
            && flag(field(credits, "has_credits")).unwrap_or_else(|| {
                raw.pointer("/ambient_usage/default/source/kind")
                    .and_then(Value::as_str)
                    == Some("credits")
            }))
}

fn blocked_until(q: &CodexQuota, now: i64) -> Option<i64> {
    [
        (
            q.hourly_window_present,
            q.hourly_percentage,
            q.hourly_reset_time,
        ),
        (
            q.weekly_window_present,
            q.weekly_percentage,
            q.weekly_reset_time,
        ),
    ]
    .into_iter()
    .filter_map(|(present, pct, reset)| {
        reset.filter(|&t| present != Some(false) && pct == 0 && t > now)
    })
    .max()
    .filter(|_| !usable_credits(q))
}

#[derive(Debug, PartialEq, Eq)]
enum ItemGate {
    Ready,
    Defer,
    Skip(&'static str),
}

fn follower_gate(q: &CodexQuota, updated: i64, now: i64) -> ItemGate {
    if blocked_until(q, now).is_some() {
        return ItemGate::Skip("skipped_quota_exhausted");
    }
    if q.hourly_window_present != Some(false)
        && q.hourly_window_minutes.unwrap_or(300) == 300
        && q.hourly_reset_time.is_some_and(|reset| {
            reset > now
                && (q.hourly_percentage < 100
                    || (updated > 0 && reset.saturating_add(300) < updated.saturating_add(18000)))
        })
    {
        let reset = q.hourly_reset_time.unwrap_or(now);
        if reset <= now.saturating_add(DRIFT_WAIT_WINDOW_SECS) {
            return ItemGate::Defer;
        }
        return ItemGate::Skip("skipped_already_active");
    }
    ItemGate::Ready
}

fn stagger_account_gate(account: &CodexAccount, pos: u32, now: i64) -> ItemGate {
    if account.frozen {
        return ItemGate::Skip("skipped_account_frozen");
    }
    if codex_account::is_account_background_auth_blocked(account) {
        return ItemGate::Skip("skipped_auth_required");
    }
    if pos == 0 {
        return if account
            .quota
            .as_ref()
            .is_none_or(|q| blocked_until(q, now).is_some())
        {
            ItemGate::Defer
        } else {
            ItemGate::Ready
        };
    }
    account.quota.as_ref().map_or(ItemGate::Ready, |q| {
        follower_gate(q, account.usage_updated_at.unwrap_or(0), now)
    })
}

#[derive(Default, PartialEq, Clone)]
struct Anchor {
    consumed: i64,
    primary: Option<i64>,
    secondary: Option<i64>,
}

impl Anchor {
    fn read(db: &Connection, task: &CodexWakeupTask) -> rusqlite::Result<Self> {
        db.query_row(
            "SELECT last_reset_at,primary_at,secondary_at,config_hash FROM stagger_anchor_state
             WHERE task_id=?1 AND anchor_account_id=?2",
            params![task.id, task.account_ids[0]],
            |r| {
                let same = r.get::<_, String>(3)? == config_hash(task);
                Ok(Self {
                    consumed: r.get(0)?,
                    primary: if same { r.get(1)? } else { None },
                    secondary: if same { r.get(2)? } else { None },
                })
            },
        )
        .optional()
        .map(Option::unwrap_or_default)
    }

    fn write(&self, db: &Connection, task: &CodexWakeupTask) -> rusqlite::Result<()> {
        db.execute(
            "INSERT INTO stagger_anchor_state(task_id,anchor_account_id,config_hash,last_reset_at,primary_at,secondary_at)
             VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(task_id,anchor_account_id) DO UPDATE SET config_hash=excluded.config_hash,
                last_reset_at=excluded.last_reset_at,primary_at=excluded.primary_at,secondary_at=excluded.secondary_at",
            params![task.id, task.account_ids[0], config_hash(task), self.consumed, self.primary, self.secondary],
        )?;
        Ok(())
    }

    fn observe_early_reset(
        &mut self,
        db: &Connection,
        task: &CodexWakeupTask,
        q: &CodexQuota,
        now: i64,
        manual: bool,
    ) -> rusqlite::Result<()> {
        let Some(event) = q.early_primary_reset else {
            return Ok(());
        };
        // The app may have slept past the original deadline.
        if self.primary == Some(event.previous_reset_at) {
            self.primary = None;
        }
        if event.observed_at <= self.consumed.max(task.created_at)
            || event.observed_at > now
            || task.schedule.quota_reset_window.as_deref() == Some("secondary_window")
        {
            return Ok(());
        }
        // A manual start or the anchor's own preflight can cover this reset.
        // Only use task-wide history before the first staggered round. Later
        // last_run_at values can come from followers, not the anchor itself.
        let covered = manual
            || db
                .query_row(
                    "SELECT i.dispatched_at FROM stagger_rounds r
                     JOIN stagger_items i ON i.round_id=r.round_id AND i.position=0
                     WHERE r.task_id=?1 AND r.anchor_account_id=?2
                     ORDER BY r.anchor_reset_at DESC LIMIT 1",
                    params![task.id, task.account_ids[0]],
                    |row| row.get::<_, Option<i64>>(0),
                )
                .optional()?
                .unwrap_or(task.last_run_at)
                .is_some_and(|sent| sent >= event.observed_at);
        if covered {
            self.consumed = event.observed_at;
        } else {
            self.primary = Some(event.observed_at);
        }
        Ok(())
    }

    // Keep an elapsed reset through quota refresh, delay and blocking windows.
    // Of multiple overdue observations only the newest may open a round.
    fn observe(&mut self, task: &CodexWakeupTask, q: &CodexQuota, now: i64) -> Option<(i64, i64)> {
        let window = task.schedule.quota_reset_window.as_deref();
        let delay = i64::from(task.schedule.quota_reset_delay_minutes.unwrap_or(0)) * 60;
        let after = self.consumed.max(task.created_at);
        let mut due = None;
        let mut next = None;
        for (saved, observed, enabled) in [
            (
                &mut self.primary,
                q.scheduled_primary_reset(),
                window != Some("secondary_window") && q.hourly_window_present != Some(false),
            ),
            (
                &mut self.secondary,
                q.weekly_reset_time,
                window != Some("primary_window") && q.weekly_window_present != Some(false),
            ),
        ] {
            if !enabled {
                *saved = None;
                continue;
            }
            let current = observed.filter(|&t| t > after);
            let elapsed = saved.filter(|&t| t > after && t <= now);
            *saved = elapsed.or(current);
            for reset in [elapsed, current].into_iter().flatten() {
                let Some(at) = reset.checked_add(delay) else {
                    continue;
                };
                if at <= now {
                    due = Some(due.map_or(reset, |old: i64| old.max(reset)));
                } else {
                    next = Some(next.map_or(reset, |old: i64| old.min(reset)));
                }
            }
        }
        let reset = due.or(next)?;
        let planned = (reset + delay).max(blocked_until(q, now).unwrap_or(0));
        Some((reset, planned))
    }
}

fn last_dispatch(db: &Connection, task: &CodexWakeupTask) -> rusqlite::Result<Option<i64>> {
    db.query_row(
        "SELECT MAX(last_dispatch_at) FROM stagger_rounds WHERE task_id=?1",
        [&task.id],
        |r| r.get(0),
    )
}

fn effective_due(planned: i64, last: Option<i64>, seconds: i64) -> i64 {
    last.map_or(planned, |t| planned.max(t.saturating_add(seconds)))
}

pub(in crate::modules) fn next_run_at(task: &CodexWakeupTask, now: i64) -> Option<i64> {
    if let Some(due) = task.stagger_progress.as_ref().and_then(|p| p.next_due_at) {
        return Some(due);
    }
    let quota = codex_account::load_account(&task.account_ids[0])?.quota?;
    let db = super::run_store().ok()?.open().ok()?;
    let mut anchor = Anchor::read(&db, task).ok()?;
    anchor
        .observe_early_reset(&db, task, &quota, now, false)
        .ok()?;
    let (_, planned) = anchor.observe(task, &quota, now)?;
    Some(effective_due(
        planned,
        last_dispatch(&db, task).ok()?,
        interval(task),
    ))
}

pub(super) fn progress(
    db: &Connection,
    task: &CodexWakeupTask,
) -> rusqlite::Result<Option<CodexWakeupStaggerProgress>> {
    let mut progress = db.query_row(
        "SELECT r.round_id,r.anchor_account_id,r.anchor_reset_at,COUNT(*),
                SUM(i.status='success'),SUM(i.status IN ('failed','unknown')),SUM(i.status='skipped')
         FROM stagger_rounds r JOIN stagger_items i USING(round_id)
         WHERE r.task_id=?1 AND r.status='active' AND r.config_hash=?2 GROUP BY r.round_id",
        params![task.id, config_hash(task)], |r| {
            let success_count = r.get::<_, u32>(4)?;
            let failure_count = r.get::<_, u32>(5)?;
            let skipped_count = r.get::<_, u32>(6)?;
            Ok(CodexWakeupStaggerProgress {
                round_id: r.get(0)?, anchor_account_id: r.get(1)?, anchor_reset_at: r.get(2)?,
                total_count: r.get(3)?, success_count, failure_count, skipped_count,
                completed_count: success_count + failure_count + skipped_count,
                next_account_id: None, next_due_at: None,
            })
        }).optional()?;
    if let Some(p) = &mut progress {
        if let Some((_, id, at)) = next_item(db, &p.round_id, interval(task))? {
            p.next_account_id = Some(id);
            p.next_due_at = Some(at);
        }
    }
    Ok(progress)
}

fn next_item(
    db: &Connection,
    round: &str,
    seconds: i64,
) -> rusqlite::Result<Option<(u32, String, i64)>> {
    db.query_row(
        "SELECT position,account_id,planned_at,last_dispatch_at
         FROM stagger_items i JOIN stagger_rounds r USING(round_id)
         WHERE round_id=?1 AND i.status='pending' AND r.status='active'
         ORDER BY position LIMIT 1",
        [round],
        |r| {
            let position = r.get(0)?;
            let planned = r.get(2)?;
            let due = if position == 0 {
                planned
            } else {
                effective_due(planned, r.get(3)?, seconds)
            };
            Ok((position, r.get(1)?, due))
        },
    )
    .optional()
}

fn close(db: &Connection, task_id: &str, status: &str) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE stagger_items SET status=?2 WHERE round_id IN
            (SELECT round_id FROM stagger_rounds WHERE task_id=?1 AND status='active')
            AND status IN ('pending','dispatching')",
        params![task_id, status],
    )?;
    db.execute(
        "UPDATE stagger_rounds SET status=?2 WHERE task_id=?1 AND status='active'",
        params![task_id, status],
    )?;
    Ok(())
}

pub(super) fn reconcile(db: &mut Connection, state: &CodexWakeupState) -> Result<(), String> {
    // Caller holds the rules lock. Avoid taking a SQLite writer lock on clean reads.
    let mut stale = Vec::new();
    {
        let mut stmt = db
            .prepare("SELECT task_id,config_hash FROM stagger_rounds WHERE status='active'")
            .map_err(error)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(error)?;
        for row in rows {
            let (id, hash) = row.map_err(error)?;
            if !state.enabled
                || !state.tasks.iter().any(|t| {
                    t.id == id && t.enabled && is_staggered_quota_reset(t) && config_hash(t) == hash
                })
            {
                stale.push(id);
            }
        }
    }
    if !stale.is_empty() {
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        for id in &stale {
            close(&tx, id, "cancelled").map_err(error)?;
        }
        tx.commit().map_err(error)?;
        for id in stale {
            codex_wakeup_scheduler::cancel_task_scope(&id)?;
        }
    }
    Ok(())
}

pub(super) fn cancel(db: &mut Connection, task_id: &str) -> Result<(), String> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(error)?;
    close(&tx, task_id, "cancelled").map_err(error)?;
    tx.commit().map_err(error)?;
    codex_wakeup_scheduler::cancel_task_scope(task_id)
}

fn complete(db: &Connection, round: &str) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE stagger_rounds SET status='completed' WHERE round_id=?1 AND status='active'
         AND NOT EXISTS(SELECT 1 FROM stagger_items WHERE round_id=?1
                        AND status IN ('pending','dispatching'))",
        [round],
    )?;
    Ok(())
}

// Called only after acquiring the exclusive OS lease. A busy SQLite row alone
// is never evidence of a crash, even if a confirmation has been open for hours.
fn recover(db: &Connection, task_id: &str) -> rusqlite::Result<()> {
    let round = db
        .query_row(
            "SELECT round_id FROM stagger_rounds WHERE task_id=?1 AND status='active'",
            [task_id],
            |r| r.get::<_, String>(0),
        )
        .optional()?;
    if let Some(id) = round {
        if db.execute(
            "UPDATE stagger_items SET status='unknown',result_code='interrupted'
             WHERE round_id=?1 AND status='dispatching'",
            [&id],
        )? > 0
        {
            complete(db, &id)?;
        }
    }
    Ok(())
}

fn advance_anchor(
    db: &Connection,
    task: &CodexWakeupTask,
    q: &CodexQuota,
    now: i64,
) -> rusqlite::Result<()> {
    let mut anchor = Anchor::read(db, task)?;
    let before = anchor.clone();
    anchor.observe_early_reset(db, task, q, now, false)?;
    if let Some((reset, planned)) = anchor.observe(task, q, now).filter(|(_, due)| *due <= now) {
        let seconds = interval(task);
        let first = effective_due(planned, last_dispatch(db, task)?, seconds);
        close(db, &task.id, "expired")?;
        let round = Uuid::new_v4().to_string();
        db.execute(
            "INSERT INTO stagger_rounds(round_id,task_id,config_hash,anchor_account_id,anchor_reset_at,status)
             VALUES(?1,?2,?3,?4,?5,'active')",
            params![round, task.id, config_hash(task), task.account_ids[0], reset])?;
        let mut insert = db.prepare(
            "INSERT INTO stagger_items(round_id,position,account_id,planned_at,status)
             VALUES(?1,?2,?3,?4,'pending')",
        )?;
        for (pos, id) in task.account_ids.iter().enumerate() {
            let at = if pos == 0 {
                first
            } else {
                planned.saturating_add(seconds.saturating_mul(pos as i64))
            };
            insert.execute(params![round, pos as i64, id, at])?;
        }
        anchor.consumed = reset;
        // Capture a replacement window already visible when a delayed reset
        // fires. It may disappear from the next refreshed quota snapshot.
        anchor.observe(task, q, now);
    }
    if anchor != before {
        anchor.write(db, task)?;
    }
    Ok(())
}

#[derive(Debug)]
pub(in crate::modules) struct Claim {
    pub id: String,
    pub account_id: String,
}

pub(in crate::modules) enum Tick {
    Idle,
    Changed,
    Dispatch(Box<CodexWakeupTask>, Claim),
}

fn claim_one(
    db: &Connection,
    task: &CodexWakeupTask,
    now: i64,
    check: impl FnOnce(u32, &str) -> Result<ItemGate, String>,
) -> Result<Option<Claim>, String> {
    let Some(round) = db.query_row(
        "SELECT round_id FROM stagger_rounds r WHERE task_id=?1 AND status='active' AND config_hash=?2
         AND NOT EXISTS(SELECT 1 FROM stagger_items i WHERE i.round_id=r.round_id AND i.status='dispatching')",
        params![task.id, config_hash(task)], |r| r.get::<_, String>(0)).optional().map_err(error)?
    else { return Ok(None) };
    let Some((pos, account_id, due)) = next_item(db, &round, interval(task)).map_err(error)? else {
        return Ok(None);
    };
    if due > now {
        return Ok(None);
    }
    match check(pos, &account_id)? {
        ItemGate::Ready => {}
        ItemGate::Defer => return Ok(None),
        ItemGate::Skip(code) => {
            if pos > 0 || code == "skipped_auth_required" || code == "skipped_account_frozen" {
                db.execute(
                    "UPDATE stagger_items SET status='skipped',result_code=?3
                            WHERE round_id=?1 AND position=?2 AND status='pending'",
                    params![round, pos, code],
                )
                .map_err(error)?;
                complete(db, &round).map_err(error)?;
            }
            return Ok(None);
        }
    }
    let id = Uuid::new_v4().to_string();
    let changed = db
        .execute(
            "UPDATE stagger_items SET status='dispatching',claim_id=?3,claimed_at=?4
         WHERE round_id=?1 AND position=?2 AND status='pending'",
            params![round, pos, id, now],
        )
        .map_err(error)?;
    Ok((changed == 1).then_some(Claim { id, account_id }))
}

// The saved reset schedules the whole round even if its first account can
// no longer authenticate. Gate each dispatch separately, including position 0.
fn claim_due_account(
    db: &Connection,
    task: &CodexWakeupTask,
    anchor: Option<&CodexAccount>,
    now: i64,
) -> Result<Option<Claim>, String> {
    if let Some(quota) = anchor
        .filter(|account| !account.frozen)
        .and_then(|account| account.quota.as_ref())
    {
        advance_anchor(db, task, quota, now).map_err(error)?;
    }
    claim_one(db, task, now, |pos, id| {
        if pos == 0 {
            return Ok(anchor.map_or(ItemGate::Defer, |account| stagger_account_gate(account, 0, now)));
        }
        let Some(account) = codex_account::load_account_checked(id)? else {
            return Ok(ItemGate::Skip("skipped_account_deleted"));
        };
        Ok(stagger_account_gate(&account, pos, now))
    })
}

pub(in crate::modules) fn tick(task_id: &str) -> Result<Tick, String> {
    let _lock = super::TASKS_LOCK.lock().map_err(|_| "CODEX_WAKEUP_LOCK")?;
    let _file = super::task_state::lock_task_state()?;
    let mut state = super::read_state_file()?;
    let Some(task) = state
        .tasks
        .iter()
        .find(|t| t.id == task_id && state.enabled && t.enabled && is_staggered_quota_reset(t))
    else {
        return Ok(Tick::Idle);
    };
    let anchor = codex_account::load_account_checked(&task.account_ids[0])?;
    let now = super::now_ts();
    let mut db = super::run_store()?.open()?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(error)?;
    recover(&tx, task_id).map_err(error)?;
    let claim = claim_due_account(&tx, task, anchor.as_ref(), now)?;
    let outcome = if let Some(claim) = claim {
        let claimed = super::task_state::claim_in_state(&mut state, task_id, None, true, now)
            .ok_or_else(super::cancelled_error)?;
        RunStore::save_run_in(&tx, &claimed)?;
        Tick::Dispatch(Box::new(claimed), claim)
    } else if progress(&tx, task).map_err(error)? != task.stagger_progress {
        Tick::Changed
    } else {
        Tick::Idle
    };
    tx.commit().map_err(error)?;
    Ok(outcome)
}

fn start_manual_round_in(
    db: &Connection,
    task: &CodexWakeupTask,
    quota: Option<&CodexQuota>,
    now: i64,
) -> rusqlite::Result<Claim> {
    recover(db, &task.id)?;
    close(db, &task.id, "expired")?;
    let seconds = interval(task);
    let round = Uuid::new_v4().to_string();
    let claim_id = Uuid::new_v4().to_string();
    db.execute(
        "INSERT INTO stagger_rounds(round_id,task_id,config_hash,anchor_account_id,anchor_reset_at,status)
         VALUES(?1,?2,?3,?4,?5,'active')",
        params![round, task.id, config_hash(task), task.account_ids[0], now],
    )?;
    let mut insert = db.prepare(
        "INSERT INTO stagger_items(round_id,position,account_id,planned_at,status,claim_id,claimed_at)
         VALUES(?1,?2,?3,?4,?5,?6,?7)",
    )?;
    for (pos, id) in task.account_ids.iter().enumerate() {
        let planned = now.saturating_add(seconds.saturating_mul(pos as i64));
        if pos == 0 {
            insert.execute(params![
                round,
                0i64,
                id,
                planned,
                "dispatching",
                claim_id,
                now
            ])?;
        } else {
            insert.execute(params![
                round,
                pos as i64,
                id,
                planned,
                "pending",
                Option::<String>::None,
                Option::<i64>::None
            ])?;
        }
    }
    if let Some(q) = quota {
        let mut anchor = Anchor::read(db, task)?;
        let before = anchor.clone();
        anchor.observe_early_reset(db, task, q, now, true)?;
        if let Some((reset, _)) = anchor.observe(task, q, now).filter(|(_, due)| *due <= now) {
            anchor.consumed = anchor.consumed.max(reset);
            anchor.observe(task, q, now);
        }
        if anchor != before {
            anchor.write(db, task)?;
        }
    }
    Ok(Claim {
        id: claim_id,
        account_id: task.account_ids[0].clone(),
    })
}

pub(in crate::modules) fn start_manual_round(
    task_id: &str,
) -> Result<Option<(CodexWakeupTask, Claim)>, String> {
    let _lock = super::TASKS_LOCK.lock().map_err(|_| "CODEX_WAKEUP_LOCK")?;
    let _file = super::task_state::lock_task_state()?;
    let mut state = super::read_state_file()?;
    let Some(task) = state
        .tasks
        .iter()
        .find(|t| t.id == task_id && state.enabled && t.enabled && is_staggered_quota_reset(t))
        .cloned()
    else {
        return Ok(None);
    };
    let anchor = codex_account::load_account_checked(&task.account_ids[0])?;
    let quota = anchor.as_ref().and_then(|a| a.quota.as_ref());
    let now = super::now_ts();
    let mut db = super::run_store()?.open()?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(error)?;
    let claim = start_manual_round_in(&tx, &task, quota, now).map_err(error)?;
    let claimed = super::task_state::claim_in_state(&mut state, task_id, None, false, now)
        .ok_or_else(super::cancelled_error)?;
    RunStore::save_run_in(&tx, &claimed)?;
    tx.commit().map_err(error)?;
    Ok(Some((claimed, claim)))
}

// Fence the actual send after confirmation and local validation. Rejections,
// skipped items and failed preflight checks never advance the dispatch clock.
pub(super) fn record_dispatch(claim_id: &str) -> Result<(), String> {
    let mut db = super::run_store()?.open()?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(error)?;
    dispatched(&tx, claim_id, super::now_ts())?;
    tx.commit().map_err(error)
}

fn dispatched(db: &Connection, claim_id: &str, now: i64) -> Result<(), String> {
    let changed = db.execute(
        "UPDATE stagger_items SET dispatched_at=?2 WHERE claim_id=?1 AND status='dispatching'
         AND dispatched_at IS NULL AND round_id IN (SELECT round_id FROM stagger_rounds WHERE status='active')",
        params![claim_id, now]).map_err(error)?;
    if changed != 1 {
        return Err(super::cancelled_error());
    }
    db.execute(
        "UPDATE stagger_rounds SET last_dispatch_at=?2
                WHERE round_id=(SELECT round_id FROM stagger_items WHERE claim_id=?1)",
        params![claim_id, now],
    )
    .map_err(error)?;
    Ok(())
}

fn finish(db: &Connection, claim_id: &str, success: bool) -> rusqlite::Result<()> {
    let round = db
        .query_row(
            "SELECT round_id FROM stagger_items WHERE claim_id=?1 AND status='dispatching'",
            [claim_id],
            |r| r.get::<_, String>(0),
        )
        .optional()?;
    if let Some(round) = round {
        db.execute("UPDATE stagger_items SET status=?2,result_code=?2 WHERE claim_id=?1 AND status='dispatching'",
            params![claim_id, if success { "success" } else { "failed" }])?;
        complete(db, &round)?;
    }
    Ok(())
}

pub(in crate::modules) fn finish_claim(claim: &Claim, success: bool) -> Result<(), String> {
    let mut db = super::run_store()?.open()?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(error)?;
    finish(&tx, &claim.id, success).map_err(error)?;
    tx.commit().map_err(error)
}

fn skip_dispatched(db: &Connection, claim_id: &str, code: &str) -> rusqlite::Result<()> {
    let round = db
        .query_row(
            "SELECT round_id FROM stagger_items WHERE claim_id=?1 AND status='dispatching'",
            [claim_id],
            |r| r.get::<_, String>(0),
        )
        .optional()?;
    if let Some(round) = round {
        db.execute(
            "UPDATE stagger_items SET status='skipped',result_code=?2 WHERE claim_id=?1 AND status='dispatching'",
            params![claim_id, code],
        )?;
        complete(db, &round)?;
    }
    Ok(())
}

pub(in crate::modules) fn skip_claim(claim: &Claim, code: &str) -> Result<(), String> {
    let mut db = super::run_store()?.open()?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(error)?;
    skip_dispatched(&tx, &claim.id, code).map_err(error)?;
    tx.commit().map_err(error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::{Arc, Barrier};

    fn task() -> CodexWakeupTask {
        super::super::normalize_task(
            &serde_json::from_value(json!({
                "id":"rotation","name":"rotation","enabled":true,"createdAt":1,"updatedAt":1,
                "accountIds":[" z ","b","z","a","c","d"],
                "schedule":{"kind":"quota_reset","accountStaggerMinutes":10}
            }))
            .unwrap(),
        )
    }

    fn quota(reset: i64) -> CodexQuota {
        serde_json::from_value(json!({
            "hourly_percentage":100,"weekly_percentage":100,"hourly_reset_time":reset
        }))
        .unwrap()
    }

    fn store() -> (tempfile::TempDir, RunStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = RunStore::new(dir.path().join("codex_wakeup_tasks.json"));
        (dir, store)
    }

    fn claim(db: &Connection, task: &CodexWakeupTask, now: i64) -> Option<Claim> {
        claim_one(db, task, now, |_, _| Ok(ItemGate::Ready)).unwrap()
    }

    fn send(db: &Connection, task: &CodexWakeupTask, now: i64, success: bool) -> String {
        let c = claim(db, task, now).unwrap();
        dispatched(db, &c.id, now).unwrap();
        finish(db, &c.id, success).unwrap();
        c.account_id
    }

    #[test]
    fn ordered_ids_and_legacy_schedule_compatibility() {
        let mut t = task();
        assert_eq!(t.account_ids, ["z", "b", "a", "c", "d"]);
        assert!(is_staggered_quota_reset(&t));
        let normalize = super::super::normalize_task;
        t.schedule.account_stagger_minutes = Some(5000);
        assert_eq!(normalize(&t).schedule.account_stagger_minutes, Some(1440));
        t.use_api_service_pool = true;
        assert_eq!(normalize(&t).schedule.account_stagger_minutes, None);
        t.use_api_service_pool = false;
        t.schedule.kind = "interval".into();
        assert_eq!(normalize(&t).schedule.account_stagger_minutes, None);
        t.schedule.kind = "quota_reset".into();
        t.schedule.account_stagger_minutes = Some(0);
        let legacy = normalize(&t);
        assert_eq!(legacy.account_ids, ["a", "b", "c", "d", "z"]);
        let wire = serde_json::to_value(&legacy).unwrap();
        assert!(wire["schedule"].get("accountStaggerMinutes").is_none());
        assert!(wire.get("staggerProgress").is_none());
        let old: CodexWakeupTask = serde_json::from_value(wire).unwrap();
        assert!(!is_staggered_quota_reset(&old));
        assert_eq!(normalize(&old).schedule, old.schedule);
        t.account_ids.truncate(1);
        t.schedule.account_stagger_minutes = Some(1);
        assert!(!is_staggered_quota_reset(&t));
    }

    #[test]
    fn upgrades_v1_and_projects_progress_without_writing_rules() {
        let (dir, store) = store();
        let path = dir.path().join("codex_wakeup_state.sqlite");
        Connection::open(path)
            .unwrap()
            .execute_batch(
                "CREATE TABLE task_runs(task_id TEXT PRIMARY KEY,payload TEXT);
             INSERT INTO task_runs VALUES('rotation','{\"lastRunAt\":7}');
             PRAGMA user_version=1;",
            )
            .unwrap();
        let db = store.open().unwrap();
        assert_eq!(
            db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            2
        );
        let t = task();
        advance_anchor(&db, &t, &quota(100), 100).unwrap();
        send(&db, &t, 100, true);
        let mut state = CodexWakeupState::default();
        state.enabled = true;
        state.tasks.push(t);
        store.save_rules(&state, &[]).unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded.tasks[0].last_run_at, Some(7));
        let p = loaded.tasks[0].stagger_progress.as_ref().unwrap();
        assert_eq!(
            (p.completed_count, p.success_count, p.next_due_at),
            (1, 1, Some(700))
        );
        assert_eq!(serde_json::to_value(p).unwrap()["nextAccountId"], "b");
        store.save_rules(&loaded, &[]).unwrap();
        let rules =
            std::fs::read_to_string(dir.path().join("codex_wakeup_tasks.rules.json")).unwrap();
        assert!(!rules.contains("staggerProgress"));
        assert!(rules.contains("accountStaggerMinutes"));
        let mut raw_unnormalized: CodexWakeupTask = serde_json::from_value(json!({
            "id": "rotation", "name": "rotation", "enabled": true, "createdAt": 1, "updatedAt": 1,
            "accountIds": [" z ", "b", "z", "a", "c", "d"],
            "schedule": {"kind": "quota_reset", "accountStaggerMinutes": 10}
        }))
        .unwrap();
        raw_unnormalized.execution_mode = None;
        assert_eq!(
            config_hash(&raw_unnormalized),
            config_hash(&loaded.tasks[0])
        );
    }

    #[test]
    fn five_accounts_three_rounds_and_failure_does_not_block() {
        let (_dir, store) = store();
        let db = store.open().unwrap();
        let t = task();
        for reset in [100, 18100, 36100] {
            for (pos, id) in t.account_ids.iter().enumerate() {
                let now = reset + pos as i64 * 600;
                advance_anchor(&db, &t, &quota(reset), now).unwrap();
                assert!(claim(&db, &t, now - 1).is_none());
                assert_eq!(&send(&db, &t, now, pos != 1), id);
            }
            advance_anchor(&db, &t, &quota(reset), reset + 3600).unwrap();
            assert!(progress(&db, &t).unwrap().is_none());
        }
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM stagger_rounds WHERE status='completed'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            3
        );
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM stagger_items WHERE status='failed'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            3
        );
    }

    #[test]
    fn sleep_restart_unknown_and_newer_reset_keep_minimum_interval() {
        let (_dir, store) = store();
        let t = task();
        let db = store.open().unwrap();
        advance_anchor(&db, &t, &quota(100), 100).unwrap();
        let first = claim(&db, &t, 100).unwrap();
        dispatched(&db, &first.id, 100).unwrap();
        drop(db);
        let db = store.open().unwrap();
        recover(&db, &t.id).unwrap();
        finish(&db, &first.id, true).unwrap();
        assert_eq!(
            db.query_row(
                "SELECT status FROM stagger_items WHERE position=0",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "unknown"
        );
        let p = progress(&db, &t).unwrap().unwrap();
        assert_eq!(
            (p.failure_count, p.next_account_id.as_deref()),
            (1, Some("b"))
        );
        assert_eq!(send(&db, &t, 10900, true), "b");
        assert!(claim(&db, &t, 11499).is_none());
        assert_eq!(send(&db, &t, 11500, true), "a");
        advance_anchor(&db, &t, &quota(11600), 11600).unwrap();
        assert_eq!(
            db.query_row(
                "SELECT status FROM stagger_rounds WHERE round_id=?1",
                [p.round_id],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "expired"
        );
        assert!(claim(&db, &t, 12099).is_none());
        assert_eq!(send(&db, &t, 12100, true), "z");
    }

    #[test]
    fn delay_and_exhaustion_survive_refresh_and_skips_do_not_consume_cooldown() {
        let (_dir, store) = store();
        let db = store.open().unwrap();
        let mut t = task();
        t.schedule.quota_reset_window = Some("primary_window".into());
        t.schedule.quota_reset_delay_minutes = Some(1);
        let mut q = quota(100);
        q.weekly_percentage = 0;
        q.weekly_reset_time = Some(400);
        advance_anchor(&db, &t, &q, 110).unwrap();
        q.hourly_reset_time = Some(18100);
        advance_anchor(&db, &t, &q, 300).unwrap();
        assert!(progress(&db, &t).unwrap().is_none());
        advance_anchor(&db, &t, &q, 400).unwrap();
        assert_eq!(send(&db, &t, 400, true), "z");
        q.weekly_reset_time = Some(9000);
        assert_eq!(
            follower_gate(&q, 0, 5000),
            ItemGate::Skip("skipped_quota_exhausted")
        );
        claim_one(&db, &t, 5000, |_, _| Ok(follower_gate(&q, 0, 5000))).unwrap();
        q.raw_data = Some(json!({"credits":{"balance":"1"}}));
        assert_eq!(follower_gate(&q, 0, 5000), ItemGate::Ready);
        let mut drift = quota(5095);
        drift.hourly_percentage = 95;
        assert_eq!(follower_gate(&drift, 5000, 5000), ItemGate::Defer);
        assert!(
            claim_one(&db, &t, 5000, |_, _| Ok(follower_gate(&drift, 5000, 5000)))
                .unwrap()
                .is_none()
        );
        assert_eq!(follower_gate(&drift, 5000, 5095), ItemGate::Ready);
        q.hourly_percentage = 70;
        assert_eq!(
            follower_gate(&q, 0, 5000),
            ItemGate::Skip("skipped_already_active")
        );
        claim_one(&db, &t, 5000, |_, _| Ok(follower_gate(&q, 0, 5000))).unwrap();
        q.hourly_percentage = 100;
        assert_eq!(
            follower_gate(&q, 5000, 5000),
            ItemGate::Skip("skipped_already_active")
        );
        assert_eq!(progress(&db, &t).unwrap().unwrap().skipped_count, 2);
        assert_eq!(send(&db, &t, 5000, true), "c");
        assert!(claim(&db, &t, 5599).is_none());
    }

    #[test]
    fn window_selection_delay_and_latest_overdue_reset() {
        let mut t = task();
        let mut q = quota(100);
        q.weekly_reset_time = Some(200);
        t.schedule.quota_reset_delay_minutes = Some(1);
        t.schedule.quota_reset_window = Some("secondary_window".into());
        let mut anchor = Anchor::default();
        assert_eq!(anchor.observe(&t, &q, 160), Some((200, 260)));
        q.weekly_reset_time = Some(9000);
        assert_eq!(anchor.observe(&t, &q, 259), Some((200, 260)));
        t.schedule.quota_reset_window = Some("either".into());
        q.hourly_reset_time = Some(300);
        assert_eq!(anchor.observe(&t, &q, 400), Some((300, 360)));
        q.weekly_percentage = 0;
        assert_eq!(anchor.observe(&t, &q, 400), Some((300, 9000)));
        q.raw_data = Some(json!({"plan_type":"team","credits":{"has_credits":true}}));
        assert_eq!(anchor.observe(&t, &q, 400), Some((300, 360)));
    }

    #[test]
    fn failed_preflight_does_not_debit_dispatch_interval() {
        let (_dir, store) = store();
        let db = store.open().unwrap();
        let t = task();
        advance_anchor(&db, &t, &quota(100), 5000).unwrap();
        let first = claim(&db, &t, 5000).unwrap();
        finish(&db, &first.id, false).unwrap();
        assert_eq!(last_dispatch(&db, &t).unwrap(), None);
        assert_eq!(send(&db, &t, 5030, true), "b");
        assert!(claim(&db, &t, 5060).is_none());
    }

    #[test]
    fn cancel_disable_delete_edit_and_reorder_fence_stale_claims() {
        for action in 0..7 {
            let (_dir, store) = store();
            let mut db = store.open().unwrap();
            let t = task();
            advance_anchor(&db, &t, &quota(100), 100).unwrap();
            let c = claim(&db, &t, 100).unwrap();
            let mut state = CodexWakeupState::default();
            state.enabled = true;
            state.tasks.push(t.clone());
            match action {
                0 => cancel(&mut db, &t.id).unwrap(),
                1 => state.enabled = false,
                2 => state.tasks.clear(),
                3 => state.tasks[0].prompt = Some("changed".into()),
                4 => state.tasks[0].account_ids.swap(1, 2),
                5 => state.tasks[0].account_ids.truncate(3),
                _ => state.tasks[0].enabled = false,
            }
            reconcile(&mut db, &state).unwrap();
            assert!(dispatched(&db, &c.id, 100).is_err());
            finish(&db, &c.id, true).unwrap();
            advance_anchor(&db, &t, &quota(100), 1000).unwrap();
            assert!(claim(&db, &t, 1000).is_none());
            assert_eq!(
                db.query_row(
                    "SELECT COUNT(*) FROM stagger_items WHERE status='cancelled'",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
                5
            );
        }
    }

    #[test]
    fn concurrent_transactions_claim_only_once() {
        let (_dir, store) = store();
        advance_anchor(&store.open().unwrap(), &task(), &quota(100), 100).unwrap();
        let barrier = Arc::new(Barrier::new(2));
        let handles = (0..2)
            .map(|_| {
                let barrier = barrier.clone();
                let store = store.clone();
                std::thread::spawn(move || {
                    let mut db = store.open().unwrap();
                    db.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
                    barrier.wait();
                    let tx = db
                        .transaction_with_behavior(TransactionBehavior::Immediate)
                        .unwrap();
                    let result = claim(&tx, &task(), 5000);
                    tx.commit().unwrap();
                    result
                })
            })
            .collect::<Vec<_>>();
        assert_eq!(
            handles
                .into_iter()
                .filter_map(|h| h.join().unwrap())
                .count(),
            1
        );
    }

    #[test]
    fn delayed_early_reset_survives_restart_and_keeps_the_next_real_reset() {
        let (_dir, store) = store();
        let mut t = task();
        t.schedule.quota_reset_delay_minutes = Some(1);
        let mut q = quota(18100);
        q.early_primary_reset = Some(crate::models::codex::CodexEarlyPrimaryReset {
            observed_at: 100,
            previous_reset_at: 200,
        });
        let db = store.open().unwrap();
        advance_anchor(&db, &t, &quota(200), 90).unwrap();
        advance_anchor(&db, &t, &q, 159).unwrap();
        assert!(claim(&db, &t, 159).is_none());
        drop(db);
        let db = store.open().unwrap();
        advance_anchor(&db, &t, &q, 160).unwrap();
        assert_eq!(send(&db, &t, 160, true), "z");
        let first = progress(&db, &t).unwrap().unwrap();
        q.hourly_reset_time = Some(200);
        advance_anchor(&db, &t, &q, 260).unwrap();
        assert_eq!(progress(&db, &t).unwrap().unwrap(), first);
        assert_eq!(send(&db, &t, 760, true), "b");
        advance_anchor(&db, &t, &quota(18100), 18160).unwrap();
        assert_eq!(send(&db, &t, 18160, true), "z");
        assert_eq!(progress(&db, &t).unwrap().unwrap().anchor_reset_at, 18100);
    }

    #[test]
    fn early_reset_during_a_follower_run_opens_a_round_but_anchor_preflight_does_not() {
        let (_dir, store) = store();
        let db = store.open().unwrap();
        let mut t = task();
        advance_anchor(&db, &t, &quota(100), 100).unwrap();
        let mut q = quota(18120);
        q.early_primary_reset = Some(crate::models::codex::CodexEarlyPrimaryReset {
            observed_at: 120,
            previous_reset_at: 10000,
        });
        // The anchor refreshed its own quota before sending at 130.
        assert_eq!(send(&db, &t, 130, true), "z");
        t.last_run_at = Some(140);
        advance_anchor(&db, &t, &q, 150).unwrap();
        assert_eq!(send(&db, &t, 730, true), "b");

        // The next early reset belongs to the anchor, not the follower whose
        // completion updated the task-wide last_run_at at 750.
        q.early_primary_reset = Some(crate::models::codex::CodexEarlyPrimaryReset {
            observed_at: 740,
            previous_reset_at: 18120,
        });
        q.hourly_reset_time = Some(18740);
        t.last_run_at = Some(750);
        advance_anchor(&db, &t, &q, 760).unwrap();
        let pending = progress(&db, &t).unwrap().unwrap();
        assert_eq!(pending.anchor_reset_at, 740);
        assert_eq!(pending.next_due_at, Some(1330));
        assert!(claim(&db, &t, 1329).is_none());
        assert_eq!(send(&db, &t, 1330, true), "z");
    }

    #[test]
    fn manual_round_during_early_reset_delay_does_not_restart_at_either_deadline() {
        let (_dir, store) = store();
        let mut t = task();
        t.schedule.quota_reset_delay_minutes = Some(5);
        let mut q = quota(18100);
        q.early_primary_reset = Some(crate::models::codex::CodexEarlyPrimaryReset {
            observed_at: 100,
            previous_reset_at: 300,
        });
        let db = store.open().unwrap();
        advance_anchor(&db, &t, &quota(300), 90).unwrap();
        advance_anchor(&db, &t, &q, 100).unwrap();
        assert!(claim(&db, &t, 100).is_none());
        let manual = start_manual_round_in(&db, &t, Some(&q), 150).unwrap();
        dispatched(&db, &manual.id, 150).unwrap();
        finish(&db, &manual.id, true).unwrap();
        t.last_run_at = Some(150);
        let round = progress(&db, &t).unwrap().unwrap();
        drop(db);
        let db = store.open().unwrap();
        for at in [400, 600] {
            advance_anchor(&db, &t, &q, at).unwrap();
            assert_eq!(progress(&db, &t).unwrap(), Some(round.clone()));
        }
        assert_eq!(send(&db, &t, 750, true), "b");
    }

    #[test]
    fn manual_start_opens_round_consumes_past_anchor_and_queues_followers() {
        let (_dir, store) = store();
        let db = store.open().unwrap();
        let t = task();
        let step = interval(&t);
        assert_eq!(step, 600);
        let stale_quota = quota(500);
        let c1 = start_manual_round_in(&db, &t, Some(&stale_quota), 1_000).unwrap();
        assert_eq!(c1.account_id, "z");
        dispatched(&db, &c1.id, 1_000).unwrap();
        finish(&db, &c1.id, true).unwrap();

        advance_anchor(&db, &t, &stale_quota, 1_030).unwrap();
        let p = progress(&db, &t).unwrap().unwrap();
        assert_eq!(p.total_count, 5);
        assert_eq!(p.completed_count, 1);
        assert_eq!(p.success_count, 1);
        assert_eq!(p.next_account_id.as_deref(), Some("b"));
        assert_eq!(p.next_due_at, Some(1_000 + step));

        assert!(claim(&db, &t, 1_000 + step - 1).is_none());
        let c2 = claim(&db, &t, 1_000 + step).unwrap();
        assert_eq!(c2.account_id, "b");
        dispatched(&db, &c2.id, 1_000 + step).unwrap();
        finish(&db, &c2.id, true).unwrap();
        let p2 = progress(&db, &t).unwrap().unwrap();
        assert_eq!(p2.next_account_id.as_deref(), Some("a"));
        assert_eq!(p2.next_due_at, Some(1_000 + step * 2));
    }

    #[test]
    fn stagger_gate_skips_blocked_anchor_and_follower_without_starving_followers() {
        use crate::models::codex::{CodexQuotaErrorInfo, CodexTokens};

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
            account.quota = Some(quota(5000));
            account
        };

        let healthy = make("healthy");
        assert_eq!(stagger_account_gate(&healthy, 0, 1000), ItemGate::Ready);
        assert_eq!(stagger_account_gate(&healthy, 1, 1000), ItemGate::Ready);

        let mut revoked = make("revoked");
        revoked.requires_reauth = true;
        assert_eq!(
            stagger_account_gate(&revoked, 0, 1000),
            ItemGate::Skip("skipped_auth_required")
        );
        assert_eq!(
            stagger_account_gate(&revoked, 1, 1000),
            ItemGate::Skip("skipped_auth_required")
        );

        let mut deactivated = make("deactivated");
        deactivated.quota_error = Some(CodexQuotaErrorInfo {
            code: Some("deactivated_workspace".into()),
            message: "API 返回错误 401 Unauthorized [error_code:deactivated_workspace]".into(),
            timestamp: 1,
        });
        assert_eq!(
            stagger_account_gate(&deactivated, 0, 1000),
            ItemGate::Skip("skipped_auth_required")
        );
        assert_eq!(
            stagger_account_gate(&deactivated, 1, 1000),
            ItemGate::Skip("skipped_auth_required")
        );

        // Start without an active round. The revoked anchor still supplies the reset.
        let (_dir, store) = store();
        let db = store.open().unwrap();
        let t = task();
        revoked.quota = Some(quota(100));
        assert!(claim_due_account(&db, &t, Some(&revoked), 100).unwrap().is_none());
        let p = progress(&db, &t).unwrap().unwrap();
        assert_eq!(p.skipped_count, 1);
        assert_eq!(p.next_account_id.as_deref(), Some("b"));
        let next = claim_one(&db, &t, 700, |pos, _| {
            Ok(stagger_account_gate(&healthy, pos, 700))
        })
        .unwrap()
        .expect("healthy follower must not be starved by blocked anchor");
        assert_eq!(next.account_id, "b");
    }
}
