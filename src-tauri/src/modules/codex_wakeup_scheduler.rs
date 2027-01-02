use crate::models::codex::CodexQuota;
use crate::modules::codex_wakeup::{is_staggered_quota_reset, stagger, QuotaResetPlan};
use crate::modules::{codex_account, codex_local_access, codex_wakeup, logger};
use chrono::{DateTime, Datelike, Local, TimeZone};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::time::sleep;

static STARTED: OnceLock<Mutex<bool>> = OnceLock::new();
static RUNNING_TASKS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static ACTIVE_RUN_SCOPES: OnceLock<Mutex<HashMap<String, ActiveRunScope>>> = OnceLock::new();
static STARTUP_TRIGGERED: OnceLock<Mutex<bool>> = OnceLock::new();
static EARLY_RESET: tokio::sync::Notify = tokio::sync::Notify::const_new();
const WAKEUP_QUOTA_REFRESH_TIMEOUT: Duration = Duration::from_secs(60);
const PRIMARY_RESET_RECHECK_DELAY: Duration = Duration::from_secs(30);

// Wake the existing scheduler only after the account write commits. Concurrent
// notifications coalesce and never dispatch outside the normal task lease.
pub(super) fn notify_early_reset() {
    EARLY_RESET.notify_one();
}

fn started_flag() -> &'static Mutex<bool> {
    STARTED.get_or_init(|| Mutex::new(false))
}

fn running_tasks() -> &'static Mutex<HashSet<String>> {
    RUNNING_TASKS.get_or_init(|| Mutex::new(HashSet::new()))
}

fn startup_triggered_flag() -> &'static Mutex<bool> {
    STARTUP_TRIGGERED.get_or_init(|| Mutex::new(false))
}

fn lock_or_recover<'a, T>(mutex: &'a Mutex<T>, label: &str) -> std::sync::MutexGuard<'a, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(err) => {
            logger::log_warn(&format!(
                "[CodexWakeup] 检测到锁中毒，继续使用恢复数据: {}",
                label
            ));
            err.into_inner()
        }
    }
}

fn parse_time_to_minutes(value: &str) -> Option<i32> {
    let parts: Vec<&str> = value.trim().split(':').collect();
    if parts.len() != 2 {
        return None;
    }
    let hour: i32 = parts[0].parse().ok()?;
    let minute: i32 = parts[1].parse().ok()?;
    if !(0..=23).contains(&hour) || !(0..=59).contains(&minute) {
        return None;
    }
    Some(hour * 60 + minute)
}

fn build_local_datetime(date: chrono::NaiveDate, minutes: i32) -> Option<DateTime<Local>> {
    let hour = (minutes / 60) as u32;
    let minute = (minutes % 60) as u32;
    Local
        .with_ymd_and_hms(date.year(), date.month(), date.day(), hour, minute, 0)
        .earliest()
        .or_else(|| {
            Local
                .with_ymd_and_hms(date.year(), date.month(), date.day(), hour, minute, 0)
                .latest()
        })
}

struct QuotaResetTiming {
    plan: Option<QuotaResetPlan>,
    due: Option<i64>,
    next: Option<i64>,
    blocked: HashMap<String, i64>,
}

fn quota_reset_timing(task: &codex_wakeup::CodexWakeupTask, now: i64) -> QuotaResetTiming {
    let mut timing = QuotaResetTiming {
        plan: None,
        due: None,
        next: None,
        blocked: HashMap::new(),
    };
    let pool;
    let account_ids = if task.use_api_service_pool {
        pool = match codex_local_access::configured_active_pool_member_ids() {
            Ok(ids) => ids,
            Err(error) => {
                logger::log_warn(&format!("[CodexWakeup] 无法读取账号池重置计划: {error}"));
                timing.plan = task.quota_reset_plan.clone();
                return timing;
            }
        };
        &pool
    } else {
        &task.account_ids
    };
    if account_ids.is_empty() {
        return timing;
    }
    let quota_reset_window = task
        .schedule
        .quota_reset_window
        .as_deref()
        .unwrap_or("either");
    let include_primary = quota_reset_window == "either" || quota_reset_window == "primary_window";
    let include_secondary =
        quota_reset_window == "either" || quota_reset_window == "secondary_window";

    let mut accounts = if task.use_api_service_pool {
        codex_account::load_accounts_for_routing(account_ids)
            .filter(codex_wakeup::is_pool_wakeup_account)
            .collect::<Vec<_>>()
    } else {
        codex_account::load_indexed_accounts_by_ids(account_ids)
            .into_iter()
            .filter(|account| !codex_account::is_account_background_auth_blocked(account))
            .collect()
    };
    accounts.retain(|account| !account.frozen);
    let after = task.last_run_at.unwrap_or(task.created_at);
    // Compare each scheduled event with the last exhausted window, even on a late tick.
    for account in &accounts {
        if let Some(reset) = codex_local_access::known_quota_reset_at(account, after) {
            timing.blocked.insert(account.id.clone(), reset);
        }
    }
    let delay = i64::from(task.schedule.quota_reset_delay_minutes.unwrap_or(0)) * 60;
    let observed = accounts.iter().flat_map(|account| {
        let quota = account.quota.as_ref();
        let early = quota.and_then(|value| value.early_primary_reset);
        [
            (true, include_primary, early.map(|event| event.observed_at)),
            (true, include_primary, quota.and_then(CodexQuota::scheduled_primary_reset)),
            (false, include_secondary, quota.and_then(|value| value.weekly_reset_time)),
        ]
        .into_iter()
        .filter_map(move |(primary, include, reset)| {
            let reset_at = reset.filter(|_| include)?;
            Some((account.id.as_str(), primary, reset_at))
        })
    });
    // Once a known reset has passed, a quota refresh can replace it with the
    // next window while this task is still waiting out its configured delay.
    let retained = task.quota_reset_plan.as_ref().filter(|plan| {
        delay > 0 && plan.reset_at <= now
            && (if plan.primary { include_primary } else { include_secondary })
            && accounts.iter().any(|account| {
                let early = account.quota.as_ref().and_then(|q| q.early_primary_reset);
                account.id == plan.account_id
                    && (!plan.primary || early.is_none_or(|event| event.previous_reset_at != plan.reset_at))
            })
    });
    let retained = retained.map(|plan| (plan.account_id.as_str(), plan.primary, plan.reset_at));
    for (account_id, primary, reset_at) in observed.chain(retained) {
        if reset_at <= 0 || reset_at <= after {
            continue;
        }
        let Some(due) = reset_at.checked_add(delay) else {
            continue;
        };
        if timing.blocked.get(account_id).is_some_and(|reset| due < *reset) {
            continue;
        }
        if due <= now {
            timing.due = Some(timing.due.map_or(due, |current| current.max(due)));
        } else {
            timing.next = Some(timing.next.map_or(due, |current| current.min(due)));
        }
        if delay > 0 && timing.plan.as_ref().is_none_or(|plan| reset_at < plan.reset_at) {
            timing.plan = Some(QuotaResetPlan { account_id: account_id.into(), primary, reset_at });
        }
    }
    // Another member can trigger the batch while this account is still blocked.
    timing.blocked.retain(|_, reset| *reset > now);
    timing
}

pub(super) fn due_with_quota_blocks(
    task: &codex_wakeup::CodexWakeupTask,
    now: DateTime<Local>,
) -> (Option<i64>, HashMap<String, i64>) {
    if task.schedule.kind == "quota_reset" {
        if is_staggered_quota_reset(task) {
            return (None, HashMap::new());
        }
        let timing = quota_reset_timing(task, now.timestamp());
        return (timing.due, timing.blocked);
    }
    (current_due_at(task, now), HashMap::new())
}

fn current_due_at(
    task: &codex_wakeup::CodexWakeupTask,
    now: DateTime<Local>,
) -> Option<i64> {
    match task.schedule.kind.as_str() {
        "daily" => {
            let minutes = parse_time_to_minutes(task.schedule.daily_time.as_deref()?)?;
            let candidate = build_local_datetime(now.date_naive(), minutes)?.timestamp();
            if candidate <= now.timestamp() && task.last_run_at.unwrap_or(0) < candidate {
                Some(candidate)
            } else {
                None
            }
        }
        "weekly" => {
            let minutes = parse_time_to_minutes(task.schedule.weekly_time.as_deref()?)?;
            let weekday = now.weekday().num_days_from_sunday() as i32;
            if !task.schedule.weekly_days.contains(&weekday) {
                return None;
            }
            let candidate = build_local_datetime(now.date_naive(), minutes)?.timestamp();
            if candidate <= now.timestamp() && task.last_run_at.unwrap_or(0) < candidate {
                Some(candidate)
            } else {
                None
            }
        }
        "interval" => {
            let interval_seconds =
                i64::from(task.schedule.interval_hours.unwrap_or(4).max(1)) * 3600;
            let due_at = task.last_run_at.unwrap_or(task.created_at) + interval_seconds;
            if due_at <= now.timestamp() {
                Some(due_at)
            } else {
                None
            }
        }
        "startup" => None,
        _ => None,
    }
}

pub fn calculate_next_run_at(task: &codex_wakeup::CodexWakeupTask) -> Option<i64> {
    let now = Local::now();
    match task.schedule.kind.as_str() {
        "daily" => {
            let minutes = parse_time_to_minutes(task.schedule.daily_time.as_deref()?)?;
            for offset in 0..7 {
                let date = now.date_naive() + chrono::Duration::days(offset);
                let Some(candidate) = build_local_datetime(date, minutes).map(|dt| dt.timestamp())
                else {
                    continue;
                };
                if candidate > now.timestamp() {
                    return Some(candidate);
                }
            }
            None
        }
        "weekly" => {
            let minutes = parse_time_to_minutes(task.schedule.weekly_time.as_deref()?)?;
            for offset in 0..14 {
                let date = now.date_naive() + chrono::Duration::days(offset);
                let weekday = date.weekday().num_days_from_sunday() as i32;
                if !task.schedule.weekly_days.contains(&weekday) {
                    continue;
                }
                let Some(candidate) = build_local_datetime(date, minutes).map(|dt| dt.timestamp())
                else {
                    continue;
                };
                if candidate > now.timestamp() {
                    return Some(candidate);
                }
            }
            None
        }
        "interval" => {
            let interval_seconds =
                i64::from(task.schedule.interval_hours.unwrap_or(4).max(1)) * 3600;
            Some(task.last_run_at.unwrap_or(task.created_at) + interval_seconds)
        }
        "quota_reset" if is_staggered_quota_reset(task) => stagger::next_run_at(task, now.timestamp()),
        "quota_reset" => quota_reset_timing(task, now.timestamp()).next,
        "startup" => None,
        _ => None,
    }
}

fn mark_running(task_id: &str) -> bool {
    let mut guard = lock_or_recover(running_tasks(), "codex wakeup running tasks lock");
    guard.insert(task_id.to_string())
}

fn unmark_running(task_id: &str) {
    let mut guard = lock_or_recover(running_tasks(), "codex wakeup running tasks lock");
    guard.remove(task_id);
}

struct ActiveRunScope {
    scope: String,
    automatic: bool,
}

fn active_run_scopes() -> &'static Mutex<HashMap<String, ActiveRunScope>> {
    ACTIVE_RUN_SCOPES.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) fn cancel_task_scope(task_id: &str) -> Result<(), String> {
    let scopes = lock_or_recover(active_run_scopes(), "codex wakeup scopes lock");
    if let Some(active) = scopes.get(task_id) {
        codex_wakeup::cancel_wakeup_scope(&active.scope)?;
    }
    Ok(())
}

pub fn cancel_disabled_tasks(state: &codex_wakeup::CodexWakeupState) {
    let scopes = lock_or_recover(active_run_scopes(), "codex wakeup scopes lock");
    for (task_id, active) in scopes.iter() {
        let task = state.tasks.iter().find(|task| task.id == *task_id);
        let should_cancel = task.is_none()
            || (active.automatic && (!state.enabled || task.is_some_and(|task| !task.enabled)));
        if should_cancel {
            if let Err(error) = codex_wakeup::cancel_wakeup_scope(&active.scope) {
                logger::log_warn(&format!("[CodexWakeup] 取消任务失败: {}", error));
            }
        }
    }
}

struct TaskRunGuard {
    task_id: String,
    scope: String,
    lease: std::fs::File,
}

impl Drop for TaskRunGuard {
    fn drop(&mut self) {
        lock_or_recover(active_run_scopes(), "codex wakeup scopes lock").remove(&self.task_id);
        let _ = codex_wakeup::release_wakeup_scope(&self.scope);
        unmark_running(&self.task_id);
        // An inherited descriptor can keep a flock alive after this handle
        // closes. End this task's ownership explicitly before returning.
        if let Err(error) = fs2::FileExt::unlock(&self.lease) {
            logger::log_warn(&format!("[CodexWakeup] Failed to release task lease: {error}"));
        }
    }
}

#[cfg(all(test, unix))]
#[test]
fn completed_wakeup_releases_the_task_lease_even_if_another_descriptor_is_open() {
    use fs2::FileExt;
    let file = tempfile::NamedTempFile::new().unwrap();
    let lease = file.reopen().unwrap();
    lease.try_lock_exclusive().unwrap();
    let inherited = lease.try_clone().unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    assert!(mark_running(&id));
    let guard = TaskRunGuard {
        task_id: id.clone(),
        scope: id.clone(),
        lease,
    };
    let next = file.reopen().unwrap();
    assert!(next.try_lock_exclusive().is_err());
    drop(guard);
    next.try_lock_exclusive().expect("the finished task should no longer own the file lock");
    assert!(mark_running(&id));
    unmark_running(&id);
    drop(inherited);
    assert!(file.reopen().unwrap().try_lock_exclusive().is_err());
}

pub async fn run_task_now(
    app: Option<&AppHandle>,
    task_id: &str,
    trigger_type: &str,
    run_id: Option<String>,
) -> Result<codex_wakeup::CodexWakeupBatchResult, String> {
    Box::pin(run_task(app, task_id, trigger_type, run_id, None))
        .await?
        .ok_or_else(|| "唤醒任务已停用、删除或正在执行中".to_string())
}

fn primary_reset_pending(quota: &CodexQuota, now: i64) -> bool {
    quota.hourly_reset_time.is_none_or(|reset_at| reset_at <= now)
}

async fn refresh_after_wakeup(
    app: Option<&AppHandle>,
    ids: &[String],
) -> Vec<(String, CodexQuota)> {
    let refreshed = match tokio::time::timeout(
        WAKEUP_QUOTA_REFRESH_TIMEOUT,
        crate::modules::codex_quota::refresh_quotas_for_account_ids_in_background(ids, true),
    )
    .await
    {
        Ok(Ok(results)) => results
            .into_iter()
            .filter_map(|(id, result)| result.ok().map(|quota| (id, quota)))
            .collect::<Vec<_>>(),
        Ok(Err(error)) => {
            logger::log_warn(&format!("[CodexWakeup] 更新重置时间失败: {error}"));
            Vec::new()
        }
        Err(_) => {
            logger::log_warn("[CodexWakeup] 更新重置时间超时");
            Vec::new()
        }
    };
    if let Some(app) = app.filter(|_| !refreshed.is_empty()) {
        let _ = app.emit("codex://wakeup-quota-refreshed", ());
    }
    refreshed
}

enum RunOutcome {
    Completed(codex_wakeup::CodexWakeupBatchResult),
    SkippedAuth,
    SkippedFrozen,
}

#[derive(Debug, PartialEq, Eq)]
enum TaskAuthOutcome {
    Proceed(Vec<String>),
    SkippedAuth,
    PoolEmpty,
}

fn resolve_task_accounts_for_run(
    task: &codex_wakeup::CodexWakeupTask,
    candidate_ids: Vec<String>,
    blocked: &HashMap<String, i64>,
    require_enabled: bool,
) -> Result<TaskAuthOutcome, String> {
    if task.use_api_service_pool {
        return resolve_pool_for_run(None, blocked);
    }
    let mut ids = candidate_ids;
    ids.retain(|id| !blocked.contains_key(id));
    if !require_enabled {
        return Ok(TaskAuthOutcome::Proceed(ids));
    }
    let had_candidates = !ids.is_empty();
    let mut available = Vec::with_capacity(ids.len());
    let mut skipped_auth = false;
    for id in ids {
        let Some(account) = codex_account::load_account_checked(&id)? else {
            continue;
        };
        if codex_account::is_account_background_auth_blocked(&account) {
            skipped_auth = true;
        } else {
            available.push(id);
        }
    }
    if had_candidates && available.is_empty() {
        if skipped_auth {
            return Ok(TaskAuthOutcome::SkippedAuth);
        }
        return Err("CODEX_STALE_ACCOUNT".into());
    }
    Ok(TaskAuthOutcome::Proceed(available))
}

fn resolve_pool_for_run(
    confirmed: Option<&HashSet<String>>,
    blocked: &HashMap<String, i64>,
) -> Result<TaskAuthOutcome, String> {
    match codex_wakeup::resolve_pool_wakeup_accounts(confirmed)? {
        codex_wakeup::PoolWakeupResolution::Ready(mut ids) => {
            ids.retain(|id| !blocked.contains_key(id));
            Ok(TaskAuthOutcome::Proceed(ids))
        }
        codex_wakeup::PoolWakeupResolution::AllAuthBlocked => Ok(TaskAuthOutcome::SkippedAuth),
        codex_wakeup::PoolWakeupResolution::NoConfiguredAccounts => Ok(TaskAuthOutcome::PoolEmpty),
    }
}

// Confirmation may sit open while credentials or the pool change. Never expand
// the approved set and never label a removed member as a revoked credential.
fn resolve_confirmed_accounts(
    task: &codex_wakeup::CodexWakeupTask,
    ids: Vec<String>,
) -> Result<TaskAuthOutcome, String> {
    if task.use_api_service_pool {
        let approved = ids.into_iter().collect();
        resolve_pool_for_run(Some(&approved), &HashMap::new())
    } else {
        resolve_task_accounts_for_run(task, ids, &HashMap::new(), true)
    }
}

fn finalize_task_outcome(
    completed: &codex_wakeup::CodexWakeupTask,
    stagger_claim: Option<stagger::Claim>,
    outcome: Result<RunOutcome, String>,
) -> Result<Option<codex_wakeup::CodexWakeupBatchResult>, String> {
    match outcome {
        Ok(RunOutcome::SkippedAuth) => {
            if let Some(claim) = stagger_claim {
                if let Err(err) = stagger::skip_claim(&claim, "skipped_auth_required") {
                    logger::log_warn(&format!(
                        "[CodexWakeup] 更新错位唤醒跳过状态失败: task_id={}, error={}",
                        completed.id, err
                    ));
                }
            }
            if let Err(err) = codex_wakeup::mark_task_run_skipped_auth(completed) {
                logger::log_warn(&format!(
                    "[CodexWakeup] 记录唤醒鉴权跳过状态失败: task_id={}, error={}",
                    completed.id, err
                ));
            }
            Ok(None)
        }
        Ok(RunOutcome::SkippedFrozen) => {
            if let Some(claim) = stagger_claim {
                if let Err(err) = stagger::skip_claim(&claim, "skipped_account_frozen") {
                    logger::log_warn(&format!(
                        "[CodexWakeup] 更新错位唤醒静置跳过状态失败: task_id={}, error={}",
                        completed.id, err
                    ));
                }
            }
            if let Err(err) = codex_wakeup::mark_task_run_skipped_frozen(completed) {
                logger::log_warn(&format!(
                    "[CodexWakeup] 记录唤醒静置跳过状态失败: task_id={}, error={}",
                    completed.id, err
                ));
            }
            Ok(None)
        }
        Ok(RunOutcome::Completed(batch)) => {
            if let Some(claim) = stagger_claim {
                if let Err(err) = stagger::finish_claim(&claim, batch.success_count == 1) {
                    logger::log_warn(&format!(
                        "[CodexWakeup] 更新错位唤醒完成状态失败: task_id={}, error={}",
                        completed.id, err
                    ));
                }
            }
            if let Err(err) = codex_wakeup::update_task_after_run(completed, &batch.records) {
                logger::log_warn(&format!(
                    "[CodexWakeup] 更新唤醒任务状态失败: task_id={}, error={}",
                    completed.id, err
                ));
            }
            Ok(Some(batch))
        }
        Err(error) => {
            if let Some(claim) = stagger_claim {
                if let Err(err) = stagger::finish_claim(&claim, false) {
                    logger::log_warn(&format!(
                        "[CodexWakeup] 更新错位唤醒失败状态失败: task_id={}, error={}",
                        completed.id, err
                    ));
                }
            }
            if let Err(err) = codex_wakeup::mark_task_run_failed(completed, &error) {
                logger::log_warn(&format!(
                    "[CodexWakeup] 记录唤醒任务失败状态失败: task_id={}, error={}",
                    completed.id, err
                ));
            }
            Err(error)
        }
    }
}

enum ScheduledRun {
    Due(i64),
    Stagger,
}

async fn run_task(
    app: Option<&AppHandle>,
    task_id: &str,
    trigger_type: &str,
    run_id: Option<String>,
    scheduled: Option<ScheduledRun>,
) -> Result<Option<codex_wakeup::CodexWakeupBatchResult>, String> {
    let lease_task = task_id.to_string();
    let Some(lease) = codex_wakeup::run_state_task(move || {
        codex_wakeup::try_task_run_lease(&lease_task)
    }).await? else {
        return Ok(None);
    };
    if !mark_running(task_id) {
        return Ok(None);
    }
    let scope = format!("codex-wakeup-task:{}:{}", task_id, uuid::Uuid::new_v4());
    let _guard = TaskRunGuard {
        task_id: task_id.to_string(),
        scope: scope.clone(),
        lease,
    };
    let cancel_flag =
        codex_wakeup::resolve_cancel_flag(Some(&scope))?.ok_or("CODEX_WAKEUP_CANCEL_SCOPE")?;
    let require_enabled = trigger_type != "manual_task";
    lock_or_recover(active_run_scopes(), "codex wakeup scopes lock").insert(
        task_id.to_string(),
        ActiveRunScope {
            scope: scope.clone(),
            automatic: require_enabled,
        },
    );

    // Register cancellation first, then re-read enabled state while claiming.
    // A disable racing either side of the claim therefore cannot be lost.
    let claim_task = task_id.to_string();
    let (task, stagger_claim, blocked) = match scheduled {
        Some(ScheduledRun::Stagger) => {
            match codex_wakeup::run_state_task(move || stagger::tick(&claim_task)).await? {
                stagger::Tick::Dispatch(task, claim) => (*task, Some(claim), HashMap::new()),
                stagger::Tick::Idle => return Ok(None),
                stagger::Tick::Changed => {
                    drop(_guard);
                    if let Some(app) = app {
                        let _ = app.emit("codex://wakeup-task-finished", ());
                    }
                    return Ok(None);
                }
            }
        }
        other => {
            if other.is_none() && trigger_type == "manual_task" {
                let manual_task = claim_task.clone();
                if let Some((task, claim)) =
                    codex_wakeup::run_state_task(move || stagger::start_manual_round(&manual_task))
                        .await?
                {
                    (task, Some(claim), HashMap::new())
                } else {
                    let Some((task, blocked)) = codex_wakeup::run_state_task(move || {
                        codex_wakeup::claim_task_run(&claim_task, None, require_enabled)
                    })
                    .await?
                    else {
                        return Ok(None);
                    };
                    (task, None, blocked)
                }
            } else {
                let due_at = if let Some(ScheduledRun::Due(at)) = other {
                    Some(at)
                } else {
                    None
                };
                let Some((task, blocked)) = codex_wakeup::run_state_task(move || {
                    codex_wakeup::claim_task_run(&claim_task, due_at, require_enabled)
                })
                .await?
                else {
                    return Ok(None);
                };
                (task, None, blocked)
            }
        }
    };
    let context = codex_wakeup::TaskRunContext {
        session_task: task.session_ids.as_ref().map(|_| std::sync::Arc::new(task.clone())),
        stagger_claim_id: stagger_claim.as_ref().map(|claim| claim.id.clone()),
        trigger_type: trigger_type.to_string(),
        task_id: Some(task.id.clone()),
        task_name: Some(task.name.clone()),
    };
    let result: Result<RunOutcome, String> = async {
        let mut batch_task = task.clone();
        let initial_ids = if let Some(claim) = &stagger_claim {
            vec![claim.account_id.clone()]
        } else {
            batch_task.account_ids.clone()
        };
        let resolve_task = task.clone();
        let blocked_ids = blocked.clone();
        match codex_wakeup::run_state_task(move || {
            match resolve_task_accounts_for_run(
                &resolve_task,
                initial_ids,
                &blocked_ids,
                require_enabled,
            )? {
                TaskAuthOutcome::Proceed(ids) => Ok(Some(ids)),
                TaskAuthOutcome::SkippedAuth => Ok(None),
                TaskAuthOutcome::PoolEmpty => Err("CODEX_WAKEUP_POOL_EMPTY".to_string()),
            }
        })
        .await?
        {
            Some(ids) => batch_task.account_ids = ids,
            None => return Ok(RunOutcome::SkippedAuth),
        }
        if require_enabled {
            let before_freeze = batch_task.account_ids.len();
            let candidate_ids = batch_task.account_ids.clone();
            batch_task.account_ids = codex_wakeup::run_state_task(move || {
                Ok(codex_account::filter_unfrozen_account_ids(&candidate_ids))
            })
            .await?;
            if before_freeze > 0 && batch_task.account_ids.is_empty() {
                logger::log_info(&format!(
                    "[CodexWakeup] 目标账号均已静置，跳过本次定时唤醒: task_id={}",
                    task.id
                ));
                return Ok(RunOutcome::SkippedFrozen);
            }
        }
        Box::pin(crate::modules::codex_wakeup_confirmation::dispatch(
            app, &batch_task, require_enabled, cancel_flag, async {
                let mut ids = batch_task.account_ids.clone();
                if require_enabled && task.execution_mode.as_deref() == Some("confirm") {
                    let approved = task.clone();
                    ids = match codex_wakeup::run_state_task(move || {
                        resolve_confirmed_accounts(&approved, ids)
                    }).await? {
                        TaskAuthOutcome::Proceed(active) => active,
                        TaskAuthOutcome::SkippedAuth => return Ok(RunOutcome::SkippedAuth),
                        TaskAuthOutcome::PoolEmpty => return Err("CODEX_WAKEUP_POOL_EMPTY".into()),
                    };
                }
                if require_enabled {
                    let before_freeze = ids.len();
                    let candidate_ids = ids;
                    ids = codex_wakeup::run_state_task(move || {
                        Ok(codex_account::filter_unfrozen_account_ids(&candidate_ids))
                    })
                    .await?;
                    if before_freeze > 0 && ids.is_empty() {
                        logger::log_info(&format!(
                            "[CodexWakeup] 确认前目标账号均已静置，跳过本次定时唤醒: task_id={}",
                            task.id
                        ));
                        return Ok(RunOutcome::SkippedFrozen);
                    }
                }
                let expected = task.clone();
                codex_wakeup::run_state_task(move || {
                    codex_wakeup::authorize_task_dispatch(&expected, require_enabled)
                }).await?;
                Box::pin(codex_wakeup::run_batch(
                    app, ids, task.prompt.clone(),
                    codex_wakeup::CodexWakeupExecutionConfig {
                        model: task.model.clone(),
                        model_display_name: task.model_display_name.clone(),
                        model_reasoning_effort: task.model_reasoning_effort.clone(),
                    }, context, run_id, Some(&scope),
                )).await
                .map(RunOutcome::Completed)
            },
        )).await
    }.await;

    let completed = task.clone();
    let stagger_id = stagger_claim.as_ref().map(|claim| claim.account_id.clone());
    let finalized = codex_wakeup::run_state_task(move || {
        Ok(finalize_task_outcome(&completed, stagger_claim, result))
    }).await?;
    drop(_guard);
    if let Some(app) = app {
        let _ = app.emit("codex://wakeup-task-finished", ());
    }
    let result = match finalized {
        Ok(Some(batch)) => Ok(batch),
        Ok(None) => {
            return if !require_enabled {
                Err("CODEX_WAKEUP_AUTH_REQUIRED".into())
            } else {
                Ok(None)
            };
        }
        Err(error) => Err(error),
    };
    // Manual runs already report failure in their execution results dialog.
    if let Some(app) = app.filter(|_| require_enabled) {
        crate::modules::wakeup_failure_alerts::report_codex(app, &task.name, &result);
    }
    // Refresh reset windows through the existing deduplicating background
    // queue, after committing the run result. No scheduler lock spans I/O.
    let quota_reset = task.schedule.kind == "quota_reset";
    if let Some(batch) = result.as_ref().ok().filter(|_| quota_reset || task.use_api_service_pool) {
        let successful: Vec<_> = batch.records.iter().filter(|record| record.success)
            .map(|record| record.account_id.clone()).collect();
        let ids = if let Some(id) = stagger_id {
            vec![id]
        } else if task.use_api_service_pool {
            successful.clone()
        } else {
            task.account_ids.clone()
        };
        if ids.is_empty() {
            return result.map(Some);
        }
        let recheck_primary = quota_reset
            && task.schedule.quota_reset_window.as_deref() != Some("secondary_window");
        let successful: HashSet<_> = successful.into_iter().collect();
        let app = app.cloned();
        tauri::async_runtime::spawn(async move {
            let refreshed = refresh_after_wakeup(app.as_ref(), &ids).await;
            if !recheck_primary {
                return;
            }
            let now = Local::now().timestamp();
            let pending: Vec<_> = refreshed.into_iter()
                .filter(|(id, quota)| successful.contains(id) && primary_reset_pending(quota, now))
                .map(|(id, _)| id)
                .collect();
            if pending.is_empty() {
                return;
            }
            sleep(PRIMARY_RESET_RECHECK_DELAY).await;
            // A periodic or manual refresh may have filled the same window
            // while we waited. Re-read the authoritative snapshot first.
            let pending = codex_wakeup::run_state_task(move || {
                let now = Local::now().timestamp();
                Ok(pending.into_iter().filter(|id| {
                    codex_account::load_account(id).and_then(|account| account.quota)
                        .is_some_and(|quota| primary_reset_pending(&quota, now))
                }).collect::<Vec<_>>())
            }).await;
            match pending {
                Ok(ids) if !ids.is_empty() => { refresh_after_wakeup(app.as_ref(), &ids).await; }
                Ok(_) => {}
                Err(error) => logger::log_warn(&format!("[CodexWakeup] 复查主额度重置时间失败: {error}")),
            }
        });
    }
    result.map(Some)
}

pub async fn run_enabled_tasks_now(
    app: Option<&AppHandle>,
    trigger_type: &str,
) -> Result<u32, String> {
    let state = codex_wakeup::run_state_task(codex_wakeup::load_state_for_scheduler).await?;
    if !state.enabled {
        return Ok(0);
    }

    let normalized_trigger = {
        let trimmed = trigger_type.trim();
        if trimmed.is_empty() {
            "startup"
        } else {
            trimmed
        }
    };

    if normalized_trigger == "startup" {
        let app_handle = app.cloned();
        let startup_tasks: Vec<(String, i32)> = state
            .tasks
            .into_iter()
            .filter(|task| task.enabled && task.schedule.kind == "startup")
            .map(|task| {
                (
                    task.id,
                    task.schedule.startup_delay_minutes.unwrap_or(0).max(0),
                )
            })
            .collect();

        for (task_id, delay_minutes) in &startup_tasks {
            let task_id = task_id.clone();
            let app_handle = app_handle.clone();
            let delay_seconds = (*delay_minutes as u64) * 60;
            tauri::async_runtime::spawn(async move {
                if delay_seconds > 0 {
                    sleep(Duration::from_secs(delay_seconds)).await;
                }

                let current_state = match codex_wakeup::run_state_task(codex_wakeup::load_state_for_scheduler).await {
                    Ok(state) => state,
                    Err(err) => {
                        logger::log_warn(&format!(
                            "[CodexWakeup] 读取启动后任务状态失败: task_id={}, error={}",
                            task_id, err
                        ));
                        return;
                    }
                };
                let runnable_task = current_state
                    .tasks
                    .into_iter()
                    .find(|task| {
                        task.id == task_id && task.enabled && task.schedule.kind == "startup"
                    });
                let should_run = current_state.enabled && runnable_task.is_some();
                if !should_run {
                    return;
                }

                if let Err(err) = Box::pin(run_task(
                    app_handle.as_ref(),
                    &task_id,
                    "startup",
                    None,
                    None,
                ))
                .await
                {
                    logger::log_warn(&format!(
                        "[CodexWakeup] 启动后执行任务失败: task_id={}, error={}",
                        task_id, err
                    ));
                }
            });
        }
        return Ok(startup_tasks.len() as u32);
    }

    let mut started_count: u32 = 0;
    for task in state.tasks {
        if !task.enabled || task.schedule.kind == "startup" {
            continue;
        }
        match Box::pin(run_task(app, &task.id, normalized_trigger, None, None)).await {
            Ok(Some(_)) => {
                started_count += 1;
            }
            Ok(None) => {}
            Err(err) => {
                logger::log_warn(&format!(
                    "[CodexWakeup] 执行任务失败: task_id={}, error={}",
                    task.id, err
                ));
            }
        }
    }

    Ok(started_count)
}

pub fn trigger_startup_tasks_if_needed(app: AppHandle) {
    let state = match codex_wakeup::load_state_for_scheduler() {
        Ok(state) => state,
        Err(err) => {
            logger::log_warn(&format!("[CodexWakeup] 读取启动任务状态失败: {}", err));
            return;
        }
    };
    let has_startup_tasks = state
        .tasks
        .iter()
        .any(|task| task.enabled && task.schedule.kind == "startup");
    if !state.enabled || !has_startup_tasks {
        return;
    }

    let should_trigger = {
        let mut startup_triggered = lock_or_recover(
            startup_triggered_flag(),
            "codex wakeup startup trigger lock",
        );
        if *startup_triggered {
            false
        } else {
            *startup_triggered = true;
            true
        }
    };
    if !should_trigger {
        return;
    }

    tauri::async_runtime::spawn(async move {
        match run_enabled_tasks_now(Some(&app), "startup").await {
            Ok(started) => {
                if started > 0 {
                    logger::log_info(&format!(
                        "[CodexWakeup] 应用启动触发自启任务: started={}",
                        started
                    ));
                }
            }
            Err(err) => {
                logger::log_warn(&format!("[CodexWakeup] 应用启动触发自启任务失败: {}", err));
            }
        }
    });
}

async fn run_scheduler_once(app: &AppHandle) {
    let (state, due_tasks) = match codex_wakeup::run_state_task(|| {
        let state = codex_wakeup::load_state_for_scheduler()?;
        let now = Local::now();
        let due_tasks = if state.enabled && crate::modules::tray_layout::is_platform_enabled("codex") {
            let mut plans = Vec::new();
            let due = state.tasks.iter().filter(|task| task.enabled).filter_map(|task| {
                if task.schedule.kind != "quota_reset" {
                    return current_due_at(task, now).map(|due| (task.id.clone(), ScheduledRun::Due(due), false));
                }
                if is_staggered_quota_reset(task) {
                    // Even while waiting for the next item, check for a newer anchor reset.
                    return Some((task.id.clone(), ScheduledRun::Stagger, true));
                }
                let timing = quota_reset_timing(task, now.timestamp());
                if task.quota_reset_plan != timing.plan {
                    plans.push((task, timing.plan));
                }
                timing.due.map(|due| (task.id.clone(), ScheduledRun::Due(due), true))
            }).collect::<Vec<_>>();
            if !plans.is_empty() {
                if let Err(error) = codex_wakeup::save_quota_reset_plans(plans) {
                    logger::log_warn(&format!("[CodexWakeup] 保存额度重置计划失败: {error}"));
                }
            }
            due
        } else {
            Vec::new()
        };
        Ok((state, due_tasks))
    }).await {
        Ok(snapshot) => snapshot,
        Err(err) => {
            logger::log_warn(&format!("[CodexWakeup] 读取任务状态失败: {}", err));
            return;
        }
    };

    cancel_disabled_tasks(&state);
    for (task_id, scheduled, quota_reset) in due_tasks {
        if lock_or_recover(running_tasks(), "codex wakeup running tasks lock").contains(&task_id) {
            continue;
        }

        let trigger_type = if quota_reset {
            "quota_reset"
        } else {
            "scheduled"
        }
        .to_string();
        let app_handle = app.clone();
        tauri::async_runtime::spawn(async move {
            let result = Box::pin(run_task(
                Some(&app_handle),
                &task_id,
                &trigger_type,
                None,
                Some(scheduled),
            ))
            .await;
            if let Err(err) = result {
                logger::log_warn(&format!(
                    "[CodexWakeup] 调度任务执行失败: task_id={}, error={}",
                    task_id, err
                ));
            }
        });
    }
}

pub fn ensure_started(app: AppHandle) {
    let mut started = lock_or_recover(started_flag(), "codex wakeup scheduler started lock");
    if *started {
        return;
    }
    *started = true;

    tauri::async_runtime::spawn(async move {
        loop {
            run_scheduler_once(&app).await;
            tokio::select! {
                _ = sleep(Duration::from_secs(30)) => {}
                _ = EARLY_RESET.notified() => {}
            }
        }
    });
}

#[cfg(test)]
#[path = "codex_wakeup_stack_test.rs"]
mod stack_test;

#[cfg(test)]
#[path = "codex_wakeup_early_reset_tests.rs"]
mod early_reset_tests;

#[cfg(test)]
mod auth_skip_tests {
    use super::*;
    use crate::models::codex::{
        CodexAccount, CodexAccountIndex, CodexAccountSummary, CodexQuotaErrorInfo, CodexTokens,
    };
    use crate::modules::account_storage_tests::isolated_data;
    use serde_json::json;

    fn save_account_with_index(accounts: Vec<CodexAccount>) {
        let mut index = CodexAccountIndex::default();
        for account in accounts {
            index.accounts.push(CodexAccountSummary {
                id: account.id.clone(),
                email: account.email.clone(),
                plan_type: None,
                subscription_active_until: None,
                created_at: account.created_at,
                last_used: account.last_used,
            });
            codex_account::save_account(&account).unwrap();
        }
        codex_account::save_account_index(&index).unwrap();
    }

    fn make_account(id: &str, requires_reauth: bool, deactivated: bool) -> CodexAccount {
        let mut account = CodexAccount::new(
            id.into(),
            format!("{id}@example.invalid"),
            CodexTokens {
                id_token: "fixture-id".into(),
                access_token: "fixture-access".into(),
                refresh_token: Some("fixture-refresh".into()),
            },
        );
        account.requires_reauth = requires_reauth;
        if deactivated {
            account.quota_error = Some(CodexQuotaErrorInfo {
                code: Some("account_deactivated".into()),
                message: "API 返回错误 403 Forbidden [error_code:account_deactivated]".into(),
                timestamp: 1,
            });
        }
        account
    }

    #[test]
    fn pool_all_auth_blocked_skips_without_error_and_distinguishes_empty_pool() {
        let Some(_) = isolated_data(concat!(
            module_path!(),
            "::pool_all_auth_blocked_skips_without_error_and_distinguishes_empty_pool"
        )) else {
            return;
        };
        let task: codex_wakeup::CodexWakeupTask = serde_json::from_value(json!({
            "id": "pool-job", "name": "pool", "enabled": true,
            "accountIds": [], "useApiServicePool": true,
            "schedule": {"kind": "interval", "intervalHours": 4},
            "createdAt": 1, "updatedAt": 1
        }))
        .unwrap();

        // Truly empty pool stays PoolEmpty.
        assert_eq!(
            resolve_task_accounts_for_run(&task, vec![], &HashMap::new(), true).unwrap(),
            TaskAuthOutcome::PoolEmpty
        );

        let mut fixed = task.clone();
        fixed.use_api_service_pool = false;
        assert_eq!(
            resolve_task_accounts_for_run(&fixed, vec!["deleted".into()], &HashMap::new(), true),
            Err("CODEX_STALE_ACCOUNT".into())
        );

        // Pool with only auth-blocked OAuth members skips cleanly without error.
        let blocked_a = make_account("pool-a", true, false);
        let blocked_b = make_account("pool-b", false, true);
        save_account_with_index(vec![blocked_a, blocked_b, make_account("ready", false, false)]);
        assert_eq!(
            resolve_confirmed_accounts(&fixed, vec!["pool-a".into(), "deleted".into(), "ready".into()]).unwrap(),
            TaskAuthOutcome::Proceed(vec!["ready".to_owned()])
        );
        assert_eq!(
            resolve_confirmed_accounts(&fixed, vec!["pool-a".into()]).unwrap(),
            TaskAuthOutcome::SkippedAuth
        );
        let pool_path = crate::modules::account::get_data_dir()
            .unwrap()
            .join("codex_local_access.json");
        std::fs::write(
            pool_path,
            serde_json::to_vec(&json!({
                "enabled": true,
                "port": 1455,
                "apiKey": "fixture-primary-key",
                "accountIds": ["pool-a", "pool-b"],
                "createdAt": 1,
                "updatedAt": 2
            }))
            .unwrap(),
        )
        .unwrap();

        assert_eq!(
            resolve_task_accounts_for_run(&task, vec![], &HashMap::new(), true).unwrap(),
            TaskAuthOutcome::SkippedAuth
        );

        // This member was removed after confirmation. The remaining (blocked)
        // members were never approved and must not change the reported status.
        assert_eq!(
            resolve_confirmed_accounts(&task, vec!["ready".into()]).unwrap(),
            TaskAuthOutcome::PoolEmpty
        );
        codex_wakeup::save_state(&codex_wakeup::CodexWakeupState {
            enabled: true,
            tasks: vec![task],
            ..Default::default()
        })
        .unwrap();
        let _lease = codex_wakeup::try_task_run_lease("pool-job")
            .unwrap()
            .unwrap();
        let (claimed, _) = codex_wakeup::claim_task_run("pool-job", None, true)
            .unwrap()
            .unwrap();
        let finalized = finalize_task_outcome(&claimed, None, Ok(RunOutcome::SkippedAuth));
        assert!(matches!(finalized, Ok(None)));
        let saved = codex_wakeup::get_task("pool-job").unwrap().unwrap();
        assert_eq!(
            saved.last_status.as_deref(),
            Some("skipped_auth_required")
        );
        assert!(saved.last_message.is_none());
        assert_eq!(saved.last_failure_count, Some(0));
    }

    #[test]
    fn stagger_claim_turning_auth_blocked_finalizes_as_skipped_not_failed() {
        let Some(_) = isolated_data(concat!(
            module_path!(),
            "::stagger_claim_turning_auth_blocked_finalizes_as_skipped_not_failed"
        )) else {
            return;
        };
        let a = make_account("a", false, false);
        let b = make_account("b", false, false);
        save_account_with_index(vec![a, b]);
        let task: codex_wakeup::CodexWakeupTask = serde_json::from_value(json!({
            "id": "stagger-job", "name": "stagger", "enabled": true,
            "accountIds": ["a", "b"],
            "schedule": {"kind": "quota_reset", "accountStaggerMinutes": 10},
            "createdAt": 1, "updatedAt": 1
        }))
        .unwrap();
        codex_wakeup::save_state(&codex_wakeup::CodexWakeupState {
            enabled: true,
            tasks: vec![task],
            ..Default::default()
        })
        .unwrap();
        let _lease = codex_wakeup::try_task_run_lease("stagger-job")
            .unwrap()
            .unwrap();
        let (claimed, claim) = stagger::start_manual_round("stagger-job")
            .unwrap()
            .unwrap();

        // Account becomes auth-blocked right after claim before dispatch.
        let blocked_a = make_account("a", true, false);
        codex_account::save_account(&blocked_a).unwrap();
        assert_eq!(
            resolve_task_accounts_for_run(
                &claimed,
                vec![claim.account_id.clone()],
                &HashMap::new(),
                true
            )
            .unwrap(),
            TaskAuthOutcome::SkippedAuth
        );

        let finalized = finalize_task_outcome(&claimed, Some(claim), Ok(RunOutcome::SkippedAuth));
        assert!(matches!(finalized, Ok(None)));
        let saved = codex_wakeup::get_task("stagger-job").unwrap().unwrap();
        assert_eq!(
            saved.last_status.as_deref(),
            Some("skipped_auth_required")
        );
        assert!(saved.last_message.is_none());
        let progress = saved.stagger_progress.unwrap();
        assert_eq!(progress.skipped_count, 1);
        assert_eq!(progress.failure_count, 0);
        assert_eq!(progress.next_account_id.as_deref(), Some("b"));
    }
}
