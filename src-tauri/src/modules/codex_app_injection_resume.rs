use super::activity::SESSION_RPC;
use super::{activity, is_codex_app_target, query_targets};
use crate::commands::codex_instance::{
    codex_instance_start_cancelled, codex_instance_start_in_progress, DEFAULT_INSTANCE_ID,
};
use crate::modules::{codex_account, codex_session_resume, logger, process};
use codex_session_resume::{
    ActiveDesktopRecovery, QuotaRecovery, QuotaRecoveryTurn, ResumeSettings, StopWindow,
};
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
    quota: Option<QuotaRequest>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct QuotaRequest {
    #[serde(flatten)]
    recovery: QuotaRecovery,
    #[serde(flatten)]
    desktop: QuotaDesktop,
}

#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct QuotaDesktop {
    #[serde(skip)]
    local_id: String,
    #[serde(skip)]
    pid: u32,
    #[serde(skip)]
    port: u16,
    expected_user_id: String,
    expected_account_id: String,
}

fn quota_desktop(refreshed: &HashSet<String>) -> Option<QuotaDesktop> {
    use crate::modules::codex_instance;
    if codex_instance_start_in_progress(DEFAULT_INSTANCE_ID) {
        return None;
    }
    let settings = codex_instance::load_default_settings().ok()?;
    if settings.launch_mode != crate::models::InstanceLaunchMode::App {
        return None;
    }
    let home = codex_instance::get_default_codex_home().ok()?;
    if codex_account::profile_mutation_in_progress(&home) {
        return None;
    }
    let account = if settings.follow_local_account {
        codex_account::get_current_account()?
    } else {
        codex_account::load_account(settings.bind_account_id.as_deref()?)?
    };
    if !refreshed.contains(&account.id)
        || !codex_account::is_quota_refresh_enabled_for_account(&account.id)
        || account.is_api_key_auth()
        || account.is_agent_identity_auth()
        || account.is_web_session_auth()
    {
        return None;
    }
    let pids = process::default_codex_desktop_pids().ok()?;
    let [pid] = pids.as_slice() else { return None };
    if settings.last_pid != Some(*pid) {
        return None;
    }
    let port = super::remote_debugging_port_for_pid(*pid)?;
    let identity = codex_account::read_official_oauth_identity(&home)?;
    if codex_account::compare_official_oauth_identity(&identity, &account)
        != codex_account::CodexOfficialOAuthIdentityMatch::Matched
        || identity.user_id != account.user_id
        || identity.account_id != account.account_id
    {
        return None;
    }
    Some(QuotaDesktop {
        local_id: account.id,
        pid: *pid,
        port,
        expected_user_id: identity.user_id?,
        expected_account_id: identity.account_id?,
    })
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
                            quota: None,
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

// Keep CDP latency out of the switch/alert worker. Only one desktop probe can
// run at a time. Coalesce commits arriving while it awaits the renderer.
pub(crate) fn schedule_desktop_quota_recovery(refreshed: Vec<String>) {
    static PENDING_ACCOUNTS: Mutex<Option<HashSet<String>>> = Mutex::new(None);
    {
        let mut pending = PENDING_ACCOUNTS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(accounts) = pending.as_mut() {
            accounts.extend(refreshed);
            return;
        }
        *pending = Some(HashSet::new());
    }
    tauri::async_runtime::spawn(async move {
        let mut accounts = refreshed.into_iter().collect();
        loop {
            if let Err(error) = check_desktop_quota_recovery(accounts).await {
                logger::log_warn(&format!("[Codex Session Resume][Quota Recovery] {error}"));
            }
            let mut pending = PENDING_ACCOUNTS.lock().unwrap_or_else(|e| e.into_inner());
            accounts = pending.take().unwrap_or_default();
            if accounts.is_empty() {
                return;
            }
            *pending = Some(HashSet::new());
        }
    });
}

async fn check_desktop_quota_recovery(refreshed: HashSet<String>) -> Result<(), String> {
    let instance = DEFAULT_INSTANCE_ID;
    let snapshot = tauri::async_runtime::spawn_blocking(move || {
        let Some((settings, recovery)) = codex_session_resume::quota_recovery_state(instance)? else {
            return Ok(None);
        };
        Ok::<_, String>(settings.thread_id.zip(quota_desktop(&refreshed))
            .map(|(thread, desktop)| (settings, thread, QuotaRequest { recovery, desktop })))
    })
    .await
    .map_err(|error| error.to_string())??;
    let Some((settings, thread, quota)) = snapshot else {
        return Ok(());
    };
    let (pid, port) = (quota.desktop.pid, quota.desktop.port);
    let client = activity::local_desktop_client().ok_or("Unable to connect to Codex Desktop")?;
    let script = format!(
        r#"({SCRIPT})("quota", {}, {}, {SESSION_RPC})"#,
        json!({ "quota": quota }),
        json!(thread)
    );
    let result = timeout(Duration::from_secs(23), async {
        for target in query_targets(&client, port)
            .await
            .into_iter()
            .filter(is_codex_app_target)
        {
            let Some(url) = target.websocket_url else {
                continue;
            };
            if let Some(result) = activity::evaluate_owned_target(&url, &script).await {
                if matches!(
                    status(&result),
                    Some("observed" | "recovered" | "waiting" | "tracking" | "skipped")
                ) {
                    return Some(result);
                }
            }
        }
        None
    })
    .await
    .ok()
    .flatten();
    let Some(result) = result else {
        return Ok(());
    };
    match status(&result) {
        Some("observed") => {
            let observed: QuotaRecoveryTurn =
                serde_json::from_value(result).map_err(|error| error.to_string())?;
            if quota.recovery.observed.as_ref() != Some(&observed) {
                tauri::async_runtime::spawn_blocking(move || {
                    codex_session_resume::record_quota_turn(
                        instance,
                        &settings,
                        &quota.recovery,
                        &observed,
                    )
                })
                .await
                .map_err(|error| error.to_string())??;
            }
        }
        Some("recovered") => {
            let Some(observed) = &quota.recovery.observed else {
                return Ok(());
            };
            let job = ResumeJob {
                pid,
                port,
                settings,
                anchor: Some(DesktopResumeAnchor {
                    thread,
                    last_turn: Some(observed.turn.clone()),
                    stop: None,
                    quota: Some(quota),
                }),
                selected: Some(thread),
                retry_id: None,
                switched: false,
            };
            let outcome = resume(instance, &job).await?;
            if matches!(outcome, "started" | "submitted" | "uncertain") {
                logger::log_info(&format!("[Codex Session Resume][Quota Recovery] {outcome}"));
            }
        }
        _ => {}
    }
    Ok(())
}

struct ResumeJob {
    pid: u32,
    port: u16,
    settings: ResumeSettings,
    anchor: Option<DesktopResumeAnchor>,
    selected: Option<Uuid>,
    retry_id: Option<Uuid>,
    switched: bool,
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
    switched: bool,
) {
    tauri::async_runtime::spawn(async move {
        run_desktop_resume(&instance, pid, port, settings, automatic_anchor, switched).await;
    });
}

pub(crate) async fn run_desktop_resume(
    instance: &str,
    pid: u32,
    port: u16,
    settings: ResumeSettings,
    automatic_anchor: Option<Option<DesktopResumeAnchor>>,
    switched: bool,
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
            switched,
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
                        quota: None,
                    }),
                    retry_id: Some(retry_id),
                    switched: false,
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
    let quota = anchor.as_ref().and_then(|anchor| anchor.quota.as_ref());
    if let Some(anchor) = anchor {
        prepare_settings["expectedTurn"] = json!(anchor.last_turn);
        prepare_settings["stop"] = json!(stop);
        prepare_settings["quota"] = json!(quota);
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
                        return Ok((
                            url,
                            id,
                            result.get("turn").cloned().unwrap_or(Value::Null),
                            result["quotaFailed"].as_bool() == Some(true),
                        ));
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
    let (url, thread, last_turn, quota_failed) = match prepared {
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
    let claim = {
        let instance = instance.to_owned();
        let settings = settings.clone();
        let previous = last_turn.as_str().map(str::to_owned);
        let snapshot = quota.map(|request| request.recovery.clone());
        let switched = job.switched;
        tauri::async_runtime::spawn_blocking(move || {
            codex_session_resume::claim_desktop_turn(
                &instance, thread, &launch, &settings, previous.as_deref(), snapshot.as_ref(),
                stop.is_some(), quota_failed, switched,
            )
        })
        .await
        .map_err(|error| error.to_string())??
    };
    let Some(claim) = claim else {
        return Ok("deduplicated");
    };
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
        let payload = json!({
            "prompt": prompt, "expectedTurn": last_turn, "stop": stop, "quota": quota,
            "clientUserMessageId": claim.client_user_message_id,
        });
        let result = if let Some(request) = quota {
            let send = format!(
                r#"({SCRIPT})("send", {payload}, {}, {SESSION_RPC}, "cdp")"#, json!(thread)
            );
            let desktop = request.desktop.clone();
            let pending = claim.clone();
            let mut approved = false;
            let authorize = async {
                approved = tauri::async_runtime::spawn_blocking(move || {
                    let ids = HashSet::from([desktop.local_id.clone()]);
                    quota_desktop(&ids).as_ref() == Some(&desktop)
                        && !codex_instance_start_cancelled(DEFAULT_INSTANCE_ID)
                        && codex_session_resume::quota_claim_is_current(&pending).unwrap_or(false)
                }).await.unwrap_or(false);
                approved
            };
            let response = timeout(
                Duration::from_secs(33),
                activity::evaluate_target(&url, &send, Some(authorize)),
            ).await.ok().flatten();
            // No approval crossed the socket. A future refresh may retry.
            response.or_else(|| (!approved).then(|| json!({"status": "notReady"})))
        } else {
            let send = format!(r#"({SCRIPT})("send", {payload}, {}, {SESSION_RPC})"#, json!(thread));
            timeout(Duration::from_secs(16), activity::evaluate_owned_target(&url, &send))
                .await.ok().flatten()
        };
        match result.as_ref().and_then(status) {
            Some("started") => "started",
            Some("submitted") => "submitted",
            Some("busy") => "busy",
            Some("approval") => "approval",
            Some("native") => "native",
            Some("skipped") => "skipped",
            Some("turnNotReady") => "turnNotReady",
            Some("changed") => "changed",
            Some("cancelled") => "cancelled",
            Some("rejected") => "rejected",
            Some("unavailableThread") => "unavailableThread",
            Some("notReady") if result.as_ref().and_then(|r| r["stage"].as_str()) == Some("turn") => "turnNotReady",
            Some("pending" | "notReady") => "notReady",
            _ => "uncertain",
        }
    };
    tauri::async_runtime::spawn_blocking(move || {
        let recorded = if stop.is_some() && can_retry_active(outcome) {
            "notReady"
        } else {
            outcome
        };
        codex_session_resume::settle_desktop_turn(&claim, recorded)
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
