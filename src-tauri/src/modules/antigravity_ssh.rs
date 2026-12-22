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

#[cfg(any(target_os = "windows", target_os = "macos"))]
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

#[cfg(any(target_os = "windows", target_os = "macos"))]
#[derive(Serialize)]
pub struct SwitchResult {
    label: String,
    outcome: Outcome,
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
#[derive(Serialize)]
pub enum SwitchResult {}

#[tauri::command]
pub async fn list_antigravity_ssh_targets() -> Result<Vec<DiscoveredTarget>, String> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    return switching::discover(None).await;
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    Ok(Vec::new())
}

#[tauri::command]
pub async fn get_antigravity_ssh_sync_config(app: AppHandle) -> Result<SyncConfig, String> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    return settings::load(&settings::path(&app)?).await;
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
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
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    return settings::save(&settings::path(&app)?, revision, enabled, targets).await;
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (app, revision, enabled, targets);
        Err("ANTIGRAVITY_SSH_UNSUPPORTED".into())
    }
}

// Shared SSH parsing and host-key proof logic is platform neutral. It also
// compiles under `test` so Linux CI can exercise it.
#[cfg(any(target_os = "windows", target_os = "macos", test))]
#[cfg_attr(
    all(test, not(any(target_os = "windows", target_os = "macos"))),
    allow(dead_code)
)]
#[path = "antigravity_ssh/common.rs"]
mod common;

#[cfg(target_os = "windows")]
#[path = "antigravity_ssh/windows.rs"]
mod windows;

#[cfg(any(target_os = "macos", all(test, unix)))]
#[cfg_attr(all(test, not(target_os = "macos")), allow(dead_code))]
#[path = "antigravity_ssh/macos.rs"]
mod macos;

#[cfg(any(target_os = "windows", target_os = "macos"))]
#[path = "antigravity_ssh/settings.rs"]
mod settings;

#[cfg(any(target_os = "windows", target_os = "macos"))]
#[path = "antigravity_ssh/switching.rs"]
mod switching;

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) use switching::prepare_for_switch;

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) use common::try_record_host_key_proof;
