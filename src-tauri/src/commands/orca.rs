use tauri::{AppHandle, Emitter};

use crate::models::orca::{
    OrcaCodexSwitchConsent, OrcaEnvVar, OrcaLocalImportResult, OrcaNativeSettingsPatch, OrcaNativeSettingsView,
    OrcaSwitchView, OrcaWorkspaceView,
};
use crate::models::t3code::T3CodeQuotaWindowView;
use crate::modules::{orca, tray};

#[tauri::command]
pub async fn get_orca_workspace() -> Result<OrcaWorkspaceView, String> {
    tokio::task::spawn_blocking(orca::get_orca_workspace)
        .await
        .map_err(|e| format!("读取 Orca 工作区失败: {e}"))?
}

#[tauri::command]
pub async fn get_orca_api_service_quota() -> Option<Vec<T3CodeQuotaWindowView>> {
    crate::modules::codex_app_injection::read_t3code_api_service_quota().await
}

#[tauri::command]
pub async fn add_orca_provider_account(
    app: AppHandle,
    driver: String,
    cockpit_account_id: String,
    codex_consent: Option<OrcaCodexSwitchConsent>,
) -> Result<OrcaSwitchView, String> {
    let view = orca::add_orca_provider_account(
        &driver, &cockpit_account_id, codex_consent.as_ref(),
    ).await?;
    let _ = tray::update_tray_menu(&app);
    Ok(view)
}

#[tauri::command]
pub async fn activate_orca_provider_binding(
    app: AppHandle,
    binding_id: String,
    codex_consent: Option<OrcaCodexSwitchConsent>,
) -> Result<OrcaSwitchView, String> {
    let view = orca::activate_orca_provider_binding(&binding_id, codex_consent.as_ref()).await?;
    let _ = tray::update_tray_menu(&app);
    Ok(view)
}

#[tauri::command]
pub async fn switch_orca_provider_binding_account(
    app: AppHandle,
    binding_id: String,
    cockpit_account_id: String,
    codex_consent: Option<OrcaCodexSwitchConsent>,
) -> Result<OrcaSwitchView, String> {
    let view = orca::switch_orca_provider_binding_account(
        &binding_id, &cockpit_account_id, codex_consent.as_ref(),
    ).await?;
    let _ = tray::update_tray_menu(&app);
    Ok(view)
}

#[tauri::command]
pub async fn remove_orca_provider_binding(
    app: AppHandle,
    binding_id: String,
) -> Result<OrcaSwitchView, String> {
    let view = orca::remove_orca_provider_binding(&binding_id).await?;
    let _ = tray::update_tray_menu(&app);
    Ok(view)
}

#[tauri::command]
pub async fn update_orca_agent_runtime(
    app: AppHandle,
    driver: String,
    command_override: String,
    extra_args: String,
    extra_env: Vec<OrcaEnvVar>,
) -> Result<OrcaSwitchView, String> {
    let view =
        orca::update_orca_agent_runtime(&driver, command_override, extra_args, extra_env).await?;
    let _ = tray::update_tray_menu(&app);
    Ok(view)
}

#[tauri::command]
pub async fn refresh_orca_binding_quota(
    app: AppHandle,
    binding_id: String,
) -> Result<OrcaWorkspaceView, String> {
    let view = orca::refresh_orca_binding_quota(&binding_id).await?;
    let _ = tray::update_tray_menu(&app);
    Ok(view)
}

#[tauri::command]
pub async fn get_orca_native_settings() -> Result<OrcaNativeSettingsView, String> {
    tokio::task::spawn_blocking(orca::read_orca_native_settings)
        .await
        .map_err(|e| format!("读取 Orca 设置失败: {e}"))?
}

#[tauri::command]
pub async fn update_orca_native_settings(
    patch: OrcaNativeSettingsPatch,
) -> Result<OrcaNativeSettingsView, String> {
    orca::save_orca_native_settings(patch).await
}

#[tauri::command]
pub async fn orca_start_or_restart(
    app: AppHandle,
    restart_if_running: Option<bool>,
) -> Result<OrcaWorkspaceView, String> {
    let result = orca::launch_or_restart_orca(restart_if_running.unwrap_or(true)).await;
    complete_orca_launch(&app, result)
}

fn complete_orca_launch(
    app: &AppHandle,
    result: Result<OrcaWorkspaceView, String>,
) -> Result<OrcaWorkspaceView, String> {
    match result {
        Ok(view) => {
            let _ = tray::update_tray_menu(app);
            Ok(view)
        }
        Err(error) => {
            if error == "APP_PATH_NOT_FOUND:orca" {
                let _ = app.emit(
                    "app:path_missing",
                    serde_json::json!({
                        "app": "orca",
                        "retry": { "kind": "default" }
                    }),
                );
            }
            Err(error)
        }
    }
}

#[tauri::command]
pub async fn orca_launch_current(app: AppHandle) -> Result<(), String> {
    let result = orca::launch_or_restart_orca(false).await;
    complete_orca_launch(&app, result).map(|_| ())
}

#[tauri::command]
pub async fn import_accounts_from_local_orca(
    app: AppHandle,
) -> Result<OrcaLocalImportResult, String> {
    let res = tokio::task::spawn_blocking(orca::import_accounts_from_local_orca)
        .await
        .map_err(|e| format!("从本机 Orca 导入账号失败: {e}"))??;
    let _ = tray::update_tray_menu(&app);
    Ok(res)
}

#[tauri::command]
pub async fn get_orca_usage_summary(
    query: crate::modules::t3code_usage::T3CodeUsageQuery,
) -> Result<crate::modules::t3code_usage::T3CodeUsageResponse, String> {
    orca::get_orca_usage_summary(query).await
}
