use crate::modules::instance_storage_cleanup::{self, CleanupPreview, CleanupResult};

#[tauri::command]
pub async fn scan_orphan_instance_dirs() -> Result<CleanupPreview, String> {
    tauri::async_runtime::spawn_blocking(instance_storage_cleanup::scan_orphan_instance_dirs)
        .await
        .map_err(|error| format!("Instance storage scan failed: {}", error))?
}

#[tauri::command]
pub async fn delete_orphan_instance_dirs(paths: Vec<String>) -> Result<CleanupResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        instance_storage_cleanup::delete_orphan_instance_dirs(paths)
    })
    .await
    .map_err(|error| format!("Instance storage cleanup failed: {}", error))?
}

#[tauri::command]
pub async fn read_cached_storage_overview(
) -> Result<Option<crate::modules::storage_overview::StorageOverview>, String> {
    tauri::async_runtime::spawn_blocking(crate::modules::storage_overview::read_cached)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn refresh_storage_overview(
) -> Result<Option<crate::modules::storage_overview::StorageOverview>, String> {
    crate::modules::storage_overview::refresh().await
}

#[tauri::command]
pub fn cancel_storage_overview_scan() {
    crate::modules::storage_overview::cancel_scan();
}

#[tauri::command]
pub async fn scan_acp_storage() -> Result<crate::modules::acp_storage::Preview, String> {
    crate::modules::acp_storage::scan().await
}

#[tauri::command]
pub fn cancel_acp_storage_scan() {
    crate::modules::acp_storage::cancel_scan();
}

#[tauri::command]
pub async fn clear_acp_storage(
    preview_id: String,
    include_recovery: bool,
) -> Result<crate::modules::acp_storage::Removed, String> {
    crate::modules::acp_storage::clear(preview_id, include_recovery).await
}
