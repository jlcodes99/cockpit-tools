//! Antigravity local token usage module.
//!
//! Scans the primary Antigravity data directory and managed instance data read-only,
//! caching file fingerprints inside Cockpit Tools' own data folder (`antigravity_token_usage/`).
//!
//! Concurrency design:
//! - `SNAPSHOT_STORE` (`RwLock<Option<SnapshotEntry>>`): Lock-free/shared read path for
//!   `query_token_usage` and `get_conversation_detail` — NEVER blocked by an active background scan
//!   once a snapshot exists!
//! - `SCAN_COORDINATOR` (`Mutex<Option<ScannerState>>`): Single-flight scan serializer that
//!   coalesces concurrent or back-to-back incremental `sync_token_usage(false)` requests within
//!   `RECENT_SCAN_REUSE_WINDOW`.

mod account_cost;
pub mod aggregator;
pub mod audit;
#[cfg(test)]
mod isolated_tests;
mod jsonl;
pub mod models;
mod orca_roots;
mod overview_cache;
pub mod pricing;
pub mod protobuf;
pub mod quota_calibration;
pub mod rehydrate;
pub mod scanner;
mod t3_roots;
pub mod types;
pub(crate) use account_cost::{
    observe_desktop_usage, query_account_window_costs, AccountWindow, AccountWindowCost,
};
pub use quota_calibration::{
    analyze_quota_capacity, QuotaCalibrationRequest, QuotaCalibrationResponse,
};

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::modules::account;

use self::aggregator::{aggregate_dashboard, query_conversation_list};
use self::audit::{finalize_companion_scan, merge_companion_scan, resolve_companion_cli_data_dir};
use self::rehydrate::{get_rehydrate_status, set_rehydrate_enabled};
use self::scanner::{
    build_conversation_detail, get_default_antigravity_data_dir, AntigravityScanner,
};
use self::types::{
    AntigravityRehydrateStatus, AntigravityTokenUsageSettings, ClientSourceKind,
    ConversationDetailResponse, DashboardBundleResponse, DashboardQueryRequest, ScanResult,
};

const STORAGE_SUBDIR: &str = "antigravity_token_usage";
const SETTINGS_FILE_NAME: &str = "settings.json";
const RECENT_SCAN_REUSE_WINDOW: Duration = Duration::from_millis(2_500);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedTokenUsageSettings {
    #[serde(default)]
    retain_deleted: bool,
    #[serde(default)]
    custom_data_dir: Option<String>,
}

#[derive(Clone)]
struct SnapshotEntry {
    storage_dir: PathBuf,
    custom_data_dir: Option<String>,
    completed_at: Instant,
    scan: Arc<ScanResult>,
}

struct ScannerState {
    storage_dir: PathBuf,
    custom_data_dir: Option<String>,
    scanner: AntigravityScanner,
    cli_scanner: Option<AntigravityScanner>,
    isolated_scanners: HashMap<PathBuf, AntigravityScanner>,
    #[cfg(target_os = "windows")]
    instance_scanners: HashMap<PathBuf, AntigravityScanner>,
}

fn create_cli_scanner(
    custom_data_dir: Option<&str>,
    storage_dir: &Path,
) -> Option<AntigravityScanner> {
    if custom_data_dir.is_some() {
        return None;
    }
    let primary_dir = get_default_antigravity_data_dir();
    let cli_dir = resolve_companion_cli_data_dir(&primary_dir)?;
    Some(AntigravityScanner::new(
        Some(cli_dir),
        storage_dir.join("cli_cache"),
        true,
    ))
}

fn scan_with_companions(state: &mut ScannerState, rebuild: bool) -> ScanResult {
    if state.cli_scanner.is_none() {
        state.cli_scanner =
            create_cli_scanner(state.custom_data_dir.as_deref(), &state.storage_dir);
    }
    if state.custom_data_dir.is_some() {
        state.isolated_scanners.clear();
        return state.scanner.scan(rebuild, true);
    }
    let mut primary = state
        .scanner
        .scan_for_merge(rebuild, state.cli_scanner.is_none());
    #[cfg(target_os = "windows")]
    scan_windows_instance_roots(state, &mut primary, rebuild);
    if let Some(ref mut cli_sc) = state.cli_scanner {
        cli_sc.retain_deleted = state.scanner.retain_deleted;
        let cli_res = cli_sc.scan_for_merge(rebuild, false);
        merge_companion_scan(&mut primary, cli_res, ClientSourceKind::Cli);
    }
    scan_isolated_roots(
        state,
        &mut primary,
        rebuild,
        t3_roots::discover_t3_data_dirs(),
        orca_roots::discover_orca_data_dirs(),
    );
    finalize_companion_scan(&mut primary);
    primary
}

/// Reconcile T3 profiles and Orca slots together so aliases are scanned just once.
fn scan_isolated_roots(
    state: &mut ScannerState,
    primary: &mut ScanResult,
    rebuild: bool,
    (t3, mut warnings): (Vec<PathBuf>, Vec<String>),
    (orca, orca_warnings): (Vec<PathBuf>, Vec<String>),
) {
    if state.custom_data_dir.is_some() {
        state.isolated_scanners.clear();
        return;
    }
    warnings.extend(orca_warnings);
    let incomplete = !warnings.is_empty();
    if let Some(error) = warnings.first() {
        primary
            .scan
            .discovery_error
            .get_or_insert_with(|| error.clone());
    }
    primary.scan.warnings.extend(warnings);
    let mut visited = HashSet::new();
    if let Ok(path) = primary.data_dir.canonicalize() {
        visited.insert(path);
    }
    for path in primary.companion_data_dirs.values() {
        if let Ok(path) = path.canonicalize() {
            visited.insert(path);
        }
    }
    for path in &primary.scan.instance_data_dirs {
        if let Ok(path) = Path::new(path).canonicalize() {
            visited.insert(path);
        }
    }
    // Include the official CLI root even if it contributed no conversations.
    if let Some(path) = resolve_companion_cli_data_dir(&primary.data_dir) {
        if let Ok(path) = path.canonicalize() {
            visited.insert(path);
        }
    }
    let mut active = HashSet::new();
    let roots = t3
        .into_iter()
        .map(|root| (root, "t3_cache"))
        .chain(orca.into_iter().map(|root| (root, "orca_cache")));
    for (root, cache) in roots {
        if !visited.insert(root.clone()) {
            continue;
        }
        active.insert(root.clone());
        let scanner = state
            .isolated_scanners
            .entry(root.clone())
            .or_insert_with(|| {
                AntigravityScanner::new(Some(root), state.storage_dir.join(cache), true)
            });
        scanner.retain_deleted = state.scanner.retain_deleted;
        merge_companion_scan(
            primary,
            scanner.scan_for_merge(rebuild, false),
            ClientSourceKind::Cli,
        );
    }
    if !incomplete {
        state
            .isolated_scanners
            .retain(|root, _| active.contains(root));
    }
}

#[cfg(target_os = "windows")]
fn scan_windows_instance_roots(state: &mut ScannerState, primary: &mut ScanResult, rebuild: bool) {
    use super::{antigravity_desktop_isolation, antigravity_legacy_instance};

    let mut incomplete = false;
    let mut warn = |primary: &mut ScanResult, error: String| {
        incomplete = true;
        primary
            .scan
            .discovery_error
            .get_or_insert_with(|| error.clone());
        primary.scan.warnings.push(error);
    };
    let instances = match antigravity_legacy_instance::load_instance_store() {
        Ok(store) => store.instances,
        Err(error) => {
            warn(primary, format!("Antigravity instance data: {error}"));
            return;
        }
    };
    let mut visited = HashSet::new();
    if let Ok(path) = primary.data_dir.canonicalize() {
        visited.insert(path);
    }
    let mut active_scanners = HashSet::new();
    for instance in instances {
        let gemini = match antigravity_desktop_isolation::instance_gemini_dir(&instance.id) {
            Ok(Some(path)) => path,
            Ok(None) => continue,
            Err(error) => {
                warn(primary, format!("{}: {error}", instance.name));
                continue;
            }
        };
        let root = gemini.join("antigravity");
        let canonical = match root.canonicalize() {
            Ok(path) => path,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                warn(primary, format!("{}: {error}", root.display()));
                continue;
            }
        };
        if !visited.insert(canonical.clone()) {
            continue;
        }
        active_scanners.insert(canonical.clone());
        let scanner = state.instance_scanners.entry(canonical).or_insert_with(|| {
            AntigravityScanner::new(
                Some(root),
                state.storage_dir.join("instance_cache").join(&instance.id),
                true,
            )
        });
        scanner.retain_deleted = state.scanner.retain_deleted;
        merge_companion_scan(
            primary,
            scanner.scan_for_merge(rebuild, false),
            ClientSourceKind::Desktop,
        );
    }
    if !incomplete {
        state
            .instance_scanners
            .retain(|path, _| active_scanners.contains(path));
    }
}

static SNAPSHOT_STORE: OnceLock<RwLock<Option<SnapshotEntry>>> = OnceLock::new();
static SCAN_COORDINATOR: OnceLock<Mutex<Option<ScannerState>>> = OnceLock::new();

fn snapshot_lock() -> &'static RwLock<Option<SnapshotEntry>> {
    SNAPSHOT_STORE.get_or_init(|| RwLock::new(None))
}

fn coordinator_lock() -> &'static Mutex<Option<ScannerState>> {
    SCAN_COORDINATOR.get_or_init(|| Mutex::new(None))
}

fn sanitize_custom_dir(raw: Option<&str>) -> Option<String> {
    raw.and_then(|s| {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

fn resolve_storage_dir() -> Result<PathBuf, String> {
    Ok(account::get_data_dir()?.join(STORAGE_SUBDIR))
}

fn read_persisted_settings(storage_dir: &Path) -> PersistedTokenUsageSettings {
    load_scan_settings(storage_dir).unwrap_or_default()
}

// A transient settings error must not turn a retention-enabled scan into a purge.
fn load_scan_settings(storage_dir: &Path) -> Result<PersistedTokenUsageSettings, String> {
    match fs::read_to_string(storage_dir.join(SETTINGS_FILE_NAME)) {
        Ok(raw) => serde_json::from_str(&raw).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
        Err(e) => Err(e.to_string()),
    }
}

fn write_persisted_settings(
    storage_dir: &Path,
    settings: &PersistedTokenUsageSettings,
) -> Result<(), String> {
    fs::create_dir_all(storage_dir).map_err(|e| format!("Failed to create settings dir: {e}"))?;
    let mut raw = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("Failed to serialize settings: {e}"))?;
    raw.push('\n');

    let dest = storage_dir.join(SETTINGS_FILE_NAME);
    let tmp = storage_dir.join(format!(
        ".{SETTINGS_FILE_NAME}.tmp-{}-{}",
        std::process::id(),
        Utc::now().timestamp_subsec_nanos()
    ));
    let res = (|| -> std::io::Result<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(raw.as_bytes())?;
        f.sync_all()?;
        drop(f);
        if fs::rename(&tmp, &dest).is_err() {
            let _ = fs::remove_file(&dest);
            fs::rename(&tmp, &dest)?;
        }
        Ok(())
    })();
    if let Err(err) = res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Failed to persist settings: {err}"));
    }
    Ok(())
}

fn build_settings_snapshot(custom_data_dir: Option<&str>) -> AntigravityTokenUsageSettings {
    let clean_custom = sanitize_custom_dir(custom_data_dir);
    let default_dir = get_default_antigravity_data_dir()
        .to_string_lossy()
        .to_string();
    let (effective_data_dir, is_custom_data_dir) = match &clean_custom {
        Some(custom) => (custom.clone(), true),
        None => (default_dir.clone(), false),
    };
    AntigravityTokenUsageSettings {
        retain_deleted: resolve_storage_dir().is_ok_and(|dir| read_persisted_settings(&dir).retain_deleted),
        custom_data_dir: clean_custom,
        effective_data_dir,
        default_data_dir: default_dir,
        is_custom_data_dir,
        rehydrate: get_rehydrate_status(),
    }
}

fn build_bundle(
    scan: &ScanResult,
    custom_data_dir: Option<&str>,
    query: Option<&DashboardQueryRequest>,
) -> DashboardBundleResponse {
    let agg = aggregate_dashboard(scan, query, Utc::now());
    let conversations = query_conversation_list(&agg.filtered_conversations, query);
    let settings = build_settings_snapshot(custom_data_dir);
    DashboardBundleResponse {
        summary: agg.summary,
        conversations,
        settings,
    }
}

fn read_snapshot_if_matching(storage_dir: &Path) -> Option<SnapshotEntry> {
    let guard = snapshot_lock().read().ok()?;
    guard
        .as_ref()
        .filter(|entry| entry.storage_dir == storage_dir)
        .cloned()
}

fn run_coordinated_scan(
    storage_dir: PathBuf,
    rebuild: bool,
    reuse_if_any: bool,
) -> Result<SnapshotEntry, String> {
    let wait_started = Instant::now();

    if !rebuild {
        if let Some(existing) = read_snapshot_if_matching(&storage_dir) {
            if reuse_if_any || existing.completed_at.elapsed() <= RECENT_SCAN_REUSE_WINDOW {
                return Ok(existing);
            }
        }
    }

    let mut coord_guard = coordinator_lock()
        .lock()
        .map_err(|_| "Antigravity token usage scan lock poisoned".to_string())?;

    // Single-flight check after acquiring `SCAN_COORDINATOR`: if another caller just finished
    // scanning while we waited, reuse that fresh snapshot instead of scanning a second time!
    if !rebuild {
        if let Some(existing) = read_snapshot_if_matching(&storage_dir) {
            if reuse_if_any
                || existing.completed_at >= wait_started
                || existing.completed_at.elapsed() <= RECENT_SCAN_REUSE_WINDOW
            {
                return Ok(existing);
            }
        }
    }

    let persisted = load_scan_settings(&storage_dir)?;
    let state = coord_guard.get_or_insert_with(|| {
        let custom = sanitize_custom_dir(persisted.custom_data_dir.as_deref());
        let cli_scanner = create_cli_scanner(custom.as_deref(), &storage_dir);
        ScannerState {
            storage_dir: storage_dir.clone(),
            custom_data_dir: custom.clone(),
            scanner: AntigravityScanner::new(custom.map(PathBuf::from), storage_dir.clone(), true),
            cli_scanner,
            isolated_scanners: HashMap::new(),
            #[cfg(target_os = "windows")]
            instance_scanners: HashMap::new(),
        }
    });

    if state.storage_dir != storage_dir {
        let custom = sanitize_custom_dir(persisted.custom_data_dir.as_deref());
        state.storage_dir = storage_dir.clone();
        state.custom_data_dir = custom.clone();
        state.scanner =
            AntigravityScanner::new(custom.map(PathBuf::from), storage_dir.clone(), true);
        state.cli_scanner = create_cli_scanner(state.custom_data_dir.as_deref(), &storage_dir);
        state.isolated_scanners.clear();
        #[cfg(target_os = "windows")]
        state.instance_scanners.clear();
    }

    state.scanner.retain_deleted = persisted.retain_deleted;
    let scan = Arc::new(scan_with_companions(state, rebuild));
    if let Some(error) = &scan.scan.discovery_error {
        // Keep the existing complete snapshot, including its workspace labels
        // and companion roots. A cold query can still show saved conversations.
        if !reuse_if_any
            || scan.conversations.is_empty()
            || read_snapshot_if_matching(&storage_dir).is_some()
        {
            return Err(error.clone());
        }
        return Ok(SnapshotEntry {
            storage_dir,
            custom_data_dir: state.custom_data_dir.clone(),
            completed_at: Instant::now(),
            scan,
        });
    }
    let entry = SnapshotEntry {
        storage_dir,
        custom_data_dir: state.custom_data_dir.clone(),
        completed_at: Instant::now(),
        scan,
    };

    if let Ok(mut snap_guard) = snapshot_lock().write() {
        *snap_guard = Some(entry.clone());
    }

    Ok(entry)
}

/// Fast lock-free query: uses in-memory `Arc<ScanResult>` immediately when available
/// (never waiting on a concurrent background `sync`), or runs/joins a single initial scan.
pub fn query_token_usage(
    query: Option<DashboardQueryRequest>,
) -> Result<DashboardBundleResponse, String> {
    let storage_dir = resolve_storage_dir()?;
    if let Some(entry) = read_snapshot_if_matching(&storage_dir) {
        return Ok(bundle_and_cache_overview(&entry, query.as_ref()));
    }
    let entry = run_coordinated_scan(storage_dir, false, true)?;
    Ok(bundle_and_cache_overview(&entry, query.as_ref()))
}

pub fn read_cached_usage_overview(preset: &str) -> Result<Option<types::KpiSummary>, String> {
    Ok(overview_cache::read_overview(
        &resolve_storage_dir()?,
        preset,
    ))
}

fn bundle_and_cache_overview(
    entry: &SnapshotEntry,
    query: Option<&DashboardQueryRequest>,
) -> DashboardBundleResponse {
    let bundle = build_bundle(&entry.scan, entry.custom_data_dir.as_deref(), query);
    if entry.scan.scan.discovery_error.is_none() {
        overview_cache::save_overview(&entry.storage_dir, query, &bundle);
    }
    bundle
}

/// Incremental WAL-aware sync, with a full rescan only on explicit rebuild.
pub fn sync_token_usage(
    rebuild: bool,
    query: Option<DashboardQueryRequest>,
) -> Result<DashboardBundleResponse, String> {
    let storage_dir = resolve_storage_dir()?;
    let entry = run_coordinated_scan(storage_dir, rebuild, false)?;
    Ok(bundle_and_cache_overview(&entry, query.as_ref()))
}

/// Extracts full per-turn breakdown for a single conversation on demand (~1–2 ms) without blocking scans.
pub fn get_conversation_detail(
    conversation_id: &str,
) -> Result<ConversationDetailResponse, String> {
    let id = conversation_id.trim();
    if id.is_empty() {
        return Err("conversation_id is required".to_string());
    }
    let storage_dir = resolve_storage_dir()?;
    let entry = match read_snapshot_if_matching(&storage_dir) {
        Some(hit) => hit,
        None => run_coordinated_scan(storage_dir, false, true)?,
    };
    let conversation = build_conversation_detail(&entry.scan, id)?;
    Ok(ConversationDetailResponse {
        scan: entry.scan.scan.clone(),
        conversation,
    })
}

pub fn get_token_usage_settings() -> Result<AntigravityTokenUsageSettings, String> {
    let storage_dir = resolve_storage_dir()?;
    if let Some(entry) = read_snapshot_if_matching(&storage_dir) {
        return Ok(build_settings_snapshot(entry.custom_data_dir.as_deref()));
    }
    let persisted = read_persisted_settings(&storage_dir);
    Ok(build_settings_snapshot(
        persisted.custom_data_dir.as_deref(),
    ))
}

pub fn set_custom_data_dir(
    retain_deleted: Option<bool>,
    custom_dir: Option<String>,
    query: Option<DashboardQueryRequest>,
) -> Result<DashboardBundleResponse, String> {
    let storage_dir = resolve_storage_dir()?;
    let next_custom = sanitize_custom_dir(custom_dir.as_deref());

    let mut coord_guard = coordinator_lock()
        .lock()
        .map_err(|_| "Antigravity token usage scan lock poisoned".to_string())?;

    let mut settings = load_scan_settings(&storage_dir)?;
    if let Some(keep) = retain_deleted {
        settings.retain_deleted = keep;
    }
    settings.custom_data_dir = next_custom.clone();
    write_persisted_settings(&storage_dir, &settings)?;
    let scanner = AntigravityScanner::new(
        next_custom.clone().map(PathBuf::from),
        storage_dir.clone(),
        true,
    );
    let cli_scanner = create_cli_scanner(next_custom.as_deref(), &storage_dir);
    let mut next_state = ScannerState {
        storage_dir: storage_dir.clone(),
        custom_data_dir: next_custom.clone(),
        scanner,
        cli_scanner,
        isolated_scanners: HashMap::new(),
        #[cfg(target_os = "windows")]
        instance_scanners: HashMap::new(),
    };
    next_state.scanner.retain_deleted = settings.retain_deleted;
    let scan = Arc::new(scan_with_companions(&mut next_state, false));
    *coord_guard = Some(next_state);

    let entry = SnapshotEntry {
        storage_dir,
        custom_data_dir: next_custom,
        completed_at: Instant::now(),
        scan,
    };
    if let Ok(mut snap_guard) = snapshot_lock().write() {
        *snap_guard = Some(entry.clone());
    }
    drop(coord_guard);

    Ok(build_bundle(
        &entry.scan,
        entry.custom_data_dir.as_deref(),
        query.as_ref(),
    ))
}

pub fn toggle_rehydrate_hook(enabled: bool) -> Result<AntigravityRehydrateStatus, String> {
    set_rehydrate_enabled(enabled)
}
