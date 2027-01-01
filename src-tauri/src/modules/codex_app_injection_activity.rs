use super::*;
use crate::models::InstanceLaunchMode;
use crate::modules::codex_session_resume::{
    ActiveDesktopRecovery, ActiveDesktopThread, StopWindow,
};
use crate::modules::{codex_instance, codex_session_resume, process};
use futures_util::future::join_all;

pub(super) const SESSION_RPC: &str = include_str!("codex_app_enhancements/session_rpc.js");
const ACTIVITY_SCRIPT: &str = include_str!("codex_app_enhancements/session_activity.js");
pub(super) const DRAFT_SCRIPT: &str = include_str!("codex_app_enhancements/session_draft.js");
const ACTIVITY_RPC_TIMEOUT: Duration = Duration::from_secs(6);
const NAVIGATION_SCRIPT: &str = include_str!("codex_app_enhancements/session_navigation.js");
const NAVIGATION_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SelectedThread {
    thread_id: uuid::Uuid,
    focused: bool,
}

pub(super) fn local_desktop_client() -> Option<Client> {
    Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()
}

enum DefaultAppPortsProbe {
    Ports(Vec<Option<u16>>),
    PathMissing,
    Unknown,
}

async fn probe_default_app_ports() -> DefaultAppPortsProbe {
    let result = tauri::async_runtime::spawn_blocking(|| {
        if codex_instance::load_default_settings()?.launch_mode != InstanceLaunchMode::App {
            return Ok::<_, String>(Vec::new());
        }
        let pids = process::default_codex_desktop_pids()?;
        Ok(pids
            .into_iter()
            .map(remote_debugging_port_for_pid)
            .collect())
    })
    .await;
    match result {
        Ok(Ok(ports)) => DefaultAppPortsProbe::Ports(ports),
        Ok(Err(error)) if error.trim() == "APP_PATH_NOT_FOUND:codex" => {
            DefaultAppPortsProbe::PathMissing
        }
        _ => DefaultAppPortsProbe::Unknown,
    }
}

pub(super) async fn default_app_ports() -> Option<Vec<Option<u16>>> {
    match probe_default_app_ports().await {
        DefaultAppPortsProbe::Ports(ports) => Some(ports),
        DefaultAppPortsProbe::PathMissing | DefaultAppPortsProbe::Unknown => None,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DesktopActivity {
    Idle,
    Busy,
    Draft,
    Unknown(&'static str),
}

fn merge_active_threads(
    snapshots: impl IntoIterator<Item = Vec<ActiveDesktopThread>>,
) -> Option<Vec<ActiveDesktopThread>> {
    let mut threads = std::collections::BTreeMap::<_, ActiveDesktopThread>::new();
    for thread in snapshots.into_iter().flatten() {
        if !thread.waiting && thread.turn.as_deref().is_none_or(str::is_empty) {
            return None;
        }
        if let Some(previous) = threads.get(&thread.thread_id) {
            if thread.waiting != previous.waiting || thread.turn != previous.turn {
                return None;
            }
        } else {
            threads.insert(thread.thread_id, thread);
        }
    }
    Some(threads.into_values().collect())
}

#[test]
fn active_threads_require_consistent_turns_across_desktop_processes() {
    let id = uuid::Uuid::new_v4();
    let thread = |turn: Option<&str>, waiting| ActiveDesktopThread {
        thread_id: id,
        parent_thread_id: None,
        name: None,
        turn: turn.map(str::to_owned),
        waiting,
    };
    let first = || vec![thread(Some("turn-1"), false)];
    assert_eq!(merge_active_threads([first(), first()]).unwrap().len(), 1);
    assert!(merge_active_threads([first(), vec![thread(Some("turn-2"), false)]]).is_none());
    assert!(merge_active_threads([first(), vec![thread(None, true)]]).is_none());
    assert!(merge_active_threads([vec![thread(None, false)]]).is_none());
    assert!(merge_active_threads([vec![thread(None, true)]]).unwrap()[0].waiting);
}

pub(crate) async fn capture_active_desktop_threads(quota_since: i64) -> Option<Vec<ActiveDesktopThread>> {
    capture_active_threads(default_app_ports().await?, Some(quota_since)).await
}

/// Windows within a process share one app-server. Every process in the
/// profile must yield a complete snapshot before we can stop it automatically.
async fn capture_active_threads(ports: Vec<Option<u16>>, quota_since: Option<i64>) -> Option<Vec<ActiveDesktopThread>> {
    let client = local_desktop_client()?;
    let script = format!("({ACTIVITY_SCRIPT})({SESSION_RPC}, true, {})", json!(quota_since));
    let snapshots = timeout(ACTIVITY_RPC_TIMEOUT, async {
        let mut snapshots = Vec::new();
        for port in ports {
            let mut snapshot = None;
            for target in query_targets(&client, port?)
                .await
                .into_iter()
                .filter(is_codex_app_target)
            {
                let Some(url) = &target.websocket_url else {
                    continue;
                };
                if let Some(value) = evaluate_owned_target(url, &script).await {
                    if let Ok(threads) = serde_json::from_value::<Vec<ActiveDesktopThread>>(value) {
                        snapshot = Some(threads);
                        break;
                    }
                }
            }
            snapshots.push(snapshot?);
        }
        Some(snapshots)
    })
    .await
    .ok()??;
    merge_active_threads(snapshots)
}

pub(crate) async fn default_desktop_activity() -> DesktopActivity {
    inspect_default_desktop(false).await
}

/// Recheck all windows immediately before an automatic stop, even if an active
/// turn was explicitly allowed to continue through a countdown.
pub(crate) async fn desktop_composers_clear() -> bool {
    matches!(timeout(ACTIVITY_RPC_TIMEOUT, inspect_default_desktop(true)).await, Ok(DesktopActivity::Idle))
}

async fn inspect_default_desktop(drafts_only: bool) -> DesktopActivity {
    use DesktopActivity::{Busy, Idle, Unknown};

    let ports = match probe_default_app_ports().await {
        DefaultAppPortsProbe::Ports(ports) => ports,
        DefaultAppPortsProbe::PathMissing => return Unknown("APP_PATH_NOT_FOUND:codex"),
        DefaultAppPortsProbe::Unknown => return Unknown("desktop_process_unknown"),
    };
    if ports.is_empty() {
        return Idle;
    }

    let Some(client) = local_desktop_client() else {
        return Unknown("desktop_connection_failed");
    };

    let observations = join_all(ports.into_iter().map(|port| {
        let client = &client;
        async move {
            match port {
                Some(port) => instance_activity(client, port, drafts_only).await,
                None => Unknown("desktop_port_missing"),
            }
        }
    }))
    .await;
    if observations.contains(&DesktopActivity::Draft) {
        DesktopActivity::Draft
    } else if observations.contains(&Busy) {
        Busy
    } else {
        observations.into_iter().find(|state| matches!(state, Unknown(_))).unwrap_or(Idle)
    }
}

/// Desktop windows of the same profile use one local app-server. Send once.
pub(crate) async fn reload_extensions(
    pid: Option<u32>,
    kind: crate::modules::client_extensions::reload::ReloadKind,
) -> crate::modules::client_extensions::reload::ReloadState {
    use crate::modules::client_extensions::reload::ReloadState;
    let Some(pid) = pid else {
        return ReloadState::Absent;
    };
    let Ok(Some(port)) =
        tauri::async_runtime::spawn_blocking(move || remote_debugging_port_for_pid(pid)).await
    else {
        return ReloadState::Unavailable;
    };
    let Some(client) = local_desktop_client() else {
        return ReloadState::Failed;
    };
    let targets = query_targets(&client, port).await;
    let Some(url) = targets
        .iter()
        .filter(|t| is_codex_app_target(t))
        .find_map(|t| t.websocket_url.as_deref())
    else {
        return ReloadState::Failed;
    };
    const SCRIPT: &str = include_str!("codex_app_enhancements/extension_reload.js");
    let expression = format!("{SCRIPT}({})", kind.request());
    match evaluate_owned_target(url, &expression)
        .await
        .as_ref()
        .and_then(Value::as_str)
    {
        Some("accepted") => ReloadState::Accepted,
        Some("unavailable") => ReloadState::Unavailable,
        state => {
            let reason = match state {
                Some(known @ ("disconnected" | "unconfirmed" | "request-failed" |
                              "timeout" | "bridge-rejected")) => known,
                _ => "no-response",
            };
            logger::log_warn(&format!(
                "[Extensions] desktop reload {kind:?} pid={pid} reason={reason}"
            ));
            ReloadState::Failed
        }
    }
}

async fn instance_activity(client: &Client, port: u16, drafts_only: bool) -> DesktopActivity {
    use DesktopActivity::Unknown;

    let targets = query_targets(client, port).await;
    let observations = join_all(
        targets
            .iter()
            .filter(|target| is_codex_app_target(target))
            .map(|target| async move {
                let Some(url) = target.websocket_url.as_deref() else {
                    return Unknown("desktop_window_missing");
                };
                timeout(ACTIVITY_RPC_TIMEOUT, target_activity(url, drafts_only))
                    .await
                    .ok()
                    .flatten()
                    .unwrap_or(Unknown("desktop_probe_failed"))
            }),
    )
    .await;
    merge_window_activity(observations, drafts_only)
}

fn merge_window_activity(observations: Vec<DesktopActivity>, drafts_only: bool) -> DesktopActivity {
    use DesktopActivity::{Busy, Draft, Idle, Unknown};
    // Thread activity is shared. Drafts are local to each window.
    if observations.contains(&Draft) {
        Draft
    } else if drafts_only && observations.iter().any(|state| *state != Idle) {
        Unknown("desktop_draft_unknown")
    } else if observations.contains(&Busy) {
        Busy
    } else if observations.contains(&Idle) {
        Idle
    } else {
        observations.into_iter().next().unwrap_or(Unknown("desktop_window_missing"))
    }
}

async fn target_activity(url: &str, drafts_only: bool) -> Option<DesktopActivity> {
    let expression = if drafts_only {
        format!("({DRAFT_SCRIPT})()")
    } else {
        format!("(() => {{ const draft = ({DRAFT_SCRIPT})(); return draft === 'clear' ? ({ACTIVITY_SCRIPT})({SESSION_RPC}) : draft; }})()")
    };
    match evaluate_owned_target(url, &expression)
        .await?
        .as_str()?
    {
        "idle" | "clear" => Some(DesktopActivity::Idle),
        "draft" => Some(DesktopActivity::Draft),
        "busy" => Some(DesktopActivity::Busy),
        "disconnected" => Some(DesktopActivity::Unknown("desktop_rpc_unavailable")),
        "unknown" => Some(DesktopActivity::Unknown("desktop_activity_unknown")),
        _ => None,
    }
}

#[test]
fn a_window_with_a_draft_overrides_activity_and_unknown_drafts_defer_the_stop() {
    use DesktopActivity::*;
    assert_eq!(merge_window_activity(vec![Idle, Busy, Draft], false), Draft);
    assert_eq!(merge_window_activity(vec![Idle, Draft], true), Draft);
    assert_ne!(merge_window_activity(vec![Idle, Unknown("timeout")], true), Idle);
    assert_ne!(merge_window_activity(Vec::new(), true), Idle);
    assert_eq!(merge_window_activity(vec![Idle, Idle], true), Idle);
    assert_eq!(merge_window_activity(vec![Busy, Idle], false), Busy);
}

pub(super) async fn evaluate_owned_target(url: &str, expression: &str) -> Option<Value> {
    evaluate_target(url, expression, None::<std::future::Ready<bool>>).await
}

// For quota sends the first evaluation can only return an early status or
// a one-shot function. Its CDP object ID is scoped to this exact connection.
pub(super) async fn evaluate_target(
    url: &str,
    expression: &str,
    authorize: Option<impl std::future::Future<Output = bool>>,
) -> Option<Value> {
    let (mut socket, _) = timeout(CDP_CONNECT_TIMEOUT, connect_async(url))
        .await
        .ok()?
        .ok()?;
    socket
        .send(Message::Text(
            json!({
                "id": 1,
                "method": "Runtime.evaluate",
                "params": {
                    "expression": expression,
                    "returnByValue": authorize.is_none(),
                    "awaitPromise": true,
                }
            })
            .to_string()
            .into(),
        ))
        .await
        .ok()?;
    let mut authorize = authorize;
    let mut request_id = 1;
    while let Some(message) = socket.next().await {
        let Message::Text(message) = message.ok()? else {
            continue;
        };
        let response: Value = serde_json::from_str(&message).ok()?;
        if response.get("id").and_then(Value::as_i64) != Some(request_id) {
            continue;
        }
        let result = response.pointer("/result/result")?;
        let Some(permit) = authorize.take() else {
            return result.get("value").cloned();
        };
        if result["type"] != "function" {
            return serde_json::from_str(result["value"].as_str()?).ok();
        }
        let object = result["objectId"].as_str()?;
        let approved = permit.await;
        request_id = 2;
        socket.send(Message::Text(json!({
            "id": request_id,
            "method": "Runtime.callFunctionOn",
            "params": {
                "objectId": object, "functionDeclaration": "function(ok) { return this(ok); }",
                "arguments": [{"value": approved}], "awaitPromise": true, "returnByValue": true
            }
        }).to_string().into())).await.ok()?;
    }
    None
}

fn navigation_expression(mode: &str, thread: Option<uuid::Uuid>) -> String {
    format!("({NAVIGATION_SCRIPT})({}, {}, {SESSION_RPC})", json!(mode), json!(thread))
}

pub(crate) async fn capture_default_desktop_thread() -> Option<uuid::Uuid> {
    let ports = default_app_ports().await?;
    capture_desktop_thread(ports.into_iter().flatten()).await
}

pub(crate) enum DesktopStop {
    Previous(Option<uuid::Uuid>),
    AllRunning(Option<ActiveDesktopRecovery>),
}

impl DesktopStop {
    pub(crate) fn selected(&self) -> Option<uuid::Uuid> {
        match self {
            Self::Previous(thread) => *thread,
            Self::AllRunning(_) => None,
        }
    }
}

/// A missing process preserves a previous explicit stop. An unreadable
/// running desktop replaces its old snapshot so we never replay stale turns.
pub(crate) async fn capture_before_desktop_stop(instance: &str) -> Option<DesktopStop> {
    capture_for_stop(instance, true).await
}

pub(crate) async fn capture_before_profile_switch(instance: &str) -> Option<DesktopStop> {
    capture_for_stop(instance, false).await
}

async fn capture_for_stop(instance: &str, include_previous: bool) -> Option<DesktopStop> {
    let id = instance.to_owned();
    let settings = tauri::async_runtime::spawn_blocking(move || codex_session_resume::get(&id))
        .await
        .ok()?
        .ok()?;
    if !(settings.uses_all_running()
        || (include_previous && settings.uses_previous_desktop_session()))
    {
        return None;
    }
    let ports = instance_desktop_ports(instance).await?;
    if ports.is_empty() {
        return None;
    }
    if settings.uses_all_running() {
        let snapshot = capture_active_threads(ports, None)
            .await
            .map(|threads| ActiveDesktopRecovery {
                threads,
                settings,
                stop: StopWindow {
                    start: chrono::Utc::now().timestamp(),
                    end: 0,
                    quota_since: None,
                },
            });
        return Some(DesktopStop::AllRunning(snapshot));
    }
    Some(DesktopStop::Previous(
        capture_desktop_thread(ports.into_iter().flatten()).await,
    ))
}

pub(crate) async fn capture_desktop_thread_for_guardian_repair(
    instance: &str,
    profile: std::path::PathBuf,
) -> Option<uuid::Uuid> {
    let eligible = tauri::async_runtime::spawn_blocking(move || {
        crate::modules::codex_guardian_budget_repair::has_local_elastic_budget(&profile)
    }).await.ok()?;
    if !eligible {
        return None;
    }
    let ports = instance_desktop_ports(instance).await?;
    capture_desktop_thread(ports.into_iter().flatten()).await
}

async fn instance_desktop_ports(instance: &str) -> Option<Vec<Option<u16>>> {
    if instance == crate::commands::codex_instance::DEFAULT_INSTANCE_ID {
        return default_app_ports().await;
    }
    let instance = instance.to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let profile = codex_instance::load_instance_store()
            .ok()?
            .instances
            .into_iter()
            .find(|profile| {
                profile.id == instance && profile.launch_mode == InstanceLaunchMode::App
            })?;
        let pid = process::resolve_codex_pid(profile.last_pid, Some(&profile.user_data_dir))?;
        Some(vec![remote_debugging_port_for_pid(pid)])
    })
    .await
    .ok()
    .flatten()
}

pub(crate) async fn record_after_desktop_stop(
    instance: &str,
    selection: Option<DesktopStop>,
) {
    let Some(selection) = selection else { return };
    let stopped_at = chrono::Utc::now().timestamp();
    let instance = instance.to_owned();
    let result = tauri::async_runtime::spawn_blocking(move || match selection {
        DesktopStop::Previous(thread) => {
            codex_session_resume::record_stopped_thread(&instance, thread)
        }
        DesktopStop::AllRunning(mut batch) => {
            if let Some(batch) = &mut batch {
                batch.stop.end = stopped_at;
            }
            codex_session_resume::record_stopped_turns(&instance, batch)
        }
    })
    .await
    .map_err(|error| error.to_string())
    .and_then(|result| result);
    if let Err(error) = result {
        logger::log_warn(&format!(
            "[Codex Session Resume] 记录上次桌面会话失败: {error}"
        ));
    }
}

async fn capture_desktop_thread(ports: impl IntoIterator<Item = u16>) -> Option<uuid::Uuid> {
    let client = local_desktop_client()?;
    let targets = join_all(ports.into_iter().map(|port| query_targets(&client, port))).await;
    let expression = navigation_expression("capture", None);
    let candidates = join_all(
        targets
            .iter()
            .flatten()
            .filter(|target| is_codex_app_target(target))
            .filter_map(|target| target.websocket_url.as_deref())
            .map(|url| timeout(CDP_CONNECT_TIMEOUT, evaluate_owned_target(url, &expression))),
    )
    .await;
    let candidates: Vec<SelectedThread> = candidates
        .into_iter()
        .filter_map(|result| serde_json::from_value(result.ok().flatten()?).ok())
        .collect();
    let prefer_focused = candidates.iter().any(|candidate| candidate.focused);
    let mut matches = candidates
        .into_iter()
        .filter(|candidate| !prefer_focused || candidate.focused);
    let first = matches.next()?.thread_id;
    matches
        .all(|candidate| candidate.thread_id == first)
        .then_some(first)
}

pub(crate) async fn reopen_desktop_thread_after_switch(pid: u32, thread: uuid::Uuid) {
    let Some(client) = local_desktop_client() else {
        return;
    };
    let port = tauri::async_runtime::spawn_blocking(move || remote_debugging_port_for_pid(pid))
        .await
        .ok()
        .flatten();
    let Some(port) = port else { return };
    let reopened = timeout(NAVIGATION_TIMEOUT, async {
        let open = navigation_expression("open", Some(thread));
        let confirm = navigation_expression("confirm", Some(thread));
        let mut dispatched = false;
        loop {
            if !process::is_pid_running(pid) {
                return false;
            }
            for target in query_targets(&client, port)
                .await
                .iter()
                .filter(|target| is_codex_app_target(target))
            {
                let Some(url) = target.websocket_url.as_deref() else {
                    continue;
                };
                let expression = if dispatched { &confirm } else { &open };
                let result = timeout(CDP_CONNECT_TIMEOUT, evaluate_owned_target(url, expression))
                    .await
                    .ok()
                    .flatten();
                match result.as_ref().and_then(Value::as_str) {
                    Some("opened") => return true,
                    Some("dispatched") => {
                        dispatched = true;
                        break;
                    }
                    _ => {}
                }
            }
            tokio::time::sleep(Duration::from_millis(350)).await;
        }
    })
    .await
    .unwrap_or(false);
    if reopened {
        logger::log_info("[AutoSwitch][Codex] 已打开切号前的桌面会话");
    } else {
        logger::log_warn("[AutoSwitch][Codex] 未确认重新打开切号前的桌面会话");
    }
}
