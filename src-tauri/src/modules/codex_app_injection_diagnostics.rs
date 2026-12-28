//! Auth diagnostics share process and socket observation across all profiles.
//! Every profile retains one handle until its blocking read actually finishes.
use super::*;

const PROCESS_SNAPSHOT_TTL: Duration = AUTH_DIAGNOSTIC_INTERVAL;

#[derive(Default)]
struct ProcessObservation {
    profiles: HashMap<String, Vec<u32>>,
    sockets: HashMap<u32, Vec<String>>,
}

type SharedProcessSnapshot = std::sync::Arc<ProcessObservation>;
type ProcessReport = (Instant, Option<SharedProcessSnapshot>);
type ProcessReceiver = tokio::sync::watch::Receiver<Option<ProcessReport>>;

#[derive(Default)]
struct ProcessPoller {
    snapshot: Option<ProcessReport>,
    worker: Option<ProcessReceiver>,
}

async fn shared_process_snapshot() -> Option<SharedProcessSnapshot> {
    static POLLER: OnceLock<Mutex<ProcessPoller>> = OnceLock::new();
    let mut worker = {
        let mut state = POLLER
            .get_or_init(|| Mutex::new(ProcessPoller::default()))
            .lock()
            .ok()?;
        if let Some(worker) = &state.worker {
            let report = worker.borrow().clone();
            if report.is_some() || worker.has_changed().is_err() {
                state.worker = None;
                state.snapshot = report;
            }
        }
        if state.worker.is_none()
            && state
                .snapshot
                .as_ref()
                .is_none_or(|(captured, _)| captured.elapsed() >= PROCESS_SNAPSHOT_TTL)
        {
            let (send, receive) = tokio::sync::watch::channel(None);
            tokio::task::spawn_blocking(move || {
                let result = collect_process_snapshot();
                let _ = send.send(Some((Instant::now(), result)));
            });
            state.worker = Some(receive);
        }
        if let Some((_, snapshot)) = &state.snapshot {
            return snapshot.clone();
        }
        state.worker.clone()?
    };
    // Wait only for the first result. All instances subscribe to the same
    // worker, with an independent wait deadline and no blocking thread per instance.
    let ready = timeout(AUTH_SNAPSHOT_TIMEOUT, worker.wait_for(Option::is_some))
        .await
        .ok()?
        .ok()?;
    ready.as_ref()?.1.clone()
}

fn collect_process_snapshot() -> Option<SharedProcessSnapshot> {
    let profiles = match crate::modules::process::collect_codex_app_server_pids_by_profile() {
        Ok(profiles) => profiles,
        Err(error) => {
            logger::log_warn(&format!(
                "[Codex Diagnostic] app-server scan failed: {error}"
            ));
            return None;
        }
    };
    let mut pids = profiles.values().flatten().copied().collect::<Vec<_>>();
    pids.sort_unstable();
    pids.dedup();
    let sockets = socket_endpoints(&pids);
    Some(std::sync::Arc::new(ProcessObservation {
        profiles,
        sockets,
    }))
}

#[cfg(target_os = "macos")]
fn socket_endpoints(pids: &[u32]) -> HashMap<u32, Vec<String>> {
    if pids.is_empty() {
        return HashMap::new();
    }
    let pids = pids
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let output = crate::modules::process_timeout::output_with_timeout(
        Command::new("lsof").args(["-nP", "-a", "-p", &pids, "-i", "-FpnP"]),
        Duration::from_secs(1),
    );
    match output {
        Ok(output) => parse_socket_endpoints(&String::from_utf8_lossy(&output.stdout)),
        Err(_) => HashMap::new(),
    }
}

#[cfg(any(target_os = "macos", test))]
fn parse_socket_endpoints(text: &str) -> HashMap<u32, Vec<String>> {
    let mut sockets = HashMap::<u32, Vec<String>>::new();
    let mut pid = None;
    let mut internet = false;
    for line in text.lines() {
        let Some(tag) = line.as_bytes().first() else {
            continue;
        };
        match tag {
            b'p' => {
                pid = line[1..].parse::<u32>().ok();
                internet = false;
            }
            b'f' => internet = false,
            b'P' => internet = matches!(&line[1..], "TCP" | "UDP"),
            b'n' if internet => {
                let address = line[1..].rsplit("->").next().unwrap_or("").trim();
                if let Some(pid) = pid.filter(|_| !address.is_empty()) {
                    sockets.entry(pid).or_default().push(address.to_owned());
                }
            }
            _ => {}
        }
    }
    for endpoints in sockets.values_mut() {
        endpoints.sort_unstable();
        endpoints.dedup();
    }
    sockets
}

#[cfg(not(target_os = "macos"))]
fn socket_endpoints(_pids: &[u32]) -> HashMap<u32, Vec<String>> {
    // Windows and Linux continue to report the diagnostics available from
    // their platform process collectors.
    HashMap::new()
}

#[derive(Clone)]
struct AuthObservation {
    file: Option<profile::FileStamp>,
    description: String,
}

fn auth_observation(dir: &Path, previous: Option<AuthObservation>) -> Option<AuthObservation> {
    let path = dir.join("auth.json");
    let file = profile::file_stamp(&path).ok()?;
    if let Some(previous) = previous.filter(|previous| previous.file == file) {
        return Some(previous);
    }
    let description = match file.as_ref() {
        Some(stamp) => {
            let contents = profile::read_profile_file(&path).ok()?;
            let digest = Sha256::digest(&contents);
            let modified = stamp.modified.duration_since(UNIX_EPOCH).ok()?.as_secs();
            if file != profile::file_stamp(&path).ok()? {
                return None;
            }
            format!(
                "exists=true,size={},mtime={},sha256={digest:x}",
                contents.len(),
                modified
            )
        }
        None => "exists=false".to_owned(),
    };
    Some(AuthObservation { file, description })
}

fn observe(
    dir: &Path,
    previous: Option<AuthObservation>,
    snapshot: &ProcessObservation,
) -> Option<(AuthObservation, AppServerDiagnosticObservation)> {
    let profile_key = crate::modules::process::codex_diagnostic_profile_key(dir);
    let pids = snapshot
        .profiles
        .get(&profile_key)
        .cloned()
        .unwrap_or_default();
    let sockets = pids
        .iter()
        .flat_map(|pid| {
            snapshot
                .sockets
                .get(pid)
                .into_iter()
                .flatten()
                .map(move |endpoint| format!("pid={pid}:{endpoint}"))
        })
        .collect::<Vec<_>>()
        .join("|");
    let auth = auth_observation(dir, previous)?;
    let observation = AppServerDiagnosticObservation {
        pids,
        sockets,
        stdio: "owned_by_official_electron".to_owned(),
        auth_file: auth.description.clone(),
    };
    Some((auth, observation))
}

#[derive(Default)]
pub(super) struct AppServerPoller {
    worker:
        Option<tokio::task::JoinHandle<Option<(AuthObservation, AppServerDiagnosticObservation)>>>,
    auth: Option<AuthObservation>,
}

impl AppServerPoller {
    pub async fn tick(&mut self, profile: &Path) -> Option<AppServerDiagnosticObservation> {
        if self.worker.as_ref().is_some_and(|job| job.is_finished()) {
            let result = self.worker.take()?.await.ok().flatten();
            if let Some((auth, observation)) = result {
                self.auth = Some(auth);
                return Some(observation);
            }
        }
        if self.worker.is_none() {
            let snapshot = shared_process_snapshot().await?;
            let profile = profile.to_path_buf();
            let previous = self.auth.clone();
            self.worker = Some(tokio::task::spawn_blocking(move || {
                observe(&profile, previous, &snapshot)
            }));
        }
        // Leave the handle in place on timeout. A slow filesystem read cannot
        // stack another worker behind this one on the next diagnostic tick.
        let completed = timeout(Duration::from_secs(2), self.worker.as_mut()?)
            .await
            .ok()?;
        self.worker.take();
        let (auth, observation) = completed.ok()??;
        self.auth = Some(auth);
        Some(observation)
    }
}

// A launch can complete before the desktop has loaded its new login.
// Only user/workspace mismatches are actionable. A different mode can be
// intentional (e.g. API key with a bound OAuth account).
async fn desktop_login_status(url: &str, expression: &str) -> &'static str {
    let value = timeout(
        Duration::from_secs(6),
        activity::evaluate_owned_target(url, expression),
    )
    .await
    .ok()
    .flatten();
    match value.as_ref().and_then(Value::as_str) {
        Some("matched") => "matched",
        Some("mode_mismatch") => "desktop_mode_mismatch",
        Some("user_mismatch") => "desktop_user_mismatch",
        Some("workspace_mismatch") => "desktop_workspace_mismatch",
        _ => "desktop_unknown",
    }
}

fn actionable_mismatch(status: &str) -> bool {
    matches!(status, "desktop_user_mismatch" | "desktop_workspace_mismatch")
}

// The profile write and the app-server's currently loaded login are separate
// observations. The warning must never change the switch result or credentials.
async fn check_desktop_login(
    observation: &ProfileOAuthIdentityObservation,
    url: Option<String>,
    confirm: bool,
) -> bool {
    let result = match observation {
        ProfileOAuthIdentityObservation::Mismatched { .. } => "profile_mismatch",
        ProfileOAuthIdentityObservation::Unknown { .. } => "profile_unknown",
        ProfileOAuthIdentityObservation::Matched { observed, .. } => {
            let Some(url) = url else { return false };
            let expression = format!("({})({}, {}, {})",
                include_str!("codex_app_enhancements/session_login_check.js"),
                activity::SESSION_RPC, json!(observed.user_id), json!(observed.account_id));
            let status = desktop_login_status(&url, &expression).await;
            if confirm && actionable_mismatch(status) {
                tokio::time::sleep(Duration::from_secs(3)).await;
                let latest = desktop_login_status(&url, &expression).await;
                logger::log_info(&format!(
                    "[Codex Switch] desktop_login_check={status}, recheck={latest}"
                ));
                return latest == status;
            }
            status
        }
    };
    logger::log_info(&format!("[Codex Switch] desktop_login_check={result}"));
    false
}

pub(super) async fn capture_auth_network(
    instance_id: String,
    profile_key: String,
    profile_dir: PathBuf,
    bind_account_id: Option<String>,
    targets: Vec<CdpTarget>,
    gate: std::sync::Arc<tokio::sync::Semaphore>,
    check_login: bool,
) {
    let started = crate::modules::codex_device_restrictions::now();
    let before =
        observe_profile_oauth_identity(profile_dir.clone(), bind_account_id.clone(), gate.clone())
            .await;
    let mut windows = JoinSet::new();
    if check_login {
        let url = targets.iter().find(|t| t.url.starts_with("app://-/index.html"))
            .and_then(|t| t.websocket_url.clone());
        let observation = before.clone();
        let confirm = instance_id == crate::commands::codex_instance::DEFAULT_INSTANCE_ID
            && matches!(&observation, ProfileOAuthIdentityObservation::Matched { account_id, .. }
                if Some(account_id.as_str()) == bind_account_id.as_deref());
        let profile = profile_dir.clone();
        let binding = bind_account_id.clone();
        let login_gate = gate.clone();
        windows.spawn(async move {
            if check_desktop_login(&observation, url, confirm).await
                && observe_profile_oauth_identity(profile, binding, login_gate).await == observation
            {
                if let (Some(app), ProfileOAuthIdentityObservation::Matched { account_id, .. }) =
                    (crate::get_app_handle(), observation)
                {
                    use tauri::Emitter;
                    // Only the local catalog key, never the desktop's identity.
                    let _ = app.emit("codex:desktop-login-mismatch", account_id);
                }
            }
            None
        });
    }
    for target in targets {
        let instance_id = instance_id.clone();
        let profile_key = profile_key.clone();
        windows.spawn(async move { monitor_cdp_target(&instance_id, &profile_key, &target).await });
    }
    let mut evidence = Vec::new();
    while let Some(result) = windows.join_next().await {
        if let Ok(Some(snapshot)) = result {
            if snapshot.device_limit_observed {
                evidence.push(snapshot.device_limit_account_id);
            }
        }
    }
    if evidence.is_empty() {
        return;
    }
    let after = observe_profile_oauth_identity(profile_dir, bind_account_id, gate).await;
    for account_id in evidence {
        // A stable auth.json alone does not identify a different account being
        // entered in a sign-in page. Require request identity too.
        let subject = confirmed_device_limit_subject(&before, &after, account_id.as_deref())
            .unwrap_or_else(|| format!("login:desktop-{instance_id}"));
        crate::modules::codex_device_restrictions::observe(
            subject,
            crate::modules::codex_device_restrictions::DESKTOP,
            "official_auth_response",
            Some(instance_id.clone()),
            started,
            true,
        )
        .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_login_warning_requires_an_explicit_user_or_workspace_mismatch() {
        assert!(actionable_mismatch("desktop_user_mismatch"));
        assert!(actionable_mismatch("desktop_workspace_mismatch"));
        for status in ["desktop_mode_mismatch", "profile_mismatch", "desktop_unknown", "matched"] {
            assert!(!actionable_mismatch(status));
        }
    }

    #[test]
    fn sockets_are_assigned_to_each_process_in_one_lsof_response() {
        let sockets = parse_socket_endpoints(concat!(
            "p41\nf1\nPTCP\nn127.0.0.1:20->127.0.0.1:40\n",
            "f2\nPTCP\nn127.0.0.1:20->127.0.0.1:40\n",
            "p52\nf3\nPUDP\nn127.0.0.1:60\n",
            "f4\nnignored\n",
        ));
        assert_eq!(sockets[&41], ["127.0.0.1:40"]);
        assert_eq!(sockets[&52], ["127.0.0.1:60"]);
    }
}
