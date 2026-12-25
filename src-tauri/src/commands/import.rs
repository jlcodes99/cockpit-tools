use crate::models;
use crate::modules;
use tauri::AppHandle;

#[tauri::command]
pub async fn import_from_old_tools() -> Result<Vec<models::Account>, String> {
    modules::import::import_from_old_tools_logic().await
}

#[tauri::command]
pub async fn import_from_local(
    app: AppHandle,
    runtime_target: Option<String>,
) -> Result<models::Account, String> {
    use super::account::{normalize_antigravity_runtime_target, AntigravityRuntimeTarget};

    let account = match normalize_antigravity_runtime_target(runtime_target.as_deref()) {
        AntigravityRuntimeTarget::Legacy => modules::import::import_from_desktop_logic().await?,
        AntigravityRuntimeTarget::Ide => modules::import::import_from_local_logic().await?,
    };
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(account)
}

pub(super) fn refresh_imported_quotas(app: &AppHandle, accounts: &[models::Account]) {
    use modules::antigravity_background_quota_refresh::{schedule, Trigger};
    schedule(
        app,
        accounts.iter().filter(|a| !a.pending_oauth).map(|a| a.id.clone()),
        Trigger::Import,
    );
}

#[tauri::command]
pub async fn import_from_json(
    app: AppHandle,
    json_content: String,
    refresh_quota: Option<bool>,
) -> Result<modules::import::FileImportResult, String> {
    let result = modules::import::import_from_json_logic(json_content).await?;
    if refresh_quota == Some(true) {
        refresh_imported_quotas(&app, &result.imported);
    }
    Ok(result)
}

#[tauri::command]
pub async fn import_from_files(
    app: AppHandle,
    file_paths: Vec<String>,
    refresh_quota: Option<bool>,
) -> Result<modules::import::FileImportResult, String> {
    let result = modules::import::import_from_files_logic(file_paths).await?;
    if refresh_quota == Some(true) { refresh_imported_quotas(&app, &result.imported); }
    Ok(result)
}

#[tauri::command]
pub async fn export_accounts(
    account_ids: Vec<String>,
    include_report: Option<bool>,
) -> Result<crate::modules::account_export::Response, String> {
    tokio::task::spawn_blocking(move || {
        let accounts = if account_ids.is_empty() {
            modules::list_accounts()?
        } else {
            account_ids
                .iter()
                .filter_map(|id| modules::load_account(id).ok())
                .collect()
        };
        modules::account_export::indexed_with(
            &account_ids,
            accounts,
            |row| &row.id,
            modules::import::serialize_accounts_for_export,
        )?
        .response(include_report.unwrap_or(false))
    })
    .await
    .map_err(|error| error.to_string())?
}
