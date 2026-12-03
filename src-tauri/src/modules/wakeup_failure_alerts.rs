use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use super::{codex_wakeup, wakeup_history::WakeupHistoryItem};

static PENDING: Mutex<Vec<WakeupFailureAlert>> = Mutex::new(Vec::new());

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum Platform {
    Antigravity,
    Codex,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WakeupFailureAlert {
    id: String,
    platform: Platform,
    task_name: String,
    timestamp: i64,
    failures: Vec<Failure>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Failure {
    account_email: Option<String>,
    model: Option<String>,
    error: Option<String>,
}

// Startup tasks can finish before the main window subscribes. Queue each run
// before signaling the window so its initial drain can also retrieve those runs.
fn publish(app: &AppHandle, platform: Platform, task_name: &str, failures: Vec<Failure>) {
    if failures.is_empty() {
        return;
    }
    PENDING
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .push(WakeupFailureAlert {
            id: uuid::Uuid::new_v4().to_string(),
            platform,
            task_name: task_name.to_string(),
            timestamp: chrono::Utc::now().timestamp_millis(),
            failures,
        });
    let _ = app.emit("wakeup://failure-alerts-available", ());
}

pub fn take_pending() -> Vec<WakeupFailureAlert> {
    std::mem::take(&mut *PENDING.lock().unwrap_or_else(|err| err.into_inner()))
}

pub fn report_antigravity(app: &AppHandle, task_name: &str, records: &[WakeupHistoryItem]) {
    let failures = records
        .iter()
        .filter(|record| !record.success)
        .map(|record| Failure {
            account_email: Some(record.account_email.clone()),
            model: Some(record.model_id.clone()),
            error: record.message.clone(),
        })
        .collect();
    publish(app, Platform::Antigravity, task_name, failures);
}

fn is_codex_cancellation(error: &str) -> bool {
    matches!(
        error,
        codex_wakeup::CODEX_WAKEUP_TEST_CANCELLED_MESSAGE
            | "CODEX_CONFIRMATION_CANCELLED"
            | "CODEX_CONFIRMATION_DECLINED"
            | "CODEX_CONFIRMATION_EXPIRED"
    )
}

pub fn report_codex(
    app: &AppHandle,
    task_name: &str,
    result: &Result<codex_wakeup::CodexWakeupBatchResult, String>,
) {
    let records = result
        .as_ref()
        .map(|batch| batch.records.as_slice())
        .map_err(String::as_str);
    publish(app, Platform::Codex, task_name, codex_failures(records));
}

fn codex_failures(result: Result<&[codex_wakeup::CodexWakeupHistoryItem], &str>) -> Vec<Failure> {
    match result {
        Ok(records) => records
            .iter()
            .filter(|record| {
                !record.success && !record.error.as_deref().is_some_and(is_codex_cancellation)
            })
            .map(|record| Failure {
                account_email: Some(record.account_email.clone()),
                model: record
                    .model_display_name
                    .clone()
                    .or_else(|| record.model.clone()),
                error: record.error.clone(),
            })
            .collect(),
        Err(error) if is_codex_cancellation(error) => Vec::new(),
        Err(error) => vec![Failure {
            account_email: None,
            model: None,
            error: Some(error.to_string()),
        }],
    }
}
