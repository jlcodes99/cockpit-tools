//! Keep the current SSH forward and, during a busy handover, the daemon's old port.
use super::*;
use crate::modules::codex_local_access::SshApiService;
use std::collections::HashMap;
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
    // A failed replacement or a local service restart drops the SSH child.
    // Only verified targets can keep their port and manual sync intent.
    verified: HashMap<String, VerifiedPort>,
}

struct VerifiedPort {
    server: SshServer,
    port: u16,
    manual: bool,
}

impl Tunnels {
    fn preferred_port(&self, server: &SshServer) -> Option<u16> {
        self.verified.get(&server.id)
            .filter(|entry| same_target(&entry.server, server))
            .map(|entry| entry.port)
            .or_else(|| persisted_api_service_port_u16(server))
    }

    fn retry_manual(&self, server: &SshServer) -> bool {
        self.verified.get(&server.id)
            .is_some_and(|entry| entry.manual && same_target(&entry.server, server))
    }

    fn close(&mut self, unbound: bool) {
        self.generation += 1;
        self.by_server.clear();
        if unbound {
            self.verified.clear();
        }
    }

    fn retain_targets(&mut self, list: &SshServerList) {
        self.verified.retain(|_, entry| {
            list.servers.iter().any(|server| same_target(&entry.server, server))
        });
        self.by_server.retain(|_, tunnel| {
            list.servers.iter().any(|server| {
                same_target(&tunnel.server, server)
                    && (!tunnel.automatic || is_selected(server, &list.selected_server_ids))
            })
        });
    }
}

pub(super) fn persisted_api_service_port_u16(server: &SshServer) -> Option<u16> {
    let status = server.last_sync.as_ref()?;
    if !codex_instance::is_api_service_bind_account_id(&status.account_id)
        && !codex_local_access::is_local_access_runtime_account_id(&status.account_id)
    {
        return None;
    }
    status.remote_api_port.filter(|port| *port != 0)
}

fn tunnel_failure_status(server: &SshServer, error: String) -> SshCodexSyncStatus {
    // Nothing was uploaded. The receipt can still be compared to the daemon
    // on the same port, but this attempt must remain visibly unsuccessful.
    let remote_api_port = persisted_api_service_port_u16(server);
    SshCodexSyncStatus {
        daemon_receipt: remote_api_port.and_then(|port| refresh::previous_daemon_receipt(server, Some(port))),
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

struct Tunnel {
    server: SshServer,
    local_port: u16,
    forward: process::ReverseForward,
    draining: Option<DrainingPort>,
    applied: Option<SshApiService>,
    automatic: bool,
}

// A verified config can already point at the new port while the same remote
// daemon still owns a turn using the old one. Keep at most that one listener.
struct DrainingPort {
    port: u16,
    forward: Option<process::ReverseForward>,
}

impl DrainingPort {
    fn for_reconnect(existing: Option<Self>, previous: u16, current: u16) -> Option<Self> {
        // A second reconnect must not replace the port still in use by the
        // daemon with an intermediate port it never loaded.
        let port = existing.unwrap_or(Self { port: previous, forward: None });
        (port.port != current).then_some(port)
    }

    fn pending(&mut self) -> Option<u16> {
        if self.forward.as_mut().is_some_and(process::ReverseForward::is_running) {
            return None;
        }
        Some(self.port)
    }
}

fn tunnels() -> MutexGuard<'static, Tunnels> {
    TUNNELS.lock().unwrap_or_else(|error| error.into_inner())
}

pub(crate) fn close_api_service_tunnels() {
    tunnels().close(false);
}

pub(crate) fn api_service_activated() {
    CHANGED.notify_one();
}

pub(crate) fn default_binding_saved(binding: Option<&str>) {
    if !binding.is_some_and(codex_instance::is_api_service_bind_account_id) {
        tunnels().close(true);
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

pub(super) fn server_list_changed(list: &SshServerList) {
    tunnels().retain_targets(list);
    CHANGED.notify_one();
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

    fn forward_command(&self, server: &SshServer, remote_port: u16) -> Command {
        let forwarding = format!("127.0.0.1:{remote_port}:127.0.0.1:{}", self.service.port);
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
                if remote_port == 0 { "LogLevel=INFO" } else { "LogLevel=DEBUG1" },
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

    async fn connect(&self, server: &SshServer) -> Result<u16, String> {
        self.verify(server).await?;
        validate_server(server)?;
        if let Some(port) = live_port(server, self.service.port) {
            return Ok(port);
        }
        // A running remote turn keeps using the port it read at startup.
        // Reclaim only this profile's disconnected forward, never another target's port.
        let previous = tunnels().preferred_port(server);
        let forward = process::reverse_forward(
            |port| self.forward_command(server, port),
            self.service.port,
            previous,
            Duration::from_secs(TEST_COMMAND_TIMEOUT_SECS),
            || self.verify(server),
        )
        .await
        .map_err(|error| {
            if error.starts_with("ssh_sync_superseded:") { error }
            else { format!("ssh_tunnel_failed: {}", sanitize_error(error)) }
        })?;
        self.verify(server).await?;
        let port = forward.remote_port();
        if let Some(old) = previous.filter(|old| *old != port) {
            logger::log_warn(&format!(
                "[Codex SSH] 原反向端口不可用，已重新分配: server_id={}, {old} -> {port}", server.id
            ));
        }
        let mut tunnels = tunnels();
        if tunnels.generation != self.generation {
            return Err("ssh_sync_superseded: API Service stopped".into());
        }
        let draining = tunnels.by_server.get_mut(&server.id)
            .filter(|old| same_target(&old.server, server) && old.applied.as_ref() == Some(&self.service))
            .and_then(|old| DrainingPort::for_reconnect(old.draining.take(), previous?, port));
        tunnels.by_server.insert(
            server.id.clone(),
            Tunnel {
                server: server.clone(),
                local_port: self.service.port,
                forward,
                draining,
                applied: None,
                automatic: self.automatic,
            },
        );
        Ok(port)
    }

    pub(super) async fn verify_forward(&self, server: &SshServer) -> Result<(), String> {
        self.verify(server).await?;
        live_port(server, self.service.port)
            .filter(|port| self.remote_port == Some(*port))
            .map(|_| ())
            .ok_or_else(|| "ssh_tunnel_failed: reverse forwarding disconnected".into())
    }

    // Called exclusively by the existing bounded busy-daemon worker under
    // the per-target lock. No polling loop, re-upload or forced restart.
    pub(super) async fn restore_draining_port(&self, server: &SshServer) -> Result<(), String> {
        let Some(port) = tunnels().by_server.get_mut(&server.id)
            .filter(|t| same_target(&t.server, server) && t.applied.as_ref() == Some(&self.service)
                && self.remote_port == Some(t.forward.remote_port()))
            .and_then(|t| t.draining.as_mut()?.pending())
        else { return Ok(()) };
        self.verify_forward(server).await?;
        let Some(forward) = process::restore_fixed_forward(
            self.forward_command(server, port),
            self.service.port,
            port,
            Duration::from_secs(TEST_COMMAND_TIMEOUT_SECS),
        ).await? else {
            logger::log_info(&format!("[Codex SSH] 远端仍忙，原端口尚未释放: server_id={}, port={port}", server.id));
            return Ok(());
        };
        self.verify_forward(server).await?;
        {
            let mut tunnels = tunnels();
            if tunnels.generation != self.generation { return Ok(()); }
            let Some(previous) = tunnels.by_server.get_mut(&server.id)
                .filter(|t| same_target(&t.server, server) && t.applied.as_ref() == Some(&self.service)
                    && self.remote_port == Some(t.forward.remote_port()))
                .and_then(|t| t.draining.as_mut()).filter(|old| old.port == port)
            else { return Ok(()) };
            previous.forward = Some(forward);
        }
        logger::log_info(&format!("[Codex SSH] 已恢复旧会话转发，等待远端空闲后切换: server_id={}, port={port}", server.id));
        Ok(())
    }

    pub(super) fn finish_handover(&self, server: &SshServer) {
        let mut tunnels = tunnels();
        if tunnels.generation == self.generation {
            if let Some(tunnel) = tunnels.by_server.get_mut(&server.id).filter(|t|
                same_target(&t.server, server) && self.remote_port == Some(t.forward.remote_port())
            ) {
                tunnel.draining = None;
            }
        }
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
        Ok(port) => port,
        Err(error) => {
            let status = tunnel_failure_status(&server, error);
            return if route.verify(&server).await.is_ok() {
                publish_sync_status(&server, status)
            } else {
                result_from_status(&server, status)
            };
        }
    };
    route.remote_port = Some(port);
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
    if tunnels.generation != generation { return result; }
    if let Some(tunnel) = tunnels.by_server.get_mut(&server.id)
        .filter(|t| same_target(&t.server, &server) && t.forward.remote_port() == port)
    {
        if result.verified {
            // The projection has been verified. Deferred refreshes own their
            // own retry; never replay an uncertain restart on every heartbeat.
            if result.error.is_none() || tunnel.applied.as_ref().is_some_and(|previous| previous != service) {
                tunnel.draining = None;
            }
            tunnel.applied = Some(service.clone());
            tunnel.automatic = automatic;
            tunnels.verified.insert(server.id.clone(), VerifiedPort { server, port, manual: !automatic });
        } else if tunnel.applied.is_none() {
            tunnels.by_server.remove(&server.id);
        }
    }
    result
}

#[test]
fn busy_reconnect_keeps_the_daemons_port_until_the_primary_reclaims_it() {
    assert!(DrainingPort::for_reconnect(None, 41001, 41001).is_none());
    let mut old = DrainingPort::for_reconnect(None, 41001, 41002).unwrap();
    assert_eq!(old.pending(), Some(41001));
    let mut old = DrainingPort::for_reconnect(Some(old), 41002, 41003).unwrap();
    assert_eq!(old.pending(), Some(41001));
    assert!(DrainingPort::for_reconnect(Some(old), 41003, 41001).is_none());
}

#[cfg(test)]
mod reconnect_tests {
    use super::*;

    fn verified_host() -> SshServer {
        serde_json::from_value(serde_json::json!({
            "id":"a", "name":"test", "host":"first.invalid", "port":22, "username":"tester",
            "codex_home":"~/.codex", "auth":{"kind":"agent"}, "sync_on_codex_switch":false,
            "created_at":1, "updated_at":1,
            "last_sync":{
                "account_id":"codex_local_access_runtime", "account_email":"service",
                "token_generation":0, "bundle_hash":"verified", "synced_at":1, "verified":true,
                "remote_api_port":41122, "daemon_receipt":"confirmed"
            }
        })).unwrap()
    }

    #[test]
    fn cold_start_reclaims_only_the_verified_api_target() {
        let state = Tunnels::default();
        let server = verified_host();
        assert_eq!(state.preferred_port(&server), Some(41122));
        assert!(!state.retry_manual(&server));
        let mut old = serde_json::to_value(&server).unwrap();
        old["last_sync"].as_object_mut().unwrap().remove("remote_api_port");
        let old: SshServer = serde_json::from_value(old).unwrap();
        assert_eq!(state.preferred_port(&old), None);
        let mut edited = server.clone();
        edited.host = "second.invalid".into();
        assert_eq!(state.preferred_port(&normalize_server(edited, Some(&server)).unwrap()), None);
        let mut ordinary = server.clone();
        ordinary.last_sync.as_mut().unwrap().account_id = "ordinary".into();
        assert_eq!(state.preferred_port(&ordinary), None);
        let mut invalid = server;
        invalid.last_sync.as_mut().unwrap().remote_api_port = Some(0);
        assert_eq!(state.preferred_port(&invalid), None);
    }

    #[test]
    fn manual_sync_survives_a_service_restart_but_not_retargeting_or_unbinding() {
        let mut state = Tunnels::default();
        let server = verified_host();
        let remember = |state: &mut Tunnels| {
            state.verified.insert(server.id.clone(), VerifiedPort {
                server: server.clone(), port: 41123, manual: true,
            });
        };
        remember(&mut state);
        state.close(false);
        assert!(state.retry_manual(&server));
        assert_eq!(state.preferred_port(&server), Some(41123));
        let mut edited = server.clone();
        edited.username = "other".into();
        let edited = normalize_server(edited, Some(&server)).unwrap();
        assert_eq!(state.preferred_port(&edited), None);
        assert!(!state.retry_manual(&edited));
        state.retain_targets(&SshServerList { servers: vec![edited], selected_server_ids: vec![] });
        assert!(!state.retry_manual(&server));
        remember(&mut state);
        state.close(true);
        assert!(!state.retry_manual(&server));
    }

    #[test]
    fn failed_tunnels_preserve_a_proof_only_before_upload_and_on_the_same_port() {
        let mut server = verified_host();
        for _ in 0..2 {
            let status = tunnel_failure_status(&server, "ssh_tunnel_failed: network".into());
            assert!(!status.verified);
            assert!(status.error.is_some());
            server.last_sync = Some(status);
            assert_eq!(refresh::previous_daemon_receipt(&server, Some(41122)).as_deref(), Some("confirmed"));
            assert!(refresh::previous_daemon_receipt(&server, Some(41123)).is_none());
            assert!(refresh::previous_daemon_receipt(&server, None).is_none());
        }
        server.last_sync.as_mut().unwrap().bundle_hash = "interrupted".into();
        assert!(refresh::previous_daemon_receipt(&server, Some(41122)).is_none());
        let last = server.last_sync.as_mut().unwrap();
        last.bundle_hash.clear();
        last.error = Some("ssh_connection_refresh_failed: busy".into());
        assert!(tunnel_failure_status(&server, "ssh_tunnel_failed: closed".into()).daemon_receipt.is_none());
    }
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
        tunnels().close(true);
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
                if !automatic && !tunnels().retry_manual(&server) {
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
                if !automatic && !tunnels().retry_manual(&server) {
                    return;
                }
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
