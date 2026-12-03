//! Explicit WorkBuddy directory refresh. Never starts/stops a gateway or writes
//! Codex profiles; only linked provider account model IDs are updated.
use super::{codex_account, workbuddy_model_probe};
use crate::models::codex::CodexAccount;
use futures_util::{stream, StreamExt};

pub(crate) async fn refresh_account(account_id: String) -> Result<CodexAccount, String> {
    let (account, source) = tokio::task::spawn_blocking(move || {
        let account = codex_account::load_account(&account_id)
            .ok_or("WORKBUDDY_MODEL_CATALOG_ACCOUNT_UNAVAILABLE")?;
        if !codex_account::is_workbuddy_upstream_provider(&account)
            || account.api_base_url.as_deref() != Some(codex_account::WORKBUDDY_ACP_BASE_URL)
        {
            return Err("WORKBUDDY_MODEL_CATALOG_ACCOUNT_UNAVAILABLE");
        }
        let source = codex_account::workbuddy_upstream_account(&account)
            .ok_or("WORKBUDDY_MODEL_CATALOG_ACCOUNT_UNAVAILABLE")?;
        if source.access_token.trim().is_empty()
            || source
                .expires_at
                .is_some_and(|at| at <= chrono::Utc::now().timestamp_millis())
            || source.status.as_deref().is_some_and(|status| {
                matches!(
                    status,
                    "expired" | "reauth_required" | "reauthorization_required"
                )
            })
        {
            return Err("WORKBUDDY_MODEL_CATALOG_REAUTH_REQUIRED");
        }
        Ok((account, source))
    })
    .await
    .map_err(|_| "WORKBUDDY_MODEL_CATALOG_ACCOUNT_UNAVAILABLE")??;
    // Do not report an empty/invalid response as a successful replacement.
    // The existing catalog remains durable on every fetch/parse/save failure.
    let models = workbuddy_model_probe::fetch_cloud_models(&source)
        .await
        .map_err(|_| "WORKBUDDY_MODEL_CATALOG_FETCH_FAILED")?
        .into_iter()
        .map(|model| model.id)
        .collect();
    tokio::task::spawn_blocking(move || {
        codex_account::save_workbuddy_provider_model_catalog(&account, &source, models)
    })
    .await
    .map_err(|_| "WORKBUDDY_MODEL_CATALOG_SAVE_FAILED")?
}

pub(crate) async fn refresh_all() -> Result<(), String> {
    let ids = tokio::task::spawn_blocking(|| {
        codex_account::list_accounts()
            .into_iter()
            .filter(codex_account::is_workbuddy_upstream_provider)
            .map(|account| account.id)
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|_| "WORKBUDDY_MODEL_CATALOG_ACCOUNT_UNAVAILABLE")?;
    let results = stream::iter(ids.into_iter().map(refresh_account))
        .buffer_unordered(3)
        .collect::<Vec<_>>()
        .await;
    if results.iter().any(Result::is_err) {
        return Err("WORKBUDDY_MODEL_CATALOG_REFRESH_FAILED".into());
    }
    Ok(())
}
