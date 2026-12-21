use crate::modules::remote_config;
use crate::modules::remote_config::RemoteConfigState;

#[tauri::command]
pub async fn remote_config_get_state() -> Result<RemoteConfigState, String> {
    remote_config::get_remote_config_state().await
}

#[tauri::command]
pub async fn remote_config_force_refresh() -> Result<RemoteConfigState, String> {
    remote_config::force_refresh_remote_config_state().await
}

#[tauri::command]
pub async fn remote_config_cached_routes(
) -> Result<crate::modules::apikey_fun_links::Routes, String> {
    tauri::async_runtime::spawn_blocking(crate::modules::apikey_fun_links::current)
        .await
        .map_err(|e| e.to_string())
}
