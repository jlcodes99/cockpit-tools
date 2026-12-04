use tauri::AppHandle;

use crate::{
    models::gemini_desktop::{GeminiDesktopClientInfo, GeminiDesktopStatus, GeminiSwitchResult},
    modules::{gemini_desktop_client as client, gemini_desktop_switch as switch},
};

#[tauri::command]
pub async fn gemini_desktop_status() -> Result<GeminiDesktopStatus, String> {
    client::status().await
}

#[tauri::command]
pub async fn gemini_desktop_client_info() -> Result<GeminiDesktopClientInfo, String> {
    client::info().await
}

#[tauri::command]
pub async fn gemini_desktop_launch() -> Result<(), String> {
    switch::launch().await
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn gemini_desktop_open_account_picker() -> Result<(), String> {
    switch::open_account_picker().await
}

#[tauri::command]
pub async fn switch_gemini_desktop_account(
    app: AppHandle,
    account_id: String,
    launch_on_switch: bool,
) -> Result<GeminiSwitchResult, String> {
    let result = switch::switch(account_id, launch_on_switch)
        .await
        .map_err(|reason| {
            // The first segment is the error code. I/O details can contain local paths.
            let code = reason.split(':').next().unwrap_or_default();
            let code = if code.starts_with("GEMINI_")
                && code
                    .bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
            {
                code
            } else {
                "GEMINI_SWITCH_FAILED"
            };
            crate::modules::logger::log_warn(&format!(
                "[Gemini Desktop] native switch failed: {code}"
            ));
            reason
        })?;
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(result)
}
