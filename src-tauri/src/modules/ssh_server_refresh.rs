//! Keep SSH refresh independent of renderer startup, attachment and UI state.
use super::*;

const SUPERSEDED: &str = "ssh_sync_superseded: account or SSH target changed";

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

pub(super) async fn run(
    server: &SshServer,
    target: &Target,
    account: &CodexAccount,
    bundle: &codex_account::CodexAccountProjectionBundle,
    status: &mut SshCodexSyncStatus,
) {
    let result = match daemon::Plan::new(account, bundle) {
        Ok(plan) => plan.refresh(server, || target.check(server)).await,
        Err(error) => Err(error),
    };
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
