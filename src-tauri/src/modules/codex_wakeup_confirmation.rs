//! A confirmation is tied to one claimed run. Nothing is sent before approval.
use crate::modules::codex_wakeup::CodexWakeupTask;
use serde::Serialize;
use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::sync::oneshot;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmationRequest {
    pub request_id: String,
    pub task_name: String,
    pub account_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_count: Option<usize>,
    pub model: Option<String>,
    pub prompt: Option<String>,
    pub expires_at: i64,
}

pub(super) struct ConfirmationDetails {
    pub task_name: String,
    pub account_count: usize,
    pub session_count: Option<usize>,
    pub model: Option<String>,
    pub prompt: Option<String>,
    pub timeout: Duration,
}

#[derive(Debug, PartialEq, Eq)]
enum Decision {
    Approve,
    Decline,
    Expire,
}

struct Pending {
    request: ConfirmationRequest,
    reply: oneshot::Sender<Decision>,
}
static PENDING: OnceLock<Mutex<HashMap<String, Pending>>> = OnceLock::new();
fn pending() -> &'static Mutex<HashMap<String, Pending>> {
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn list_pending() -> Result<Vec<ConfirmationRequest>, String> {
    let now = chrono::Utc::now().timestamp();
    Ok(pending()
        .lock()
        .map_err(|_| "CODEX_CONFIRMATION_LOCK")?
        .values()
        .filter(|p| p.request.expires_at > now)
        .map(|p| p.request.clone())
        .collect())
}

pub fn respond(request_id: &str, approved: bool) -> Result<(), String> {
    let item = pending()
        .lock()
        .map_err(|_| "CODEX_CONFIRMATION_LOCK")?
        .remove(request_id)
        .ok_or("CODEX_CONFIRMATION_EXPIRED")?;
    let decision = if chrono::Utc::now().timestamp() >= item.request.expires_at {
        Decision::Expire
    } else if approved {
        Decision::Approve
    } else {
        Decision::Decline
    };
    item.reply
        .send(decision)
        .map_err(|_| "CODEX_CONFIRMATION_EXPIRED".to_string())
}

struct PendingGuard<'a> {
    id: String,
    app: Option<&'a AppHandle>,
}
impl Drop for PendingGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut pending) = pending().lock() {
            pending.remove(&self.id);
        }
        if let Some(app) = self.app {
            let _ = app.emit("codex:wakeup-confirmation-ended", &self.id);
        }
    }
}

// The dispatch future remains unpolled for rejected, expired, closed or cancelled
// confirmations. The same guard also covers cancellation while awaiting a reply.
async fn after_approval<T>(
    reply: oneshot::Receiver<Decision>,
    timeout: Duration,
    cancel: Option<Arc<AtomicBool>>,
    dispatch: impl Future<Output = Result<T, String>>,
) -> Result<T, String> {
    let dispatch = Box::pin(dispatch);
    let cancellation = async {
        let Some(cancel) = &cancel else {
            return std::future::pending().await;
        };
        loop {
            if cancel.load(Ordering::SeqCst) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let decision = tokio::select! {
        biased;
        _ = cancellation => return Err("CODEX_CONFIRMATION_CANCELLED".into()),
        result = tokio::time::timeout(timeout, reply) => result,
    };
    match decision {
        Ok(Ok(Decision::Approve)) => {}
        Ok(Ok(Decision::Decline)) => return Err("CODEX_CONFIRMATION_DECLINED".into()),
        Ok(Ok(Decision::Expire)) | Err(_) => return Err("CODEX_CONFIRMATION_EXPIRED".into()),
        Ok(Err(_)) => return Err("CODEX_CONFIRMATION_CANCELLED".into()),
    }
    if cancel.is_some_and(|cancel| cancel.load(Ordering::SeqCst)) {
        return Err("CODEX_CONFIRMATION_CANCELLED".into());
    }
    dispatch.await
}

pub async fn dispatch<T>(
    app: Option<&AppHandle>,
    task: &CodexWakeupTask,
    automatic: bool,
    cancel: Arc<AtomicBool>,
    send: impl Future<Output = Result<T, String>>,
) -> Result<T, String> {
    let send = Box::pin(send);
    if !automatic || task.execution_mode.as_deref().unwrap_or("auto") == "auto" {
        return send.await;
    }
    if task.execution_mode.as_deref() != Some("confirm") {
        return Err("CODEX_CONFIRMATION_MODE_INVALID".into());
    }
    let app = app.ok_or("CODEX_CONFIRMATION_UI_UNAVAILABLE")?;
    Box::pin(dispatch_with_confirmation(
        app,
        ConfirmationDetails {
            task_name: task.name.clone(),
            account_count: task.account_ids.len(),
            session_count: task.session_ids.as_ref().map(Vec::len),
            model: task.model_display_name.clone().or(task.model.clone()),
            prompt: task.prompt.clone(),
            timeout: Duration::from_secs(
                task.confirm_timeout_minutes.unwrap_or(5).max(1) as u64 * 60,
            ),
        },
        Some(cancel),
        send,
    ))
    .await
}

pub(super) async fn dispatch_with_confirmation<T>(
    app: &AppHandle,
    details: ConfirmationDetails,
    cancel: Option<Arc<AtomicBool>>,
    send: impl Future<Output = Result<T, String>>,
) -> Result<T, String> {
    let timeout = details.timeout;
    let request = ConfirmationRequest {
        request_id: uuid::Uuid::new_v4().to_string(),
        task_name: details.task_name,
        account_count: details.account_count,
        session_count: details.session_count,
        model: details.model,
        prompt: details.prompt,
        expires_at: chrono::Utc::now().timestamp() + timeout.as_secs() as i64,
    };
    let (reply, receiver) = oneshot::channel();
    pending()
        .lock()
        .map_err(|_| "CODEX_CONFIRMATION_LOCK")?
        .insert(
            request.request_id.clone(),
            Pending {
                request: request.clone(),
                reply,
            },
        );
    let _guard = PendingGuard {
        id: request.request_id.clone(),
        app: Some(app),
    };
    app.emit("codex:wakeup-confirmation", &request)
        .map_err(|e| e.to_string())?;
    Box::pin(after_approval(receiver, timeout, cancel, Box::pin(send))).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[tokio::test]
    async fn dispatch_requires_current_approval() {
        for (decision, expected) in [
            (Some(Decision::Approve), Ok(())),
            (Some(Decision::Decline), Err("CODEX_CONFIRMATION_DECLINED")),
            (Some(Decision::Expire), Err("CODEX_CONFIRMATION_EXPIRED")),
            (None, Err("CODEX_CONFIRMATION_EXPIRED")),
        ] {
            let (sender, receiver) = oneshot::channel();
            let _pending = if let Some(decision) = decision {
                sender.send(decision).unwrap();
                None
            } else {
                Some(sender)
            };
            let dispatched = Cell::new(false);
            let result = after_approval(receiver, Duration::ZERO, None, async {
                dispatched.set(true);
                Ok(())
            })
            .await;
            assert_eq!(
                result.as_ref().map(|_| ()).map_err(String::as_str),
                expected
            );
            assert_eq!(dispatched.get(), expected.is_ok());
        }
    }
}
