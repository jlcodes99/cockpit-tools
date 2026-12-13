use crate::models::codex::CodexQuota;
use crate::modules::codex_wakeup::QuotaResetPlan;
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
const WAKEUP_QUOTA_REFRESH_TIMEOUT: Duration = Duration::from_secs(60);
const PRIMARY_RESET_RECHECK_DELAY: Duration = Duration::from_secs(30);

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
}

fn quota_reset_timing(task: &codex_wakeup::CodexWakeupTask, now: i64) -> QuotaResetTiming {
    let mut timing = QuotaResetTiming {
        plan: None,
        due: None,
        next: None,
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

    let accounts = if task.use_api_service_pool {
        account_ids.iter().filter_map(|id| codex_account::load_account(id))
            .filter(codex_wakeup::is_pool_wakeup_account).collect::<Vec<_>>()
    } else {
        codex_account::load_indexed_accounts_by_ids(account_ids)
    };
    let delay = i64::from(task.schedule.quota_reset_delay_minutes.unwrap_or(0)) * 60;
    let after = task.last_run_at.unwrap_or(task.created_at);
    let observed = accounts.iter().flat_map(|account| {
        let quota = account.quota.as_ref();
        [
            (true, include_primary, quota.and_then(|value| value.hourly_reset_time)),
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
            && accounts.iter().any(|account| account.id == plan.account_id)
    });
    let retained = retained.map(|plan| (plan.account_id.as_str(), plan.primary, plan.reset_at));
    for (account_id, primary, reset_at) in observed.chain(retained) {
        if reset_at <= 0 || reset_at <= after {
            continue;
        }
        let Some(due) = reset_at.checked_add(delay) else {
            continue;
        };
        if due <= now {
            timing.due = Some(timing.due.map_or(due, |current| current.max(due)));
        } else {
            timing.next = Some(timing.next.map_or(due, |current| current.min(due)));
        }
        if delay > 0 && timing.plan.as_ref().is_none_or(|plan| reset_at < plan.reset_at) {
            timing.plan = Some(QuotaResetPlan { account_id: account_id.into(), primary, reset_at });
        }
    }
    timing
}

pub(super) fn current_due_at(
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
        "quota_reset" => quota_reset_timing(task, now.timestamp()).due,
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
                let candidate = build_local_datetime(date, minutes)?.timestamp();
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
                let candidate = build_local_datetime(date, minutes)?.timestamp();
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
    _lease: std::fs::File,
}

impl Drop for TaskRunGuard {
    fn drop(&mut self) {
        lock_or_recover(active_run_scopes(), "codex wakeup scopes lock").remove(&self.task_id);
        let _ = codex_wakeup::release_wakeup_scope(&self.scope);
        unmark_running(&self.task_id);
    }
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

async fn run_task(
    app: Option<&AppHandle>,
    task_id: &str,
    trigger_type: &str,
    run_id: Option<String>,
    due_at: Option<i64>,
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
        _lease: lease,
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
    let Some(task) = codex_wakeup::run_state_task(move || {
        codex_wakeup::claim_task_run(&claim_task, due_at, require_enabled)
    }).await? else {
        return Ok(None);
    };
    let context = codex_wakeup::TaskRunContext {
        trigger_type: trigger_type.to_string(),
        task_id: Some(task.id.clone()),
        task_name: Some(task.name.clone()),
    };
    let result = Box::pin(async {
        let mut batch_task = task.clone();
        if task.use_api_service_pool {
            batch_task.account_ids =
                codex_wakeup::run_state_task(codex_wakeup::resolve_pool_wakeup_account_ids).await?;
            if batch_task.account_ids.is_empty() {
                return Err("CODEX_WAKEUP_POOL_EMPTY".to_string());
            }
        }
        Box::pin(crate::modules::codex_wakeup_confirmation::dispatch(
            app,
            &batch_task,
            require_enabled,
            cancel_flag,
            Box::pin(async {
                let mut ids = batch_task.account_ids.clone();
                if task.use_api_service_pool
                    && require_enabled
                    && task.execution_mode.as_deref() == Some("confirm")
                {
                    let active =
                        codex_wakeup::run_state_task(codex_wakeup::resolve_pool_wakeup_account_ids)
                            .await?;
                    let active = active.into_iter().collect::<HashSet<_>>();
                    ids.retain(|id| active.contains(id));
                    if ids.is_empty() {
                        return Err("CODEX_WAKEUP_POOL_EMPTY".to_string());
                    }
                }
                let expected = task.clone();
                codex_wakeup::run_state_task(move || {
                    codex_wakeup::authorize_task_dispatch(&expected, require_enabled)
                })
                .await?;
                Box::pin(codex_wakeup::run_batch(
                    app,
                    ids,
                    task.prompt.clone(),
                    codex_wakeup::CodexWakeupExecutionConfig {
                        model: task.model.clone(),
                        model_display_name: task.model_display_name.clone(),
                        model_reasoning_effort: task.model_reasoning_effort.clone(),
                    },
                    context,
                    run_id,
                    Some(&scope),
                ))
                .await
            }),
        ))
        .await
    })
    .await;

    let completed = task.clone();
    let (result, update_result) = codex_wakeup::run_state_task(move || {
        let update = match &result {
            Ok(batch) => codex_wakeup::update_task_after_run(&completed, &batch.records),
            Err(error) => codex_wakeup::mark_task_run_failed(&completed, error),
        };
        Ok((result, update))
    }).await?;
    if let Err(error) = update_result {
        logger::log_warn(&format!("[CodexWakeup] 更新任务执行结果失败: {}", error));
    } else if let Some(app) = app {
        let _ = app.emit("codex://wakeup-task-finished", ());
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
        let ids = if task.use_api_service_pool {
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
        tauri::async_runtime::spawn(Box::pin(async move {
            let refreshed = Box::pin(refresh_after_wakeup(app.as_ref(), &ids)).await;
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
                Ok(ids) if !ids.is_empty() => {
                    Box::pin(refresh_after_wakeup(app.as_ref(), &ids)).await;
                }
                Ok(_) => {}
                Err(error) => logger::log_warn(&format!("[CodexWakeup] 复查主额度重置时间失败: {error}")),
            }
        }));
    }
    result.map(Some)
}

async fn run_startup_task(app_handle: Option<AppHandle>, task_id: String, delay_seconds: u64) {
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

    if let Err(err) = Box::pin(run_task_now(app_handle.as_ref(), &task_id, "startup", None)).await {
        logger::log_warn(&format!(
            "[CodexWakeup] 启动后执行任务失败: task_id={}, error={}",
            task_id, err
        ));
    }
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
            tauri::async_runtime::spawn(Box::pin(run_startup_task(app_handle, task_id, delay_seconds)));
        }
        return Ok(startup_tasks.len() as u32);
    }

    let mut started_count: u32 = 0;
    for task in state.tasks {
        if !task.enabled || task.schedule.kind == "startup" {
            continue;
        }

        match Box::pin(run_task_now(app, &task.id, normalized_trigger, None)).await {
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

    tauri::async_runtime::spawn(Box::pin(async move {
        match Box::pin(run_enabled_tasks_now(Some(&app), "startup")).await {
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
    }));
}

async fn run_scheduled_task(
    app_handle: Option<AppHandle>,
    task_id: String,
    trigger_type: String,
    due_at: i64,
) {
    let result = Box::pin(run_task(
        app_handle.as_ref(),
        &task_id,
        &trigger_type,
        None,
        Some(due_at),
    ))
    .await;
    if let Err(err) = result {
        logger::log_warn(&format!(
            "[CodexWakeup] 调度任务执行失败: task_id={}, error={}",
            task_id, err
        ));
    }
}

async fn run_scheduler_once(app: &AppHandle) {
    let _ = run_scheduler_once_with_app(Some(app)).await;
}

pub(crate) async fn run_scheduler_once_with_app(
    app: Option<&AppHandle>,
) -> Vec<tauri::async_runtime::JoinHandle<()>> {
    let (state, due_tasks) = match codex_wakeup::run_state_task(|| {
        let state = codex_wakeup::load_state_for_scheduler()?;
        let now = Local::now();
        let due_tasks = if state.enabled && crate::modules::tray_layout::is_platform_enabled("codex") {
            let mut plans = Vec::new();
            let due = state.tasks.iter().filter(|task| task.enabled).filter_map(|task| {
                if task.schedule.kind != "quota_reset" {
                    return current_due_at(task, now).map(|due| (task.id.clone(), due, false));
                }
                let timing = quota_reset_timing(task, now.timestamp());
                if task.quota_reset_plan != timing.plan {
                    plans.push((task, timing.plan));
                }
                timing.due.map(|due| (task.id.clone(), due, true))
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
            return Vec::new();
        }
    };

    cancel_disabled_tasks(&state);
    let mut handles = Vec::new();
    for (task_id, due_at, quota_reset) in due_tasks {
        if lock_or_recover(running_tasks(), "codex wakeup running tasks lock").contains(&task_id) {
            continue;
        }

        let trigger_type = if quota_reset {
            "quota_reset"
        } else {
            "scheduled"
        }
        .to_string();
        let app_handle = app.cloned();
        handles.push(tauri::async_runtime::spawn(Box::pin(run_scheduled_task(
            app_handle,
            task_id,
            trigger_type,
            due_at,
        ))));
    }
    handles
}

pub fn ensure_started(app: AppHandle) {
    let mut started = lock_or_recover(started_flag(), "codex wakeup scheduler started lock");
    if *started {
        return;
    }
    *started = true;

    tauri::async_runtime::spawn(Box::pin(async move {
        loop {
            Box::pin(run_scheduler_once(&app)).await;
            sleep(Duration::from_secs(30)).await;
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    const MAX_UNPOLLED_FUTURE_BYTES: usize = 16 * 1024;

    fn check_future_bounded<F: std::future::Future>(
        failures: &mut Vec<String>,
        label: &str,
        fut: &F,
    ) {
        let size = std::mem::size_of_val(fut);
        eprintln!(
            "[future-size] {label}: {size} B ({:.1} KiB)",
            size as f64 / 1024.0
        );
        if size > MAX_UNPOLLED_FUTURE_BYTES {
            failures.push(format!("{label}: {size} B > {MAX_UNPOLLED_FUTURE_BYTES} B"));
        }
    }

    #[test]
    fn codex_wakeup_scheduler_futures_stay_bounded() {
        let mut failures = Vec::new();

        let fut_run_task = run_task(None, "task-1", "scheduled", None, None);
        check_future_bounded(&mut failures, "run_task", &fut_run_task);

        let fut_run_task_now = run_task_now(None, "task-1", "manual_task", None);
        check_future_bounded(&mut failures, "run_task_now", &fut_run_task_now);

        let fut_enabled = run_enabled_tasks_now(None, "scheduled");
        check_future_bounded(&mut failures, "run_enabled_tasks_now", &fut_enabled);

        let fut_startup = run_startup_task(None, "task-1".to_string(), 0);
        check_future_bounded(&mut failures, "run_startup_task", &fut_startup);

        let fut_scheduled =
            run_scheduled_task(None, "task-1".to_string(), "scheduled".to_string(), 0);
        check_future_bounded(&mut failures, "run_scheduled_task", &fut_scheduled);

        let fut_once = run_scheduler_once_with_app(None);
        check_future_bounded(&mut failures, "run_scheduler_once_with_app", &fut_once);

        assert!(
            failures.is_empty(),
            "oversized futures:\n{}",
            failures.join("\n")
        );
    }

    #[test]
    fn codex_wakeup_runs_on_2mib_tokio_worker_stack_without_overflow() {
        const CHILD_DATA_DIR: &str = "COCKPIT_WAKEUP_STACK_TEST_CHILD_DIR";
        let Some(data_dir) = std::env::var_os(CHILD_DATA_DIR) else {
            let data_dir = tempfile::tempdir().unwrap();
            let test_name = format!(
                "{}::codex_wakeup_runs_on_2mib_tokio_worker_stack_without_overflow",
                module_path!().split_once("::").unwrap().1
            );
            let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
            cmd.args(["--exact", &test_name, "--nocapture"])
                .env(CHILD_DATA_DIR, data_dir.path())
                .env("COCKPIT_TOOLS_TEST_DATA_DIR", data_dir.path())
                .env("COCKPIT_TOOLS_DATA_DIR", data_dir.path())
                .env("HOME", data_dir.path())
                .env("XDG_DATA_HOME", data_dir.path().join("xdg_data"))
                .env("XDG_CONFIG_HOME", data_dir.path().join("xdg_config"))
                .env("CODEX_HOME", data_dir.path().join(".codex"));
            for var in [
                "http_proxy",
                "https_proxy",
                "HTTP_PROXY",
                "HTTPS_PROXY",
                "all_proxy",
                "ALL_PROXY",
                "no_proxy",
                "NO_PROXY",
            ] {
                cmd.env_remove(var);
            }
            let output = cmd.output().unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                output.status.success() && stdout.contains("1 passed"),
                "isolated child failed (status={:?}):\nstdout:\n{stdout}\nstderr:\n{stderr}",
                output.status
            );
            return;
        };

        let data_dir = PathBuf::from(data_dir);
        assert_eq!(crate::modules::account::get_data_dir().unwrap(), data_dir);

        // Bind a local mock proxy that immediately returns 502 on CONNECT so
        // reqwest exercises the full transport/HTTP stack offline.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy_addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop_proxy = Arc::new(AtomicBool::new(false));
        let stop_proxy_thread = Arc::clone(&stop_proxy);
        let proxy_thread = std::thread::spawn(move || {
            while !stop_proxy_thread.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
                        let mut buf = [0u8; 1024];
                        let _ = stream.read(&mut buf);
                        let _ = stream.write_all(
                            b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
                        );
                        let _ = stream.flush();
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        let config_json = serde_json::json!({
            "global_proxy_enabled": true,
            "global_proxy_url": format!("http://{proxy_addr}"),
            "global_proxy_no_proxy": ""
        });
        std::fs::write(
            data_dir.join("config.json"),
            serde_json::to_vec_pretty(&config_json).unwrap(),
        )
        .unwrap();

        let access_token = format!(
            "e30.{}.sig",
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(r#"{"exp":4102444800}"#)
        );
        let now = chrono::Utc::now().timestamp();
        let mut account = crate::models::codex::CodexAccount::new(
            "acc-wakeup-stack-test".to_string(),
            "wakeup-stack-test@example.invalid".to_string(),
            crate::models::codex::CodexTokens {
                id_token: String::new(),
                access_token,
                refresh_token: None,
            },
        );
        account.requires_reauth = false;
        account.token_updated_at = Some(now);
        std::fs::create_dir_all(data_dir.join("codex_accounts")).unwrap();
        codex_account::save_account(&account).unwrap();
        let mut index = codex_account::load_account_index();
        index
            .accounts
            .push(crate::models::codex::CodexAccountSummary {
                id: account.id.clone(),
                email: account.email.clone(),
                plan_type: account.plan_type.clone(),
                subscription_active_until: account.subscription_active_until.clone(),
                created_at: account.created_at,
                last_used: account.last_used,
            });
        codex_account::save_account_index(&index).unwrap();

        let task = codex_wakeup::CodexWakeupTask {
            id: "task-wakeup-stack-test".to_string(),
            name: "Wakeup Stack Test".to_string(),
            enabled: true,
            account_ids: vec![account.id.clone()],
            use_api_service_pool: false,
            prompt: Some("hi".to_string()),
            model: None,
            model_display_name: None,
            model_reasoning_effort: None,
            schedule: codex_wakeup::CodexWakeupSchedule {
                kind: "interval".to_string(),
                daily_time: None,
                weekly_days: Vec::new(),
                weekly_time: None,
                interval_hours: Some(1),
                quota_reset_window: None,
                quota_reset_delay_minutes: None,
                startup_delay_minutes: None,
            },
            created_at: now - 7200,
            updated_at: now - 7200,
            last_run_at: None,
            last_status: None,
            last_message: None,
            last_success_count: None,
            last_failure_count: None,
            last_duration_ms: None,
            next_run_at: None,
            quota_reset_plan: None,
            execution_mode: Some("auto".to_string()),
            confirm_timeout_minutes: None,
        };
        let mut state = codex_wakeup::CodexWakeupState::default();
        state.enabled = true;
        state.tasks.push(task);
        codex_wakeup::save_state(&state).unwrap();

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_stack_size(2 * 1024 * 1024)
            .enable_all()
            .build()
            .unwrap();
        tauri::async_runtime::set(rt.handle().clone());

        rt.block_on(async {
            let handles = run_scheduler_once_with_app(None).await;
            assert_eq!(handles.len(), 1);
            for handle in handles {
                handle.await.unwrap();
            }

            let manual = tokio::spawn(async {
                run_task_now(None, "task-wakeup-stack-test", "manual_task", None).await
            })
            .await
            .unwrap()
            .unwrap();
            assert_eq!(manual.records.len(), 1);
            assert_eq!(manual.failure_count, 1);
        });

        let saved_task = codex_wakeup::get_task("task-wakeup-stack-test")
            .unwrap()
            .expect("task should remain in isolated state");
        assert_eq!(saved_task.last_failure_count, Some(1));

        stop_proxy.store(true, Ordering::Release);
        let _ = proxy_thread.join();
    }
}
