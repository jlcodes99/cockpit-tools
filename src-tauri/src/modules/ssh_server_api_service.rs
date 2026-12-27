//! Keep one reverse SSH forward per synchronized Codex profile.
use super::*;
use crate::modules::codex_local_access::SshApiService;
use std::collections::HashMap;
use std::future::Future;
use std::num::NonZeroU16;
use std::sync::{LazyLock, Mutex, MutexGuard};
use tauri::Emitter;
use tokio::sync::Notify;

const RETRY_INTERVAL: Duration = Duration::from_secs(20);
static CHANGED: Notify = Notify::const_new();
static TUNNELS: LazyLock<Mutex<Tunnels>> = LazyLock::new(Mutex::default);

#[derive(Default)]
struct Tunnels {
    generation: u64,
    by_server: HashMap<String, Tunnel>,
    /// Last verified remote loopback port per target, preserved across transient
    /// tunnel drops and brief API Service restarts so reconnects can reclaim it.
    remembered_ports: HashMap<String, RememberedPort>,
}

struct Tunnel {
    server: SshServer,
    local_port: u16,
    forward: process::ReverseForward,
    applied: Option<SshApiService>,
    automatic: bool,
}

struct RememberedPort {
    server: SshServer,
    remote_port: NonZeroU16,
    // Only a successful manual sync keeps an unselected target active in this session.
    manual: bool,
}

fn tunnels() -> MutexGuard<'static, Tunnels> {
    TUNNELS.lock().unwrap_or_else(|error| error.into_inner())
}

fn close_tunnels_locked(tunnels: &mut Tunnels) {
    tunnels.generation += 1;
    tunnels.by_server.clear();
}

pub(crate) fn close_api_service_tunnels() {
    close_tunnels_locked(&mut tunnels());
}

pub(crate) fn api_service_activated() {
    CHANGED.notify_one();
}

pub(crate) fn default_binding_saved(binding: Option<&str>) {
    if !binding.is_some_and(codex_instance::is_api_service_bind_account_id) {
        let mut tunnels = tunnels();
        close_tunnels_locked(&mut tunnels);
        tunnels.remembered_ports.clear();
    }
    CHANGED.notify_one();
}

pub(super) fn is_bound() -> bool {
    !crate::modules::app_lifecycle::is_shutdown_started()
        && codex_instance::load_default_settings().is_ok_and(|settings| {
            settings
                .bind_account_id
                .as_deref()
                .is_some_and(codex_instance::is_api_service_bind_account_id)
        })
}

fn is_selected(server: &SshServer, selected_ids: &[String]) -> bool {
    server.sync_on_codex_switch && selected_ids.contains(&server.id)
}

fn remember_verified_port(tunnels: &mut Tunnels, server: &SshServer, port: u16, automatic: bool) {
    if let Some(remote_port) = NonZeroU16::new(port) {
        tunnels.remembered_ports.insert(
            server.id.clone(),
            RememberedPort {
                server: server.clone(),
                remote_port,
                manual: !automatic,
            },
        );
    }
}

fn retry_manual_sync(tunnels: &Tunnels, server: &SshServer) -> bool {
    tunnels
        .remembered_ports
        .get(&server.id)
        .is_some_and(|saved| saved.manual && same_target(&saved.server, server))
}

fn retain_for_server_list(tunnels: &mut Tunnels, list: &SshServerList) {
    tunnels.by_server.retain(|id, tunnel| {
        list.servers
            .iter()
            .find(|server| &server.id == id)
            .is_some_and(|server| {
                same_target(&tunnel.server, server)
                    && (!tunnel.automatic || is_selected(server, &list.selected_server_ids))
            })
    });
    tunnels.remembered_ports.retain(|id, remembered| {
        list.servers
            .iter()
            .find(|server| &server.id == id)
            .is_some_and(|server| same_target(&remembered.server, server))
    });
}

pub(super) fn server_list_changed(list: &SshServerList) {
    retain_for_server_list(&mut tunnels(), list);
    CHANGED.notify_one();
}

fn is_api_service_sync_status(status: &SshCodexSyncStatus) -> bool {
    codex_instance::is_api_service_bind_account_id(&status.account_id)
        || codex_local_access::is_local_access_runtime_account_id(&status.account_id)
}

fn persisted_api_service_port(server: &SshServer) -> Option<NonZeroU16> {
    server
        .last_sync
        .as_ref()
        .filter(|status| is_api_service_sync_status(status))
        .and_then(|status| status.remote_api_port)
        .and_then(NonZeroU16::new)
}

pub(super) fn persisted_api_service_port_u16(server: &SshServer) -> Option<u16> {
    persisted_api_service_port(server).map(NonZeroU16::get)
}

fn take_live_or_preferred_port(
    tunnels: &mut Tunnels,
    server: &SshServer,
    local_port: u16,
) -> Result<u16, Option<NonZeroU16>> {
    if let Some(tunnel) = tunnels.by_server.get_mut(&server.id) {
        if same_target(server, &tunnel.server)
            && tunnel.local_port == local_port
            && tunnel.forward.is_running()
        {
            return Ok(tunnel.forward.remote_port());
        }
        // Release the old SSH child before rebinding. The verified port and
        // manual retry intent must outlive even a failed replacement attempt.
        tunnels.by_server.remove(&server.id);
    }
    if let Some(remembered) = tunnels.remembered_ports.get(&server.id) {
        if same_target(server, &remembered.server) {
            return Err(Some(remembered.remote_port));
        }
        tunnels.remembered_ports.remove(&server.id);
    }
    Err(persisted_api_service_port(server))
}

fn tunnel_failure_status(server: &SshServer, error: String) -> SshCodexSyncStatus {
    let remote_api_port = persisted_api_service_port_u16(server);
    // No upload or restart was attempted. Keep the last confirmed receipt
    // separate from the outcome of this attempt, which is still a failure.
    let daemon_receipt = remote_api_port
        .filter(|_| error.starts_with("ssh_tunnel_failed:"))
        .and_then(|port| refresh::previous_daemon_receipt(server, Some(port)));
    SshCodexSyncStatus {
        daemon_receipt,
        remote_api_port,
        account_id: codex_instance::CODEX_API_SERVICE_BIND_ACCOUNT_ID.into(),
        account_email: "Codex API Service".into(),
        token_generation: 0,
        bundle_hash: String::new(),
        synced_at: now_timestamp(),
        verified: false,
        error: Some(error),
    }
}

fn reverse_forward_command(
    server: &SshServer,
    local_port: u16,
    requested_remote_port: Option<NonZeroU16>,
) -> Command {
    let remote_port = requested_remote_port.map_or(0, NonZeroU16::get);
    let log_level = if requested_remote_port.is_some() {
        "LogLevel=DEBUG1"
    } else {
        "LogLevel=INFO"
    };
    let forwarding = format!("127.0.0.1:{remote_port}:127.0.0.1:{local_port}");
    let mut command = ssh_command(
        server,
        TEST_COMMAND_TIMEOUT_SECS,
        &[
            "-o",
            "IgnoreUnknown=ForkAfterAuthentication,SessionType,StdinNull",
            "-T",
            "-o",
            "ExitOnForwardFailure=yes",
            "-o",
            log_level,
            "-o",
            "ControlMaster=no",
            "-o",
            "ControlPath=none",
            "-o",
            "ForkAfterAuthentication=no",
            "-o",
            "RemoteCommand=none",
            "-o",
            "SessionType=default",
            "-o",
            "StdinNull=no",
            "-o",
            "ForwardAgent=no",
            "-o",
            "PermitLocalCommand=no",
            "-o",
            "ClearAllForwardings=no",
            "-R",
            &forwarding,
        ],
    );
    command.args(["exec", "cat", ">/dev/null"]);
    command
}

fn format_tunnel_error(error: String) -> String {
    if error.starts_with("ssh_sync_superseded:") {
        error
    } else {
        format!("ssh_tunnel_failed: {}", sanitize_error(error))
    }
}

async fn establish_reverse_forward_with<F, Fut>(
    server_id: &str,
    preferred_port: Option<NonZeroU16>,
    mut attempt: F,
) -> Result<process::ReverseForward, String>
where
    F: FnMut(Option<NonZeroU16>) -> Fut,
    Fut: Future<Output = Result<process::ReverseForward, process::ReverseForwardError>>,
{
    if let Some(preferred) = preferred_port {
        match attempt(Some(preferred)).await {
            Ok(forward) => {
                logger::log_info(&format!(
                    "[Codex SSH] API 服务反向隧道已复用远端端口: server_id={}, remote_port={}",
                    server_id,
                    forward.remote_port(),
                ));
                return Ok(forward);
            }
            Err(process::ReverseForwardError::RemotePortRejected(reason)) => {
                logger::log_warn(&format!(
                    "[Codex SSH] API 服务反向隧道复用远端端口 {} 失败，回退动态端口: server_id={}, reason={}",
                    preferred,
                    server_id,
                    sanitize_error(&reason),
                ));
            }
            Err(process::ReverseForwardError::Other(error)) => {
                return Err(format_tunnel_error(error));
            }
        }
    }
    let forward = attempt(None)
        .await
        .map_err(|error| format_tunnel_error(error.into_message()))?;
    if let Some(previous) = preferred_port {
        logger::log_info(&format!(
            "[Codex SSH] API 服务反向隧道远端端口已变更: server_id={}, previous_port={}, remote_port={}",
            server_id,
            previous,
            forward.remote_port(),
        ));
    }
    Ok(forward)
}

#[derive(Clone)]
pub(super) struct SyncRoute {
    service: SshApiService,
    automatic: bool,
    generation: u64,
    remote_port: Option<u16>,
}

impl SyncRoute {
    pub(super) fn remote_port(&self) -> Option<u16> {
        self.remote_port
    }

    pub(super) async fn verify(&self, server: &SshServer) -> Result<(), String> {
        let store = load_store()?;
        let still_selected = store.servers.iter().any(|candidate| {
            same_target(server, candidate)
                && (!self.automatic || is_selected(candidate, &store.selected_server_ids))
        });
        if still_selected
            && is_bound()
            && codex_local_access::running_api_service_for_ssh()
                .await
                .as_ref()
                == Some(&self.service)
            && tunnels().generation == self.generation
        {
            return Ok(());
        }
        Err("ssh_sync_superseded: API Service or SSH target changed".into())
    }

    async fn connect(&self, server: &SshServer) -> Result<u16, String> {
        self.verify(server).await?;
        validate_server(server)?;
        let preferred_port =
            match take_live_or_preferred_port(&mut tunnels(), server, self.service.port) {
                Ok(port) => return Ok(port),
                Err(preferred) => preferred,
            };
        let forward =
            establish_reverse_forward_with(&server.id, preferred_port, |requested_port| {
                async move {
                    // Re-check before a second connection, after a rejected fixed port.
                    if preferred_port.is_some() && requested_port.is_none() {
                        self.verify(server)
                            .await
                            .map_err(process::ReverseForwardError::Other)?;
                    }
                    let command =
                        reverse_forward_command(server, self.service.port, requested_port);
                    process::reverse_forward(
                        command,
                        self.service.port,
                        requested_port,
                        Duration::from_secs(TEST_COMMAND_TIMEOUT_SECS),
                    )
                    .await
                }
            })
            .await?;
        self.verify(server).await?;
        let port = forward.remote_port();
        let mut tunnels = tunnels();
        if tunnels.generation != self.generation {
            return Err("ssh_sync_superseded: API Service stopped".into());
        }
        tunnels.by_server.insert(
            server.id.clone(),
            Tunnel {
                server: server.clone(),
                local_port: self.service.port,
                forward,
                applied: None,
                automatic: self.automatic,
            },
        );
        Ok(port)
    }

    pub(super) async fn verify_forward(&self, server: &SshServer) -> Result<(), String> {
        self.verify(server).await?;
        live_port(server, self.service.port)
            .filter(|port| Some(*port) == self.remote_port)
            .map(|_| ())
            .ok_or_else(|| "ssh_tunnel_failed: reverse forwarding disconnected".into())
    }
}

fn live_port(server: &SshServer, local_port: u16) -> Option<u16> {
    let mut tunnels = tunnels();
    let tunnel = tunnels.by_server.get_mut(&server.id)?;
    (same_target(server, &tunnel.server)
        && tunnel.local_port == local_port
        && tunnel.forward.is_running())
    .then(|| tunnel.forward.remote_port())
}

pub(super) async fn sync_server(
    server: SshServer,
    service: &SshApiService,
    automatic: bool,
    restart_for: Option<&str>,
) -> SshCodexSyncResult {
    let generation = tunnels().generation;
    let mut route = SyncRoute {
        service: service.clone(),
        automatic,
        generation,
        remote_port: None,
    };
    let port = match route.connect(&server).await {
        Ok(port) => {
            route.remote_port = Some(port);
            port
        }
        Err(error) => {
            let status = tunnel_failure_status(&server, error);
            return if route.verify(&server).await.is_ok() {
                publish_sync_status(&server, status)
            } else {
                result_from_status(&server, status)
            };
        }
    };
    let account = service.remote_account(port);
    let result = sync_account_to_server(
        server.clone(),
        &account,
        automatic,
        Some(&route),
        restart_for,
    )
    .await;
    if result
        .error
        .as_deref()
        .is_some_and(|e| e.starts_with("ssh_sync_superseded:"))
    {
        return result;
    }
    let mut tunnels = tunnels();
    if let Some(tunnel) = tunnels.by_server.get_mut(&server.id) {
        if result.verified {
            // The projection has been verified. Deferred refreshes own their
            // own retry; never replay an uncertain restart on every heartbeat.
            tunnel.applied = Some(service.clone());
            tunnel.automatic = automatic;
            let remote_port = tunnel.forward.remote_port();
            remember_verified_port(&mut tunnels, &server, remote_port, automatic);
        } else if tunnel.applied.is_none() {
            tunnels.by_server.remove(&server.id);
        }
    }
    result
}

fn publish_result(result: SshCodexSyncResult) {
    if let Some(error) = &result.error {
        if error.starts_with("ssh_sync_superseded:") {
            return;
        }
        logger::log_warn(&format!(
            "[Codex SSH] API 服务同步失败: server_id={}, error={}",
            result.server_id, error,
        ));
    }
    if let Some(app) = crate::get_app_handle() {
        let _ = app.emit("codex:ssh-sync-result", &result);
    }
}

async fn reconcile() -> bool {
    if !is_bound() {
        let mut state = tunnels();
        close_tunnels_locked(&mut state);
        state.remembered_ports.clear();
        return false;
    }
    let Some(service) = codex_local_access::running_api_service_for_ssh().await else {
        close_api_service_tunnels();
        return true;
    };
    let Ok(store) = load_store() else { return true };
    use futures_util::{stream, StreamExt};
    stream::iter(store.servers)
        .for_each_concurrent(batch::PARALLEL_HOSTS, |server| {
            let service = &service;
            let selected_ids = &store.selected_server_ids;
            async move {
                let automatic = is_selected(&server, selected_ids);
                if !automatic && !retry_manual_sync(&tunnels(), &server) {
                    return;
                }
                let _guard = batch::lock(&server).await;
                let synced = tunnels()
                    .by_server
                    .get_mut(&server.id)
                    .is_some_and(|tunnel| {
                        same_target(&server, &tunnel.server)
                            && tunnel.applied.as_ref() == Some(service)
                            && tunnel.forward.is_running()
                    });
                if synced {
                    return;
                }
                let Ok(latest) = load_store() else { return };
                let Some(server) = latest.servers.into_iter().find(|s| same_target(s, &server))
                else {
                    return;
                };
                publish_result(sync_server(server, service, automatic, None).await);
            }
        })
        .await;
    true
}

pub(crate) async fn run_api_service_sync() {
    while !crate::modules::app_lifecycle::is_shutdown_started() {
        if reconcile().await {
            tokio::select! {
                _ = CHANGED.notified() => {}
                _ = tokio::time::sleep(RETRY_INTERVAL) => {}
            }
        } else {
            CHANGED.notified().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::cell::RefCell;

    fn sample_server(id: &str, host: &str, last_sync: Option<SshCodexSyncStatus>) -> SshServer {
        SshServer {
            id: id.into(),
            name: "dev-box".into(),
            host: host.into(),
            port: 22,
            username: "dev".into(),
            codex_home: "~/.codex".into(),
            auth: SshAuthConfig::Agent,
            sync_on_codex_switch: true,
            builtin_openai_relay: false,
            created_at: 1,
            updated_at: 1,
            last_sync,
        }
    }

    fn sample_sync_status(account_id: &str, remote_api_port: Option<u16>) -> SshCodexSyncStatus {
        SshCodexSyncStatus {
            daemon_receipt: None,
            remote_api_port,
            account_id: account_id.into(),
            account_email: "Codex API Service".into(),
            token_generation: 0,
            bundle_hash: "hash".into(),
            synced_at: 1,
            verified: true,
            error: None,
        }
    }

    #[test]
    fn reverse_forward_command_switches_loglevel_and_remote_port() {
        let server = sample_server("srv-1", "10.0.0.2", None);

        let dynamic = reverse_forward_command(&server, 1456, None);
        let dynamic_args: Vec<String> = dynamic
            .as_std()
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(dynamic_args.contains(&"LogLevel=INFO".to_string()));
        assert!(dynamic_args.contains(&"127.0.0.1:0:127.0.0.1:1456".to_string()));

        let preferred = NonZeroU16::new(38669).unwrap();
        let fixed = reverse_forward_command(&server, 1456, Some(preferred));
        let fixed_args: Vec<String> = fixed
            .as_std()
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(fixed_args.contains(&"LogLevel=DEBUG1".to_string()));
        assert!(fixed_args.contains(&"127.0.0.1:38669:127.0.0.1:1456".to_string()));
    }

    #[test]
    fn persisted_port_and_remembered_port_respect_target_and_account_type() {
        let runtime_id = "codex_local_access_runtime";
        let api_server = sample_server(
            "srv-1",
            "10.0.0.2",
            Some(sample_sync_status(runtime_id, Some(38669))),
        );
        let failed_api_server = sample_server(
            "srv-1",
            "10.0.0.2",
            Some(sample_sync_status(
                codex_instance::CODEX_API_SERVICE_BIND_ACCOUNT_ID,
                Some(41288),
            )),
        );
        let oauth_server = sample_server(
            "srv-1",
            "10.0.0.2",
            Some(sample_sync_status("oauth-account", Some(38669))),
        );
        let zero_port_server = sample_server(
            "srv-1",
            "10.0.0.2",
            Some(sample_sync_status(runtime_id, Some(0))),
        );

        assert_eq!(persisted_api_service_port_u16(&api_server), Some(38669));
        assert_eq!(
            persisted_api_service_port_u16(&failed_api_server),
            Some(41288)
        );
        assert_eq!(persisted_api_service_port_u16(&oauth_server), None);
        assert_eq!(persisted_api_service_port_u16(&zero_port_server), None);

        // Cold start recovers the persisted port; in-memory remembered port takes precedence
        // for the same target and is cleared if the target host changes.
        let mut state = Tunnels::default();
        assert_eq!(
            take_live_or_preferred_port(&mut state, &api_server, 1456),
            Err(NonZeroU16::new(38669))
        );
        remember_verified_port(&mut state, &api_server, 41288, true);
        assert!(!retry_manual_sync(&state, &api_server));
        assert_eq!(
            take_live_or_preferred_port(&mut state, &api_server, 1456),
            Err(NonZeroU16::new(41288))
        );

        let edited_server = sample_server("srv-1", "10.0.0.99", None);
        retain_for_server_list(
            &mut state,
            &SshServerList {
                selected_server_ids: vec![edited_server.id.clone()],
                servers: vec![edited_server.clone()],
            },
        );
        assert!(state.remembered_ports.is_empty());
        assert_eq!(
            take_live_or_preferred_port(&mut state, &edited_server, 1456),
            Err(None)
        );
    }

    #[test]
    fn manual_retry_survives_failed_reconnect_but_not_retargeting_or_removal() {
        let mut server = sample_server("srv", "host", None);
        server.sync_on_codex_switch = false;
        let mut state = Tunnels::default();
        assert!(!retry_manual_sync(&state, &server));
        remember_verified_port(&mut state, &server, 38669, false);
        close_tunnels_locked(&mut state);
        // A failed attempt never installs a replacement in by_server.
        for _ in 0..2 {
            assert!(retry_manual_sync(&state, &server));
            assert_eq!(
                take_live_or_preferred_port(&mut state, &server, 1456),
                Err(NonZeroU16::new(38669))
            );
        }
        let edited = sample_server("srv", "other", None);
        assert!(!retry_manual_sync(&state, &edited));
        retain_for_server_list(
            &mut state,
            &SshServerList {
                selected_server_ids: vec![],
                servers: vec![],
            },
        );
        assert!(!retry_manual_sync(&state, &server));
    }

    #[test]
    fn tunnel_failures_preserve_confirmation_only_for_the_same_api_port() {
        let port = Some(38669);
        let mut confirmed = sample_sync_status("codex_local_access_runtime", port);
        confirmed.daemon_receipt = Some("confirmed".into());
        let mut server = sample_server("srv", "host", Some(confirmed.clone()));
        for _ in 0..2 {
            let failed = tunnel_failure_status(&server, "ssh_tunnel_failed: offline".into());
            assert!(!failed.verified);
            assert!(failed.error.is_some());
            assert_eq!(failed.remote_api_port, port);
            let json = serde_json::to_string(&failed).unwrap();
            server.last_sync = Some(serde_json::from_str(&json).unwrap());
            assert_eq!(
                refresh::previous_daemon_receipt(&server, port).as_deref(),
                Some("confirmed")
            );
            assert_eq!(refresh::previous_daemon_receipt(&server, Some(41288)), None);
            assert_eq!(refresh::previous_daemon_receipt(&server, None), None);
        }

        for (account_id, invalid_port) in [
            ("oauth-account", port),
            ("codex_local_access_runtime", Some(0)),
        ] {
            server.last_sync = Some(SshCodexSyncStatus {
                account_id: account_id.into(),
                remote_api_port: invalid_port,
                ..confirmed.clone()
            });
            assert!(refresh::previous_daemon_receipt(&server, invalid_port).is_none());
        }

        // A busy daemon, an uncertain upload or a non-API account cannot seed a retry.
        for (verified, error, account) in [
            (
                true,
                "ssh_connection_refresh_failed: ssh_daemon_busy",
                "codex_local_access_runtime",
            ),
            (
                false,
                "ssh_remote_verify_failed",
                "codex_local_access_runtime",
            ),
            (false, "ssh_tunnel_failed: offline", "oauth-account"),
        ] {
            server.last_sync = Some(SshCodexSyncStatus {
                verified,
                error: Some(error.into()),
                account_id: account.into(),
                ..confirmed.clone()
            });
            let failed = tunnel_failure_status(&server, "ssh_tunnel_failed: offline".into());
            assert!(failed.daemon_receipt.is_none());
        }
    }

    #[test]
    fn sync_status_remote_api_port_is_backward_compatible_in_json() {
        let legacy = r#"{
            "account_id": "codex_local_access_runtime",
            "account_email": "Codex API Service",
            "token_generation": 0,
            "bundle_hash": "abc",
            "synced_at": 123,
            "verified": true,
            "error": null
        }"#;
        let parsed: SshCodexSyncStatus = serde_json::from_str(legacy).unwrap();
        assert_eq!(parsed.remote_api_port, None);
        let encoded = serde_json::to_string(&parsed).unwrap();
        assert!(!encoded.contains("remote_api_port"));

        let with_port = sample_sync_status("codex_local_access_runtime", Some(38669));
        let roundtrip: SshCodexSyncStatus =
            serde_json::from_str(&serde_json::to_string(&with_port).unwrap()).unwrap();
        assert_eq!(roundtrip.remote_api_port, Some(38669));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn establish_reverse_forward_reuses_port_falls_back_on_rejection_and_skips_retry_on_auth_error(
    ) {
        let preferred = NonZeroU16::new(41288).unwrap();

        // 1. Fixed port reuse succeeds on the first attempt without requesting dynamic :0.
        let calls = RefCell::new(Vec::new());
        let forward = establish_reverse_forward_with("srv-1", Some(preferred), |requested| {
            calls.borrow_mut().push(requested.map(NonZeroU16::get));
            async move {
                let mut cmd = Command::new("sh");
                cmd.args([
                    "-c",
                    "printf 'debug1: remote forward success for: listen 127.0.0.1:41288, connect 127.0.0.1:1456\\n' >&2; exec cat >/dev/null",
                ]);
                process::reverse_forward(cmd, 1456, requested, Duration::from_secs(5)).await
            }
        })
        .await
        .expect("preferred port reuse should succeed");
        assert_eq!(forward.remote_port(), 41288);
        assert_eq!(*calls.borrow(), vec![Some(41288)]);
        drop(forward);

        // 2. Fixed port rejected by sshd -> automatically falls back to dynamic :0.
        let calls = RefCell::new(Vec::new());
        let forward = establish_reverse_forward_with("srv-1", Some(preferred), |requested| {
            calls.borrow_mut().push(requested.map(NonZeroU16::get));
            async move {
                let mut cmd = Command::new("sh");
                if requested.is_some() {
                    cmd.args([
                        "-c",
                        "printf 'debug1: remote forward failure for: listen 127.0.0.1:41288, connect 127.0.0.1:1456\\nError: remote port forwarding failed for listen port 41288\\n' >&2; exit 255",
                    ]);
                } else {
                    cmd.args([
                        "-c",
                        "printf 'Allocated port 43522 for remote forward to 127.0.0.1:1456\\n' >&2; exec cat >/dev/null",
                    ]);
                }
                process::reverse_forward(cmd, 1456, requested, Duration::from_secs(5)).await
            }
        })
        .await
        .expect("fallback to dynamic port should succeed");
        assert_eq!(forward.remote_port(), 43522);
        assert_eq!(*calls.borrow(), vec![Some(41288), None]);
        drop(forward);

        // 3. Auth/network failure does NOT waste a second SSH connection on dynamic :0.
        let calls = RefCell::new(Vec::new());
        let err = match establish_reverse_forward_with("srv-1", Some(preferred), |requested| {
            calls.borrow_mut().push(requested.map(NonZeroU16::get));
            async move {
                let mut cmd = Command::new("sh");
                cmd.args([
                    "-c",
                    "printf 'Permission denied (publickey).\\n' >&2; exit 255",
                ]);
                process::reverse_forward(cmd, 1456, requested, Duration::from_secs(5)).await
            }
        })
        .await
        {
            Ok(_) => panic!("auth error should fail"),
            Err(err) => err,
        };
        assert_eq!(err, "ssh_tunnel_failed: Permission denied (publickey).");
        assert_eq!(*calls.borrow(), vec![Some(41288)]);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn exited_or_stale_local_port_tunnel_drops_and_preserves_only_verified_remote_port() {
        let server = sample_server("srv-1", "10.0.0.2", None);
        let mut state = Tunnels::default();

        // Spawn a live mock tunnel on local_port=1456, remote_port=38669.
        let mut live_cmd = Command::new("sh");
        live_cmd.args([
            "-c",
            "printf 'Allocated port 38669 for remote forward to 127.0.0.1:1456\\n' >&2; exec cat >/dev/null",
        ]);
        let forward = process::reverse_forward(live_cmd, 1456, None, Duration::from_secs(5))
            .await
            .unwrap();
        state.by_server.insert(
            server.id.clone(),
            Tunnel {
                server: server.clone(),
                local_port: 1456,
                forward,
                applied: None,
                automatic: true,
            },
        );

        // Still running on the same local_port -> reuse live tunnel directly.
        assert_eq!(
            take_live_or_preferred_port(&mut state, &server, 1456),
            Ok(38669)
        );

        // If local_port changes while the tunnel was never verified (applied == None),
        // evict the stale tunnel without pinning its unverified remote port.
        assert_eq!(
            take_live_or_preferred_port(&mut state, &server, 1457),
            Err(None)
        );
        assert!(!state.by_server.contains_key(&server.id));
        assert!(!state.remembered_ports.contains_key(&server.id));

        // After a verified port is remembered, an unverified fallback tunnel drop
        // must preserve the previously verified port rather than overwriting it.
        remember_verified_port(&mut state, &server, 38669, true);
        let mut exited_cmd = Command::new("sh");
        exited_cmd.args([
            "-c",
            "printf 'Allocated port 43522 for remote forward to 127.0.0.1:1456\\n' >&2; exit 0",
        ]);
        let mut exited = process::reverse_forward(exited_cmd, 1456, None, Duration::from_secs(5))
            .await
            .unwrap();
        // Wait briefly for the mock child to exit so is_running() turns false.
        for _ in 0..50 {
            if !exited.is_running() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(!exited.is_running());
        state.by_server.insert(
            server.id.clone(),
            Tunnel {
                server: server.clone(),
                local_port: 1456,
                forward: exited,
                applied: None,
                automatic: true,
            },
        );
        assert_eq!(
            take_live_or_preferred_port(&mut state, &server, 1456),
            Err(NonZeroU16::new(38669))
        );
        assert!(!state.by_server.contains_key(&server.id));
    }
}
