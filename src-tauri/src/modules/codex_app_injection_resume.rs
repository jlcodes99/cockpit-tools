use super::activity::SESSION_RPC;
use super::{activity, is_codex_app_target, query_targets};
use crate::commands::codex_instance::codex_instance_start_cancelled;
use crate::modules::{codex_session_resume, logger, process};
use codex_session_resume::{ActiveDesktopRecovery, ResumeSettings, StopWindow};
use futures_util::{stream, StreamExt};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    sync::{LazyLock, Mutex},
};
use tokio::time::{sleep, timeout, Duration};
use uuid::Uuid;

const SCRIPT: &str = include_str!("codex_app_enhancements/session_resume.js");

#[derive(Clone)]
pub(crate) struct DesktopResumeAnchor {
    pub thread: Uuid,
    last_turn: Option<String>,
    stop: Option<StopWindow>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RecoveryResult {
    thread_id: Uuid,
    parent_thread_id: Option<Uuid>,
    #[serde(skip)]
    previous_turn: Option<String>,
    name: Option<String>,
    pub status: &'static str,
    action_id: Option<Uuid>,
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
                            stop: None,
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
    retry_id: Option<Uuid>,
}

// None is the existing single-session retry. A stale dialog must not retry a
// different turn after a subsequent launch, even for the same thread.
type RetryKey = (String, Option<Uuid>);
static RETRY_JOBS: LazyLock<Mutex<HashMap<RetryKey, ResumeJob>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

// Cancellation and submission compete for the same ID. Once a request has
// crossed the send boundary, only its real outcome may update the row.
static PENDING: LazyLock<Mutex<HashSet<Uuid>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

struct PendingResume(Uuid);

impl PendingResume {
    fn register(id: Uuid) -> Self {
        PENDING.lock().unwrap_or_else(|e| e.into_inner()).insert(id);
        Self(id)
    }
}

impl Drop for PendingResume {
    fn drop(&mut self) {
        take_pending(self.0);
    }
}

pub(crate) fn take_pending(id: Uuid) -> bool {
    PENDING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&id)
}

fn resume_cancelled(instance: &str, id: Option<Uuid>) -> bool {
    codex_instance_start_cancelled(instance)
        || id.is_some_and(|id| {
            !PENDING
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains(&id)
        })
}

pub(crate) fn clear_desktop_resume_retry(instance: &str) {
    if let Ok(mut jobs) = RETRY_JOBS.lock() {
        jobs.retain(|(id, _), _| id != instance);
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
            retry_id: None,
        },
    )
    .await
}

pub(crate) async fn run_active_desktop_recovery(
    instance: &str,
    pid: u32,
    port: Option<u16>,
    recovery: ActiveDesktopRecovery,
    update: impl Fn(&[RecoveryResult]),
) -> Vec<RecoveryResult> {
    let ActiveDesktopRecovery {
        threads,
        settings,
        stop,
    } = recovery;
    let mut rows: Vec<_> = threads
        .iter()
        .map(|thread| RecoveryResult {
            thread_id: thread.thread_id,
            parent_thread_id: thread.parent_thread_id,
            previous_turn: thread.turn.clone(),
            name: thread.name.clone(),
            status: if thread.waiting {
                "approval"
            } else {
                "waiting"
            },
            action_id: (!thread.waiting && port.is_some()).then(Uuid::new_v4),
        })
        .collect();
    let pending: Vec<_> = rows
        .iter()
        .map(|row| row.action_id.map(PendingResume::register))
        .collect();
    update(&rows);
    let jobs = stream::iter(threads.into_iter().zip(pending).enumerate())
        .map(|(index, (thread, pending))| {
            let settings = settings.clone();
            async move {
                if thread.waiting {
                    return (index, "approval", None);
                }
                let (Some(port), Some(pending)) = (port, pending) else {
                    return (index, "unavailable", None);
                };
                let retry_id = pending.0;
                let job = ResumeJob {
                    pid,
                    port,
                    settings,
                    selected: Some(thread.thread_id),
                    anchor: Some(DesktopResumeAnchor {
                        thread: thread.thread_id,
                        last_turn: thread.turn,
                        stop: Some(stop),
                    }),
                    retry_id: Some(retry_id),
                };
                let status = execute(instance, job).await;
                (index, status, can_retry_active(status).then_some(retry_id))
            }
        })
        .buffer_unordered(4);
    tokio::pin!(jobs);
    while let Some((index, status, retry_id)) = jobs.next().await {
        rows[index].status = status;
        rows[index].action_id = retry_id;
        update(&rows);
    }
    rows
}

/// Only observe unconfirmed sends. The delivery record and retry guard are
/// deliberately unchanged: a newer turn does not establish who started it.
pub(crate) fn observe_desktop_recovery(
    pid: u32,
    port: u16,
    stop: StopWindow,
    rows: Vec<RecoveryResult>,
    update: impl Fn(Vec<Uuid>) + Send + Sync + 'static,
) {
    let mut pending: Vec<_> = rows.into_iter()
        .filter(|row| matches!(row.status, "uncertain" | "submitted"))
        .filter_map(|row| Some((row.thread_id, row.previous_turn?)))
        .collect();
    if pending.is_empty() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let Some(client) = activity::local_desktop_client() else { return };
        for delay in [5, 10, 15] {
            sleep(Duration::from_secs(delay)).await;
            let check = async {
                let owned = tauri::async_runtime::spawn_blocking(move || {
                    super::remote_debugging_port_for_pid(pid)
                }).await.ok().flatten();
                if owned != Some(port) {
                    return None;
                }
                let url = query_targets(&client, port).await.into_iter()
                    .filter(is_codex_app_target)
                    .find_map(|target| target.websocket_url)?;
                let observed = stream::iter(pending.iter().cloned())
                    .map(|(thread, turn)| {
                        let settings = json!({"stop": stop, "expectedTurn": turn});
                        let script = format!(r#"({SCRIPT})("observe", {settings}, {}, {SESSION_RPC})"#, json!(thread));
                        let target = &url;
                        async move {
                            let reply = activity::evaluate_owned_target(target, &script).await?;
                            (status(&reply) == Some("observed")).then_some(thread)
                        }
                    })
                    .buffer_unordered(4)
                    .filter_map(|id| async move { id })
                    .collect::<HashSet<_>>()
                    .await;
                Some(observed)
            };
            match timeout(Duration::from_secs(8), check).await {
                Ok(Some(observed)) if !observed.is_empty() => {
                    pending.retain(|(thread, _)| !observed.contains(thread));
                    update(observed.into_iter().collect());
                    if pending.is_empty() {
                        return;
                    }
                }
                Ok(None) => return,
                Err(_) => logger::log_warn("[Codex Session Resume] observation timeout"),
                _ => {}
            }
        }
    });
}

fn can_retry_active(status: &str) -> bool {
    codex_session_resume::can_retry(status) || matches!(status, "rejected" | "unavailableThread")
}

pub(crate) async fn retry_desktop_resume(instance: &str, retry_id: Option<Uuid>) -> &'static str {
    let job = RETRY_JOBS
        .lock()
        .ok()
        .and_then(|mut jobs| jobs.remove(&(instance.to_owned(), retry_id)));
    let Some(job) = job else { return "unavailable" };
    let _pending = retry_id.map(PendingResume::register);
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
    let selected = job.selected;
    let result = match resume(instance, &job).await {
        Ok(result) => result,
        Err(error) => {
            logger::log_warn(&format!("[Codex Session Resume] {error}"));
            return "unavailable";
        }
    };
    if codex_session_resume::can_retry(result)
        || (job.retry_id.is_some() && can_retry_active(result))
    {
        if job.selected.is_none() || !process::is_pid_running(job.pid) {
            return "unavailable";
        }
        let Ok(mut jobs) = RETRY_JOBS.lock() else {
            return "unavailable";
        };
        jobs.insert((instance.to_owned(), job.retry_id), job);
    }
    logger::log_info(&format!("[Codex Session Resume] {result} thread={selected:?}"));
    result
}

async fn resume(instance: &str, job: &ResumeJob) -> Result<&'static str, String> {
    let ResumeJob {
        pid,
        port,
        settings,
        anchor,
        selected,
        ..
    } = job;
    let (pid, port) = (*pid, *port);
    let client = activity::local_desktop_client().ok_or("无法创建桌面连接")?;
    let mut prepare_settings = json!({"target":settings.target, "threadId":settings.thread_id});
    let stop = anchor.as_ref().and_then(|anchor| anchor.stop);
    if let Some(anchor) = anchor {
        prepare_settings["expectedTurn"] = json!(anchor.last_turn);
        prepare_settings["stop"] = json!(stop);
    }
    let prepare = format!(
        r#"({SCRIPT})("prepare", {}, {}, {SESSION_RPC})"#,
        prepare_settings,
        json!(selected)
    );
    let mut stage = String::from("window");
    let wait = settings.preparation_timeout();
    let started = std::time::Instant::now();
    let prepared = timeout(wait, async {
        loop {
            if resume_cancelled(instance, job.retry_id) {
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
                if resume_cancelled(instance, job.retry_id) {
                    return Err("cancelled");
                }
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
                        if let Some(anchor) = anchor {
                            if id != anchor.thread
                                || result.get("turn") != Some(&json!(anchor.last_turn))
                            {
                                return Err("changed");
                            }
                        }
                        return Ok((url, id, result.get("turn").cloned().unwrap_or(Value::Null)));
                    }
                    Some("missingThread") => return Err("missingThread"),
                    Some("unavailableThread") => return Err("unavailableThread"),
                    Some("busy") => return Err("busy"),
                    Some("approval") => return Err("approval"),
                    Some("native") => return Err("native"),
                    Some("skipped") => return Err("skipped"),
                    Some("turnNotReady") => return Err("turnNotReady"),
                    Some("changed") => return Err("changed"),
                    _ => {}
                }
            }
            sleep(Duration::from_millis(300)).await;
        }
    })
    .await;
    if resume_cancelled(instance, job.retry_id) {
        return Ok("cancelled");
    }
    let (url, thread, last_turn) = match prepared {
        Ok(Ok(prepared)) => prepared,
        Ok(Err("missingThread")) => return Ok("missingThread"),
        Ok(Err("unavailableThread")) => return Ok("unavailableThread"),
        Ok(Err("busy")) => return Ok("busy"),
        Ok(Err("approval")) => return Ok("approval"),
        Ok(Err("native")) => return Ok("native"),
        Ok(Err("skipped")) => return Ok("skipped"),
        Ok(Err("turnNotReady")) => return Ok("turnNotReady"),
        Ok(Err("changed")) => return Ok("changed"),
        Ok(Err("cancelled")) => return Ok("cancelled"),
        Ok(Err(error)) => return Err(error.into()),
        Err(_) => {
            logger::log_warn(&format!(
                "[Codex Session Resume] timeout stage={stage} thread={selected:?} elapsed_ms={} limit_s={}",
                started.elapsed().as_millis(),
                wait.as_secs()
            ));
            return Ok(match stage.as_str() {
                "turn" => "turnNotReady",
                "window" | "connection" => "clientNotReady",
                _ => "notReady",
            });
        }
    };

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
            if stop.is_some() {
                codex_session_resume::claim_stopped_turn(&instance, thread, &launch, &settings)
            } else {
                codex_session_resume::claim(&instance, thread, &launch, &settings)
            }
        })
        .await
        .map_err(|error| error.to_string())??
    };
    if !claimed {
        return Ok("deduplicated");
    }
    let outcome = if codex_instance_start_cancelled(instance)
        || job.retry_id.is_some_and(|id| !take_pending(id))
    {
        "cancelled"
    } else if !process::is_pid_running(pid) {
        if stop.is_some() {
            "unavailable"
        } else {
            "exited"
        }
    } else {
        let prompt = if stop.is_some() && !settings.enabled {
            crate::modules::i18n::translate(
                &crate::modules::config::get_user_config().language,
                "codex.activeSwitch.prompt",
                &[],
            )
        } else {
            settings.prompt.clone()
        };
        let send = format!(
            "({SCRIPT})(\"send\", {}, {}, {SESSION_RPC})",
            json!({"prompt": prompt, "expectedTurn": last_turn, "stop": stop}),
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
            Some("native") => "native",
            Some("skipped") => "skipped",
            Some("turnNotReady") => "turnNotReady",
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
        let recorded = if stop.is_some() && can_retry_active(outcome) {
            "notReady"
        } else {
            outcome
        };
        codex_session_resume::settle(&instance, thread, &launch, recorded)
    })
    .await
    .map_err(|error| error.to_string())??;
    Ok(outcome)
}

fn status(value: &Value) -> Option<&str> {
    value.get("status")?.as_str()
}

#[tokio::test]
async fn cancellations_apply_to_individual_queued_turns_before_any_network_access() {
    let recovery = ActiveDesktopRecovery {
        settings: ResumeSettings::default(),
        stop: StopWindow { start: 1, end: 2 },
        threads: (0..7)
            .map(|index| codex_session_resume::ActiveDesktopThread {
                thread_id: Uuid::new_v4(),
                parent_thread_id: None,
                name: None,
                turn: (index != 0).then(|| index.to_string()),
                waiting: index == 0,
            })
            .collect(),
    };
    let first = std::cell::Cell::new(true);
    let results = run_active_desktop_recovery("mock", 0, Some(0), recovery, |rows| {
        if first.replace(false) {
            assert_eq!(rows[0].status, "approval");
            assert!(rows[0].action_id.is_none());
            for row in &rows[1..] {
                let id = row.action_id.unwrap();
                assert_eq!(row.status, "waiting");
                assert!(take_pending(id));
                assert!(!take_pending(id));
            }
        }
    })
    .await;
    assert_eq!(results[0].status, "approval");
    assert!(results[1..]
        .iter()
        .all(|row| row.status == "cancelled" && row.action_id.is_none()));
}

#[test]
fn uncertain_or_confirmed_sends_never_get_a_retry_action() {
    for result in [
        "uncertain",
        "submitted",
        "started",
        "native",
        "changed",
        "approval",
        "cancelled",
    ] {
        assert!(!can_retry_active(result));
    }
    for result in [
        "turnNotReady",
        "notReady",
        "clientNotReady",
        "unavailableThread",
        "rejected",
    ] {
        assert!(can_retry_active(result));
    }
}
