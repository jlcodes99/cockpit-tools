use super::activity::SESSION_RPC;
use super::{activity, is_codex_app_target, query_targets};
use crate::commands::codex_instance::codex_instance_start_cancelled;
use crate::modules::{codex_session_resume, logger, process};
use codex_session_resume::ResumeSettings;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};
use tokio::time::{sleep, timeout, Duration};
use uuid::Uuid;

const SCRIPT: &str = include_str!("codex_app_enhancements/session_resume.js");

#[derive(Clone)]
pub(crate) struct DesktopResumeAnchor {
    pub thread: Uuid,
    last_turn: Option<String>,
}

pub(crate) async fn capture_desktop_resume_anchor(thread: Uuid) -> Option<DesktopResumeAnchor> {
    let client = activity::local_desktop_client()?;
    let ports = activity::default_app_ports().await?;
    let script = format!(r#"({SCRIPT})("snapshot", {{}}, {}, {SESSION_RPC})"#, json!(thread));
    timeout(Duration::from_secs(8), async {
        for port in ports.into_iter().flatten() {
            for target in query_targets(&client, port)
                .await
                .into_iter()
                .filter(is_codex_app_target)
            {
                let Some(url) = target.websocket_url else {
                    continue;
                };
                if let Some(result) = activity::evaluate_owned_target(&url, &script).await {
                    if status(&result) == Some("captured") {
                        return Some(DesktopResumeAnchor {
                            thread,
                            last_turn: serde_json::from_value(result.get("turn")?.clone()).ok()?,
                        });
                    }
                }
            }
        }
        None
    })
    .await
    .ok()
    .flatten()
}

struct ResumeJob {
    pid: u32,
    port: u16,
    settings: ResumeSettings,
    anchor: Option<DesktopResumeAnchor>,
    selected: Option<Uuid>,
}

static RETRY_JOBS: LazyLock<Mutex<HashMap<String, ResumeJob>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(crate) fn clear_desktop_resume_retry(instance: &str) {
    if let Ok(mut jobs) = RETRY_JOBS.lock() {
        jobs.remove(instance);
    }
}

pub(crate) fn schedule_desktop_resume(
    instance: String,
    pid: u32,
    port: u16,
    settings: ResumeSettings,
    automatic_anchor: Option<Option<DesktopResumeAnchor>>,
) {
    tauri::async_runtime::spawn(async move {
        run_desktop_resume(&instance, pid, port, settings, automatic_anchor).await;
    });
}

pub(crate) async fn run_desktop_resume(
    instance: &str,
    pid: u32,
    port: u16,
    settings: ResumeSettings,
    automatic_anchor: Option<Option<DesktopResumeAnchor>>,
) -> &'static str {
    let selected = if let Some(anchor) = automatic_anchor.as_ref() {
        let Some(anchor) = anchor else {
            return "missingAnchor";
        };
        Some(anchor.thread)
    } else if settings.uses_previous_desktop_session() {
        let id = instance.to_owned();
        let expected = settings.clone();
        match tauri::async_runtime::spawn_blocking(move || {
            codex_session_resume::take_stopped_thread(&id, &expected)
        })
        .await
        {
            Ok(Ok(Some(thread))) => Some(thread),
            Ok(Ok(None)) => return "missingThread",
            _ => return "unavailable",
        }
    } else if settings.target == codex_session_resume::ResumeTarget::Specific {
        settings.thread_id
    } else {
        None
    };
    execute(
        instance,
        ResumeJob {
            pid,
            port,
            settings,
            anchor: automatic_anchor.flatten(),
            selected,
        },
    )
    .await
}

pub(crate) async fn retry_desktop_resume(instance: &str) -> &'static str {
    let job = RETRY_JOBS
        .lock()
        .ok()
        .and_then(|mut jobs| jobs.remove(instance));
    let Some(job) = job else { return "unavailable" };
    let pid = job.pid;
    let owns_port =
        tauri::async_runtime::spawn_blocking(move || super::remote_debugging_port_for_pid(pid))
            .await
            .ok()
            .flatten()
            == Some(job.port);
    if !owns_port {
        return "unavailable";
    }
    execute(instance, job).await
}

async fn execute(instance: &str, job: ResumeJob) -> &'static str {
    let result = match resume(instance, &job).await {
        Ok(result) => result,
        Err(error) => {
            logger::log_warn(&format!("[Codex Session Resume] {error}"));
            return "unavailable";
        }
    };
    if codex_session_resume::can_retry(result) {
        if job.selected.is_none() || !process::is_pid_running(job.pid) {
            return "unavailable";
        }
        let Ok(mut jobs) = RETRY_JOBS.lock() else {
            return "unavailable";
        };
        jobs.insert(instance.to_owned(), job);
    }
    logger::log_info(&format!("[Codex Session Resume] {result}"));
    result
}

async fn resume(instance: &str, job: &ResumeJob) -> Result<&'static str, String> {
    let ResumeJob {
        pid,
        port,
        settings,
        anchor,
        selected,
    } = job;
    let (pid, port) = (*pid, *port);
    let client = activity::local_desktop_client().ok_or("无法创建桌面连接")?;
    let mut prepare_settings = json!({"target":settings.target, "threadId":settings.thread_id});
    if let Some(anchor) = anchor {
        prepare_settings["expectedTurn"] = json!(anchor.last_turn);
    }
    let prepare = format!(
        r#"({SCRIPT})("prepare", {}, {}, {SESSION_RPC})"#,
        prepare_settings,
        json!(selected)
    );
    let mut stage = String::from("window");
    let prepared = timeout(Duration::from_secs(25), async {
        loop {
            if codex_instance_start_cancelled(instance) {
                return Err("cancelled");
            }
            if !process::is_pid_running(pid) {
                return Err("桌面实例已退出");
            }
            for target in query_targets(&client, port)
                .await
                .into_iter()
                .filter(is_codex_app_target)
            {
                let Some(url) = target.websocket_url else {
                    continue;
                };
                let result = timeout(
                    Duration::from_secs(10),
                    activity::evaluate_owned_target(&url, &prepare),
                )
                .await
                .ok()
                .flatten();
                let Some(result) = result else { continue };
                if let Some(known @ ("connection" | "list" | "read" | "resume" | "turn")) =
                    result.get("stage").and_then(Value::as_str)
                {
                    stage = known.to_owned();
                }
                match status(&result) {
                    Some("ready") => {
                        let id = result["threadId"]
                            .as_str()
                            .and_then(|raw| Uuid::parse_str(raw).ok())
                            .ok_or("返回的会话 ID 无效")?;
                        return Ok((url, id, result.get("turn").cloned().unwrap_or(Value::Null)));
                    }
                    Some("missingThread") => return Err("missingThread"),
                    Some("unavailableThread") => return Err("unavailableThread"),
                    Some("busy") => return Err("busy"),
                    Some("approval") => return Err("approval"),
                    Some("changed") => return Err("changed"),
                    _ => {}
                }
            }
            sleep(Duration::from_millis(300)).await;
        }
    })
    .await;
    let (url, thread, last_turn) = match prepared {
        Ok(Ok(prepared)) => prepared,
        Ok(Err("missingThread")) => return Ok("missingThread"),
        Ok(Err("unavailableThread")) => return Ok("unavailableThread"),
        Ok(Err("busy")) => return Ok("busy"),
        Ok(Err("approval")) => return Ok("approval"),
        Ok(Err("changed")) => return Ok("changed"),
        Ok(Err("cancelled")) => return Ok("cancelled"),
        Ok(Err(error)) => return Err(error.into()),
        Err(_) => {
            logger::log_warn(&format!("[Codex Session Resume] timeout stage={stage}"));
            return Ok(match stage.as_str() {
                "turn" => "turnNotReady",
                "window" | "connection" => "clientNotReady",
                _ => "notReady",
            });
        }
    };

    if codex_instance_start_cancelled(instance) {
        return Ok("cancelled");
    }
    if !process::is_pid_running(pid) {
        return Err("桌面实例已退出".into());
    }
    // A restart changes the PID, while the interrupted turn remains the same.
    let launch = match anchor {
        Some(anchor) => format!(
            "automatic:{thread}:{}",
            anchor.last_turn.as_deref().unwrap_or("")
        ),
        None => format!("{pid}:{port}"),
    };
    let claimed = {
        let instance = instance.to_owned();
        let launch = launch.clone();
        let settings = settings.clone();
        tauri::async_runtime::spawn_blocking(move || {
            codex_session_resume::claim(&instance, thread, &launch, &settings)
        })
        .await
        .map_err(|error| error.to_string())??
    };
    if !claimed {
        return Ok("deduplicated");
    }
    let outcome = if codex_instance_start_cancelled(instance) {
        "cancelled"
    } else if !process::is_pid_running(pid) {
        "exited"
    } else {
        let send = format!(
            "({SCRIPT})(\"send\", {}, {}, {SESSION_RPC})",
            json!({"prompt": settings.prompt, "expectedTurn": last_turn}),
            json!(thread)
        );
        let result = timeout(
            Duration::from_secs(16),
            activity::evaluate_owned_target(&url, &send),
        )
        .await
        .ok()
        .flatten();
        match result.as_ref().and_then(status) {
            Some("started") => "started",
            Some("submitted") => "submitted",
            Some("busy") => "busy",
            Some("approval") => "approval",
            Some("changed") => "changed",
            Some("rejected") => "rejected",
            Some("unavailableThread") => "unavailableThread",
            Some("notReady") if result.as_ref().and_then(|r| r["stage"].as_str()) == Some("turn") => "turnNotReady",
            Some("pending" | "notReady") => "notReady",
            _ => "uncertain",
        }
    };
    let instance = instance.to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        codex_session_resume::settle(&instance, thread, &launch, outcome)
    })
    .await
    .map_err(|error| error.to_string())??;
    Ok(outcome)
}

fn status(value: &Value) -> Option<&str> {
    value.get("status")?.as_str()
}
