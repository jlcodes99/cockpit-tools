//! The post-refresh worker serializes countdowns for the default desktop.
use super::default_runtime_auto_switch_block_reason;
use crate::modules::{
    codex_account::CodexAutoSwitchSelection, codex_app_injection, codex_session_resume, config,
};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter};
use tokio::time::{sleep, Duration};
use uuid::Uuid;

pub(super) struct Plan {
    pub selection: CodexAutoSwitchSelection,
    pub countdown_complete: bool,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
enum Choice {
    Countdown(Uuid),
    WaitForIdle,
    Cancel,
}

// A quota refresh or a change of candidate must not undo the user's choice.
static CHOICE: Mutex<Option<(String, Choice)>> = Mutex::new(None);

pub(super) fn clear() {
    *CHOICE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[tauri::command]
pub(crate) fn codex_defer_active_switch(countdown_id: Uuid, wait_for_idle: bool) -> bool {
    let mut state = CHOICE.lock().unwrap_or_else(|e| e.into_inner());
    let Some((_, choice)) = state.as_mut() else {
        return false;
    };
    if *choice != Choice::Countdown(countdown_id) {
        return false;
    }
    *choice = if wait_for_idle {
        Choice::WaitForIdle
    } else {
        Choice::Cancel
    };
    true
}

pub(super) fn enabled() -> bool {
    config::get_user_config().allows_codex_active_switch()
}

pub(super) async fn snapshot() -> Option<codex_session_resume::ActiveDesktopRecovery> {
    let settings = tauri::async_runtime::spawn_blocking(|| {
        codex_session_resume::get(crate::commands::codex_instance::DEFAULT_INSTANCE_ID)
    })
    .await
    .ok()?
    .ok()?;
    settings.validate().ok()?;
    // The countdown does not authorize a stale list. A task can finish,
    // be cancelled, or start while the replacement account is prepared.
    let threads = codex_app_injection::capture_active_desktop_threads().await?;
    if !threads.is_empty() && threads.iter().all(|t| t.waiting) {
        return None;
    }
    if !enabled() {
        return None;
    }
    Some(codex_session_resume::ActiveDesktopRecovery {
        threads,
        settings,
        stop: codex_session_resume::StopWindow { start: 0, end: 0 },
    })
}

fn current_choice(account: &str) -> Option<Choice> {
    let mut state = CHOICE.lock().unwrap_or_else(|e| e.into_inner());
    if state.as_ref().is_some_and(|(source, _)| source != account) {
        *state = None;
    }
    state.as_ref().map(|(_, choice)| *choice)
}

#[test]
fn countdown_actions_are_scoped_to_the_current_request_and_account() {
    for (wait, action) in [(false, Choice::Cancel), (true, Choice::WaitForIdle)] {
        let id = Uuid::new_v4();
        *CHOICE.lock().unwrap() = Some(("source".into(), Choice::Countdown(id)));
        assert!(!codex_defer_active_switch(Uuid::new_v4(), wait));
        assert!(codex_defer_active_switch(id, wait));
        assert!(!codex_defer_active_switch(id, !wait));
        assert_eq!(current_choice("source"), Some(action));
        assert_eq!(current_choice("another"), None);
    }
}

pub(super) async fn check(
    app: &AppHandle,
    selection: &CodexAutoSwitchSelection,
) -> Result<bool, &'static str> {
    let active = enabled();
    if !active {
        clear();
    }
    let choice = current_choice(&selection.current_id);
    if choice == Some(Choice::Cancel) {
        return Err("switch_cancelled");
    }
    match default_runtime_auto_switch_block_reason().await {
        None => return Ok(false),
        Some("desktop_busy") if active && choice.is_none() => {}
        Some(reason) => return Err(reason),
    }
    let threads = codex_app_injection::capture_active_desktop_threads()
        .await
        .ok_or("desktop_activity_unknown")?;
    if threads.iter().all(|thread| thread.waiting) {
        return Err("desktop_busy");
    }
    let id = Uuid::new_v4();
    *CHOICE.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((selection.current_id.clone(), Choice::Countdown(id)));
    for seconds in (1..=8).rev() {
        if current_choice(&selection.current_id) != Some(Choice::Countdown(id)) {
            break;
        }
        if app.emit("codex:switch-progress", serde_json::json!({
            "type": "countdown", "accountId": selection.target_id, "countdownId": id, "seconds": seconds,
        })).is_err() {
            clear();
            break;
        }
        sleep(Duration::from_secs(1)).await;
    }
    let still_enabled = enabled();
    let mut state = CHOICE.lock().unwrap_or_else(|e| e.into_inner());
    let result = match state.as_ref().map(|(_, choice)| *choice) {
        Some(Choice::Countdown(current)) if current == id => {
            *state = None;
            if still_enabled {
                Ok(true)
            } else {
                Err("desktop_busy")
            }
        }
        Some(Choice::Cancel) => Err("switch_cancelled"),
        _ => Err("desktop_busy"),
    };
    drop(state);
    let _ = app.emit(
        "codex:switch-progress",
        serde_json::json!({
            "type": "countdown", "accountId": selection.target_id, "countdownId": id, "seconds": 0,
        }),
    );
    result
}

// The default desktop may fail to start after an automatic stop. Retain
// only this launch's snapshot for the matching retry, never a general restart.
type Interrupted = codex_session_resume::ActiveDesktopRecovery;
static FAILED_LAUNCH: Mutex<Option<(String, Interrupted)>> = Mutex::new(None);

pub(super) fn remember_failure(account: String, snapshot: Interrupted) {
    *FAILED_LAUNCH.lock().unwrap_or_else(|p| p.into_inner()) = Some((account, snapshot));
}

pub(super) fn take_retry(account: &str) -> Option<Interrupted> {
    FAILED_LAUNCH.lock().unwrap_or_else(|p| p.into_inner()).take()
        .filter(|(id, _)| id == account).map(|(_, batch)| batch)
}

#[test]
fn interrupted_batch_is_single_use_and_bound_to_the_replacement_account() {
    let batch = Interrupted {
        threads: vec![], settings: Default::default(),
        stop: codex_session_resume::StopWindow { start: 4, end: 5 },
    };
    remember_failure("target".into(), batch.clone());
    assert!(take_retry("another").is_none());
    assert!(take_retry("target").is_none());
    remember_failure("target".into(), batch);
    assert_eq!(take_retry("target").unwrap().stop.end, 5);
    assert!(take_retry("target").is_none());
}
