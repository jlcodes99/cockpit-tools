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
    total_tokens: u64,
    turns: usize,
}

#[derive(Clone, Copy, Default)]
struct WindowUsage {
    total_tokens: u64,
    turns: usize,
    cost: f64,
}

#[derive(Default)]
pub(super) struct WindowIndex {
    by_account: HashMap<String, HashMap<&'static str, Vec<(i64, WindowUsage)>>>,
}

impl WindowIndex {
    fn add(&mut self, owner: &str, key: &'static str, at: i64, sample: WindowUsage) {
        let windows = match self.by_account.get_mut(owner) {
            Some(existing) => existing,
            None => self.by_account.entry(owner.to_owned()).or_default(),
        };
        windows.entry(key).or_default().push((at, sample));
    }

    fn finish(&mut self) {
        for series in self.by_account.values_mut().flat_map(|groups| groups.values_mut()) {
            series.sort_unstable_by_key(|(at, _)| *at);
            let mut total = WindowUsage::default();
            for (_, value) in series.iter_mut().rev() {
                total.total_tokens = total.total_tokens.saturating_add(value.total_tokens);
                total.turns = total.turns.saturating_add(value.turns);
                total.cost += value.cost;
                *value = total;
            }
        }
    }

    fn read(&self, window: AccountWindow) -> Option<AccountWindowCost> {
        let series = self.by_account.get(&window.account_id)?.get(window.window_key.as_str())?;
        let (_, amount) = series.get(series.partition_point(|(at, _)| *at < window.start_at))?;
        Some(AccountWindowCost {
            account_id: window.account_id, window_key: window.window_key, start_at: window.start_at,
            estimated_cost_usd: amount.cost, total_tokens: amount.total_tokens, turns: amount.turns,
        })
    }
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
    if windows.is_empty() {
        return Ok(Vec::new());
    }
    let spans = snapshot(PLATFORM)?;
    if spans.is_empty() {
        return Ok(Vec::new());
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
    // One index per immutable scan, shared by page, filter and view changes.
    // It only contains exact turns fully inside a confirmed ownership span.
    let index = entry.window_usage.get_or_init(|| build_window_index(&entry.scan, &spans, now));
    Ok(windows.into_iter().filter_map(|window| index.read(window)).collect())
}

fn build_window_index(
    scan: &super::types::ScanResult,
    spans: &crate::modules::account_usage_attribution::Spans,
    now: i64,
) -> WindowIndex {
    let mut index = WindowIndex::default();
    let oldest_window_start = now - 8 * 86_400_000;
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
                index.add(owner, key, from, WindowUsage {
                    total_tokens: turn.exact.total_tokens,
                    turns: turn.exact_turn_count,
                    cost,
                });
            }
        }
    }
    index.finish();
    index
}

#[cfg(test)]
#[test]
fn account_window_index_uses_the_real_reset_and_keeps_unattributed_usage_unknown() {
    let mut index = WindowIndex::default();
    for (account, at, tokens) in [("a", 300, 50), ("a", 99, 100), ("b", 110, 500), ("a", 100, 200)] {
        index.add(account, "gemini:weekly", at, WindowUsage { total_tokens: tokens, turns: 1, cost: 0.5 });
    }
    index.finish();
    let read = |id: &str, key: &str, at| index.read(AccountWindow {
        account_id: id.into(), window_key: key.into(), start_at: at,
    });
    let a = read("a", "gemini:weekly", 100).unwrap();
    assert_eq!((a.total_tokens, a.turns, a.estimated_cost_usd), (250, 2, 1.));
    assert_eq!(read("b", "gemini:weekly", 100).unwrap().total_tokens, 500);
    assert!(read("unknown", "gemini:weekly", 100).is_none());
    assert!(read("a", "gemini:weekly", 301).is_none());
    assert!(read("a", "claude:weekly", 100).is_none());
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
        } else if let Some(app) = crate::get_app_handle() {
            use tauri::Emitter;
            if let Err(error) = app.emit("antigravity:account-usage-ready", ()) {
                crate::modules::logger::log_warn(&format!("[Antigravity Account Usage] {error}"));
            }
        }
    });
}
