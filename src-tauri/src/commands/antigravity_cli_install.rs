use crate::modules::antigravity_cli_install::{self, AntigravityCliInstallStatus};

#[tauri::command]
pub async fn antigravity_cli_install_status(
    force: Option<bool>,
) -> Result<AntigravityCliInstallStatus, String> {
    Ok(antigravity_cli_install::status(force.unwrap_or(false)).await)
}

#[tauri::command]
pub async fn antigravity_cli_install_start() -> Result<AntigravityCliInstallStatus, String> {
    antigravity_cli_install::start_install().await
}

#[tauri::command]
pub async fn antigravity_cli_install_cancel() -> Result<AntigravityCliInstallStatus, String> {
    Ok(antigravity_cli_install::cancel().await)
}
