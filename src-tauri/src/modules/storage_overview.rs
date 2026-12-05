//! Read-only accounting of the Cockpit data root and its managed instances.
#[cfg(unix)]
use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Mutex,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::{account, atomic_write, instance_storage_cleanup::is_link, logger};

const CACHE_FILE: &str = "storage-overview-v1.json";
const MAX_CACHE_BYTES: u64 = 2 * 1024 * 1024;
static SCAN: Mutex<()> = Mutex::new(());
static CANCEL_GENERATION: AtomicU64 = AtomicU64::new(0);

#[derive(Copy, Clone)]
enum Kind {
    Worktrees,
    Sessions,
    Runtimes,
    Caches,
    Other,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StorageSizes {
    worktrees: u64,
    sessions: u64,
    runtimes: u64,
    caches: u64,
    other: u64,
}

impl StorageSizes {
    fn add(&mut self, kind: Kind, bytes: u64) {
        let total = match kind {
            Kind::Worktrees => &mut self.worktrees,
            Kind::Sessions => &mut self.sessions,
            Kind::Runtimes => &mut self.runtimes,
            Kind::Caches => &mut self.caches,
            Kind::Other => &mut self.other,
        };
        *total = total.saturating_add(bytes);
    }

    fn total(&self) -> u64 {
        [
            self.worktrees,
            self.sessions,
            self.runtimes,
            self.caches,
            self.other,
        ]
        .into_iter()
        .fold(0, u64::saturating_add)
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StorageLocation {
    platform: Option<String>,
    path: PathBuf,
    sizes: StorageSizes,
    incomplete: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageOverview {
    root_path: PathBuf,
    scanned_at_ms: u64,
    available_bytes: Option<u64>,
    estimated_bytes: u64,
    incomplete: bool,
    locations: Vec<StorageLocation>,
}

struct ScanBudget {
    deadline: Instant,
    visited: usize,
    generation: u64,
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    hardlinks: HashSet<(u64, u64)>,
}

impl ScanBudget {
    fn new(root: &Metadata, generation: u64) -> Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        #[cfg(not(unix))]
        let _ = root;
        Self {
            deadline: Instant::now() + Duration::from_secs(30),
            visited: 0,
            generation,
            #[cfg(unix)]
            device: root.dev(),
            #[cfg(unix)]
            hardlinks: HashSet::new(),
        }
    }

    fn exhausted(&self) -> bool {
        scan_generation() != self.generation
            || self.visited >= 2_000_000
            || Instant::now() >= self.deadline
    }

    fn take(&mut self) -> bool {
        if self.exhausted() {
            return false;
        }
        self.visited += 1;
        if self.visited % 512 == 0 {
            std::thread::sleep(Duration::from_millis(2));
        }
        true
    }

    fn on_root_volume(&self, metadata: &Metadata) -> bool {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            metadata.dev() == self.device
        }
        #[cfg(not(unix))]
        {
            let _ = metadata;
            true
        }
    }

    fn file_bytes(&mut self, metadata: &Metadata) -> u64 {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if metadata.nlink() > 1 && !self.hardlinks.insert((metadata.dev(), metadata.ino())) {
                return 0;
            }
            metadata.blocks().saturating_mul(512)
        }
        #[cfg(not(unix))]
        metadata.len()
    }
}

fn classify(name: &str, inherited: Kind) -> Kind {
    if !matches!(inherited, Kind::Other) {
        return inherited;
    }
    match name {
        "worktrees" => Kind::Worktrees,
        "sessions" | "archived_sessions" => Kind::Sessions,
        "artifact-sessions"
        | "runtime-generations"
        | "official-codex-runtime"
        | "electron_runtime"
        | "proxy-engine"
        | "codex_local_access_sidecar"
        | "codex_provider_gateway_sidecars" => Kind::Runtimes,
        "cache"
        | "Cache"
        | "Code Cache"
        | "GPUCache"
        | "DawnGraphiteCache"
        | "DawnWebGPUCache"
        | "claude_desktop_login"
        | ".tmp" => Kind::Caches,
        name if name.starts_with("thread_history_") => Kind::Sessions,
        _ => Kind::Other,
    }
}

fn measure(
    path: &Path,
    kind: Kind,
    budget: &mut ScanBudget,
    row: &mut StorageLocation,
    depth: usize,
    exclude_root_entries: bool,
) {
    if !budget.take() || depth > 128 {
        row.incomplete = true;
        return;
    }
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return,
        Err(_) => {
            row.incomplete = true;
            return;
        }
    };
    if is_link(&metadata) || !budget.on_root_volume(&metadata) {
        return;
    }
    if metadata.is_file() {
        row.sizes.add(kind, budget.file_bytes(&metadata));
        return;
    }
    if !metadata.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(path) else {
        row.incomplete = true;
        return;
    };
    for entry in entries {
        if budget.exhausted() {
            row.incomplete = true;
            break;
        }
        let Ok(entry) = entry else {
            row.incomplete = true;
            continue;
        };
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if exclude_root_entries && matches!(name.as_ref(), "instances" | CACHE_FILE) {
            continue;
        }
        measure(
            &entry.path(),
            classify(&name, kind),
            budget,
            row,
            depth + 1,
            false,
        );
    }
}

fn instance_directories(
    path: &Path,
    budget: &mut ScanBudget,
    incomplete: &mut bool,
) -> Vec<PathBuf> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Vec::new(),
        Err(_) => {
            *incomplete = true;
            return Vec::new();
        }
    };
    if !metadata.is_dir() || is_link(&metadata) || !budget.on_root_volume(&metadata) {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(path) else {
        *incomplete = true;
        return Vec::new();
    };
    let mut directories = Vec::new();
    for entry in entries {
        if !budget.take() {
            *incomplete = true;
            break;
        }
        let Ok(entry) = entry else {
            *incomplete = true;
            continue;
        };
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => match fs::symlink_metadata(entry.path()) {
                Ok(metadata) if !is_link(&metadata) && budget.on_root_volume(&metadata) => {
                    directories.push(entry.path());
                }
                Ok(_) => (),
                Err(error) if error.kind() == ErrorKind::NotFound => (),
                Err(_) => *incomplete = true,
            },
            Ok(_) => (),
            Err(_) => *incomplete = true,
        }
    }
    directories.sort_unstable();
    directories
}

fn scan(root: &Path, budget: &mut ScanBudget) -> StorageOverview {
    let mut locations = Vec::new();
    let mut incomplete = false;
    let instances = root.join("instances");
    for group in instance_directories(&instances, budget, &mut incomplete) {
        let platform = group
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        for path in instance_directories(&group, budget, &mut incomplete) {
            let mut row = StorageLocation {
                path: path.clone(),
                platform: Some(platform.clone()),
                sizes: StorageSizes::default(),
                incomplete: false,
            };
            measure(&path, Kind::Other, budget, &mut row, 0, false);
            locations.push(row);
        }
    }
    let mut host = StorageLocation {
        path: root.to_path_buf(),
        platform: None,
        sizes: StorageSizes::default(),
        incomplete: false,
    };
    measure(root, Kind::Other, budget, &mut host, 0, true);
    locations.sort_by_key(|row| std::cmp::Reverse(row.sizes.total()));
    locations.insert(0, host);
    let estimated_bytes = locations
        .iter()
        .map(|row| row.sizes.total())
        .fold(0, u64::saturating_add);
    StorageOverview {
        root_path: root.to_path_buf(),
        scanned_at_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64,
        available_bytes: fs2::available_space(root).ok(),
        estimated_bytes,
        incomplete: incomplete || locations.iter().any(|row| row.incomplete),
        locations,
    }
}

pub fn read_cached() -> Result<Option<StorageOverview>, String> {
    let root = fs::canonicalize(account::get_data_dir()?).map_err(|error| error.to_string())?;
    read_snapshot(&root)
}

fn read_snapshot(root: &Path) -> Result<Option<StorageOverview>, String> {
    let path = root.join(CACHE_FILE);
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() && !is_link(&metadata) => (),
        Ok(_) => return Ok(None),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    let file = fs::File::open(path).map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_CACHE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_CACHE_BYTES {
        return Ok(None);
    }
    let cached: StorageOverview =
        serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    Ok((cached.root_path == root).then_some(cached))
}

pub fn scan_generation() -> u64 {
    CANCEL_GENERATION.load(Ordering::Relaxed)
}

pub fn cancel_scan() {
    CANCEL_GENERATION.fetch_add(1, Ordering::Relaxed);
}

pub fn refresh(generation: u64) -> Result<Option<StorageOverview>, String> {
    let _scan = SCAN
        .try_lock()
        .map_err(|_| "Storage scan is already running")?;
    if scan_generation() != generation {
        return Ok(None);
    }
    let root = fs::canonicalize(account::get_data_dir()?).map_err(|error| error.to_string())?;
    let metadata = fs::metadata(&root).map_err(|error| error.to_string())?;
    let overview = scan(&root, &mut ScanBudget::new(&metadata, generation));
    if scan_generation() != generation {
        return Ok(None);
    }
    // A partial first scan is still useful when the page opens again. A complete
    // snapshot remains available if a later pass encounters inaccessible files.
    if !overview.incomplete || read_snapshot(&root).ok().flatten().is_none() {
        let json = serde_json::to_string(&overview).map_err(|error| error.to_string())?;
        if json.len() as u64 <= MAX_CACHE_BYTES {
            if let Err(error) = atomic_write::write_string_atomic(&root.join(CACHE_FILE), &json) {
                logger::log_warn(&format!("[Storage overview] 保存统计快照失败: {error}"));
            }
        }
    }
    Ok(Some(overview))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overview_counts_instances_once_and_keeps_worktree_contents_together() {
        let root = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(root.path()).unwrap();
        let profile = root.join("instances/codex/some-profile");
        for directory in [
            "worktrees/project/cache",
            "sessions",
            "artifact-sessions",
            "Cache",
        ] {
            let path = profile.join(directory);
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("data"), "temporary test data").unwrap();
        }
        fs::write(root.join("config.json"), "{}").unwrap();
        fs::write(root.join(CACHE_FILE), "previous snapshot").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("config.json"), profile.join("linked")).unwrap();

        let mut budget = ScanBudget::new(&fs::metadata(&root).unwrap(), scan_generation());
        let result = scan(&root, &mut budget);
        assert!(!result.incomplete);
        assert_eq!(result.locations.len(), 2);
        let host = &result.locations[0].sizes;
        assert_eq!(
            host.total(),
            budget.file_bytes(&fs::metadata(root.join("config.json")).unwrap())
        );
        let instance = &result.locations[1].sizes;
        assert!(
            instance.worktrees > 0
                && instance.sessions > 0
                && instance.runtimes > 0
                && instance.caches > 0
        );
        assert_eq!(instance.other, 0);
        assert_eq!(result.estimated_bytes, host.total() + instance.total());
    }

    #[test]
    fn exhausted_scan_reports_an_incomplete_result() {
        let root = tempfile::tempdir().unwrap();
        let mut budget = ScanBudget::new(&fs::metadata(root.path()).unwrap(), scan_generation());
        budget.deadline = Instant::now();
        let result = scan(root.path(), &mut budget);
        assert!(result.incomplete);
        assert!(result.locations[0].incomplete);
    }
}
