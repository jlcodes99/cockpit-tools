//! Explicit operation prerequisite. Reads never download an engine or open an upstream connection.
use super::codex_proxy_engine as engine;
use std::{
    future::Future,
    sync::{LazyLock, Mutex},
    time::Duration,
};
use tokio::sync::watch;

type CheckResult = Result<(), String>;

/// Concurrent clicks share one bounded disk/version check. Completed results are
/// not cached: removal, damage, or a completed repair is observed on the next operation.
#[derive(Default)]
struct Checks(Mutex<Option<watch::Receiver<Option<CheckResult>>>>);
static CHECKS: LazyLock<Checks> = LazyLock::new(Checks::default);

impl Checks {
    async fn run(
        &self,
        work: impl Future<Output = CheckResult> + Send + 'static,
        timeout: Duration,
    ) -> CheckResult {
        let mut receiver = {
            let mut current = self.0.lock().map_err(|_| "PROXY_ENGINE_START_FAILED")?;
            if let Some(receiver) = current
                .as_ref()
                .filter(|rx| rx.has_changed().is_ok() && rx.borrow().is_none())
            {
                receiver.clone()
            } else {
                let (sender, receiver) = watch::channel(None);
                *current = Some(receiver.clone());
                // The supervisor stays alive after a caller cancels, so the shared
                // slot always completes. It cannot mutate catalog/account state.
                tokio::spawn(async move {
                    let result = tokio::time::timeout(timeout, work)
                        .await
                        .unwrap_or_else(|_| Err("PROXY_ENGINE_TIMEOUT".into()));
                    let _ = sender.send(Some(result));
                });
                receiver
            }
        };
        loop {
            if let Some(result) = receiver.borrow().clone() {
                return result;
            }
            receiver
                .changed()
                .await
                .map_err(|_| "PROXY_ENGINE_START_FAILED")?;
        }
    }
}

/// Call only before an explicit action, never for a page, account list, or status poll.
pub async fn require() -> CheckResult {
    super::codex_proxy_engine_install::check_not_installing()?;
    CHECKS
        .run(
            async {
                let binary = engine::engine_path_async().await?;
                let lease_binary = binary.clone();
                let _lease = tokio::time::timeout(
                    Duration::from_secs(3),
                    tokio::task::spawn_blocking(move || {
                        super::codex_proxy_engine_install::lease_managed(&lease_binary)
                    }),
                )
                .await
                .map_err(|_| "PROXY_ENGINE_TIMEOUT")?
                .map_err(|_| "PROXY_ENGINE_START_FAILED")??;
                // Never execute a managed binary before verifying its recorded digest.
                super::codex_proxy_engine_install::verify_managed(&binary).await?;
                engine::verify_version(&binary).await
            },
            Duration::from_secs(15),
        )
        .await?;
    // A repair can start while the shared hash/version check is in flight.
    super::codex_proxy_engine_install::check_not_installing()
}

/// These prerequisite failures must not be reclassified as account authorization errors.
pub(crate) fn is_prerequisite_error(error: &str) -> bool {
    matches!(
        error,
        "PROXY_ENGINE_MISSING"
            | "PROXY_PROFILE_RESOURCE"
            | "PROXY_PROFILE_DIRECTORY"
            | "PROXY_ENGINE_TIMEOUT"
            | "PROXY_ENGINE_VERSION"
            | "PROXY_ENGINE_START_FAILED"
            | "ENGINE_INSTALL_VERIFY"
            | "ENGINE_INSTALL_IO"
            | "ENGINE_INSTALL_TIMEOUT"
            | "ENGINE_INSTALL_BUSY"
            | "ENGINE_INSTALL_UNSUPPORTED"
            | "ENGINE_INSTALL_ARCHIVE"
            | "ENGINE_INSTALL_TOO_LARGE"
    )
}

#[derive(Clone, Copy)]
pub(crate) enum Usage {
    AccountRequest,
    Desktop,
}

pub(crate) fn requires_engine(value: &str, usage: Usage) -> bool {
    match usage {
        Usage::AccountRequest => !super::codex_proxy_runtime::is_direct(value),
        Usage::Desktop => super::codex_proxy_runtime::desktop_engine_required(value),
    }
}

pub(crate) async fn for_url(value: &str, usage: Usage) -> CheckResult {
    if requires_engine(value, usage) {
        require().await?;
    }
    Ok(())
}

pub(crate) async fn for_account(account_id: &str, usage: Usage) -> CheckResult {
    let account = super::codex_proxy_runtime::load(account_id).await?;
    if !super::codex_account_proxy::eligible(&account) {
        return Ok(());
    }
    if let Some(value) = super::codex_account_proxy::configured_url(&account)? {
        for_url(value.as_ref(), usage).await?;
    }
    Ok(())
}
