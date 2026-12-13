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
    tauri::async_runtime::spawn(async move {
        for attempt in 1..=RETRY_COUNT {
            tokio::time::sleep(RETRY_DELAY).await;
            let _guard = ACCOUNT_SYNC_LOCK.lock().await;
            let Ok(store) = load_store() else {
                return;
            };
            if !store
                .servers
                .iter()
                .any(|s| same_target(&server, s) && pending(s, &status))
                || target.check(&server).await.is_err()
            {
                return;
            }
            let mut result = plan.refresh(&server, || target.check(&server)).await;
            if result.as_ref().err().is_some_and(|e| e == daemon::BUSY) {
                if attempt < RETRY_COUNT {
                    continue;
                }
                result = Err("ssh_daemon_busy_timeout".into());
            }
            if target.check(&server).await.is_err() {
                return;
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

pub(super) async fn run(
    server: &SshServer,
    target: &Target,
    account: &CodexAccount,
    bundle: &codex_account::CodexAccountProjectionBundle,
    status: &mut SshCodexSyncStatus,
) {
    let mut plan = match daemon::Plan::new(account, bundle, target.selected) {
        Ok(plan) => plan,
        Err(error) => return set_result(server, status, Err(error)),
    };
    let result = plan.refresh(server, || target.check(server)).await;
    let busy = result.as_ref().err().is_some_and(|e| e == daemon::BUSY);
    set_result(server, status, result);
    if busy && !target.selected {
        defer(server.clone(), target.clone(), plan, status.clone());
    }
}
