//! Keep SSH refresh independent of renderer startup, attachment and UI state.
//! Deferred work never repeats the upload or retries a dispatched restart.
use super::*;
use tauri::Emitter;

const RETRY_DELAY: Duration = Duration::from_secs(20);
const RETRY_COUNT: usize = 30;
const SUPERSEDED: &str = "ssh_sync_superseded: account or SSH target changed";

#[derive(Clone)]
pub(super) struct Target {
    account_id: String,
    generation: u64,
    automatic: bool,
    selected: bool,
    pub(super) route: Option<api_service::SyncRoute>,
}

impl Target {
    pub(super) fn new(
        server: &SshServer,
        account: &CodexAccount,
        automatic: bool,
        route: Option<&api_service::SyncRoute>,
    ) -> Self {
        // A selected host can also be synced manually with auto-sync disabled.
        // Snapshot the choice here and re-check it immediately before dispatch.
        let selected =
            automatic || load_store().is_ok_and(|s| s.selected_server_ids.contains(&server.id));
        Self {
            account_id: account.id.clone(),
            generation: account.token_generation,
            automatic,
            selected,
            route: route.cloned(),
        }
    }

    pub(super) async fn check(&self, server: &SshServer) -> Result<(), String> {
        if crate::modules::app_lifecycle::is_shutdown_started() {
            return Err(SUPERSEDED.into());
        }
        let saved = load_store()?;
        if saved.selected_server_ids.contains(&server.id) != self.selected
            || !saved
                .servers
                .iter()
                .any(|s| same_target(s, server) && (!self.automatic || s.sync_on_codex_switch))
        {
            return Err(SUPERSEDED.into());
        }
        if let Some(route) = &self.route {
            return route.verify_forward(server).await;
        }
        if api_service::is_bound()
            || !codex_account::get_current_account().is_some_and(|active| {
                active.id == self.account_id && active.token_generation == self.generation
            })
        {
            return Err(SUPERSEDED.into());
        }
        Ok(())
    }
}

fn set_result(
    server: &SshServer,
    status: &mut SshCodexSyncStatus,
    result: Result<Option<String>, String>,
) {
    match result {
        Ok(receipt) => {
            let message = if receipt.is_some() {
                "SSH 已核验远端服务账号"
            } else {
                "SSH 文件校验通过，未检测到远端控制套接字，未启动服务"
            };
            logger::log_info(&format!("[Codex SSH] {message}: server_id={}", server.id));
            status.daemon_receipt = receipt;
            status.error = None;
        }
        Err(error) => {
            status.error = Some(format!(
                "ssh_connection_refresh_failed: {}",
                sanitize_error(error)
            ));
        }
    }
}

const WAITING: &str = "ssh_connection_refresh_failed: ssh_daemon_busy";
const TIMED_OUT: &str = "ssh_connection_refresh_failed: ssh_daemon_busy_timeout";
const CHANGED: &str = "ssh_connection_refresh_failed: ssh_projection_changed";

pub(super) fn can_interrupt(
    status: &SshCodexSyncStatus,
    restart_for: Option<&str>,
    account_id: &str,
    generation: u64,
) -> bool {
    status.verified
        && !status.bundle_hash.is_empty()
        && restart_for == Some(status.bundle_hash.as_str())
        && status.account_id == account_id
        && status.token_generation == generation
        && matches!(status.error.as_deref(), Some(WAITING | TIMED_OUT))
}

// Only a live task may promise an automatic retry. Two manual uploads may
// have identical status fields in the same second, so track task ownership.
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
static RETRIES: LazyLock<Mutex<HashMap<String, Uuid>>> = LazyLock::new(Mutex::default);

struct Retry(String, Uuid);
impl Retry {
    fn begin(id: &str) -> Self {
        let token = Self(id.to_owned(), Uuid::new_v4());
        RETRIES.lock().unwrap().insert(token.0.clone(), token.1);
        token
    }
    fn current(&self) -> bool {
        RETRIES.lock().unwrap().get(&self.0) == Some(&self.1)
    }
}
impl Drop for Retry {
    fn drop(&mut self) {
        let mut tasks = RETRIES.lock().unwrap();
        if tasks.get(&self.0) == Some(&self.1) {
            tasks.remove(&self.0);
        }
    }
}

pub(super) fn reconcile_waiting(id: &str, status: &mut SshCodexSyncStatus) {
    if status.error.as_deref() == Some(WAITING) && !RETRIES.lock().unwrap().contains_key(id) {
        status.error = Some(CHANGED.into());
    }
}

fn pending(server: &SshServer, status: &SshCodexSyncStatus) -> bool {
    server.last_sync.as_ref().is_some_and(|last| {
        last.verified
            && last.error == status.error
            && last.bundle_hash == status.bundle_hash
            && last.account_id == status.account_id
            && last.token_generation == status.token_generation
            && last.synced_at == status.synced_at
    })
}

fn defer(
    server: SshServer,
    target: Target,
    mut plan: daemon::Plan,
    mut status: SshCodexSyncStatus,
) {
    let retry = Retry::begin(&server.id);
    tauri::async_runtime::spawn(async move {
        for attempt in 1..=RETRY_COUNT {
            tokio::time::sleep(RETRY_DELAY).await;
            let _guard = batch::lock(&server).await;
            if !retry.current() {
                return;
            }
            let Ok(store) = load_store() else {
                return;
            };
            if !store
                .servers
                .iter()
                .any(|s| same_target(&server, s) && pending(s, &status))
            {
                return;
            }
            let mut result = plan.refresh(&server, || target.check(&server)).await;
            if result.as_ref().err().is_some_and(|e| e == daemon::BUSY) {
                if let Some(route) = &target.route {
                    if let Err(error) = route.restore_draining_port(&server).await {
                        logger::log_warn(&format!(
                            "[Codex SSH] 无法恢复旧会话转发: server_id={}, error={}",
                            server.id, sanitize_error(error)
                        ));
                    }
                }
                if attempt < RETRY_COUNT {
                    continue;
                }
                result = Err("ssh_daemon_busy_timeout".into());
            }
            if target.check(&server).await.is_err() {
                result = Err("ssh_projection_changed".into());
            }
            if result.is_ok() {
                if let Some(route) = &target.route {
                    route.finish_handover(&server);
                }
            }
            set_result(&server, &mut status, result);
            let result = publish_sync_status(&server, status);
            if let Some(app) = crate::get_app_handle() {
                let _ = app.emit("codex:ssh-sync-result", &result);
            }
            return;
        }
    });
}

/// A tunnel failure can carry a previously confirmed receipt across retries.
/// It never authorizes a different port or an interrupted/failed projection.
pub(super) fn previous_daemon_receipt(
    server: &SshServer,
    remote_api_port: Option<u16>,
) -> Option<String> {
    let last = server.last_sync.as_ref()?;
    if last.remote_api_port != remote_api_port
        || (remote_api_port.is_some()
            && api_service::persisted_api_service_port_u16(server) != remote_api_port)
    {
        return None;
    }
    let reconnect = remote_api_port.is_some()
        && codex_instance::is_api_service_bind_account_id(&last.account_id)
        && !last.verified
        && last.bundle_hash.is_empty()
        && last
            .error
            .as_deref()
            .is_some_and(|e| e.starts_with("ssh_tunnel_failed:"));
    if (last.verified && last.error.is_none()) || reconnect {
        last.daemon_receipt.clone()
    } else {
        None
    }
}

pub(super) async fn run(
    server: &SshServer,
    target: &Target,
    account: &CodexAccount,
    bundle: &codex_account::CodexAccountProjectionBundle,
    status: &mut SshCodexSyncStatus,
    interrupt: bool,
) {
    let port = target
        .route
        .as_ref()
        .and_then(api_service::SyncRoute::remote_port);
    let previous = previous_daemon_receipt(server, port);
    let mut plan = match daemon::Plan::new(account, bundle, interrupt, previous) {
        Ok(plan) => plan,
        Err(error) => return set_result(server, status, Err(error)),
    };
    let result = plan.refresh(server, || target.check(server)).await;
    let busy = result.as_ref().err().is_some_and(|e| e == daemon::BUSY);
    set_result(server, status, result);
    if busy {
        defer(server.clone(), target.clone(), plan, status.clone());
    }
}

#[test]
fn retry_status_expires_and_replaced_tasks_do_not_cancel_new_retries() {
    let id = "ssh-test";
    let mut status = SshCodexSyncStatus {
        account_id: "test".into(),
        account_email: String::new(),
        token_generation: 1,
        bundle_hash: "bundle".into(),
        synced_at: 0,
        daemon_receipt: None,
        remote_api_port: None,
        verified: true,
        error: Some(WAITING.into()),
    };
    let first = Retry::begin(id);
    let next = Retry::begin(id);
    assert!(!first.current());
    drop(first);
    reconcile_waiting(id, &mut status);
    assert!(!can_interrupt(&status, None, "test", 1));
    assert!(!can_interrupt(&status, Some("old"), "test", 1));
    assert!(!can_interrupt(&status, Some("bundle"), "other", 1));
    assert!(!can_interrupt(&status, Some("bundle"), "test", 2));
    assert!(can_interrupt(&status, Some("bundle"), "test", 1));
    drop(next);
    reconcile_waiting(id, &mut status);
    assert_eq!(status.error.as_deref(), Some(CHANGED));
    assert!(!can_interrupt(&status, Some("bundle"), "test", 1));
}
