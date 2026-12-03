use serde::{Deserialize, Serialize};
use tauri::AppHandle;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct SshTarget {
    id: String,
    label: String,
    identity: String,
}

#[derive(Serialize)]
pub struct DiscoveredTarget {
    id: String,
    label: String,
    identity: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default)]
pub struct SyncConfig {
    enabled: bool,
    targets: Vec<SshTarget>,
    revision: String,
}

#[derive(Deserialize)]
pub struct TargetSelection {
    id: String,
    identity: String,
}

#[cfg(target_os = "windows")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Outcome {
    Verified,
    Reconnect,
    Unverified,
    ManualSignIn,
    Incompatible,
    Busy,
    Interrupted,
    Unavailable,
    Offline,
    IdentityChanged,
    Cancelled,
    Failed,
}

#[cfg(target_os = "windows")]
#[derive(Serialize)]
pub struct SwitchResult {
    label: String,
    outcome: Outcome,
}

#[cfg(not(target_os = "windows"))]
#[derive(Serialize)]
pub enum SwitchResult {}

#[tauri::command]
pub async fn list_antigravity_ssh_targets() -> Result<Vec<DiscoveredTarget>, String> {
    #[cfg(target_os = "windows")]
    return switching::discover(None).await;
    #[cfg(not(target_os = "windows"))]
    Ok(Vec::new())
}

#[tauri::command]
pub async fn get_antigravity_ssh_sync_config(app: AppHandle) -> Result<SyncConfig, String> {
    #[cfg(target_os = "windows")]
    return settings::load(&settings::path(&app)?).await;
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        Ok(SyncConfig::default())
    }
}

#[tauri::command]
pub async fn save_antigravity_ssh_sync_config(
    app: AppHandle,
    revision: String,
    enabled: bool,
    targets: Option<Vec<TargetSelection>>,
) -> Result<SyncConfig, String> {
    #[cfg(target_os = "windows")]
    return settings::save(&settings::path(&app)?, revision, enabled, targets).await;
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, revision, enabled, targets);
        Err("ANTIGRAVITY_SSH_UNSUPPORTED".into())
    }
}

#[cfg(target_os = "windows")]
#[path = "antigravity_ssh/settings.rs"]
mod settings;

#[cfg(target_os = "windows")]
#[path = "antigravity_ssh/windows.rs"]
mod windows;

#[cfg(target_os = "windows")]
#[path = "antigravity_ssh/switching.rs"]
mod switching;

#[cfg(target_os = "windows")]
pub(crate) use switching::prepare_for_switch;

#[cfg(target_os = "windows")]
pub(crate) use windows::try_record_host_key_proof;
