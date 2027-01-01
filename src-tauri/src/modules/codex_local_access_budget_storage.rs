//! Per-key budget persistence and single-flight restore. The caller owns
//! routing decisions and how the restored counters enter the running gateway.
use super::merge_key_budget_usage;
use crate::models::codex_local_access::{CodexApiKeyBudgetUsage, CodexLocalAccessApiKey};
use crate::modules::{account, atomic_write::update_string_atomic};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::{Mutex as TokioMutex, Semaphore};

// Small per-key accounting snapshots are independent of display history and
// collection settings. Reads happen on first API use, never on account listing.
static BUDGET_RESTORED: std::sync::LazyLock<Mutex<HashSet<String>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashSet::new()));
static BUDGET_RESTORE_FLIGHTS: std::sync::LazyLock<
    Mutex<HashMap<String, std::sync::Weak<TokioMutex<()>>>>,
> = std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

fn key_budget_path(id: &str) -> Result<PathBuf, String> {
    // File names never interpolate externally supplied account/key identifiers.
    use sha2::{Digest, Sha256};
    Ok(account::get_data_dir()?
        .join("codex_key_budgets")
        .join(format!("{:x}.json", Sha256::digest(id.as_bytes()))))
}

fn save_key_budget_to_path(path: &Path, usage: &CodexApiKeyBudgetUsage) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    update_string_atomic(path, |current| {
        let mut usage = usage.clone();
        if let Some(current) = current {
            let previous: CodexApiKeyBudgetUsage =
                serde_json::from_str(current).map_err(|error| error.to_string())?;
            merge_key_budget_usage(&mut usage, &previous);
        }
        serde_json::to_string(&usage).map_err(|error| error.to_string())
    })
}

pub(super) fn save_collection_key_usage_to_path(
    path: &Path,
    snapshots: &[CodexLocalAccessApiKey],
) -> Result<(), String> {
    let snapshots: HashMap<_, _> = snapshots.iter().map(|key| (key.id.as_str(), key)).collect();
    // Request accounting owns only the counters. A late flush must not replay
    // routing settings or API key definitions captured before a user edit.
    update_string_atomic(path, |current| {
        let current = current.ok_or("API 服务配置文件不存在")?;
        let mut collection: Value = serde_json::from_str(current)
            .map_err(|error| format!("读取 API 服务配置失败: {error}"))?;
        let Some(keys) = collection
            .as_object_mut()
            .ok_or("API 服务配置应为 JSON 对象")?
            .get_mut("apiKeys")
        else {
            return Ok(current.to_owned());
        };
        let keys = keys.as_array_mut().ok_or("API 服务密钥列表格式错误")?;
        let mut changed = false;
        for key in keys {
            let Some(snapshot) = key
                .get("id")
                .and_then(Value::as_str)
                .and_then(|id| snapshots.get(id))
            else {
                continue;
            };
            let previous: CodexLocalAccessApiKey = serde_json::from_value(key.clone())
                .map_err(|error| format!("读取 API Key 用量失败: {error}"))?;
            if snapshot.token_used > previous.token_used {
                key["tokenUsed"] = json!(snapshot.token_used);
                changed = true;
            }
            let mut usage = previous.budget_usage.clone();
            merge_key_budget_usage(&mut usage, &snapshot.budget_usage);
            if usage != previous.budget_usage {
                key["budgetUsage"] =
                    serde_json::to_value(usage).map_err(|error| error.to_string())?;
                changed = true;
            }
        }
        if !changed {
            return Ok(current.to_owned());
        }
        serde_json::to_string_pretty(&collection).map_err(|error| error.to_string())
    })
}

pub(super) async fn persist_key_budget(
    id: String,
    usage: CodexApiKeyBudgetUsage,
) -> Result<(), String> {
    static IO: std::sync::LazyLock<Arc<Semaphore>> =
        std::sync::LazyLock::new(|| Arc::new(Semaphore::new(4)));
    let permit = IO
        .clone()
        .acquire_owned()
        .await
        .map_err(|error| error.to_string())?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        save_key_budget_to_path(&key_budget_path(&id)?, &usage)
    })
    .await
    .map_err(|error| error.to_string())?
}

pub(super) async fn restore<F, Fut>(id: &str, merge: F) -> Result<(), &'static str>
where
    F: FnOnce(CodexApiKeyBudgetUsage) -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    let restored = || BUDGET_RESTORED.lock().is_ok_and(|keys| keys.contains(id));
    if restored() {
        return Ok(());
    }
    let flight = {
        let mut flights = BUDGET_RESTORE_FLIGHTS
            .lock()
            .map_err(|_| "Budget accounting unavailable")?;
        flights.retain(|_, value| value.strong_count() > 0);
        let flight = flights
            .get(id)
            .and_then(std::sync::Weak::upgrade)
            .unwrap_or_else(|| Arc::new(TokioMutex::new(())));
        flights.insert(id.to_string(), Arc::downgrade(&flight));
        flight
    };
    let _guard = tokio::time::timeout(Duration::from_secs(3), flight.lock())
        .await
        .map_err(|_| "Budget accounting busy")?;
    if restored() {
        return Ok(());
    }
    let owned_id = id.to_string();
    let task = tokio::task::spawn_blocking(move || {
        let path = key_budget_path(&owned_id)?;
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str::<CodexApiKeyBudgetUsage>(&text)
                .map(Some)
                .map_err(|error| error.to_string()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    });
    let usage = tokio::time::timeout(Duration::from_secs(3), task)
        .await
        .map_err(|_| "Budget accounting read timed out")?
        .map_err(|_| "Budget accounting read failed")?
        .map_err(|_| "Budget accounting read failed")?;
    if let Some(usage) = usage {
        merge(usage).await;
    }
    if let Ok(mut restored) = BUDGET_RESTORED.lock() {
        restored.insert(id.to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_flush_keeps_newer_usage_and_a_failed_read_preserves_input() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("usage.json");
        let budget = |amount| CodexApiKeyBudgetUsage {
            lifetime_microusd: amount,
            ..Default::default()
        };
        save_key_budget_to_path(&path, &budget(12)).unwrap();
        save_key_budget_to_path(&path, &budget(4)).unwrap();
        let saved: CodexApiKeyBudgetUsage =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved.lifetime_microusd, 12);
        std::fs::write(&path, "not-json").unwrap();
        assert!(save_key_budget_to_path(&path, &budget(14)).is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "not-json");
    }
}
