use serde::de::DeserializeOwned;
use serde_json::Value;

#[path = "../../../crates/cockpit-core/src/modules/provider_json_import.rs"]
mod rows;
use rows::save_rows;
pub(crate) use rows::Progress;

pub(crate) async fn run<A: DeserializeOwned + Send + 'static>(
    content: String,
    progress: Option<tauri::ipc::Channel<Progress>>,
    save_record: fn(A) -> Result<A, String>,
    save_payload: impl FnMut(Value, usize) -> Result<A, String> + Send + 'static,
) -> Result<Vec<A>, String> {
    static IMPORTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let permit = IMPORTS.acquire().await.map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        save_rows(
            &content,
            |state| {
                if let Some(channel) = &progress {
                    let _ = channel.send(state);
                }
            },
            save_record,
            save_payload,
        )
    })
    .await
    .map_err(|error| error.to_string())?
}
