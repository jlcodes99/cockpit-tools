use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::modules::account_usage_attribution::{owner_at, snapshot, source_key};

use super::{pricing, read_snapshot_if_matching, resolve_storage_dir, run_coordinated_scan};

const PLATFORM: &str = "antigravity";

#[cfg(target_os = "windows")]
pub(crate) fn observe_desktop_usage() -> Vec<(String, String, u32)> {
    use crate::commands::antigravity_legacy_instance::active_accounts;
    use crate::modules::antigravity_desktop_isolation::instance_gemini_dir;

    if !crate::modules::tray_layout::is_platform_enabled(PLATFORM) {
        return Vec::new();
    }
    active_accounts()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|usage| {
            let root = if usage.is_default {
                super::get_default_antigravity_data_dir()
            } else {
                instance_gemini_dir(&usage.instance_id)
                    .ok()??
                    .join("antigravity")
            };
            Some((source_key(PLATFORM, &root)?, usage.account_id, usage.pid))
        })
        .collect()
}

#[cfg(any(not(target_os = "windows"), test))]
use crate::modules::instance_registry::AccountBindings;

#[cfg(any(not(target_os = "windows"), test))]
struct RunningClient<'a> {
    entries: &'a [(u32, Option<String>)],
    bindings: AccountBindings,
    default_dir: Option<std::path::PathBuf>,
}

#[cfg(not(target_os = "windows"))]
fn running_client<'a>(
    entries: &'a [(u32, Option<String>)],
    path: fn() -> Result<std::path::PathBuf, String>,
    default_dir: fn() -> Result<std::path::PathBuf, String>,
) -> Result<RunningClient<'a>, String> {
    let default_dir = default_dir().ok();
    let bindings = if entries.is_empty() {
        AccountBindings::default()
    } else {
        let named = entries
            .iter()
            .filter_map(|(_, dir)| dir.as_deref())
            .any(|dir| Some(std::path::Path::new(dir)) != default_dir.as_deref());
        crate::modules::instance_registry::account_bindings(&path()?, named)?
    };
    Ok(RunningClient {
        entries,
        bindings,
        default_dir,
    })
}

// The IDE and Desktop have independent bindings, but this usage directory
// has one timeline. A global "last account" or the lowest PID alone cannot
// tell which client owns a turn when different accounts are running.
#[cfg(any(not(target_os = "windows"), test))]
fn desktop_owner(current: Option<&str>, clients: [RunningClient<'_>; 2]) -> Option<(String, u32)> {
    let mut observed: Option<(String, u32)> = None;
    for RunningClient {
        entries,
        bindings,
        default_dir,
    } in clients
    {
        let settings = bindings.default;
        let default_owner = if settings.follow_local_account {
            current
        } else {
            settings.bind_account_id.as_deref().or(current)
        };
        for (pid, path) in entries.iter().filter(|(pid, _)| *pid > 0) {
            let owner = match path.as_deref().map(std::path::Path::new) {
                None => default_owner,
                Some(dir) if Some(dir) == default_dir.as_deref() => default_owner,
                Some(dir) => bindings.named.get(dir).and_then(Option::as_deref),
            }
            .filter(|id| !id.trim().is_empty())?;
            match &mut observed {
                Some((previous, _)) if previous != owner => return None,
                Some((_, primary)) => *primary = (*primary).min(*pid),
                None => observed = Some((owner.to_owned(), *pid)),
            }
        }
    }
    observed
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn observe_desktop_usage() -> Vec<(String, String, u32)> {
    use crate::modules::{antigravity_legacy_instance as desktop, instance as ide};
    if !crate::modules::tray_layout::is_platform_enabled(PLATFORM) {
        return Vec::new();
    }
    let ide_entries = crate::modules::process::collect_antigravity_process_entries();
    let desktop_entries = crate::modules::process::collect_antigravity_legacy_process_entries();
    if ide_entries.is_empty() && desktop_entries.is_empty() {
        return Vec::new();
    }
    let ide = running_client(
        &ide_entries,
        ide::instances_path,
        ide::get_default_user_data_dir,
    );
    let desktop = running_client(
        &desktop_entries,
        desktop::instances_path,
        desktop::get_default_user_data_dir,
    );
    let (ide, desktop) = match (ide, desktop) {
        (Ok(ide), Ok(desktop)) => (ide, desktop),
        (Err(reason), _) | (_, Err(reason)) => {
            crate::modules::logger::log_warn(&format!(
                "[Antigravity] usage bindings unavailable: {reason}"
            ));
            return Vec::new();
        }
    };
    let current = crate::modules::account::get_current_account_id()
        .ok()
        .flatten();
    let Some((account_id, pid)) = desktop_owner(current.as_deref(), [ide, desktop]) else {
        return Vec::new();
    };
    let root = super::scanner::get_default_antigravity_data_dir();
    let Some(key) = source_key(PLATFORM, &root) else {
        return Vec::new();
    };
    vec![(key, account_id, pid)]
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AccountWindow {
    account_id: String,
    window_key: String,
    start_at: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AccountWindowCost {
    account_id: String,
    window_key: String,
    start_at: i64,
    estimated_cost_usd: f64,
}

fn quota_windows(model: &str) -> &'static [&'static str] {
    if model.starts_with("claude-") || model == "gpt-oss-120b-medium" {
        &["claude:5h", "claude:weekly"]
    } else if model.starts_with("gemini-") && model.contains("carbon") {
        &["carbon:weekly"]
    } else if model.starts_with("gemini-") {
        &["gemini:5h", "gemini:weekly"]
    } else {
        &[]
    }
}

pub(crate) fn query_account_window_costs(
    windows: Vec<AccountWindow>,
) -> Result<Vec<AccountWindowCost>, String> {
    let now = chrono::Utc::now().timestamp_millis();
    if windows.len() > 4096
        || windows.iter().any(|window| {
            window.account_id.is_empty()
                || window.account_id.len() > 256
                || !matches!(
                    window.window_key.as_str(),
                    "gemini:5h" | "gemini:weekly" | "claude:5h" | "claude:weekly" | "carbon:weekly"
                )
                || !(now - 8 * 86_400_000..=now).contains(&window.start_at)
        })
    {
        return Err("Invalid Antigravity quota windows".into());
    }
    let spans = snapshot(PLATFORM)?;
    if windows.is_empty() || spans.is_empty() {
        return Ok(Vec::new());
    }
    let mut amounts = HashMap::new();
    for window in &windows {
        amounts.insert(
            (window.account_id.as_str(), window.window_key.as_str()),
            (window.start_at, None::<f64>),
        );
    }

    let storage_dir = resolve_storage_dir()?;
    let entry = read_snapshot_if_matching(&storage_dir);
    if entry
        .as_ref()
        .is_none_or(|entry| entry.completed_at.elapsed() >= Duration::from_secs(60))
    {
        schedule_scan(storage_dir);
    }
    let Some(entry) = entry else {
        return Ok(Vec::new());
    };
    let scan = &entry.scan;
    let oldest_window_start = windows
        .iter()
        .map(|window| window.start_at)
        .min()
        .unwrap_or(now);
    let mut keys = HashMap::new();
    for conversation in &scan.conversations {
        let root = scan
            .companion_data_dirs
            .get(&conversation.summary.conversation_id)
            .map(AsRef::as_ref)
            .unwrap_or(scan.data_dir.as_path());
        let root_spans = keys
            .entry(root)
            .or_insert_with(|| source_key(PLATFORM, root).and_then(|key| spans.get(&key)));
        let Some(root_spans) = root_spans else {
            continue;
        };
        for turn in &conversation.turn_groups {
            let Some(to) = turn.max_ts_ms else {
                continue;
            };
            let window_keys = quota_windows(&turn.model_id);
            if turn.exact_turn_count == 0 || to < oldest_window_start || window_keys.is_empty() {
                continue;
            }
            // A minute bucket may contain several requests. Never assign a
            // whole bucket across a switch or an account reset boundary.
            let from = if turn.exact_turn_count + turn.estimated_turn_count > 1 {
                to.div_euclid(60_000) * 60_000
            } else {
                to
            };
            let Some(owner) = owner_at(root_spans, from, to) else {
                continue;
            };
            let cost = pricing::estimate_exact_cost_usd_at(&turn.model_id, &turn.exact, Some(to)).0;
            for key in window_keys {
                if let Some((start, amount)) = amounts.get_mut(&(owner, *key)) {
                    if from >= *start {
                        *amount.get_or_insert(0.0) += cost;
                    }
                }
            }
        }
    }
    Ok(amounts
        .into_iter()
        .filter_map(|((account_id, window_key), (start_at, amount))| {
            Some(AccountWindowCost {
                account_id: account_id.into(),
                window_key: window_key.into(),
                start_at,
                estimated_cost_usd: amount?,
            })
        })
        .collect())
}

#[cfg(test)]
#[test]
fn account_window_usage_respects_antigravity_quota_pools() {
    assert_eq!(
        quota_windows("gemini-4-hydrogen-high"),
        ["gemini:5h", "gemini:weekly"]
    );
    assert_eq!(quota_windows("gemini-4-carbon-high"), ["carbon:weekly"]);
    assert_eq!(
        quota_windows("claude-sonnet-5-5-high"),
        ["claude:5h", "claude:weekly"]
    );
    assert_eq!(
        quota_windows("gpt-oss-120b-medium"),
        ["claude:5h", "claude:weekly"]
    );
    assert!(quota_windows("unknown").is_empty());
}

#[cfg(test)]
#[test]
fn desktop_usage_observes_only_a_unique_live_binding() {
    fn client<'a>(entries: &'a [(u32, Option<String>)], id: Option<&str>) -> RunningClient<'a> {
        let mut bindings = AccountBindings::default();
        bindings.default.follow_local_account = id.is_none();
        bindings.default.bind_account_id = id.map(str::to_owned);
        RunningClient {
            entries,
            bindings,
            default_dir: Some("/app/default".into()),
        }
    }
    let inactive = || client(&[], None);
    let owner = |clients| desktop_owner(Some("global"), clients);
    assert_eq!(owner([inactive(), inactive()]), None);
    assert_eq!(
        owner([inactive(), client(&[(94255, None)], Some("desktop"))]),
        Some(("desktop".into(), 94255))
    );
    assert_eq!(
        owner([client(&[(12000, None)], None), inactive()]),
        Some(("global".into(), 12000))
    );
    let desktop_entries = [(94255, Some("/app/default".into())), (0, None)];
    for other in ["desktop", "ide"] {
        let selected = owner([
            client(&[(42000, None), (18000, None)], Some("ide")),
            client(&desktop_entries, Some(other)),
        ]);
        assert_eq!(selected, (other == "ide").then_some(("ide".into(), 18000)));
    }
    let named = [(9, Some("/app/child".into()))];
    let mut child = client(&named, Some("desktop"));
    child
        .bindings
        .named
        .insert("/app/child".into(), Some("named".into()));
    assert_eq!(owner([inactive(), child]), Some(("named".into(), 9)));
    assert_eq!(owner([inactive(), client(&named, Some("desktop"))]), None);
}

fn schedule_scan(storage_dir: std::path::PathBuf) {
    static SCAN: Mutex<Option<Instant>> = Mutex::new(None);
    if !crate::modules::process_memory::background_work_allowed() {
        return;
    }
    let Ok(mut last) = SCAN.try_lock() else {
        return;
    };
    if last.is_some_and(|last| last.elapsed() < Duration::from_secs(60)) {
        return;
    }
    *last = Some(Instant::now());
    tokio::task::spawn_blocking(move || {
        let Ok(_running) = SCAN.lock() else { return };
        if let Err(error) = run_coordinated_scan(storage_dir, false, false) {
            crate::modules::logger::log_warn(&format!("[Antigravity Account Usage] {error}"));
        }
    });
}
