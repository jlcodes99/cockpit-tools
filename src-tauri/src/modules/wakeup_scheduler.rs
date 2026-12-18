use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use chrono::{DateTime, Datelike, Local, LocalResult, NaiveDate, TimeZone, Timelike};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;
use tokio::time::sleep;

use crate::{
    models::{quota::ModelQuota, Account},
    modules::{
        self,
        codex_wakeup_confirmation::{dispatch_with_confirmation, ConfirmationDetails},
    },
};

const DEFAULT_PROMPT: &str = "hi";
const DEFAULT_RESET_COOLDOWN_MINUTES: i32 = 10;
const RESET_SAFETY_MARGIN_MS: i64 = 2 * 60 * 1000;
const WAKEUP_TASKS_FILE: &str = "wakeup_tasks.json";

#[path = "antigravity_wakeup_store.rs"]
mod store;
#[cfg(test)]
#[path = "antigravity_wakeup_scheduler_tests.rs"]
mod tests;
static RULES_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WakeupTaskInput {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_run_at: Option<i64>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(
        default,
        alias = "execution_mode",
        skip_serializing_if = "Option::is_none"
    )]
    pub execution_mode: Option<String>,
    #[serde(
        default,
        alias = "confirm_timeout_minutes",
        skip_serializing_if = "Option::is_none"
    )]
    pub confirm_timeout_minutes: Option<i32>,
    pub schedule: ScheduleConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PersistedWakeupState {
    #[serde(default)]
    pub(crate) enabled: bool,
    #[serde(default)]
    tasks: Vec<WakeupTaskInput>,
    #[serde(default)]
    webview_seeded: bool,
    #[serde(default)]
    rules_revision: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleConfig {
    pub repeat_mode: String,
    pub daily_times: Option<Vec<String>>,
    pub weekly_days: Option<Vec<i32>>,
    pub weekly_times: Option<Vec<String>>,
    pub interval_hours: Option<i32>,
    pub interval_start_time: Option<String>,
    pub interval_end_time: Option<String>,
    pub selected_models: Vec<String>,
    pub selected_accounts: Vec<String>,
    pub crontab: Option<String>,
    pub wake_on_reset: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weekly_reset_only: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_reset_cooldown_minutes: Option<i32>,
    pub custom_prompt: Option<String>,
    pub max_output_tokens: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transport_mode: Option<modules::wakeup::WakeupTransportMode>,
    pub time_window_enabled: Option<bool>,
    pub time_window_start: Option<String>,
    pub time_window_end: Option<String>,
    pub fallback_times: Option<Vec<String>>,
    pub startup_delay_minutes: Option<i32>,
    pub execution_mode: Option<String>,
    pub confirm_timeout_minutes: Option<i32>,
}

#[derive(Debug, Clone)]
pub struct WakeupTask {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub last_run_at: Option<i64>,
    pub schedule: ScheduleConfigNormalized,
    pub execution_mode: String,
    pub confirm_timeout_minutes: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScheduleConfigNormalized {
    pub repeat_mode: String,
    pub daily_times: Vec<String>,
    pub weekly_days: Vec<i32>,
    pub weekly_times: Vec<String>,
    pub interval_hours: i32,
    pub interval_start_time: String,
    pub interval_end_time: String,
    pub selected_models: Vec<String>,
    pub selected_accounts: Vec<String>,
    pub crontab: Option<String>,
    pub wake_on_reset: bool,
    pub weekly_reset_only: bool,
    pub quota_reset_cooldown_minutes: i32,
    pub custom_prompt: Option<String>,
    pub max_output_tokens: i32,
    pub transport_mode: Option<modules::wakeup::WakeupTransportMode>,
    pub time_window_enabled: bool,
    pub time_window_start: Option<String>,
    pub time_window_end: Option<String>,
    pub fallback_times: Vec<String>,
    pub startup_delay_minutes: Option<i32>,
    pub execution_mode: String,
    pub confirm_timeout_minutes: i32,
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
struct ResetState {
    last_reset_trigger_timestamps: HashMap<String, String>,
    last_reset_trigger_at: HashMap<String, i64>,
    last_reset_remaining: HashMap<String, i32>,
    #[serde(default)]
    weekly_reset_boundaries: HashMap<String, i64>,
}

enum WakeupTargets {
    Models(Vec<String>),
    Reset(ResetPlan),
}

struct ResetPlan {
    pairs: HashMap<String, (String, String)>,
    state: ResetState,
    cooldown_ms: Option<i64>,
}

impl ResetPlan {
    fn target_is_current(&self, key: &str, account: &Account) -> bool {
        let Some((id, model)) = self.pairs.get(key) else {
            return false;
        };
        if *id != account.id {
            return false;
        }
        if self.cooldown_ms.is_none() {
            return true;
        }
        quota_for_model(account, model).is_some_and(|quota| {
            quota.percentage >= 100
                && self.state.last_reset_trigger_timestamps.get(key) == Some(&quota.reset_time)
        })
    }
}

impl WakeupTargets {
    fn model_for_account<'a>(&'a self, key: &'a str, account_id: &str) -> Option<&'a str> {
        match self {
            Self::Models(_) => Some(key),
            Self::Reset(plan) => plan
                .pairs
                .get(key)
                .filter(|(id, _)| id == account_id)
                .map(|(_, model)| model.as_str()),
        }
    }
}

#[derive(Default, Clone)]
struct SchedulerState {
    enabled: bool,
    tasks: Vec<WakeupTask>,
    running_tasks: HashSet<String>,
    reset_states: HashMap<String, ResetState>,
    /// 记录每个任务的实际执行时间，不会被前端 sync_state 覆盖
    last_executed_at: HashMap<String, i64>,
    last_claim_at: HashMap<String, i64>,
}

static STATE: OnceLock<Mutex<SchedulerState>> = OnceLock::new();
static STARTED: OnceLock<Mutex<bool>> = OnceLock::new();
static STARTUP_TRIGGERED: OnceLock<Mutex<bool>> = OnceLock::new();

#[derive(Debug, Clone)]
struct PendingConfirmation {
    task: WakeupTask,
    trigger_source: String,
    scheduled_at: i64,
    timeout_at: i64,
    due_at: Option<i64>,
}

static PENDING_CONFIRMATIONS: OnceLock<Mutex<HashMap<String, PendingConfirmation>>> =
    OnceLock::new();

fn pending_confirmations() -> &'static Mutex<HashMap<String, PendingConfirmation>> {
    PENDING_CONFIRMATIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn state() -> &'static Mutex<SchedulerState> {
    STATE.get_or_init(|| Mutex::new(SchedulerState::default()))
}

fn started_flag() -> &'static Mutex<bool> {
    STARTED.get_or_init(|| Mutex::new(false))
}

fn startup_triggered_flag() -> &'static Mutex<bool> {
    STARTUP_TRIGGERED.get_or_init(|| Mutex::new(false))
}

fn lock_or_recover<'a, T>(mutex: &'a Mutex<T>, label: &str) -> std::sync::MutexGuard<'a, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(err) => {
            modules::logger::log_warn(&format!(
                "[WakeupTasks] 检测到锁中毒，继续使用恢复数据: {}",
                label
            ));
            err.into_inner()
        }
    }
}

fn wakeup_store() -> Result<store::WakeupStore, String> {
    Ok(store::WakeupStore::new(
        modules::account::get_data_dir()?.join(WAKEUP_TASKS_FILE),
    ))
}

fn apply_state(config: &PersistedWakeupState, runtime: HashMap<String, store::Runtime>) {
    let mut guard = lock_or_recover(state(), "wakeup state lock");
    guard.enabled = config.enabled;
    guard.tasks = config
        .tasks
        .iter()
        .map(|task| {
            let mut schedule = task.schedule.clone();
            schedule.execution_mode = task.execution_mode.clone().or(schedule.execution_mode);
            schedule.confirm_timeout_minutes = task
                .confirm_timeout_minutes
                .or(schedule.confirm_timeout_minutes);
            let schedule = normalize_schedule(schedule);
            WakeupTask {
                id: task.id.clone(),
                name: task.name.clone(),
                enabled: task.enabled,
                last_run_at: task.last_run_at,
                execution_mode: schedule.execution_mode.clone(),
                confirm_timeout_minutes: schedule.confirm_timeout_minutes,
                schedule,
            }
        })
        .collect();
    guard.last_executed_at.clear();
    guard.last_claim_at.clear();
    let ids: HashSet<_> = config.tasks.iter().map(|task| task.id.as_str()).collect();
    guard.reset_states.retain(|id, _| ids.contains(id.as_str()));
    for (id, row) in runtime {
        if let Some(last_run) = row.last_run_at {
            guard.last_executed_at.insert(id.clone(), last_run);
        }
        if let Some(last_claim) = row.last_claim_at {
            guard.last_claim_at.insert(id.clone(), last_claim);
        }
        let previous = guard.reset_states.entry(id).or_default();
        previous.last_reset_trigger_timestamps = row.reset.last_reset_trigger_timestamps;
        previous.last_reset_trigger_at = row.reset.last_reset_trigger_at;
        previous.weekly_reset_boundaries = row.reset.weekly_reset_boundaries;
        previous
            .last_reset_remaining
            .extend(row.reset.last_reset_remaining);
    }
    lock_or_recover(pending_confirmations(), "pending confirmations lock")
        .retain(|_, pending| task_rule_is_current(&guard, &pending.task));
}

fn task_rule_is_current(state: &SchedulerState, expected: &WakeupTask) -> bool {
    state.enabled
        && state.tasks.iter().any(|task| {
            task.id == expected.id && task.enabled && task.schedule == expected.schedule
        })
}

pub fn load_state() -> Result<PersistedWakeupState, String> {
    let _guard = lock_or_recover(&RULES_LOCK, "wakeup rules lock");
    Ok(wakeup_store()?.load()?.0.unwrap_or_default())
}

fn apply_saved_state(store: &store::WakeupStore) -> Result<PersistedWakeupState, String> {
    let (config, runtime) = store.load()?;
    let config = config.unwrap_or_default();
    apply_state(&config, runtime);
    Ok(config)
}

pub fn restore_state_from_disk() {
    let _guard = lock_or_recover(&RULES_LOCK, "wakeup rules lock");
    if let Err(error) = wakeup_store().and_then(|store| apply_saved_state(&store)) {
        modules::logger::log_warn(&format!("[WakeupTasks] 读取持久化任务失败: {error}"));
    }
}

pub fn initialize_state(
    legacy: Option<PersistedWakeupState>,
) -> Result<PersistedWakeupState, String> {
    let _guard = lock_or_recover(&RULES_LOCK, "wakeup rules lock");
    let store = wakeup_store()?;
    if let Some(legacy) = legacy {
        seed_webview(&store, legacy)?;
    }
    apply_saved_state(&store)
}

fn seed_webview(store: &store::WakeupStore, legacy: PersistedWakeupState) -> Result<(), String> {
    let current = store.load()?.0;
    match current {
        Some(mut config) if !config.webview_seeded => {
            let old: HashMap<_, _> = legacy
                .tasks
                .iter()
                .map(|task| (task.id.as_str(), task))
                .collect();
            for task in &mut config.tasks {
                if let Some(old) = old.get(task.id.as_str()) {
                    if task.created_at == 0 {
                        task.created_at = old.created_at;
                    }
                    if task.execution_mode.is_none() && task.schedule.execution_mode.is_none() {
                        task.execution_mode = old
                            .execution_mode
                            .clone()
                            .or_else(|| old.schedule.execution_mode.clone());
                    }
                    if task.confirm_timeout_minutes.is_none()
                        && task.schedule.confirm_timeout_minutes.is_none()
                    {
                        task.confirm_timeout_minutes = old
                            .confirm_timeout_minutes
                            .or(old.schedule.confirm_timeout_minutes);
                    }
                    if old.last_run_at > task.last_run_at {
                        task.last_run_at = old.last_run_at;
                        store.seed_latest_run(task)?;
                    }
                }
            }
            config.webview_seeded = true;
            store.save_rules(&config, &[])?;
        }
        None => {
            let config = PersistedWakeupState {
                webview_seeded: true,
                ..legacy
            };
            store.save_rules(&config, &config.tasks.iter().collect::<Vec<_>>())?;
        }
        Some(_) => {}
    }
    Ok(())
}

fn normalize_schedule(raw: ScheduleConfig) -> ScheduleConfigNormalized {
    let daily_times = raw
        .daily_times
        .filter(|times| !times.is_empty())
        .unwrap_or_else(|| vec!["08:00".to_string()]);
    let weekly_days = raw
        .weekly_days
        .filter(|days| !days.is_empty())
        .unwrap_or_else(|| vec![1, 2, 3, 4, 5]);
    let weekly_times = raw
        .weekly_times
        .filter(|times| !times.is_empty())
        .unwrap_or_else(|| vec!["08:00".to_string()]);
    let interval_hours = raw.interval_hours.unwrap_or(4).max(1);
    let interval_start_time = raw
        .interval_start_time
        .unwrap_or_else(|| "07:00".to_string());
    let interval_end_time = raw.interval_end_time.unwrap_or_else(|| "22:00".to_string());
    let max_output_tokens = raw.max_output_tokens.unwrap_or(0).max(0);
    let fallback_times = raw
        .fallback_times
        .filter(|times| !times.is_empty())
        .unwrap_or_else(|| vec!["07:00".to_string()]);
    let startup_delay_minutes = raw
        .startup_delay_minutes
        .map(|value| value.clamp(0, 24 * 60));
    let execution_mode = raw
        .execution_mode
        .filter(|mode| mode == "auto" || mode == "confirm")
        .unwrap_or_else(|| "auto".to_string());
    let confirm_timeout_minutes = raw
        .confirm_timeout_minutes
        .filter(|&v| v >= 1 && v <= 60)
        .unwrap_or(5);
    let wake_on_reset = raw.wake_on_reset.unwrap_or(false);
    let weekly_reset_only = raw.weekly_reset_only.unwrap_or(false);
    let quota_reset_cooldown_minutes = raw
        .quota_reset_cooldown_minutes
        .filter(|&minutes| {
            wake_on_reset && !weekly_reset_only && minutes >= DEFAULT_RESET_COOLDOWN_MINUTES
        })
        .unwrap_or(DEFAULT_RESET_COOLDOWN_MINUTES);
    ScheduleConfigNormalized {
        repeat_mode: raw.repeat_mode,
        daily_times,
        weekly_days,
        weekly_times,
        interval_hours,
        interval_start_time,
        interval_end_time,
        selected_models: raw.selected_models,
        selected_accounts: raw.selected_accounts,
        crontab: raw.crontab,
        wake_on_reset,
        weekly_reset_only,
        quota_reset_cooldown_minutes,
        custom_prompt: raw.custom_prompt,
        max_output_tokens,
        transport_mode: raw.transport_mode,
        time_window_enabled: raw.time_window_enabled.unwrap_or(false),
        time_window_start: raw.time_window_start,
        time_window_end: raw.time_window_end,
        fallback_times,
        startup_delay_minutes,
        execution_mode,
        confirm_timeout_minutes,
    }
}

pub fn sync_state(
    enabled: bool,
    tasks: Vec<WakeupTaskInput>,
    expected_rules_revision: Option<u64>,
) -> Result<PersistedWakeupState, String> {
    let _guard = lock_or_recover(&RULES_LOCK, "wakeup rules lock");
    let store = wakeup_store()?;
    let current = store.load()?.0.unwrap_or_default();
    if expected_rules_revision.is_some_and(|revision| revision != current.rules_revision) {
        return Err("WAKEUP_RULES_CHANGED".into());
    }
    let existing: HashSet<_> = current.tasks.iter().map(|task| task.id.as_str()).collect();
    let config = PersistedWakeupState {
        enabled,
        tasks,
        webview_seeded: true,
        rules_revision: current.rules_revision.saturating_add(1),
    };
    let new_tasks: Vec<_> = config
        .tasks
        .iter()
        .filter(|task| !existing.contains(task.id.as_str()))
        .collect();
    store.save_rules(&config, &new_tasks)?;
    apply_saved_state(&store)
}

pub fn trigger_startup_tasks_if_needed(app: AppHandle) {
    let has_startup_tasks = {
        let guard = lock_or_recover(state(), "wakeup state lock");
        guard.enabled
            && guard
                .tasks
                .iter()
                .any(|task| task.enabled && task.schedule.startup_delay_minutes.is_some())
    };
    if !has_startup_tasks {
        return;
    }

    let should_trigger = {
        let mut startup_triggered =
            lock_or_recover(startup_triggered_flag(), "wakeup startup trigger lock");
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
        let started = run_enabled_tasks_now(&app, "startup").await;
        if started > 0 {
            modules::logger::log_info(&format!(
                "[WakeupTasks] 应用启动触发自启任务: started={}",
                started
            ));
        }
    });
}

pub fn ensure_started(app: AppHandle) {
    let mut started = lock_or_recover(started_flag(), "wakeup started lock");
    if *started {
        return;
    }
    *started = true;

    tauri::async_runtime::spawn(async move {
        loop {
            run_scheduler_once(&app).await;
            // 检查确认超时，避免因前端未调用导致确认任务堆积
            if let Err(e) = check_and_handle_timeouts(&app).await {
                modules::logger::log_warn(&format!("[WakeupTasks] 超时检查失败: {}", e));
            }
            sleep(Duration::from_secs(30)).await;
        }
    });
}

pub async fn run_enabled_tasks_now(app: &AppHandle, trigger_source: &str) -> usize {
    let snapshot = {
        let guard = lock_or_recover(state(), "wakeup state lock");
        guard.clone()
    };

    if !snapshot.enabled {
        return 0;
    }

    let source = {
        let trimmed = trigger_source.trim();
        if trimmed.is_empty() {
            "startup"
        } else {
            trimmed
        }
    };

    if source == "startup" {
        let startup_tasks: Vec<(String, i32)> = snapshot
            .tasks
            .iter()
            .filter(|task| task.enabled)
            .filter_map(|task| {
                task.schedule
                    .startup_delay_minutes
                    .map(|delay| (task.id.clone(), delay.max(0)))
            })
            .collect();

        for (task_id, delay_minutes) in startup_tasks.iter() {
            let app_handle = app.clone();
            let task_id = task_id.clone();
            let delay_seconds = (*delay_minutes as u64) * 60;
            tauri::async_runtime::spawn(async move {
                if delay_seconds > 0 {
                    sleep(Duration::from_secs(delay_seconds)).await;
                }
                if let Some(task) = resolve_startup_task_to_run(&task_id) {
                    run_task(&app_handle, &task, "startup", None).await;
                }
            });
        }
        return startup_tasks.len();
    }

    let mut started_count = 0usize;
    for task in snapshot.tasks.iter() {
        if !task.enabled || task.schedule.startup_delay_minutes.is_some() {
            continue;
        }
        let running = {
            let guard = lock_or_recover(state(), "wakeup state lock");
            guard.running_tasks.contains(&task.id)
        };
        if running {
            continue;
        }
        run_task(app, task, source, None).await;
        started_count += 1;
    }

    started_count
}

fn resolve_startup_task_to_run(task_id: &str) -> Option<WakeupTask> {
    let guard = lock_or_recover(state(), "wakeup state lock");
    if !guard.enabled || guard.running_tasks.contains(task_id) {
        return None;
    }
    guard
        .tasks
        .iter()
        .find(|task| {
            task.id == task_id && task.enabled && task.schedule.startup_delay_minutes.is_some()
        })
        .cloned()
}

fn parse_time_to_minutes(value: &str) -> Option<i32> {
    let parts: Vec<&str> = value.trim().split(':').collect();
    if parts.len() != 2 {
        return None;
    }
    let h: i32 = parts[0].parse().ok()?;
    let m: i32 = parts[1].parse().ok()?;
    if h < 0 || h > 23 || m < 0 || m > 59 {
        return None;
    }
    Some(h * 60 + m)
}

fn is_in_time_window(start: Option<&String>, end: Option<&String>, now: DateTime<Local>) -> bool {
    let Some(start) = start else {
        return true;
    };
    let Some(end) = end else {
        return true;
    };
    let Some(start_minutes) = parse_time_to_minutes(start) else {
        return true;
    };
    let Some(end_minutes) = parse_time_to_minutes(end) else {
        return true;
    };
    let current_minutes = (now.hour() as i32) * 60 + now.minute() as i32;

    if start_minutes <= end_minutes {
        current_minutes >= start_minutes && current_minutes < end_minutes
    } else {
        current_minutes >= start_minutes || current_minutes < end_minutes
    }
}

fn next_run_time(
    schedule: &ScheduleConfigNormalized,
    after: DateTime<Local>,
) -> Option<DateTime<Local>> {
    let mut results: Vec<DateTime<Local>> = Vec::new();
    if schedule.repeat_mode == "daily" && !schedule.daily_times.is_empty() {
        let mut times = schedule.daily_times.clone();
        times.sort();
        for day_offset in 0..7 {
            for time in &times {
                if let Some(candidate) = build_datetime(after, day_offset, &time) {
                    if candidate > after {
                        results.push(candidate);
                        if !results.is_empty() {
                            return results.into_iter().min();
                        }
                    }
                }
            }
        }
    } else if schedule.repeat_mode == "weekly"
        && !schedule.weekly_days.is_empty()
        && !schedule.weekly_times.is_empty()
    {
        let mut times = schedule.weekly_times.clone();
        times.sort();
        for day_offset in 0..14 {
            let date = after + chrono::Duration::days(day_offset);
            let weekday = date.weekday().num_days_from_sunday() as i32;
            if schedule.weekly_days.contains(&weekday) {
                for time in &times {
                    if let Some(candidate) = build_datetime_from_date(date, &time) {
                        if candidate > after {
                            results.push(candidate);
                            if !results.is_empty() {
                                return results.into_iter().min();
                            }
                        }
                    }
                }
            }
        }
    } else if schedule.repeat_mode == "interval" {
        let start_minutes = parse_time_to_minutes(&schedule.interval_start_time).unwrap_or(7 * 60);
        let end_minutes = parse_time_to_minutes(&schedule.interval_end_time).unwrap_or(22 * 60);
        let interval = chrono::Duration::hours(i64::from(schedule.interval_hours.max(1)));
        let crosses_midnight = start_minutes > end_minutes;
        let first_day_offset = if crosses_midnight { -1 } else { 0 };
        let after_date = after.date_naive();
        let mut next_run: Option<DateTime<Local>> = None;

        for day_offset in first_day_offset..7 {
            let Some(base_date) = after_date.checked_add_signed(chrono::Duration::days(day_offset))
            else {
                continue;
            };
            let Some(window_start) = build_datetime_from_minutes(base_date, start_minutes).single()
            else {
                continue;
            };
            if next_run.is_some_and(|next| next <= window_start) {
                break;
            }
            let window_end = if crosses_midnight {
                build_datetime_from_minutes(base_date.succ_opt()?, end_minutes)
                    .earliest()
                    .or_else(|| {
                        // A missing end during a spring-forward gap uses the old offset,
                        // advancing by the gap as the JavaScript preview does.
                        build_datetime_from_minutes(base_date, end_minutes)
                            .single()
                            .and_then(|end| end.checked_add_signed(chrono::Duration::days(1)))
                    })
            } else {
                build_datetime_from_minutes(base_date, end_minutes).single()
            };
            let Some(window_end) = window_end else {
                continue;
            };

            let mut candidate = window_start;
            while candidate <= window_end {
                if candidate > after {
                    next_run = Some(next_run.map_or(candidate, |next| candidate.min(next)));
                    break;
                }
                candidate += interval;
            }
        }
        return next_run;
    }
    None
}

fn build_datetime(base: DateTime<Local>, day_offset: i64, time: &str) -> Option<DateTime<Local>> {
    let date = base + chrono::Duration::days(day_offset);
    build_datetime_from_date(date, time)
}

fn build_datetime_from_date(date: DateTime<Local>, time: &str) -> Option<DateTime<Local>> {
    let parts: Vec<&str> = time.split(':').collect();
    if parts.len() != 2 {
        return None;
    }
    let h: u32 = parts[0].parse().ok()?;
    let m: u32 = parts[1].parse().ok()?;
    let naive_date = date.date_naive();
    let naive = naive_date.and_hms_opt(h, m, 0)?;
    Local.from_local_datetime(&naive).single()
}

fn build_datetime_from_minutes(date: NaiveDate, minutes: i32) -> LocalResult<DateTime<Local>> {
    let h = (minutes / 60) as u32;
    let m = (minutes % 60) as u32;
    match date.and_hms_opt(h, m, 0) {
        Some(naive) => Local.from_local_datetime(&naive),
        None => LocalResult::None,
    }
}

#[cfg(test)]
mod interval_schedule_tests {
    use super::*;

    fn schedule(start: &str, end: &str) -> ScheduleConfigNormalized {
        normalize_schedule(
            serde_json::from_value(serde_json::json!({
                "repeatMode": "interval",
                "intervalStartTime": start,
                "intervalEndTime": end,
                "intervalHours": 2,
                "selectedModels": [],
                "selectedAccounts": []
            }))
            .unwrap(),
        )
    }

    #[test]
    fn finds_the_remaining_run_in_yesterdays_overnight_window() {
        let interval = schedule("22:00", "02:00");
        let after_midnight = Local.with_ymd_and_hms(2026, 1, 1, 0, 1, 0).unwrap();
        let window_end = Local.with_ymd_and_hms(2026, 1, 1, 2, 0, 0).unwrap();
        let next_window = Local.with_ymd_and_hms(2026, 1, 1, 22, 0, 0).unwrap();

        assert_eq!(next_run_time(&interval, after_midnight), Some(window_end));
        assert_eq!(next_run_time(&interval, window_end), Some(next_window));
    }

    #[test]
    fn equal_interval_bounds_run_once_per_day() {
        let interval = schedule("10:00", "10:00");
        let after = Local.with_ymd_and_hms(2026, 1, 1, 10, 1, 0).unwrap();
        let next_day = Local.with_ymd_and_hms(2026, 1, 2, 10, 0, 0).unwrap();

        assert_eq!(next_run_time(&interval, after), Some(next_day));
    }
}

#[derive(Debug, Clone)]
struct CronField {
    values: HashSet<i32>,
    wildcard: bool,
}

impl CronField {
    fn contains(&self, value: i32) -> bool {
        self.values.contains(&value)
    }
}

#[derive(Debug, Clone)]
struct ParsedCrontab {
    minute: CronField,
    hour: CronField,
    day_of_month: CronField,
    month: CronField,
    day_of_week: CronField,
}

fn next_crontab_time(expr: &str, after: DateTime<Local>) -> Option<DateTime<Local>> {
    let parsed = parse_crontab_expression(expr).ok()?;
    let mut candidate = (after + chrono::Duration::minutes(1))
        .with_second(0)
        .and_then(|value| value.with_nanosecond(0))?;

    const MAX_LOOKAHEAD_MINUTES: i64 = 366 * 24 * 60;
    for _ in 0..MAX_LOOKAHEAD_MINUTES {
        if crontab_matches_time(&parsed, candidate) {
            return Some(candidate);
        }
        candidate += chrono::Duration::minutes(1);
    }
    None
}

fn crontab_matches_time(expr: &ParsedCrontab, candidate: DateTime<Local>) -> bool {
    let minute = candidate.minute() as i32;
    let hour = candidate.hour() as i32;
    let day_of_month = candidate.day() as i32;
    let month = candidate.month() as i32;
    let day_of_week = candidate.weekday().num_days_from_sunday() as i32;

    if !expr.minute.contains(minute) || !expr.hour.contains(hour) || !expr.month.contains(month) {
        return false;
    }

    let day_of_month_match = expr.day_of_month.contains(day_of_month);
    let day_of_week_match = expr.day_of_week.contains(day_of_week);
    let day_match = if expr.day_of_month.wildcard && expr.day_of_week.wildcard {
        true
    } else if expr.day_of_month.wildcard {
        day_of_week_match
    } else if expr.day_of_week.wildcard {
        day_of_month_match
    } else {
        day_of_month_match || day_of_week_match
    };

    day_match
}

pub fn validate_crontab_expression(expr: &str) -> Result<(), String> {
    parse_crontab_expression(expr).map(|_| ())
}

fn parse_crontab_expression(expr: &str) -> Result<ParsedCrontab, String> {
    let parts: Vec<&str> = expr.trim().split_whitespace().collect();
    if parts.len() != 5 {
        return Err("crontab 表达式必须是 5 段（分 时 日 月 周）".to_string());
    }

    Ok(ParsedCrontab {
        minute: parse_cron_field(parts[0], 0, 59, false, "分钟")?,
        hour: parse_cron_field(parts[1], 0, 23, false, "小时")?,
        day_of_month: parse_cron_field(parts[2], 1, 31, false, "日期")?,
        month: parse_cron_field(parts[3], 1, 12, false, "月份")?,
        day_of_week: parse_cron_field(parts[4], 0, 7, true, "星期")?,
    })
}

fn parse_cron_field(
    field: &str,
    min: i32,
    max: i32,
    normalize_weekday: bool,
    field_label: &str,
) -> Result<CronField, String> {
    let trimmed = field.trim();
    if trimmed.is_empty() {
        return Err(format!("crontab {}字段不能为空", field_label));
    }

    if trimmed == "*" {
        let mut values = HashSet::new();
        for value in min..=max {
            values.insert(normalize_cron_value(value, normalize_weekday));
        }
        return Ok(CronField {
            values,
            wildcard: true,
        });
    }

    let mut values = HashSet::new();
    for segment in trimmed.split(',') {
        let segment = segment.trim();
        if segment.is_empty() {
            return Err(format!("crontab {}字段包含空片段", field_label));
        }
        parse_cron_segment(
            segment,
            min,
            max,
            normalize_weekday,
            field_label,
            &mut values,
        )?;
    }

    if values.is_empty() {
        return Err(format!("crontab {}字段没有可用取值", field_label));
    }

    Ok(CronField {
        values,
        wildcard: false,
    })
}

fn parse_cron_segment(
    segment: &str,
    min: i32,
    max: i32,
    normalize_weekday: bool,
    field_label: &str,
    out: &mut HashSet<i32>,
) -> Result<(), String> {
    let (range_part, step) = if let Some((left, right)) = segment.split_once('/') {
        let step = parse_cron_number(right, field_label, "步长")?;
        if step <= 0 {
            return Err(format!("crontab {}字段步长必须大于 0", field_label));
        }
        (left.trim(), step)
    } else {
        (segment, 1)
    };

    if range_part == "*" {
        insert_cron_range(out, min, max, step, normalize_weekday);
        return Ok(());
    }

    if let Some((start_raw, end_raw)) = range_part.split_once('-') {
        let start = parse_cron_number(start_raw, field_label, "范围起点")?;
        let end = parse_cron_number(end_raw, field_label, "范围终点")?;
        validate_cron_value(start, min, max, normalize_weekday, field_label)?;
        validate_cron_value(end, min, max, normalize_weekday, field_label)?;
        if end < start {
            return Err(format!(
                "crontab {}字段范围无效：{}-{}",
                field_label, start, end
            ));
        }
        insert_cron_range(out, start, end, step, normalize_weekday);
        return Ok(());
    }

    let single = parse_cron_number(range_part, field_label, "取值")?;
    validate_cron_value(single, min, max, normalize_weekday, field_label)?;
    if step == 1 {
        out.insert(normalize_cron_value(single, normalize_weekday));
    } else {
        insert_cron_range(out, single, max, step, normalize_weekday);
    }
    Ok(())
}

fn parse_cron_number(raw: &str, field_label: &str, value_label: &str) -> Result<i32, String> {
    raw.trim().parse::<i32>().map_err(|_| {
        format!(
            "crontab {}字段{}无效：{}",
            field_label,
            value_label,
            raw.trim()
        )
    })
}

fn validate_cron_value(
    value: i32,
    min: i32,
    max: i32,
    normalize_weekday: bool,
    field_label: &str,
) -> Result<(), String> {
    if normalize_weekday && value == 7 {
        return Ok(());
    }
    if value < min || value > max {
        return Err(format!(
            "crontab {}字段取值超出范围（{}-{}）：{}",
            field_label, min, max, value
        ));
    }
    Ok(())
}

fn normalize_cron_value(value: i32, normalize_weekday: bool) -> i32 {
    if normalize_weekday && value == 7 {
        0
    } else {
        value
    }
}

fn insert_cron_range(
    out: &mut HashSet<i32>,
    start: i32,
    end: i32,
    step: i32,
    normalize_weekday: bool,
) {
    let mut value = start;
    while value <= end {
        out.insert(normalize_cron_value(value, normalize_weekday));
        value += step;
    }
}

fn normalize_max_tokens(value: i32) -> u32 {
    if value > 0 {
        value as u32
    } else {
        0
    }
}

fn quota_reset_window_available(
    state: &ResetState,
    pair_key: &str,
    model_key: &str,
    reset_at: &str,
    now: i64,
    cooldown_ms: i64,
) -> bool {
    // Older versions sent a model's claim to every selected account. Honor it
    // until this account and model have a claim of their own.
    let key = if state.last_reset_trigger_timestamps.contains_key(pair_key) {
        pair_key
    } else {
        model_key
    };
    if let Some(last_reset_at) = state.last_reset_trigger_timestamps.get(key) {
        // Full five-hour buckets can omit resetTime until the next request.
        // An empty timestamp must neither block every future reset nor let a
        // newly populated timestamp trigger a second wakeup in this window.
        if last_reset_at.is_empty() {
            let window_ms = chrono::Duration::hours(5).num_milliseconds();
            return state.last_reset_trigger_at.get(key).is_some_and(|at| {
                now.saturating_sub(*at) >= cooldown_ms.max(window_ms + RESET_SAFETY_MARGIN_MS)
            });
        }
        if last_reset_at == reset_at
            || DateTime::parse_from_rfc3339(last_reset_at).is_ok_and(|last_reset_time| {
                now < last_reset_time.timestamp_millis() + RESET_SAFETY_MARGIN_MS
            })
        {
            return false;
        }
    }
    state
        .last_reset_trigger_at
        .get(key)
        .is_none_or(|last_trigger_at| now.saturating_sub(*last_trigger_at) >= cooldown_ms)
}

fn selected_accounts<'a>(accounts: &'a [Account], emails: &[String]) -> Vec<&'a Account> {
    let mut seen = HashSet::new();
    emails
        .iter()
        .filter_map(|email| {
            accounts
                .iter()
                .find(|account| account.email.eq_ignore_ascii_case(email))
        })
        .filter(|account| seen.insert(account.id.as_str()))
        .collect()
}

fn quota_for_model<'a>(account: &'a Account, model: &str) -> Option<&'a ModelQuota> {
    use modules::account::{model_summary_family, summary_bucket_window, SummaryWindow};
    use modules::quota::{summary_bucket_family, SummaryBucketFamily};

    let quota = account
        .quota
        .as_ref()
        .filter(|q| !q.quota_data_stale && !q.is_forbidden)?;
    if !quota.quota_summary_stale {
        let family = if model == "gemini-4-neon"
            || model.starts_with("gemini-4-neon-")
            || model == "gemini-4-helium"
            || model.starts_with("gemini-4-helium-")
            || model.starts_with("gemini-helium-")
        {
            Some(SummaryBucketFamily::Gemini)
        } else {
            model_summary_family(model)
        };
        if let Some(family) = family {
            if let Some(bucket) = quota.models.iter().find(|item| {
                summary_bucket_family(&item.name) == Some(family)
                    && summary_bucket_window(&item.name) == Some(SummaryWindow::FiveHour)
            }) {
                return Some(bucket);
            }
        }
    }
    quota.models.iter().find(|item| item.name == model)
}

fn plan_quota_reset(
    accounts: &[&Account],
    models: &[String],
    mut state: ResetState,
    now: i64,
    cooldown_ms: i64,
) -> ResetPlan {
    let mut pairs = HashMap::new();
    for account in accounts {
        for model in models {
            let Some(quota) = quota_for_model(account, model) else {
                continue;
            };
            // Keep these claims separate from both the old model-only keys
            // and the account/model keys used for weekly boundaries.
            let key = serde_json::json!(["quota_reset", account.id, model]).to_string();
            state
                .last_reset_remaining
                .insert(key.clone(), quota.percentage);
            if quota.percentage >= 100
                && quota_reset_window_available(
                    &state,
                    &key,
                    model,
                    &quota.reset_time,
                    now,
                    cooldown_ms,
                )
            {
                mark_reset_triggered(&mut state, &key, &quota.reset_time, now);
                pairs.insert(key, (account.id.clone(), model.clone()));
            }
        }
    }
    ResetPlan {
        pairs,
        state,
        cooldown_ms: Some(cooldown_ms),
    }
}

fn mark_reset_triggered(state: &mut ResetState, key: &str, reset_at: &str, now: i64) {
    state
        .last_reset_trigger_timestamps
        .insert(key.to_string(), reset_at.to_string());
    state.last_reset_trigger_at.insert(key.to_string(), now);
}

struct WeeklyResetTarget {
    account_id: String,
    model: String,
    completed_boundary: i64,
    next_boundary: Option<i64>,
}

fn observe_weekly_resets(
    accounts: &[Account],
    schedule: &ScheduleConfigNormalized,
    reset: &mut ResetState,
    now: i64,
) -> HashMap<String, WeeklyResetTarget> {
    use modules::account::{model_summary_family, summary_bucket_window, SummaryWindow};
    use modules::quota::{summary_bucket_family, SummaryBucketFamily};

    let models: Vec<_> = schedule
        .selected_models
        .iter()
        .filter_map(|model| {
            let family = if model == "gemini-4-neon"
                || model.starts_with("gemini-4-neon-")
                || model == "gemini-4-helium"
                || model.starts_with("gemini-4-helium-")
                || model.starts_with("gemini-helium-")
            {
                Some(SummaryBucketFamily::Gemini)
            } else {
                model_summary_family(model)
            };
            family.map(|family| (model, family))
        })
        .collect();
    let mut due = HashMap::new();
    for email in &schedule.selected_accounts {
        let Some(account) = accounts
            .iter()
            .find(|account| account.email.eq_ignore_ascii_case(email))
        else {
            continue;
        };
        let Some(quota) = account
            .quota
            .as_ref()
            .filter(|quota| !quota.quota_summary_stale && !quota.is_forbidden)
        else {
            continue;
        };
        for (model, family) in &models {
            let Some((remaining, reported_boundary)) = quota
                .models
                .iter()
                .filter(|bucket| {
                    summary_bucket_family(&bucket.name) == Some(*family)
                        && summary_bucket_window(&bucket.name) == Some(SummaryWindow::Weekly)
                })
                .filter_map(|bucket| {
                    let boundary = if bucket.reset_time.is_empty() {
                        None
                    } else {
                        Some(
                            DateTime::parse_from_rfc3339(&bucket.reset_time)
                                .ok()?
                                .timestamp_millis(),
                        )
                    };
                    Some((bucket.percentage, boundary))
                })
                .min()
            else {
                continue;
            };
            let next_boundary = reported_boundary.filter(|boundary| *boundary > now);
            let key = serde_json::json!([account.id, model]).to_string();
            let Some(previous) = reset.weekly_reset_boundaries.get(&key).copied() else {
                if let Some(boundary) = next_boundary {
                    reset.weekly_reset_boundaries.insert(key, boundary);
                }
                continue;
            };
            let already_claimed = reset
                .last_reset_trigger_timestamps
                .get(&key)
                .is_some_and(|claimed| claimed == &previous.to_string());
            if previous > now || already_claimed {
                // An adjusted future deadline does not signal a completed reset.
                if let Some(boundary) = next_boundary {
                    reset.weekly_reset_boundaries.insert(key, boundary);
                }
            } else if quota.quota_summary_updated_at.unwrap_or(quota.last_updated)
                >= previous.div_euclid(1000)
                && (next_boundary.is_some() || remaining == 100)
            {
                due.insert(
                    key,
                    WeeklyResetTarget {
                        account_id: account.id.clone(),
                        model: (*model).clone(),
                        completed_boundary: previous,
                        next_boundary,
                    },
                );
            }
        }
    }
    due
}

async fn handle_weekly_reset_task(app: &AppHandle, task: &WakeupTask, now: i64, can_run: bool) {
    let expected = task.clone();
    let plan = tauri::async_runtime::spawn_blocking(move || {
        let accounts = modules::list_accounts()?;
        let _rules = lock_or_recover(&RULES_LOCK, "wakeup rules lock");
        let mut guard = lock_or_recover(state(), "wakeup state lock");
        if !task_rule_is_current(&guard, &expected) || guard.running_tasks.contains(&expected.id) {
            return Ok(None);
        }
        let mut reset = guard
            .reset_states
            .get(&expected.id)
            .cloned()
            .unwrap_or_default();
        let previous_boundaries = reset.weekly_reset_boundaries.clone();
        let due = observe_weekly_resets(&accounts, &expected.schedule, &mut reset, now);
        if previous_boundaries != reset.weekly_reset_boundaries {
            wakeup_store()?.save_weekly_boundaries(&expected.id, &reset.weekly_reset_boundaries)?;
            guard.reset_states.insert(expected.id, reset.clone());
        }
        if !can_run || due.is_empty() {
            return Ok(None);
        }
        let mut pairs = HashMap::new();
        for (key, target) in due {
            mark_reset_triggered(
                &mut reset,
                &key,
                &target.completed_boundary.to_string(),
                now,
            );
            if let Some(boundary) = target.next_boundary {
                reset.weekly_reset_boundaries.insert(key.clone(), boundary);
            }
            pairs.insert(key, (target.account_id, target.model));
        }
        Ok::<_, String>(Some(ResetPlan {
            pairs,
            state: reset,
            cooldown_ms: None,
        }))
    })
    .await
    .map_err(|error| error.to_string())
    .and_then(|result| result);
    match plan {
        Ok(Some(plan)) => {
            let app = app.clone();
            let task = task.clone();
            tauri::async_runtime::spawn(async move {
                run_task_with_models(&app, &task, "quota_reset", WakeupTargets::Reset(plan), None)
                    .await;
            });
        }
        Ok(None) => {}
        Err(error) => {
            modules::logger::log_warn(&format!("[WakeupTasks] 检查周配额重置失败: {error}"));
        }
    }
}

async fn run_scheduler_once(app: &AppHandle) {
    let snapshot = {
        let guard = lock_or_recover(state(), "wakeup state lock");
        guard.clone()
    };

    if !snapshot.enabled {
        return;
    }

    // 平台在「平台布局」中被禁用时不执行唤醒任务
    if !crate::modules::tray_layout::is_platform_enabled("antigravity") {
        return;
    }

    let now = Local::now();

    for task in snapshot.tasks.iter() {
        if !task.enabled {
            continue;
        }
        if snapshot.running_tasks.contains(&task.id) {
            continue;
        }
        if task.schedule.startup_delay_minutes.is_some() {
            continue;
        }

        if task.schedule.wake_on_reset {
            handle_quota_reset_task(app, task, now).await;
            continue;
        }

        // 优先使用本地记录的执行时间，避免被前端同步覆盖导致重复执行
        let local_last_run = snapshot.last_executed_at.get(&task.id).copied();
        let after = local_last_run
            .max(task.last_run_at)
            .max(snapshot.last_claim_at.get(&task.id).copied())
            .and_then(|ts| Local.timestamp_millis_opt(ts).single())
            .unwrap_or_else(|| now - chrono::Duration::minutes(1));

        let next_run = if let Some(expr) = &task.schedule.crontab {
            next_crontab_time(expr, after)
        } else {
            next_run_time(&task.schedule, after)
        };

        // 只有到达预定时间才触发（不再提前30秒）
        if let Some(next_run) = next_run {
            if next_run <= now {
                let trigger_source = if task.schedule.crontab.is_some() {
                    "crontab"
                } else {
                    "scheduled"
                };
                let app_handle = app.clone();
                let task_clone = task.clone();
                let trigger_source = trigger_source.to_string();
                tauri::async_runtime::spawn(async move {
                    run_task(
                        &app_handle,
                        &task_clone,
                        &trigger_source,
                        Some(next_run.timestamp_millis()),
                    )
                    .await;
                });
            }
        }
    }
}

async fn handle_quota_reset_task(app: &AppHandle, task: &WakeupTask, now: DateTime<Local>) {
    let can_run = if task.schedule.time_window_enabled {
        let in_window = is_in_time_window(
            task.schedule.time_window_start.as_ref(),
            task.schedule.time_window_end.as_ref(),
            now,
        );
        let in_fallback_time = task.schedule.fallback_times.iter().any(|time| {
            parse_time_to_minutes(time) == Some((now.hour() as i32) * 60 + now.minute() as i32)
        });
        in_window || in_fallback_time
    } else {
        true
    };
    if task.schedule.weekly_reset_only {
        handle_weekly_reset_task(app, task, now.timestamp_millis(), can_run).await;
        return;
    }
    if !can_run {
        return;
    }

    let accounts = match modules::list_accounts() {
        Ok(list) => list,
        Err(_) => return,
    };

    let selected = selected_accounts(&accounts, &task.schedule.selected_accounts);
    let plan = {
        let mut guard = lock_or_recover(state(), "wakeup state lock");
        let reset = guard
            .reset_states
            .get(&task.id)
            .cloned()
            .unwrap_or_default();
        let plan = plan_quota_reset(
            &selected,
            &task.schedule.selected_models,
            reset,
            now.timestamp_millis(),
            i64::from(task.schedule.quota_reset_cooldown_minutes) * 60_000,
        );
        if plan.pairs.is_empty() {
            guard.reset_states.insert(task.id.clone(), plan.state);
            return;
        }
        plan
    };

    let app = app.clone();
    let task = task.clone();
    tauri::async_runtime::spawn(async move {
        run_task_with_models(&app, &task, "quota_reset", WakeupTargets::Reset(plan), None).await;
    });
}

async fn run_task(app: &AppHandle, task: &WakeupTask, trigger_source: &str, due_at: Option<i64>) {
    // 检查是否需要确认
    if task.execution_mode == "confirm" {
        let timeout_minutes = task.confirm_timeout_minutes;
        let timeout_at = chrono::Local::now().timestamp() + (timeout_minutes as i64 * 60);

        let pending = PendingConfirmation {
            task: task.clone(),
            trigger_source: trigger_source.to_string(),
            scheduled_at: chrono::Local::now().timestamp(),
            timeout_at,
            due_at,
        };

        {
            let state = lock_or_recover(state(), "wakeup state lock");
            if !task_rule_is_current(&state, task) {
                return;
            }
            let mut queue = lock_or_recover(pending_confirmations(), "pending confirmations lock");
            if queue.contains_key(&task.id) {
                return;
            }
            queue.insert(task.id.clone(), pending);
        }

        // 发送通知
        let notification_id = send_confirmation_notification(app, &task.name, &task.schedule).await;

        // 存储到待确认队列并发射事件
        emit_confirmation_mapping(app, task.id.clone(), notification_id);

        modules::logger::log_info(&format!(
            "[WakeupTasks] 任务 {} 需要确认，已发送通知",
            task.name
        ));
        return;
    }

    // 直接执行模式（现有逻辑）
    run_task_with_models(
        app,
        task,
        trigger_source,
        WakeupTargets::Models(task.schedule.selected_models.clone()),
        due_at,
    )
    .await;
}

async fn send_confirmation_notification(
    app: &AppHandle,
    task_name: &str,
    schedule: &ScheduleConfigNormalized,
) -> u32 {
    let account_emails: Vec<String> = schedule.selected_accounts.clone();
    let models: Vec<String> = schedule.selected_models.clone();

    let body = format!(
        "任务: {}\n账号: {}\n模型: {}\n点击确认执行唤醒",
        task_name,
        account_emails.join(", "),
        models.join(", ")
    );

    match app
        .notification()
        .builder()
        .title("唤醒任务待确认")
        .body(&body)
        .show()
    {
        Ok(()) => 0,
        Err(e) => {
            modules::logger::log_warn(&format!("[WakeupTasks] 发送通知失败: {}", e));
            0
        }
    }
}

fn emit_confirmation_mapping(app: &AppHandle, task_id: String, notification_id: u32) {
    // 发射事件通知前端建立映射
    #[derive(serde::Serialize, Clone)]
    struct NotificationMappingPayload {
        task_id: String,
        notification_id: u32,
    }

    let payload = NotificationMappingPayload {
        task_id,
        notification_id,
    };

    if let Err(e) = app.emit("wakeup://notification-mapping", payload) {
        modules::logger::log_warn(&format!("[WakeupTasks] 发射通知映射事件失败: {}", e));
    }
}

pub async fn execute_pending_confirmation(app: &AppHandle, task_id: &str) -> Result<(), String> {
    let pending = {
        let mut lock = lock_or_recover(pending_confirmations(), "pending confirmations lock");
        lock.remove(task_id)
    };

    if let Some(pending) = pending {
        // 检查是否超时
        if chrono::Local::now().timestamp() > pending.timeout_at {
            record_task_history(
                app,
                &pending.task,
                &pending.trigger_source,
                "skipped_timeout",
            )
            .await;
            return Ok(());
        }

        // 执行唤醒
        run_task_with_models(
            app,
            &pending.task,
            &pending.trigger_source,
            WakeupTargets::Models(pending.task.schedule.selected_models.clone()),
            pending.due_at,
        )
        .await;
    }

    Ok(())
}

pub fn cancel_pending_confirmation(task_id: &str) -> Result<(), String> {
    let mut lock = lock_or_recover(pending_confirmations(), "pending confirmations lock");
    lock.remove(task_id);
    Ok(())
}

pub async fn check_and_handle_timeouts(app: &AppHandle) -> Result<(), String> {
    let timed_out_tasks: Vec<(String, PendingConfirmation)> = {
        let mut lock = lock_or_recover(pending_confirmations(), "pending confirmations lock");
        let now = chrono::Local::now().timestamp();
        let expired_ids: Vec<String> = lock
            .iter()
            .filter(|(_, pending)| now > pending.timeout_at)
            .map(|(id, _)| id.clone())
            .collect();

        expired_ids
            .into_iter()
            .filter_map(|id| lock.remove(&id).map(|pending| (id, pending)))
            .collect()
    };

    for (_task_id, pending) in timed_out_tasks {
        record_task_history(
            app,
            &pending.task,
            &pending.trigger_source,
            "skipped_timeout",
        )
        .await;
    }

    Ok(())
}

async fn record_task_history(
    _app: &AppHandle,
    task: &WakeupTask,
    trigger_source: &str,
    status: &str,
) {
    let task = task.clone();
    let trigger_source = trigger_source.to_string();
    let status = status.to_string();
    let result = tauri::async_runtime::spawn_blocking(move || {
        modules::wakeup_history::record_status(&task, &trigger_source, &status)
    })
    .await
    .map_err(|error| error.to_string())
    .and_then(|result| result);
    if let Err(error) = result {
        modules::logger::log_warn(&format!("[WakeupTasks] 记录历史失败: {error}"));
    }
}

async fn run_task_with_models(
    app: &AppHandle,
    task: &WakeupTask,
    trigger_source: &str,
    mut targets: WakeupTargets,
    due_at: Option<i64>,
) {
    let accounts = match modules::list_accounts() {
        Ok(list) => list,
        Err(_) => return,
    };

    let selected = selected_accounts(&accounts, &task.schedule.selected_accounts);

    if selected.is_empty() {
        return;
    }
    let mut keys = match &targets {
        WakeupTargets::Models(models) => models.clone(),
        WakeupTargets::Reset(plan) => plan
            .pairs
            .keys()
            .filter(|key| {
                selected
                    .iter()
                    .any(|account| plan.target_is_current(key, account))
            })
            .cloned()
            .collect(),
    };
    if keys.is_empty() {
        return;
    }

    {
        let mut guard = lock_or_recover(state(), "wakeup state lock");
        if !guard.running_tasks.insert(task.id.clone()) {
            return;
        }
    }
    struct Running(String);
    impl Drop for Running {
        fn drop(&mut self) {
            lock_or_recover(state(), "wakeup state lock")
                .running_tasks
                .remove(&self.0);
        }
    }
    let _running = Running(task.id.clone());

    let expected = task.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _rules = lock_or_recover(&RULES_LOCK, "wakeup rules lock");
        {
            let guard = lock_or_recover(state(), "wakeup state lock");
            if !task_rule_is_current(&guard, &expected) {
                return Ok(None);
            }
        }
        let claimed_at = chrono::Utc::now().timestamp_millis();
        let plan = match &mut targets {
            WakeupTargets::Models(_) => None,
            WakeupTargets::Reset(plan) => Some(plan),
        };
        let claimed = wakeup_store()?.claim(
            &expected.id,
            expected.last_run_at,
            due_at,
            claimed_at,
            plan,
            &mut keys,
        )?;
        if !claimed {
            return Ok(None);
        }
        let mut guard = lock_or_recover(state(), "wakeup state lock");
        guard.last_claim_at.insert(expected.id.clone(), claimed_at);
        if let WakeupTargets::Reset(plan) = &targets {
            guard.reset_states.insert(expected.id, plan.state.clone());
        }
        Ok::<_, String>(Some((claimed_at, keys, targets)))
    })
    .await
    .map_err(|error| error.to_string())
    .and_then(|result| result);
    let (claimed_at, keys, targets) = match result {
        Ok(Some(run)) => run,
        Ok(None) => return,
        Err(error) => {
            modules::logger::log_warn(&format!("[WakeupTasks] 唤醒任务认领失败: {error}"));
            return;
        }
    };

    let prompt = task
        .schedule
        .custom_prompt
        .as_ref()
        .and_then(|p| {
            if p.trim().is_empty() {
                None
            } else {
                Some(p.trim().to_string())
            }
        })
        .unwrap_or_else(|| DEFAULT_PROMPT.to_string());
    let max_tokens = normalize_max_tokens(task.schedule.max_output_tokens);

    let refreshed_accounts = match &targets {
        WakeupTargets::Reset(plan)
            if plan.cooldown_ms.is_some() && task.execution_mode == "confirm" =>
        {
            let mut accounts = HashSet::new();
            let mut models = Vec::new();
            for (account, model) in keys.iter().filter_map(|key| plan.pairs.get(key)) {
                accounts.insert(account);
                models.push(model.as_str());
            }
            models.sort_unstable();
            models.dedup();
            let details = ConfirmationDetails {
                task_name: task.name.clone(),
                account_count: accounts.len(),
                model: Some(models.join(", ")),
                prompt: Some(prompt.clone()),
                timeout: Duration::from_secs(task.confirm_timeout_minutes as u64 * 60),
            };
            // Claim before prompting so that cancellation or expiry cannot
            // prompt again for the same reset window on the next tick.
            if let Err(error) =
                dispatch_with_confirmation(app, details, None, async { Ok(()) }).await
            {
                modules::logger::log_info(&format!("[WakeupTasks] 重置唤醒未获确认: {error}"));
                return;
            }
            match modules::list_accounts() {
                Ok(accounts) => Some(accounts),
                Err(error) => {
                    modules::logger::log_warn(&format!(
                        "[WakeupTasks] 确认后读取账号失败: {error}"
                    ));
                    return;
                }
            }
        }
        _ => None,
    };
    let selected = refreshed_accounts
        .as_deref()
        .map(|accounts| selected_accounts(accounts, &task.schedule.selected_accounts))
        .unwrap_or(selected);

    let mut history: Vec<modules::wakeup_history::WakeupHistoryItem> = Vec::new();
    let mut successful_accounts = HashSet::new();
    'accounts: for account in selected {
        for key in &keys {
            let Some(model) = targets.model_for_account(key, &account.id) else {
                continue;
            };
            if let WakeupTargets::Reset(plan) = &targets {
                if !plan.target_is_current(key, account) {
                    continue;
                }
                if plan.cooldown_ms.is_some()
                    && (!modules::tray_layout::is_platform_enabled("antigravity")
                        || !task_rule_is_current(
                            &lock_or_recover(state(), "wakeup state lock"),
                            task,
                        ))
                {
                    break 'accounts;
                }
            }
            let started = chrono::Utc::now();
            let result = modules::wakeup::trigger_wakeup(
                &account.id,
                model,
                &prompt,
                max_tokens,
                None,
                task.schedule.transport_mode,
            )
            .await;
            let duration = chrono::Utc::now()
                .signed_duration_since(started)
                .num_milliseconds()
                .max(0) as u64;
            let (success, message) = match result {
                Ok(resp) => {
                    successful_accounts.insert(account.id.clone());
                    // 唤醒成功，账号可正常发起请求，解除所有类型的禁用
                    let _ = modules::account::update_account_fields(&account.id, |acc| {
                        if acc.disabled {
                            modules::logger::log_info(&format!(
                                "[WakeupScheduler] 唤醒成功，自动解除禁用状态: {}",
                                acc.email
                            ));
                            acc.clear_disabled();
                            acc.quota_error = None;
                        }
                        Ok(())
                    });
                    (true, Some(resp.reply))
                }
                Err(err) => (false, Some(err.to_string())),
            };
            history.push(modules::wakeup_history::WakeupHistoryItem {
                id: format!(
                    "{}-{}",
                    chrono::Utc::now().timestamp_millis(),
                    history.len()
                ),
                timestamp: chrono::Utc::now().timestamp_millis(),
                trigger_type: "auto".to_string(),
                trigger_source: trigger_source.to_string(),
                task_name: Some(task.name.clone()),
                account_email: account.email.clone(),
                model_id: model.to_owned(),
                prompt: Some(prompt.clone()),
                success,
                status: if success {
                    Some("success".to_string())
                } else {
                    Some("failed".to_string())
                },
                message,
                duration: Some(duration),
            });
        }
    }

    if history.is_empty() {
        return;
    }
    let executed_at = chrono::Utc::now().timestamp_millis();
    let id = task.id.clone();
    let completion = tauri::async_runtime::spawn_blocking(move || {
        let _rules = lock_or_recover(&RULES_LOCK, "wakeup rules lock");
        if wakeup_store()?.finish(&id, claimed_at, executed_at)? {
            let mut guard = lock_or_recover(state(), "wakeup state lock");
            if let Some(item) = guard.tasks.iter_mut().find(|item| item.id == id) {
                item.last_run_at = Some(executed_at);
                guard.last_executed_at.insert(id, executed_at);
                return Ok(true);
            }
        }
        Ok::<_, String>(false)
    })
    .await
    .map_err(|error| error.to_string())
    .and_then(|result| result);
    let persisted = completion.unwrap_or_else(|error| {
        modules::logger::log_warn(&format!("[WakeupTasks] 保存唤醒任务结果失败: {error}"));
        false
    });

    let persisted_history = history.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        modules::wakeup_history::add_history_items(persisted_history)
    })
    .await
    .map_err(|error| error.to_string())
    .and_then(|result| result);
    if let Err(error) = result {
        modules::logger::log_error(&format!("写入唤醒历史失败: {error}"));
    }

    modules::wakeup_failure_alerts::report_antigravity(app, &task.name, &history);
    let payload = WakeupTaskResultPayload {
        task_id: task.id.clone(),
        last_run_at: executed_at,
        persisted,
        records: history,
    };
    let _ = app.emit("wakeup://task-result", payload);
    modules::antigravity_background_quota_refresh::schedule(
        app,
        successful_accounts,
        modules::antigravity_background_quota_refresh::Trigger::Wakeup,
    );
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct WakeupTaskResultPayload {
    task_id: String,
    last_run_at: i64,
    persisted: bool,
    records: Vec<modules::wakeup_history::WakeupHistoryItem>,
}
