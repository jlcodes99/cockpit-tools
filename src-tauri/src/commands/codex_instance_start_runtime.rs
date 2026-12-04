//! Reuse the stop completed before a prepared profile was written.
//! Only internal callers holding the profile mutation lease may pass `Stopped`.

#[derive(Clone, Copy)]
pub(super) enum StartRuntimeState {
    NeedsStop,
    Stopped,
}

pub(super) async fn stop_runtime_for_start<F>(
    state: StartRuntimeState,
    stop: F,
) -> Result<&'static str, String>
where
    F: FnOnce() -> Result<(), String> + Send + 'static,
{
    if matches!(state, StartRuntimeState::Stopped) {
        return Ok("already-stopped");
    }
    tauri::async_runtime::spawn_blocking(stop)
        .await
        .map_err(|error| format!("Codex stop worker failed: {error}"))??;
    Ok("closed")
}
