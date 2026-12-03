use serde::Serialize;

#[derive(Serialize)]
pub struct SshTarget {
    id: String,
    label: String,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
enum Outcome {
    #[cfg(target_os = "windows")]
    Verified,
    #[cfg(target_os = "windows")]
    Reconnect,
    #[cfg(target_os = "windows")]
    Unverified,
    #[cfg(target_os = "windows")]
    ManualSignIn,
    #[cfg(target_os = "windows")]
    Incompatible,
    #[cfg(target_os = "windows")]
    Busy,
    #[cfg(target_os = "windows")]
    Interrupted,
    Unavailable,
    #[cfg(target_os = "windows")]
    Failed,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchResult {
    target_id: String,
    outcome: Outcome,
}

#[tauri::command]
pub async fn list_antigravity_ssh_targets() -> Vec<SshTarget> {
    #[cfg(target_os = "windows")]
    return tokio::task::spawn_blocking(|| {
        windows::active_targets()
            .into_iter()
            .map(|target| target.view)
            .collect()
    })
    .await
    .unwrap_or_default();
    #[cfg(not(target_os = "windows"))]
    Vec::new()
}

#[tauri::command]
pub async fn switch_antigravity_ssh_targets(
    account_id: String,
    target_ids: Vec<String>,
) -> Result<Vec<SwitchResult>, String> {
    #[cfg(target_os = "windows")]
    return switching::run(account_id, target_ids).await;
    #[cfg(not(target_os = "windows"))]
    {
        let _ = account_id;
        Ok(target_ids
            .into_iter()
            .map(|target_id| SwitchResult {
                target_id,
                outcome: Outcome::Unavailable,
            })
            .collect())
    }
}

#[cfg(target_os = "windows")]
#[path = "antigravity_ssh/windows.rs"]
mod windows;

#[cfg(target_os = "windows")]
#[path = "antigravity_ssh/switching.rs"]
mod switching;
