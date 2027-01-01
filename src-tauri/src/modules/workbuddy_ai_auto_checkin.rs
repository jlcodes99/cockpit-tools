use super::checkin_state_store::{validate_config, CheckinStore};
pub use super::checkin_state_store::{
    AccountSchedule as WorkbuddyAiAccountScheduleState,
    CheckinConfig as WorkbuddyAiAutoCheckinConfig,
};
use super::wakeup_history_store::{self, checkin_timestamp, HistoryRow, HistoryStore};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, OnceLock,
};
use std::time::{Duration, Instant};

use chrono::{Local, Timelike};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;

use crate::models::workbuddy::WorkbuddyAccount;
use crate::modules::{config, logger, workbuddy_ai_account, workbuddy_ai_checkin};

static IS_CHECKIN_RUNNING: AtomicBool = AtomicBool::new(false);
static STORAGE_LOCK: Mutex<()> = Mutex::new(());
static SCHEDULER_WAKE: OnceLock<Notify> = OnceLock::new();

const SCHEDULER_POLL_DELAY: Duration = Duration::from_secs(30);
const INITIAL_RETRY_DELAY: Duration = Duration::from_secs(5 * 60);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(60 * 60);
const CONFIG_CHANGED_EVENT: &str = "workbuddy-ai-auto-checkin-config-changed";
const LOGS_CHANGED_EVENT: &str = "workbuddy-ai-auto-checkin-logs-changed";
const STATUS_CHANGED_EVENT: &str = "workbuddy-ai-auto-checkin-status-changed";

struct CheckinGuard;
impl Drop for CheckinGuard {
    fn drop(&mut self) {
        IS_CHECKIN_RUNNING.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkbuddyAiAutoCheckinAccountDetail {
    pub account_id: String,
    pub email: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credit: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkbuddyAiAutoCheckinLogRecord {
    pub id: String,
    pub timestamp: String,
    pub date: String,
    pub duration_ms: u64,
    pub total_accounts: usize,
    pub success_count: usize,
    pub already_checked_count: usize,
    pub failed_count: usize,
    pub status: String,
    pub details: Vec<WorkbuddyAiAutoCheckinAccountDetail>,
}

pub(crate) const CONFIG_FILE: &str = "workbuddy_ai_auto_checkin_config.json";

fn get_config_file_path() -> PathBuf {
    config::get_shared_dir().join(CONFIG_FILE)
}

pub(crate) const LOGS_FILE: &str = "workbuddy_ai_auto_checkin_logs.json";

fn get_logs_file_path() -> PathBuf {
    config::get_shared_dir().join(LOGS_FILE)
}

fn scheduler_wake() -> &'static Notify {
    SCHEDULER_WAKE.get_or_init(Notify::new)
}

fn wake_scheduler() {
    scheduler_wake().notify_one();
}

fn state_store() -> CheckinStore {
    state_store_at(get_config_file_path())
}

pub(super) fn state_store_at(path: PathBuf) -> CheckinStore {
    CheckinStore::new(path, "workbuddy_ai")
}

pub fn get_config_checked() -> Result<WorkbuddyAiAutoCheckinConfig, String> {
    state_store().load()
}

pub fn save_config(config: &WorkbuddyAiAutoCheckinConfig) -> Result<(), String> {
    validate_config(config)?;
    let _guard = STORAGE_LOCK.lock().map_err(|_| "自动签到存储锁已损坏")?;
    state_store().save_rules(config)?;
    wake_scheduler();
    Ok(())
}

pub fn migrate_config_if_missing(
    legacy_config: &WorkbuddyAiAutoCheckinConfig,
) -> Result<WorkbuddyAiAutoCheckinConfig, String> {
    let _guard = STORAGE_LOCK.lock().map_err(|_| "自动签到存储锁已损坏")?;
    let config = state_store().seed_webview(legacy_config)?;
    wake_scheduler();
    Ok(config)
}

async fn save_schedules(
    previous: Option<HashMap<String, WorkbuddyAiAccountScheduleState>>,
    schedules: Option<HashMap<String, WorkbuddyAiAccountScheduleState>>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        state_store().save_schedules(previous.as_ref(), schedules)
    })
    .await
    .map_err(|error| format!("自动签到状态任务失败: {error}"))?
}

impl HistoryRow for WorkbuddyAiAutoCheckinLogRecord {
    fn id(&self) -> &str {
        &self.date
    }
    fn timestamp(&self) -> i64 {
        checkin_timestamp(&self.timestamp)
    }
}

fn history_store() -> HistoryStore {
    history_store_at(get_logs_file_path())
}

pub(crate) fn history_store_at(path: PathBuf) -> HistoryStore {
    wakeup_history_store::daily_checkin(path, "workbuddy_ai")
}

pub fn schedule_log_migration() {
    history_store().schedule::<WorkbuddyAiAutoCheckinLogRecord>();
}

pub fn get_logs_checked(
    retry: bool,
) -> Result<wakeup_history_store::HistoryRead<WorkbuddyAiAutoCheckinLogRecord>, String> {
    wakeup_history_store::read_available(history_store(), retry)
}

pub fn clear_logs() -> Result<(), String> {
    history_store().clear()
}

fn merge_log_record(
    existing: &mut WorkbuddyAiAutoCheckinLogRecord,
    record: WorkbuddyAiAutoCheckinLogRecord,
) {
    let mut details: HashMap<String, WorkbuddyAiAutoCheckinAccountDetail> = existing
        .details
        .drain(..)
        .map(|detail| (detail.account_id.clone(), detail))
        .collect();
    for detail in record.details {
        details.insert(detail.account_id.clone(), detail);
    }

    existing.timestamp = record.timestamp;
    existing.duration_ms = existing.duration_ms.saturating_add(record.duration_ms);
    existing.details = details.into_values().collect();
    existing.success_count = existing
        .details
        .iter()
        .filter(|detail| detail.status == "success")
        .count();
    existing.already_checked_count = existing
        .details
        .iter()
        .filter(|detail| detail.status == "already_checked")
        .count();
    existing.failed_count = existing
        .details
        .iter()
        .filter(|detail| detail.status == "failed" || detail.status == "inactive")
        .count();
    existing.total_accounts = existing.details.len();
    existing.status = if existing.total_accounts == 0 {
        "no_accounts"
    } else if existing.failed_count == 0 {
        "success"
    } else if existing.success_count > 0 || existing.already_checked_count > 0 {
        "partial"
    } else {
        "failed"
    }
    .to_string();
}

fn history_cutoff() -> i64 {
    const THIRTY_DAYS_SECS: i64 = 30 * 24 * 60 * 60;
    Local::now().timestamp() - THIRTY_DAYS_SECS
}

fn add_log_record(record: WorkbuddyAiAutoCheckinLogRecord) -> Result<(), String> {
    history_store().merge_day(record, history_cutoff(), merge_log_record)
}

async fn persist_log_record(record: WorkbuddyAiAutoCheckinLogRecord) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || add_log_record(record))
        .await
        .map_err(|error| format!("保存签到历史任务失败: {error}"))?
}

pub fn parse_time_to_minutes(time_str: &str) -> i32 {
    let parts: Vec<&str> = time_str.split(':').collect();
    let h = parts
        .first()
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(0);
    let m = parts
        .get(1)
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(0);
    h * 60 + m
}

pub fn get_today_date_string() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

pub fn format_time_only() -> String {
    Local::now().format("%H:%M:%S").to_string()
}

pub fn ensure_account_schedules(
    config: &mut WorkbuddyAiAutoCheckinConfig,
    accounts: &[WorkbuddyAccount],
) -> bool {
    let today_str = get_today_date_string();
    let start_min = parse_time_to_minutes(&config.start_time);
    let mut end_min = parse_time_to_minutes(&config.end_time);
    if end_min < start_min {
        end_min = start_min;
    }
    let min_range = (end_min - start_min).max(0);

    let mut schedules = config.account_schedules.clone().unwrap_or_default();
    let mut changed = false;

    for account in accounts {
        let existing = schedules.get(&account.id);
        if let Some(sch) = existing {
            if sch.scheduled_date == today_str
                && sch.scheduled_minute >= start_min
                && sch.scheduled_minute <= end_min
            {
                continue;
            }
        }

        let random_offset = if min_range > 0 {
            (rand::random::<u32>() % (min_range as u32 + 1)) as i32
        } else {
            0
        };
        let scheduled_minute = start_min + random_offset;

        let last_checked = existing.and_then(|e| {
            if e.last_checked_date.as_deref() == Some(&today_str) {
                Some(today_str.clone())
            } else {
                None
            }
        });

        schedules.insert(
            account.id.clone(),
            WorkbuddyAiAccountScheduleState {
                scheduled_date: today_str.clone(),
                scheduled_minute,
                last_checked_date: last_checked,
            },
        );
        changed = true;
    }

    if changed {
        config.account_schedules = Some(schedules);
    }
    changed
}

fn mark_schedule_checked(
    schedules: &mut HashMap<String, WorkbuddyAiAccountScheduleState>,
    account_id: &str,
    today: &str,
    current_minute: i32,
) {
    let schedule =
        schedules
            .entry(account_id.to_string())
            .or_insert_with(|| WorkbuddyAiAccountScheduleState {
                scheduled_date: today.to_string(),
                scheduled_minute: current_minute,
                last_checked_date: None,
            });
    schedule.last_checked_date = Some(today.to_string());
}

pub async fn run_workbuddy_ai_auto_checkin_cycle_if_needed(
    app: &AppHandle,
    force: bool,
) -> Result<String, String> {
    if IS_CHECKIN_RUNNING.swap(true, Ordering::SeqCst) {
        return Ok("already_running".to_string());
    }
    let _guard = CheckinGuard;

    if !force && !crate::modules::tray_layout::is_platform_enabled("workbuddy_ai") {
        return Ok("platform_disabled".to_string());
    }

    let mut config = tauri::async_runtime::spawn_blocking(get_config_checked)
        .await
        .map_err(|error| format!("自动签到状态任务失败: {error}"))??;
    if !config.enabled && !force {
        return Ok("disabled".to_string());
    }

    let accounts = tauri::async_runtime::spawn_blocking(workbuddy_ai_account::list_available)
        .await
        .map_err(|error| format!("自动签到读取账号任务失败: {error}"))??;
    if accounts.is_empty() {
        if force {
            persist_log_record(WorkbuddyAiAutoCheckinLogRecord {
                id: format!(
                    "log_{}_{}",
                    Local::now().timestamp_millis(),
                    rand::random::<u16>()
                ),
                timestamp: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
                date: get_today_date_string(),
                duration_ms: 0,
                total_accounts: 0,
                success_count: 0,
                already_checked_count: 0,
                failed_count: 0,
                status: "no_accounts".to_string(),
                details: Vec::new(),
            })
            .await?;
            let _ = app.emit(LOGS_CHANGED_EVENT, ());
        }
        return Ok("no_accounts".to_string());
    }

    let previous = config.account_schedules.clone();
    let schedule_changed = ensure_account_schedules(&mut config, &accounts);
    if schedule_changed {
        save_schedules(previous, config.account_schedules.clone()).await?;
        let _ = app.emit(CONFIG_CHANGED_EVENT, ());
    }

    let today_str = get_today_date_string();
    let now = Local::now();
    let current_minute = (now.hour() * 60 + now.minute()) as i32;

    let target_accounts: Vec<&WorkbuddyAccount> = if force {
        accounts.iter().collect()
    } else {
        accounts
            .iter()
            .filter(|account| {
                let sch = config
                    .account_schedules
                    .as_ref()
                    .and_then(|s| s.get(&account.id));
                match sch {
                    Some(s) => {
                        if s.last_checked_date.as_deref() == Some(&today_str) {
                            return false;
                        }
                        s.scheduled_date == today_str && current_minute >= s.scheduled_minute
                    }
                    None => false,
                }
            })
            .collect()
    };

    if target_accounts.is_empty() {
        return Ok("waiting".to_string());
    }

    logger::log_info(&format!(
        "[WorkBuddy AI Checkin] 开始处理后台签到，目标账号数: {}",
        target_accounts.len()
    ));

    let start_instant = Instant::now();
    let start_timestamp_str = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    let mut success_count = 0;
    let mut already_checked_count = 0;
    let mut failed_count = 0;
    let mut retry_needed = false;
    let mut details = Vec::new();
    let mut did_checkin_any = false;
    // Server-confirmed checked-in statuses, broadcast so an open check-in
    // dialog does not keep showing the pre-cycle state (cf. Trae, #4030).
    let mut confirmed_statuses: HashMap<String, serde_json::Value> = HashMap::new();
    let mut new_schedules = config.account_schedules.clone().unwrap_or_default();
    let target_account_count = target_accounts.len();

    for account in target_accounts {
        let email_display = if !account.email.trim().is_empty() {
            account.email.clone()
        } else {
            account.id.clone()
        };
        let account_checkin_time = format_time_only();

        match workbuddy_ai_checkin::get_checkin_status(&account.id).await {
            Ok(status) if status.today_checked_in => {
                already_checked_count += 1;
                if let Ok(value) = serde_json::to_value(&status) {
                    confirmed_statuses.insert(account.id.clone(), value);
                }
                let credit = status.today_credit.unwrap_or(status.daily_credit);
                details.push(WorkbuddyAiAutoCheckinAccountDetail {
                    account_id: account.id.clone(),
                    email: email_display,
                    status: "already_checked".to_string(),
                    time: Some(account_checkin_time),
                    message: Some("今日已完成签到".to_string()),
                    credit: Some(serde_json::json!(credit)),
                });
                mark_schedule_checked(&mut new_schedules, &account.id, &today_str, current_minute);
            }
            Ok(status) if !status.active => {
                retry_needed = true;
                failed_count += 1;
                details.push(WorkbuddyAiAutoCheckinAccountDetail {
                    account_id: account.id.clone(),
                    email: email_display,
                    status: "inactive".to_string(),
                    time: Some(account_checkin_time),
                    message: Some("签到活动未开启或不适用".to_string()),
                    credit: None,
                });
            }
            Ok(_) => match workbuddy_ai_checkin::perform_checkin(&account.id).await {
                Ok(execution) if execution.response.success => {
                    success_count += 1;
                    did_checkin_any = true;
                    confirmed_statuses.insert(
                        account.id.clone(),
                        serde_json::json!({
                            "today_checked_in": true,
                            "active": true,
                            "streak_days": execution.response.streak_days.unwrap_or(0),
                            "daily_credit": execution.response.credit.unwrap_or(0),
                            "today_credit": execution.response.credit,
                        }),
                    );
                    details.push(WorkbuddyAiAutoCheckinAccountDetail {
                        account_id: account.id.clone(),
                        email: email_display,
                        status: "success".to_string(),
                        time: Some(account_checkin_time),
                        message: execution
                            .response
                            .warning
                            .clone()
                            .or_else(|| Some("签到成功".to_string())),
                        credit: execution
                            .response
                            .credit
                            .map(|credit| serde_json::json!(credit)),
                    });
                    mark_schedule_checked(
                        &mut new_schedules,
                        &account.id,
                        &today_str,
                        current_minute,
                    );
                }
                Ok(execution) => {
                    match workbuddy_ai_checkin::get_checkin_status(&account.id).await {
                        Ok(latest_status) if latest_status.today_checked_in => {
                            already_checked_count += 1;
                            if let Ok(value) = serde_json::to_value(&latest_status) {
                                confirmed_statuses.insert(account.id.clone(), value);
                            }
                            details.push(WorkbuddyAiAutoCheckinAccountDetail {
                                account_id: account.id.clone(),
                                email: email_display,
                                status: "already_checked".to_string(),
                                time: Some(account_checkin_time),
                                message: Some("今日已完成签到".to_string()),
                                credit: None,
                            });
                            mark_schedule_checked(
                                &mut new_schedules,
                                &account.id,
                                &today_str,
                                current_minute,
                            );
                        }
                        recheck => {
                            let terminal = execution.terminal
                                || matches!(&recheck, Err(error) if error.terminal);
                            failed_count += 1;
                            if terminal {
                                mark_schedule_checked(
                                    &mut new_schedules,
                                    &account.id,
                                    &today_str,
                                    current_minute,
                                );
                            } else {
                                retry_needed = true;
                            }
                            let message = execution
                                .response
                                .message
                                .clone()
                                .or_else(|| {
                                    recheck.err().map(|error| error.message)
                                })
                                .unwrap_or_else(|| "签到失败".to_string());
                            details.push(WorkbuddyAiAutoCheckinAccountDetail {
                                account_id: account.id.clone(),
                                email: email_display,
                                status: "failed".to_string(),
                                time: Some(account_checkin_time),
                                message: Some(message),
                                credit: None,
                            });
                        }
                    }
                }
                Err(err) => {
                    logger::log_warn(&format!(
                        "[WorkBuddy AI Checkin] 账号 {} 自动签到异常: {}",
                        account.id, err.message
                    ));
                    failed_count += 1;
                    if err.terminal {
                        mark_schedule_checked(
                            &mut new_schedules,
                            &account.id,
                            &today_str,
                            current_minute,
                        );
                    } else {
                        retry_needed = true;
                    }
                    details.push(WorkbuddyAiAutoCheckinAccountDetail {
                        account_id: account.id.clone(),
                        email: email_display,
                        status: "failed".to_string(),
                        time: Some(account_checkin_time),
                        message: Some(err.message),
                        credit: None,
                    });
                }
            },
            Err(err) => {
                logger::log_warn(&format!(
                    "[WorkBuddy AI Checkin] 账号 {} 签到状态检查异常: {}",
                    account.id, err.message
                ));
                failed_count += 1;
                if err.terminal {
                    mark_schedule_checked(
                        &mut new_schedules,
                        &account.id,
                        &today_str,
                        current_minute,
                    );
                } else {
                    retry_needed = true;
                }
                details.push(WorkbuddyAiAutoCheckinAccountDetail {
                    account_id: account.id.clone(),
                    email: email_display,
                    status: "failed".to_string(),
                    time: Some(account_checkin_time),
                    message: Some(err.message),
                    credit: None,
                });
            }
        }
    }

    if !confirmed_statuses.is_empty() {
        let _ = app.emit(STATUS_CHANGED_EVENT, confirmed_statuses);
    }
    save_schedules(config.account_schedules, Some(new_schedules)).await?;

    let duration_ms = Instant::now().duration_since(start_instant).as_millis() as u64;
    let overall_status = if failed_count == 0 {
        "success"
    } else if success_count > 0 || already_checked_count > 0 {
        "partial"
    } else {
        "failed"
    };

    persist_log_record(WorkbuddyAiAutoCheckinLogRecord {
        id: format!(
            "log_{}_{}",
            Local::now().timestamp_millis(),
            rand::random::<u16>()
        ),
        timestamp: start_timestamp_str,
        date: today_str,
        duration_ms,
        total_accounts: target_account_count,
        success_count,
        already_checked_count,
        failed_count,
        status: overall_status.to_string(),
        details,
    })
    .await?;

    if did_checkin_any {
        let _ = crate::modules::tray::update_tray_menu(app);
    }

    let _ = app.emit(LOGS_CHANGED_EVENT, ());
    let _ = app.emit(CONFIG_CHANGED_EVENT, ());

    if retry_needed {
        Ok("retry".to_string())
    } else {
        Ok("completed".to_string())
    }
}

fn next_retry_delay(current: Duration) -> Duration {
    current.saturating_mul(2).min(MAX_RETRY_DELAY)
}

pub fn start_auto_checkin_scheduler(app: AppHandle) {
    let wake = scheduler_wake();
    tauri::async_runtime::spawn(async move {
        logger::log_info("[WorkBuddy AI Checkin] 后台自动签到调度服务已启动");
        let mut next_delay = Duration::ZERO;
        let mut retry_delay = INITIAL_RETRY_DELAY;
        loop {
            if !next_delay.is_zero() {
                tokio::select! {
                    _ = tokio::time::sleep(next_delay) => {}
                    _ = wake.notified() => {
                        next_delay = Duration::ZERO;
                        retry_delay = INITIAL_RETRY_DELAY;
                        continue;
                    }
                }
            }
            match run_workbuddy_ai_auto_checkin_cycle_if_needed(&app, false).await {
                Ok(result) if result == "retry" => {
                    next_delay = retry_delay;
                    retry_delay = next_retry_delay(retry_delay);
                    logger::log_warn(&format!(
                        "[WorkBuddy AI Checkin] 本轮存在失败，{} 秒后重试",
                        next_delay.as_secs()
                    ));
                }
                Ok(_) => {
                    next_delay = SCHEDULER_POLL_DELAY;
                    retry_delay = INITIAL_RETRY_DELAY;
                }
                Err(err) => {
                    next_delay = retry_delay;
                    retry_delay = next_retry_delay(retry_delay);
                    logger::log_warn(&format!(
                        "[WorkBuddy AI Checkin] 调度异常: {}，{} 秒后重试",
                        err,
                        next_delay.as_secs()
                    ));
                }
            }
        }
    });
}
