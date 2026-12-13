use std::collections::BTreeSet;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use futures::{stream::FuturesUnordered, StreamExt};
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;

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
    Import,
}

static IMPORT_QUEUE: LazyLock<Mutex<Queue>> = LazyLock::new(|| Mutex::new(Queue::default()));
static IMPORT_READY: Notify = Notify::const_new();
static WAKEUP_QUEUE: LazyLock<Mutex<Queue>> = LazyLock::new(|| Mutex::new(Queue::default()));
static OAUTH_QUEUE: LazyLock<Mutex<Queue>> = LazyLock::new(|| Mutex::new(Queue::default()));

// Leave one of the three CLI slots free for interactive quota checks.
const IMPORT_PARALLELISM: usize = 2;
const IMPORT_NOTIFY_INTERVAL: Duration = Duration::from_secs(1);

async fn refresh_one(id: String, reason: &'static str) {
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
}

async fn drain_imports<F: std::future::Future<Output = ()>>(
    queue: &Mutex<Queue>,
    ready: &Notify,
    refresh: impl Fn(String) -> F,
    mut publish: impl FnMut(),
) {
    let mut active = BTreeSet::<String>::new();
    let mut tasks = FuturesUnordered::new();
    let mut dirty = false;
    let flush = tokio::time::sleep(IMPORT_NOTIFY_INTERVAL);
    tokio::pin!(flush);
    'drain: loop {
        while tasks.len() < IMPORT_PARALLELISM {
            let next = {
                let mut queue = queue.lock().unwrap_or_else(|error| error.into_inner());
                // A second import of a running account must wait for its first
                // request, but the other slot can immediately serve another ID.
                let next = queue
                    .pending
                    .iter()
                    .find(|id| !active.contains(*id))
                    .cloned();
                if let Some(id) = &next {
                    queue.pending.remove(id);
                } else if tasks.is_empty() {
                    queue.running = false;
                    break 'drain;
                }
                next
            };
            let Some(id) = next else { break };
            active.insert(id.clone());
            let task = refresh(id.clone());
            tasks.push(async move {
                task.await;
                id
            });
        }
        tokio::select! {
            Some(id) = tasks.next() => {
                active.remove(&id);
                if !dirty {
                    flush.as_mut().reset(tokio::time::Instant::now() + IMPORT_NOTIFY_INTERVAL);
                    dirty = true;
                }
                tokio::task::yield_now().await;
            }
            _ = &mut flush, if dirty => {
                publish();
                dirty = false;
            }
            _ = ready.notified(), if tasks.len() < IMPORT_PARALLELISM => {}
        }
    }
    if dirty {
        publish();
    }
}

pub(crate) fn schedule(app: &AppHandle, ids: impl IntoIterator<Item = String>, trigger: Trigger) {
    let (queue, reason) = match trigger {
        Trigger::Wakeup => (&*WAKEUP_QUEUE, "wakeup-quota-refresh"),
        Trigger::OAuth => (&*OAUTH_QUEUE, "oauth-quota-refresh"),
        Trigger::Import => (&*IMPORT_QUEUE, "import-quota-refresh"),
    };
    let start = queue
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .enqueue(ids);
    if !start {
        if matches!(trigger, Trigger::Import) {
            IMPORT_READY.notify_one();
        }
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let publish = || {
            let _ = app.emit(
                "accounts:changed",
                serde_json::json!({ "platformId": "antigravity", "reason": reason }),
            );
        };
        if matches!(trigger, Trigger::Import) {
            drain_imports(queue, &IMPORT_READY, |id| refresh_one(id, reason), publish).await;
            return;
        }
        loop {
            let id = queue
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .next();
            let Some(id) = id else { break };
            refresh_one(id.clone(), reason).await;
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
            publish();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[tokio::test(start_paused = true)]
    async fn imports_publish_fast_results_before_slow_member_and_coalesce_notifications() {
        let queue = Mutex::new(Queue::default());
        assert!(queue
            .lock()
            .unwrap()
            .enqueue((0..30).map(|n| format!("{n:02}"))));
        let finished = Cell::new(0);
        let snapshots = RefCell::new(Vec::new());
        let active = Cell::new(0);
        let peak = Cell::new(0);
        drain_imports(
            &queue,
            &Notify::new(),
            |id| {
                let (active, peak, finished) = (&active, &peak, &finished);
                async move {
                    active.set(active.get() + 1);
                    peak.set(peak.get().max(active.get()));
                    if id == "00" {
                        tokio::time::sleep(Duration::from_secs(20)).await;
                    }
                    finished.set(finished.get() + 1);
                    active.set(active.get() - 1);
                }
            },
            || snapshots.borrow_mut().push(finished.get()),
        )
        .await;
        assert_eq!(peak.get(), 2);
        assert_eq!(*snapshots.borrow(), [29, 30]);
        assert!(!queue.lock().unwrap().running);
    }

    #[tokio::test(start_paused = true)]
    async fn reimport_waits_for_same_id_without_blocking_a_later_batch() {
        let queue = Mutex::new(Queue::default());
        let ready = Notify::new();
        assert!(queue.lock().unwrap().enqueue(["a".into()]));
        let order = RefCell::new(Vec::new());
        let refresh = |id: String| {
            let order = &order;
            async move {
                let first = order.borrow().is_empty();
                order.borrow_mut().push(id);
                if first {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    order.borrow_mut().push("first done".into());
                }
            }
        };
        tokio::join!(drain_imports(&queue, &ready, refresh, || {}), async {
            tokio::time::sleep(Duration::from_secs(1)).await;
            assert!(!queue
                .lock()
                .unwrap()
                .enqueue(["a".into(), "a".into(), "b".into()]));
            ready.notify_one();
        });
        assert_eq!(*order.borrow(), ["a", "b", "first done", "a"]);
    }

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
