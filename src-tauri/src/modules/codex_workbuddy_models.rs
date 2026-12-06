//! Refreshes linked WorkBuddy model IDs after linking or on explicit request.
use super::{codex_account, workbuddy_model_probe};
use futures_util::{stream, StreamExt};
use std::{
    collections::HashMap,
    future::Future,
    sync::{LazyLock, Mutex},
    time::Duration,
};
use tauri::Emitter;
use tokio::sync::{watch, Semaphore};

type RefreshResult = Result<(), String>;
type RefreshReceiver = watch::Receiver<Option<RefreshResult>>;
const MAX_PROBES: usize = 3;
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
static PROBES: Semaphore = Semaphore::const_new(MAX_PROBES);
static REFRESHES: LazyLock<Mutex<HashMap<String, RefreshReceiver>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

struct RefreshSlot(String);

impl Drop for RefreshSlot {
    fn drop(&mut self) {
        REFRESHES
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&self.0);
    }
}

fn start_refresh(
    account_id: String,
    work: impl Future<Output = RefreshResult> + Send + 'static,
) -> RefreshReceiver {
    let mut refreshes = REFRESHES.lock().unwrap_or_else(|error| error.into_inner());
    if let Some(existing) = refreshes.get(&account_id) {
        return existing.clone();
    }
    let (sender, receiver) = watch::channel(None);
    refreshes.insert(account_id.clone(), receiver.clone());
    drop(refreshes);
    let slot = RefreshSlot(account_id);
    tokio::spawn(async move {
        let result = work.await;
        drop(slot);
        sender.send_replace(Some(result));
    });
    receiver
}

async fn refresh_account(account_id: String) -> RefreshResult {
    let mut receiver = start_refresh(account_id.clone(), refresh_once(account_id));
    let result = receiver
        .wait_for(Option::is_some)
        .await
        .map_err(|_| "WORKBUDDY_MODEL_CATALOG_REFRESH_FAILED".to_string())?;
    result
        .clone()
        .expect("wait_for observed a WorkBuddy refresh result")
}

/// Schedule a non-blocking refresh after a WorkBuddy provider account is linked.
pub(crate) fn schedule_after_link(account_id: String) {
    tokio::spawn(async move {
        match refresh_account(account_id).await {
            Ok(()) => {
                super::codex_local_access::emit_local_access_state_updated();
                if let Some(app) = crate::get_app_handle() {
                    let _ = app.emit(
                        "accounts:changed",
                        serde_json::json!({
                            "platformId": "codex",
                            "reason": "model-catalog-refresh",
                        }),
                    );
                }
            }
            Err(error) => super::logger::log_warn(&format!(
                "[WorkBuddy] Background model refresh failed; saved catalog was preserved: {error}"
            )),
        }
    });
}

async fn refresh_once(account_id: String) -> RefreshResult {
    let _permit = PROBES
        .acquire()
        .await
        .map_err(|_| "WORKBUDDY_MODEL_CATALOG_REFRESH_FAILED".to_string())?;
    let (account, source) = tokio::task::spawn_blocking(move || {
        let account = codex_account::load_workbuddy_catalog_refresh_account(&account_id)?;
        let source = codex_account::workbuddy_upstream_account(&account)
            .ok_or_else(|| "WORKBUDDY_MODEL_CATALOG_ACCOUNT_UNAVAILABLE".to_string())?;
        if source.access_token.trim().is_empty()
            || source
                .expires_at
                .is_some_and(|expires_at| expires_at <= chrono::Utc::now().timestamp_millis())
            || source.status.as_deref().is_some_and(|status| {
                matches!(
                    status,
                    "expired" | "reauth_required" | "reauthorization_required"
                )
            })
        {
            return Err("WORKBUDDY_MODEL_CATALOG_REAUTH_REQUIRED".to_string());
        }
        Ok::<_, String>((account, source))
    })
    .await
    .map_err(|_| "WORKBUDDY_MODEL_CATALOG_ACCOUNT_UNAVAILABLE".to_string())??;

    let models = tokio::time::timeout(
        PROBE_TIMEOUT,
        workbuddy_model_probe::fetch_cloud_models(&source),
    )
    .await
    .map_err(|_| "WORKBUDDY_MODEL_CATALOG_TIMEOUT".to_string())?
    .map_err(|_| "WORKBUDDY_MODEL_CATALOG_FETCH_FAILED".to_string())?
    .into_iter()
    .map(|model| model.id)
    .collect::<Vec<_>>();

    tokio::task::spawn_blocking(move || {
        codex_account::save_workbuddy_provider_model_catalog(&account, models)
    })
    .await
    .map_err(|_| "WORKBUDDY_MODEL_CATALOG_SAVE_FAILED".to_string())?
}

/// Refresh every linked WorkBuddy provider account. Existing catalogs are kept on failure.
pub(crate) async fn refresh_all() -> RefreshResult {
    let ids = tokio::task::spawn_blocking(|| {
        Ok::<_, String>(
            codex_account::list_accounts_checked()?
                .into_iter()
                .filter(codex_account::is_workbuddy_upstream_provider)
                .map(|account| account.id)
                .collect::<Vec<_>>(),
        )
    })
    .await
    .map_err(|_| "WORKBUDDY_MODEL_CATALOG_ACCOUNT_UNAVAILABLE".to_string())??;

    stream::iter(ids.into_iter().map(refresh_account))
        .buffer_unordered(MAX_PROBES)
        .fold(
            Ok(()),
            |combined, result| async move { combined.and(result) },
        )
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::oneshot;

    #[tokio::test]
    async fn workbuddy_refresh_shares_in_flight_failure_and_can_retry() {
        let id = "workbuddy-refresh-test".to_string();
        let (release, wait) = oneshot::channel();
        let background = start_refresh(id.clone(), async {
            wait.await.unwrap();
            Err("fixture-fetch-failed".into())
        });
        let mut manual = start_refresh(id.clone(), async {
            panic!("concurrent refresh must share the active probe");
        });
        drop(background);
        assert!(manual.borrow().is_none());
        release.send(()).unwrap();
        assert_eq!(
            manual.wait_for(Option::is_some).await.unwrap().as_ref(),
            Some(&Err("fixture-fetch-failed".into()))
        );

        let mut retry = start_refresh(id, async { Ok(()) });
        assert_eq!(
            retry.wait_for(Option::is_some).await.unwrap().as_ref(),
            Some(&Ok(()))
        );
    }
}
