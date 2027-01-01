// The queue is tied to one running desktop injection. Neither the original
// message nor a copy of the configured prompt is persisted with a stop.
use super::{activity, is_codex_app_target, CdpTarget};
use crate::modules::codex_session_resume;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::Duration,
};
use uuid::Uuid;

const SCRIPT: &str = include_str!("codex_app_enhancements/quota_resume.js");
const TTL: i64 = 86_400_000;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Stop {
    thread: Uuid,
    turn: Uuid,
    time: i64,
    #[serde(default)]
    reset: Option<i64>,
}
#[derive(Default)]
struct Queue {
    owner: Uuid,
    waiting: HashMap<Uuid, Stop>,
    seen: HashMap<Uuid, i64>,
}
impl Queue {
    fn update(
        &mut self,
        events: Vec<Stop>,
        now: i64,
        ready: bool,
        reset: Option<i64>,
    ) -> Vec<Stop> {
        self.seen.retain(|_, at| now.saturating_sub(*at) < TTL);
        self.waiting.retain(|_, s| self.seen.contains_key(&s.turn));
        for mut item in events {
            if item.time > now
                || now.saturating_sub(item.time) > 60_000
                || self.seen.contains_key(&item.turn)
            {
                continue;
            }
            self.seen.insert(item.turn, item.time);
            if !ready {
                item.reset = reset;
                self.waiting.insert(item.thread, item);
            }
        }
        if ready {
            let next = self
                .waiting
                .values()
                .min_by_key(|s| s.time)
                .map(|s| s.thread);
            next.and_then(|id| self.waiting.remove(&id))
                .into_iter()
                .collect()
        } else {
            vec![]
        }
    }
}
static QUEUES: LazyLock<Mutex<HashMap<String, Queue>>> = LazyLock::new(Default::default);
#[tauri::command]
pub(crate) fn codex_quota_resume_queue(
    instance_id: String,
    cancel: Option<Uuid>,
) -> Result<Vec<Stop>, String> {
    let mut queues = QUEUES.lock().map_err(|_| "QUEUE_UNAVAILABLE")?;
    let Some(queue) = queues.get_mut(&instance_id) else {
        return Ok(vec![]);
    };
    if let Some(id) = cancel {
        queue.waiting.retain(|_, item| item.turn != id);
    }
    let mut items: Vec<_> = queue.waiting.values().cloned().collect();
    items.sort_by_key(|s| s.time);
    Ok(items)
}
pub(super) struct Monitor {
    instance: String,
    owner: Uuid,
    task: Option<tokio::task::JoinHandle<()>>,
}
impl Monitor {
    pub(super) fn new(id: &str) -> Self {
        Self {
            instance: id.into(),
            owner: Uuid::new_v4(),
            task: None,
        }
    }
    pub(super) fn poll(&mut self, targets: &[CdpTarget], ready: Option<bool>, reset: Option<i64>) {
        if self.task.as_ref().is_some_and(|task| !task.is_finished()) {
            return;
        }
        let Some(url) = targets
            .iter()
            .find(|target| is_codex_app_target(target))
            .and_then(|t| t.websocket_url.clone())
        else {
            return;
        };
        let id = self.instance.clone();
        let owner = self.owner;
        self.task = Some(tokio::spawn(async move {
            let key = id.clone();
            let Ok(Ok(settings)) =
                tokio::task::spawn_blocking(move || codex_session_resume::get(&key)).await
            else {
                return;
            };
            if !settings.on_quota_reset || settings.prompt.trim().is_empty() {
                let removed = QUEUES.lock().ok().and_then(|mut q| q.remove(&id));
                if removed.is_some() {
                    evaluate(&url, json!({"owner":null})).await;
                }
                return;
            }
            let Some(ready) = ready else { return };
            let Some(events) = evaluate(&url, json!({"owner":owner}))
                .await
                .and_then(|v| serde_json::from_value::<Vec<Stop>>(v).ok())
            else {
                return;
            };
            let jobs = {
                let Ok(mut queues) = QUEUES.lock() else {
                    return;
                };
                let queue = queues.entry(id.clone()).or_default();
                if queue.owner != owner {
                    *queue = Queue {
                        owner,
                        ..Default::default()
                    }
                }
                queue.update(events, chrono::Utc::now().timestamp_millis(), ready, reset)
            };
            for job in jobs {
                let key = id.clone();
                if !matches!(tokio::task::spawn_blocking(move||codex_session_resume::get(&key)).await,Ok(Ok(ref current)) if *current==settings)
                {
                    break;
                }
                let outcome = evaluate(
                    &url,
                    json!({"thread":job.thread,"turn":job.turn,"prompt":settings.prompt}),
                )
                .await;
                if outcome.as_ref().and_then(Value::as_str) != Some("submitted") {
                    crate::modules::logger::log_warn(
                        "[Codex] Quota continuation skipped or unconfirmed; no retry",
                    );
                }
            }
        }));
    }
}
impl Drop for Monitor {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort()
        }
        if let Ok(mut queues) = QUEUES.lock() {
            queues.retain(|_, q| q.owner != self.owner);
        }
    }
}
async fn evaluate(url: &str, action: Value) -> Option<Value> {
    let script = format!("({SCRIPT})({action}, {})", activity::SESSION_RPC);
    tokio::time::timeout(
        Duration::from_secs(12),
        activity::evaluate_owned_target(url, &script),
    )
    .await
    .ok()
    .flatten()
}

#[test]
fn quota_stop_is_instance_local_cancelable_and_consumed_once() {
    let mut q = Queue::default();
    let item = Stop {
        thread: Uuid::new_v4(),
        turn: Uuid::new_v4(),
        time: 500,
        reset: None,
    };
    assert!(q
        .update(vec![item.clone()], 501, false, Some(1000))
        .is_empty());
    assert_eq!(q.update(vec![], 1000, true, None).len(), 1);
    assert!(q.update(vec![item.clone()], 1001, false, None).is_empty());
    assert!(q.update(vec![], 1002, true, None).is_empty());
    let next = Stop {
        turn: Uuid::new_v4(),
        ..item
    };
    q.update(vec![next.clone()], 1003, false, None);
    assert_eq!(q.waiting.len(), 1);
    q.waiting.clear();
    assert!(q.update(vec![next], 1004, true, None).is_empty());
    q.update(
        vec![Stop {
            turn: Uuid::new_v4(),
            ..item
        }],
        1005,
        false,
        None,
    );
    assert!(q.update(vec![], TTL + 500, true, None).is_empty());
}
