//! Read T3 Code's built-in multi-provider `UsageSummary` via the live local
//! WebSocket RPC (`server.getUsageSummary`) and keep an offline disk snapshot
//! inside Cockpit Tools' own data directory.
//!
//! Strictly read-only against T3 Code: never mutates T3 settings, usage access
//! permissions, or T3's SQLite database.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use chrono::{Duration as ChronoDuration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::modules::{
    atomic_write, config, logger, t3code_instance,
    t3code_provider_bindings::{self, live::ProviderControl},
};

const USAGE_RPC_METHOD: &str = "server.getUsageSummary";
const USAGE_RPC_TIMEOUT: Duration = Duration::from_secs(25);
const USAGE_CACHE_FILE: &str = "t3code_usage_cache.json";
const MAX_CACHED_ENTRIES: usize = 32;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct T3CodeUsageQuery {
    #[serde(default)]
    pub instance_id: Option<String>,
    #[serde(default = "default_range_days")]
    pub range_days: u32,
    #[serde(default)]
    pub time_zone: Option<String>,
    #[serde(default)]
    pub since_day: Option<String>,
    #[serde(default)]
    pub until_day: Option<String>,
    #[serde(default)]
    pub since_time: Option<String>,
    #[serde(default)]
    pub until_time: Option<String>,
    #[serde(default)]
    pub provisional: bool,
    #[serde(default)]
    pub cache_only: bool,
}

fn default_range_days() -> u32 {
    30
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct T3CodeUsageResponse {
    pub instance_id: String,
    pub state_dir: String,
    pub t3_running: bool,
    pub live_connected: bool,
    pub from_cache: bool,
    pub fetched_at: Option<i64>,
    pub summary: Option<Value>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CachedUsageEntry {
    state_dir: String,
    fetched_at: i64,
    summary: Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedUsageCache {
    #[serde(default)]
    entries: HashMap<String, CachedUsageEntry>,
}

fn cache_file_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn normalize_range_days(days: u32) -> u32 {
    match days {
        0..=1 => 1,
        2..=7 => 7,
        8..=30 => 30,
        _ => 90,
    }
}

fn cache_key(instance_id: &str, range_days: u32) -> String {
    format!("{}:{}", instance_id, normalize_range_days(range_days))
}

fn usage_cache_path() -> Result<PathBuf, String> {
    Ok(config::get_data_dir()?.join(USAGE_CACHE_FILE))
}

fn read_cached_entry_from_path(path: &Path, key: &str) -> Option<CachedUsageEntry> {
    let _guard = cache_file_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let content = std::fs::read_to_string(path).ok()?;
    let cache: PersistedUsageCache = atomic_write::parse_json_with_auto_restore(path, &content).ok()?;
    cache.entries.get(key).cloned()
}

fn save_cached_entry_to_path(
    path: &Path,
    key: String,
    entry: CachedUsageEntry,
) -> Result<(), String> {
    let _guard = cache_file_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut cache: PersistedUsageCache = std::fs::read_to_string(path)
        .ok()
        .and_then(|content| atomic_write::parse_json_with_auto_restore(path, &content).ok())
        .unwrap_or_default();
    cache.entries.insert(key, entry);
    if cache.entries.len() > MAX_CACHED_ENTRIES {
        let mut ordered: Vec<(String, i64)> = cache
            .entries
            .iter()
            .map(|(k, v)| (k.clone(), v.fetched_at))
            .collect();
        ordered.sort_by_key(|(_, ts)| *ts);
        let drop_count = cache.entries.len().saturating_sub(MAX_CACHED_ENTRIES);
        for (old_key, _) in ordered.into_iter().take(drop_count) {
            cache.entries.remove(&old_key);
        }
    }
    let serialized = serde_json::to_string(&cache)
        .map_err(|error| format!("序列化 T3 用量缓存失败: {}", error))?;
    atomic_write::write_string_atomic(path, &serialized)
}

pub(crate) fn build_usage_summary_rpc_payload(query: &T3CodeUsageQuery) -> Value {
    let days = normalize_range_days(query.range_days);
    let now = Utc::now();
    let time_zone = query
        .time_zone
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("UTC");

    let until_day = query
        .until_day
        .as_deref()
        .map(str::trim)
        .filter(|value| value.len() == 10)
        .map(str::to_owned)
        .unwrap_or_else(|| now.format("%Y-%m-%d").to_string());

    let since_day = query
        .since_day
        .as_deref()
        .map(str::trim)
        .filter(|value| value.len() == 10)
        .map(str::to_owned)
        .unwrap_or_else(|| {
            let offset_days = if days <= 1 { 1 } else { i64::from(days - 1) };
            (now - ChronoDuration::days(offset_days))
                .format("%Y-%m-%d")
                .to_string()
        });

    let mut payload = json!({
        "sinceDay": since_day,
        "untilDay": until_day,
        "timeZone": time_zone,
        "resolution": if days <= 1 { "hour" } else { "day" },
        "awaitRefresh": !query.provisional,
        "provisional": query.provisional,
    });

    if days <= 1 {
        let until_time = query
            .until_time
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| now.to_rfc3339());
        let since_time = query
            .since_time
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| (now - ChronoDuration::hours(24)).to_rfc3339());
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("sinceTime".to_string(), Value::String(since_time));
            obj.insert("untilTime".to_string(), Value::String(until_time));
        }
    }

    payload
}

fn is_t3_instance_running(resolved_instance_id: &str) -> bool {
    let Ok(store) = t3code_instance::load_instance_store() else {
        return false;
    };
    if resolved_instance_id == "__default__" {
        return t3code_instance::resolve_pid(None, store.default_settings.last_pid).is_some();
    }
    store
        .instances
        .into_iter()
        .find(|item| item.id == resolved_instance_id)
        .and_then(|profile| {
            t3code_instance::resolve_pid(Some(Path::new(&profile.user_data_dir)), profile.last_pid)
        })
        .is_some()
}

pub async fn get_usage_summary(query: T3CodeUsageQuery) -> Result<T3CodeUsageResponse, String> {
    let requested_instance = query.instance_id.clone();
    let range_days = normalize_range_days(query.range_days);

    let (instance_id, state_dir, t3_running, cache_path, cached) =
        tokio::task::spawn_blocking(move || -> Result<_, String> {
            let (instance_id, state_dir) =
                t3code_provider_bindings::resolve_state_dir_for_t3_instance(
                    requested_instance.as_deref(),
                )?;
            let t3_running = is_t3_instance_running(&instance_id);
            let cache_path = usage_cache_path()?;
            let key = cache_key(&instance_id, range_days);
            let cached = read_cached_entry_from_path(&cache_path, &key);
            Ok((instance_id, state_dir, t3_running, cache_path, cached))
        })
        .await
        .map_err(|error| format!("读取 T3 用量状态失败: {}", error))??;

    let state_dir_str = state_dir.to_string_lossy().to_string();

    if query.cache_only {
        return Ok(T3CodeUsageResponse {
            instance_id,
            state_dir: state_dir_str,
            t3_running,
            live_connected: false,
            from_cache: cached.is_some(),
            fetched_at: cached.as_ref().map(|entry| entry.fetched_at),
            summary: cached.map(|entry| entry.summary),
            error: None,
        });
    }

    let connect_result = ProviderControl::connect(&instance_id, &state_dir).await;
    let mut control = match connect_result {
        Ok(Some(control)) => control,
        Ok(None) => {
            return Ok(T3CodeUsageResponse {
                instance_id,
                state_dir: state_dir_str,
                t3_running,
                live_connected: false,
                from_cache: cached.is_some(),
                fetched_at: cached.as_ref().map(|entry| entry.fetched_at),
                summary: cached.map(|entry| entry.summary),
                error: None,
            });
        }
        Err(error) => {
            logger::log_warn(&format!(
                "[T3 Code Usage] 无法连接运行中 T3 RPC ({}): {}",
                instance_id, error
            ));
            return Ok(T3CodeUsageResponse {
                instance_id,
                state_dir: state_dir_str,
                t3_running,
                live_connected: false,
                from_cache: cached.is_some(),
                fetched_at: cached.as_ref().map(|entry| entry.fetched_at),
                summary: cached.map(|entry| entry.summary),
                error: Some(error),
            });
        }
    };

    let payload = build_usage_summary_rpc_payload(&query);
    match control
        .call(USAGE_RPC_METHOD, payload, USAGE_RPC_TIMEOUT)
        .await
    {
        Ok(summary) => {
            let fetched_at = Utc::now().timestamp_millis();
            let key = cache_key(&instance_id, range_days);
            let entry = CachedUsageEntry {
                state_dir: state_dir_str.clone(),
                fetched_at,
                summary: summary.clone(),
            };
            let persist_path = cache_path.clone();
            if let Err(error) = tokio::task::spawn_blocking(move || {
                save_cached_entry_to_path(&persist_path, key, entry)
            })
            .await
            .unwrap_or_else(|error| Err(error.to_string()))
            {
                logger::log_warn(&format!("[T3 Code Usage] 写入本地缓存失败: {}", error));
            }
            Ok(T3CodeUsageResponse {
                instance_id,
                state_dir: state_dir_str,
                t3_running: true,
                live_connected: true,
                from_cache: false,
                fetched_at: Some(fetched_at),
                summary: Some(summary),
                error: None,
            })
        }
        Err(error) => {
            logger::log_warn(&format!(
                "[T3 Code Usage] 调用 server.getUsageSummary 失败 ({}): {}",
                instance_id, error
            ));
            Ok(T3CodeUsageResponse {
                instance_id,
                state_dir: state_dir_str,
                t3_running: true,
                live_connected: false,
                from_cache: cached.is_some(),
                fetched_at: cached.as_ref().map(|entry| entry.fetched_at),
                summary: cached.map(|entry| entry.summary),
                error: Some(error),
            })
        }
    }
}
