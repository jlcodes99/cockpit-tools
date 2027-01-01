//! Durable scheduler claims and cancellation. Configuration saves and task
//! completion both merge against the current state under the same short lock.
use super::*;
use fs2::FileExt;
use sha2::{Digest, Sha256};
use std::future::Future;

fn try_file_lock(path: &Path) -> Result<Option<fs::File>, String> {
    let parent = path.parent().ok_or("无法定位 Codex 唤醒锁目录")?;
    fs::create_dir_all(parent).map_err(|e| format!("创建 Codex 唤醒锁目录失败: {}", e))?;
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .map_err(|e| format!("打开 Codex 唤醒锁失败: {}", e))?;
    match file.try_lock_exclusive() {
        Ok(()) => Ok(Some(file)),
        Err(error)
            if error.kind() == io::ErrorKind::WouldBlock
                || error.raw_os_error() == fs2::lock_contended_error().raw_os_error() =>
        {
            Ok(None)
        }
        Err(error) => Err(format!("获取 Codex 唤醒锁失败: {}", error)),
    }
}

pub(super) fn lock_task_state() -> Result<fs::File, String> {
    lock_task_state_at(&tasks_path()?)
}

pub(super) fn lock_task_state_at(legacy: &Path) -> Result<fs::File, String> {
    try_file_lock(&legacy.with_extension("json.lock"))?
        .ok_or_else(|| "Codex 唤醒任务状态正在更新，请重试".to_string())
}

pub fn try_task_run_lease(task_id: &str) -> Result<Option<fs::File>, String> {
    let filename = format!("{:x}.lock", Sha256::digest(task_id.as_bytes()));
    try_file_lock(&data_dir()?.join("codex_wakeup_run_locks").join(filename))
}

pub(super) fn preserve_run_metadata(next: &mut CodexWakeupState, current: &CodexWakeupState) {
    for task in &mut next.tasks {
        if let Some(saved) = current.tasks.iter().find(|saved| saved.id == task.id) {
            task.last_run_at = saved.last_run_at;
            task.last_status = saved.last_status.clone();
            task.last_message = saved.last_message.clone();
            task.last_success_count = saved.last_success_count;
            task.last_failure_count = saved.last_failure_count;
            task.last_duration_ms = saved.last_duration_ms;
        }
    }
}

pub(super) fn claim_in_state(
    state: &mut CodexWakeupState,
    task_id: &str,
    due_at: Option<i64>,
    require_enabled: bool,
    now: i64,
) -> Option<CodexWakeupTask> {
    if require_enabled && !state.enabled {
        return None;
    }
    let task = state.tasks.iter_mut().find(|task| task.id == task_id)?;
    if require_enabled && !task.enabled {
        return None;
    }
    if due_at.is_some_and(|due| due > now || task.last_run_at.unwrap_or(0) >= due) {
        return None;
    }
    task.last_run_at = Some(now);
    if task.quota_reset_plan.as_ref().is_some_and(|plan| plan.reset_at <= now) {
        task.quota_reset_plan = None;
    }
    task.last_status = Some(
        if require_enabled && task.execution_mode.as_deref() == Some("confirm") {
            "pending_confirmation"
        } else {
            "running"
        }
        .to_string(),
    );
    task.last_message = None;
    task.last_success_count = None;
    task.last_failure_count = None;
    task.last_duration_ms = None;
    task.updated_at = now;
    Some(task.clone())
}

pub(in crate::modules) fn save_quota_reset_plans(
    plans: Vec<(&CodexWakeupTask, Option<QuotaResetPlan>)>,
) -> Result<(), String> {
    let _lock = TASKS_LOCK.lock().map_err(|_| "获取 Codex 唤醒任务锁失败")?;
    let _file_lock = lock_task_state()?;
    let mut state = read_state_file()?;
    if !state.enabled {
        return Ok(());
    }
    let store = run_store()?;
    for (previous, plan) in plans {
        let Some(task) = state.tasks.iter_mut().find(|task| task.id == previous.id) else {
            continue;
        };
        if task.enabled
            && task.schedule == previous.schedule
            && task.account_ids == previous.account_ids
            && task.session_ids == previous.session_ids
            && task.use_api_service_pool == previous.use_api_service_pool
            && task.last_run_at == previous.last_run_at
            && task.quota_reset_plan == previous.quota_reset_plan
        {
            task.quota_reset_plan = plan;
            store.save_run(task)?;
        }
    }
    Ok(())
}

/// Called only while holding this task's run lease. A durable claim is written
/// before dispatch, so failures and restarts cannot blindly replay a paid call.
pub fn claim_task_run(
    task_id: &str,
    due_at: Option<i64>,
    require_enabled: bool,
) -> Result<Option<(CodexWakeupTask, HashMap<String, i64>)>, String> {
    let _lock = TASKS_LOCK.lock().map_err(|_| "获取 Codex 唤醒任务锁失败")?;
    let _file_lock = lock_task_state()?;
    let mut state = read_state_file()?;
    let mut blocked = HashMap::new();
    // A scheduled batch may have been converted to staggered mode since the
    // scheduler snapshot. Never let it bypass the single-item claim path.
    if require_enabled && state.tasks.iter().any(|t| t.id == task_id && is_staggered_quota_reset(t)) {
        return Ok(None);
    }
    if let Some(expected_due) = due_at {
        let (still_due, excluded) = state
            .tasks
            .iter()
            .find(|task| task.id == task_id)
            .map(|task| {
                crate::modules::codex_wakeup_scheduler::due_with_quota_blocks(task, chrono::Local::now())
            })
            .unwrap_or_default();
        blocked = excluded;
        if still_due != Some(expected_due) {
            return Ok(None);
        }
    }
    let Some(task) = claim_in_state(&mut state, task_id, due_at, require_enabled, now_ts()) else {
        return Ok(None);
    };
    run_store()?.save_run(&task)?;
    Ok(Some((task, blocked)))
}

fn dispatch_settings(task: &CodexWakeupTask) -> serde_json::Value {
    serde_json::json!({"account_ids":task.account_ids,"use_api_service_pool":task.use_api_service_pool,"session_ids":task.session_ids,"prompt":task.prompt,"model":task.model,
        "model_display_name":task.model_display_name,"model_reasoning_effort":task.model_reasoning_effort,
        "schedule":task.schedule,"execution_mode":task.execution_mode,"timeout":task.confirm_timeout_minutes})
}

pub(super) fn session_dispatch_current(expected: &CodexWakeupTask, automatic: bool) -> Result<bool, String> {
    let _lock = TASKS_LOCK.lock().map_err(|_| "CODEX_WAKEUP_LOCK")?;
    let _file_lock = lock_task_state()?;
    let state = read_state_file()?;
    Ok(session_dispatch_matches(&state, expected, automatic))
}

fn session_dispatch_matches(state: &CodexWakeupState, expected: &CodexWakeupTask, automatic: bool) -> bool {
    state.tasks.iter().any(|task| {
        task.id == expected.id && task.last_run_at == expected.last_run_at
            && task.last_status.as_deref() == Some("running")
            && (!automatic || (state.enabled && task.enabled))
            && dispatch_settings(task) == dispatch_settings(expected)
    })
}

#[test]
fn session_permit_is_bound_to_the_claim_and_exact_selection_after_confirmation() {
    let mut state = CodexWakeupState { enabled: true, ..Default::default() };
    let expected: CodexWakeupTask = serde_json::from_value(serde_json::json!({
        "id":"job", "name":"test", "enabled":true, "accountIds":["one"],
        "sessionIds":[uuid::Uuid::new_v4()], "prompt":"continue", "model":"fixture",
        "schedule":{"kind":"quota_reset"}, "createdAt":1, "updatedAt":2, "lastRunAt":3,
        "lastStatus":"pending_confirmation", "executionMode":"confirm"
    })).unwrap();
    state.tasks.push(expected.clone());
    assert!(!session_dispatch_matches(&state, &expected, true));
    authorize_in_state(&mut state, &expected, true).unwrap();
    assert!(session_dispatch_matches(&state, &expected, true));
    let approved = state.clone();
    state.tasks[0].session_ids = Some(vec![uuid::Uuid::new_v4()]);
    assert!(!session_dispatch_matches(&state, &expected, true));
    state = approved.clone();
    state.tasks[0].account_ids = vec!["other".into()];
    assert!(!session_dispatch_matches(&state, &expected, true));
    state = approved.clone();
    state.tasks[0].last_run_at = Some(4);
    assert!(!session_dispatch_matches(&state, &expected, true));
    state = approved;
    state.enabled = false;
    assert!(!session_dispatch_matches(&state, &expected, true));
    assert!(session_dispatch_matches(&state, &expected, false));
}

/// Revalidate the exact claimed configuration after approval, before model I/O.
pub fn authorize_task_dispatch(expected: &CodexWakeupTask, automatic: bool) -> Result<(), String> {
    let _lock = TASKS_LOCK.lock().map_err(|_| "CODEX_WAKEUP_LOCK")?;
    let _file_lock = lock_task_state()?;
    let mut state = read_state_file()?;
    let task = authorize_in_state(&mut state, expected, automatic)?;
    run_store()?.save_run(task)
}

fn authorize_in_state<'a>(
    state: &'a mut CodexWakeupState,
    expected: &CodexWakeupTask,
    automatic: bool,
) -> Result<&'a CodexWakeupTask, String> {
    if automatic && !state.enabled {
        return Err(cancelled_error());
    }
    let task = state
        .tasks
        .iter_mut()
        .find(|task| task.id == expected.id)
        .ok_or_else(cancelled_error)?;
    if (automatic && !task.enabled)
        || task.last_run_at != expected.last_run_at
        || task.last_status != expected.last_status
        || dispatch_settings(task) != dispatch_settings(expected)
    {
        return Err(cancelled_error());
    }
    task.last_status = Some("running".into());
    Ok(task)
}

pub(super) fn claimed_task_mut<'a>(
    state: &'a mut CodexWakeupState,
    claimed: &CodexWakeupTask,
) -> Option<&'a mut CodexWakeupTask> {
    state.tasks.iter_mut().find(|task| {
        task.id == claimed.id
            && task.last_run_at == claimed.last_run_at
            && matches!(
                task.last_status.as_deref(),
                Some("running" | "pending_confirmation")
            )
    })
}

fn record_dispatch_failure(task: &mut CodexWakeupTask, error: &str) {
    task.last_status = Some("error".to_string());
    task.last_message = Some(error.to_string());
    task.last_success_count = None;
    task.last_failure_count = None;
    task.last_duration_ms = None;
    task.updated_at = now_ts();
    // Keep last_run_at: failure never re-arms the same due event.
}

pub fn mark_task_run_failed(claimed: &CodexWakeupTask, error: &str) -> Result<(), String> {
    let _lock = TASKS_LOCK.lock().map_err(|_| "获取 Codex 唤醒任务锁失败")?;
    let _file_lock = lock_task_state()?;
    let mut state = read_state_file()?;
    if let Some(task) = claimed_task_mut(&mut state, claimed) {
        record_dispatch_failure(task, error);
        run_store()?.save_run(task)?;
    }
    Ok(())
}

pub(super) fn recover_interrupted_runs(
    state: &mut CodexWakeupState,
    store: &run_store::RunStore,
) -> Result<(), String> {
    recover_interrupted_runs_with(state, try_task_run_lease, |task| store.save_run(task))?;
    Ok(())
}

fn recover_interrupted_runs_with(
    state: &mut CodexWakeupState,
    mut acquire: impl FnMut(&str) -> Result<Option<fs::File>, String>,
    mut persist: impl FnMut(&CodexWakeupTask) -> Result<(), String>,
) -> Result<bool, String> {
    let mut changed = false;
    for task in &mut state.tasks {
        if !matches!(
            task.last_status.as_deref(),
            Some("running" | "pending_confirmation")
        ) {
            continue;
        }
        let Some(_lease) = acquire(&task.id)? else {
            continue;
        };
        // The process holding the run lease exited. The upstream may already
        // have accepted the request; expose failure and leave manual retry
        // available instead of automatically spending quota again.
        record_dispatch_failure(task, "CODEX_WAKEUP_RUN_INTERRUPTED");
        persist(task)?;
        logger::log_warn(&format!(
            "[CodexWakeup] 恢复中断任务，保留已认领事件并等待下次计划或手动重试: task_id={}",
            task.id
        ));
        changed = true;
    }
    Ok(changed)
}

pub(super) async fn await_with_cancel<T, F>(
    flag: Option<&Arc<AtomicBool>>,
    future: F,
) -> Result<T, String>
where
    F: Future<Output = Result<T, String>>,
{
    let future = Box::pin(future);
    let timed_request = Box::pin(async {
        tokio::time::timeout(Duration::from_secs(180), future)
            .await
            .map_err(|_| "Codex 唤醒请求超时".to_string())?
    });
    let Some(flag) = flag else {
        return timed_request.await;
    };
    tokio::select! {
        biased;
        _ = async {
            loop {
                if flag.load(Ordering::SeqCst) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(CODEX_WAKEUP_CANCEL_POLL_MS)).await;
            }
        } => Err(cancelled_error()),
        result = timed_request => result,
    }
}
