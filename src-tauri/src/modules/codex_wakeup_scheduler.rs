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
        account_ids.iter().filter_map(|id| codex_account::load_account(id))
            .filter(codex_wakeup::is_pool_wakeup_account).collect::<Vec<_>>()
    } else {
        codex_account::load_indexed_accounts_by_ids(account_ids)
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
    let result = async {
        let mut batch_task = task.clone();
        if let Some(claim) = &stagger_claim {
            batch_task.account_ids = vec![claim.account_id.clone()];
        }
        if task.use_api_service_pool {
            batch_task.account_ids = codex_wakeup::run_state_task(codex_wakeup::resolve_pool_wakeup_account_ids).await?;
            if batch_task.account_ids.is_empty() {
                return Err("CODEX_WAKEUP_POOL_EMPTY".to_string());
            }
        }
        batch_task.account_ids.retain(|id| !blocked.contains_key(id));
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
                return Err("CODEX_WAKEUP_ALL_FROZEN".to_string());
            }
        }
        Box::pin(crate::modules::codex_wakeup_confirmation::dispatch(
            app, &batch_task, require_enabled, cancel_flag, async {
                let mut ids = batch_task.account_ids.clone();
                if task.use_api_service_pool && require_enabled && task.execution_mode.as_deref() == Some("confirm") {
                    let active = codex_wakeup::run_state_task(codex_wakeup::resolve_pool_wakeup_account_ids).await?;
                    let active = active.into_iter().collect::<HashSet<_>>();
                    ids.retain(|id| active.contains(id));
                    if ids.is_empty() {
                        return Err("CODEX_WAKEUP_POOL_EMPTY".to_string());
                    }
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
                        return Err("CODEX_WAKEUP_ALL_FROZEN".to_string());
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
            },
        )).await
    }.await;

    let completed = task.clone();
    let skipped_all_frozen = matches!(&result, Err(error) if error == "CODEX_WAKEUP_ALL_FROZEN");
    let stagger_id = stagger_claim.as_ref().map(|claim| claim.account_id.clone());
    let (result, update_result) = codex_wakeup::run_state_task(move || {
        if let Some(claim) = stagger_claim {
            let success = result.as_ref().is_ok_and(|batch| batch.success_count == 1);
            stagger::finish_claim(&claim, success)?;
        }
        let update = if skipped_all_frozen {
            codex_wakeup::mark_task_run_skipped_frozen(&completed)
        } else {
            match &result {
                Ok(batch) => codex_wakeup::update_task_after_run(&completed, &batch.records),
                Err(error) => codex_wakeup::mark_task_run_failed(&completed, error),
            }
        };
        Ok((result, update))
    }).await?;
    drop(_guard);
    if let Err(error) = update_result {
        logger::log_warn(&format!("[CodexWakeup] 更新任务执行结果失败: {}", error));
    } else if let Some(app) = app {
        let _ = app.emit("codex://wakeup-task-finished", ());
    }
    if skipped_all_frozen {
        return Ok(None);
    }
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
                let should_run = current_state.enabled
                    && current_state.tasks.iter().any(|task| {
                        task.id == task_id && task.enabled && task.schedule.kind == "startup"
                    });
                if !should_run {
                    return;
                }

                if let Err(err) = run_task_now(app_handle.as_ref(), &task_id, "startup", None).await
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

        match run_task_now(app, &task.id, normalized_trigger, None).await {
            Ok(_) => {
                started_count += 1;
            }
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
