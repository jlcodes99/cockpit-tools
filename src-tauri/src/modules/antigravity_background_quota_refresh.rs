use std::collections::BTreeSet;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Emitter};

#[derive(Default)]
struct Queue {
    pending: BTreeSet<String>,
    running: bool,
}

impl Queue {
    fn enqueue(&mut self, ids: impl IntoIterator<Item = String>) -> bool {
        self.pending.extend(ids);
        if self.running || self.pending.is_empty() {
            return false;
        }
        self.running = true;
        true
    }

    fn next(&mut self) -> Option<String> {
        let id = self.pending.pop_first();
        if id.is_none() {
            self.running = false;
        }
        id
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Trigger {
    Wakeup,
    OAuth,
}

static WAKEUP_QUEUE: LazyLock<Mutex<Queue>> = LazyLock::new(|| Mutex::new(Queue::default()));
static OAUTH_QUEUE: LazyLock<Mutex<Queue>> = LazyLock::new(|| Mutex::new(Queue::default()));

pub(crate) fn schedule(app: &AppHandle, ids: impl IntoIterator<Item = String>, trigger: Trigger) {
    let (queue, reason) = match trigger {
        Trigger::Wakeup => (&*WAKEUP_QUEUE, "wakeup-quota-refresh"),
        Trigger::OAuth => (&*OAUTH_QUEUE, "oauth-quota-refresh"),
    };
    let start = queue
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .enqueue(ids);
    if !start {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            let id = queue
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .next();
            let Some(id) = id else { break };
            let result = tokio::time::timeout(
                Duration::from_secs(90),
                crate::modules::account::refresh_account_quota_in_background(id.clone()),
            )
            .await
            .map_err(|_| "刷新配额超时".to_string())
            .and_then(|result| result);
            if let Err(error) = result {
                crate::modules::logger::log_warn(&format!(
                    "[Antigravity] 后台刷新配额失败: reason={reason}, account_id={id}, error={error}"
                ));
            }
            if matches!(trigger, Trigger::OAuth) {
                let _ = app.emit(
                    "accounts:changed",
                    serde_json::json!({
                        "platformId": "antigravity",
                        "accountId": id,
                        "reason": reason,
                    }),
                );
            }
            tokio::task::yield_now().await;
        }
        if matches!(trigger, Trigger::Wakeup) {
            let _ = app.emit(
                "accounts:changed",
                serde_json::json!({
                    "platformId": "antigravity",
                    "reason": reason,
                }),
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::Queue;

    #[test]
    fn coalesces_waiting_accounts_and_refreshes_reauthorization_queued_during_a_run() {
        let mut queue = Queue::default();
        assert!(queue.enqueue(["a".into(), "a".into()]));
        assert!(!queue.enqueue(["b".into()]));
        assert_eq!(queue.next().as_deref(), Some("a"));
        assert!(!queue.enqueue(["a".into(), "a".into()]));
        assert_eq!(queue.next().as_deref(), Some("a"));
        assert_eq!(queue.next().as_deref(), Some("b"));
        assert_eq!(queue.next(), None);
        assert!(queue.enqueue(["a".into()]));
    }
}
