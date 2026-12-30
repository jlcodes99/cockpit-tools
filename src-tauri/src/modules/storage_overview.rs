//! Read-only accounting of the Cockpit data root and its managed instances.
#[cfg(unix)]
use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::{account, atomic_write, instance_storage_cleanup::is_link, logger};

const BATCH_ENTRIES: usize = 512;
const BATCH_DURATION: Duration = Duration::from_millis(50);
const STALL_TIMEOUT: Duration = Duration::from_secs(30);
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
    #[serde(default)]
    runtime_packages: Vec<RuntimePackage>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RuntimePackage {
    path: PathBuf,
    bytes: u64,
    // Only positive evidence is displayed. A process may be inaccessible,
    // or a launcher may reuse this directory on its next start.
    referenced: bool,
}

const LEGACY_WORKBUDDY: &str = "codex_local_access_sidecar/workbuddy-delegate-profiles";

fn is_runtime_package(root: &Path, path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    if name.starts_with("bundle-") {
        return path
            .parent()
            .is_some_and(|p| p.ends_with("official-codex-runtime"));
    }
    if name != "packages" {
        return false;
    }
    path.strip_prefix(root.join(LEGACY_WORKBUDDY))
        .is_ok_and(|relative| {
            let mut components = relative.components();
            let _profile = components.next();
            let Some(directory) = components.next() else {
                return false;
            };
            match components.next() {
                None => directory.as_os_str() == "packages",
                Some(_) => {
                    directory.as_os_str().to_str().is_some_and(|directory| {
                        directory == "desktop"
                            || directory.strip_prefix("desktop-").is_some_and(|suffix| {
                                suffix.len() == 32
                                    && suffix.bytes().all(|byte| byte.is_ascii_hexdigit())
                            })
                    }) && components.next().is_none()
                }
            }
        })
}

fn match_runtime_references(
    root: &Path,
    packages: &mut [RuntimePackage],
    references: impl IntoIterator<Item = PathBuf>,
) {
    use super::instance_storage_cleanup::path_key;
    let legacy = root.join(LEGACY_WORKBUDDY);
    let mut roots = std::collections::HashMap::<PathBuf, Vec<usize>>::new();
    for (index, item) in packages.iter().enumerate() {
        let base = item
            .path
            .strip_prefix(&legacy)
            .ok()
            .and_then(|p| p.components().next())
            .map(|profile| legacy.join(profile))
            .unwrap_or_else(|| item.path.clone());
        roots.entry(path_key(&base)).or_default().push(index);
    }
    for path in references {
        let text = path.to_string_lossy();
        #[cfg(windows)]
        let text = text.to_ascii_lowercase();
        if !text.contains("official-codex-runtime") && !text.contains("workbuddy-delegate-profiles")
        {
            continue;
        }
        let path = path_key(&path);
        if let Some(matches) = path.ancestors().find_map(|parent| roots.get(parent)) {
            for index in matches {
                packages[*index].referenced = true;
            }
        }
    }
}

fn annotate_runtime_packages(root: &Path, packages: &mut [RuntimePackage]) {
    if packages.is_empty() {
        return;
    }
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let registered = super::instance_storage_cleanup::registered_instance_paths(root)
        .unwrap_or_else(|error| {
            logger::log_warn(&format!("[Storage overview] {error}"));
            Vec::new()
        });
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_cmd(UpdateKind::Always)
            .with_exe(UpdateKind::Always)
            .with_cwd(UpdateKind::Always),
    );
    let running = system.processes().values().flat_map(|process| {
        let arguments = process.cmd().iter().filter_map(|arg| {
            let value = arg.to_string_lossy();
            let path = if value.starts_with('-') {
                value.split_once('=')?.1
            } else {
                value.as_ref()
            };
            let path = Path::new(path.trim_matches('"'));
            path.is_absolute().then(|| path.to_path_buf())
        });
        process
            .exe()
            .into_iter()
            .chain(process.cwd())
            .map(Path::to_owned)
            .chain(arguments)
    });
    match_runtime_references(root, packages, registered.into_iter().chain(running));
}

struct ScanBudget {
    runtime_packages: Vec<RuntimePackage>,
    batch_started: Instant,
    batch_entries: usize,
    progress: Arc<AtomicU64>,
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
            runtime_packages: Vec::new(),
            batch_started: Instant::now(),
            batch_entries: 0,
            progress: Arc::default(),
            generation,
            #[cfg(unix)]
            device: root.dev(),
            #[cfg(unix)]
            hardlinks: HashSet::new(),
        }
    }

    fn cancelled(&self) -> bool {
        scan_generation() != self.generation
    }

    fn take(&mut self) -> bool {
        // Yield with the current directory iterators and hard-link set intact.
        // A large, advancing scan must not discard its cursor every 30 seconds.
        if self.batch_entries >= BATCH_ENTRIES || self.batch_started.elapsed() >= BATCH_DURATION {
            self.progress.fetch_add(1, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(2));
            self.batch_entries = 0;
            self.batch_started = Instant::now();
        }
        self.batch_entries += 1;
        !self.cancelled()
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
        | "identity.antigravity-sessions"
        | "identity.workbuddy-sessions"
        | "identity.workbuddy-cli-sessions"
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
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return,
        Err(error) => {
            logger::log_warn(&format!(
                "[Storage overview] 无法读取目录 {}: {error}",
                path.display()
            ));
            row.incomplete = true;
            return;
        }
    };
    let package_start = (row.platform.is_none()
        && matches!(kind, Kind::Runtimes)
        && is_runtime_package(&row.path, path))
    .then_some(row.sizes.runtimes);
    for entry in entries {
        if budget.cancelled() {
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
    if let Some(start) = package_start {
        budget.runtime_packages.push(RuntimePackage {
            path: path.to_path_buf(),
            bytes: row.sizes.runtimes.saturating_sub(start),
            referenced: false,
        });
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
        runtime_packages: std::mem::take(&mut budget.runtime_packages),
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

pub async fn refresh() -> Result<Option<StorageOverview>, String> {
    let generation = scan_generation();
    let progress = Arc::new(AtomicU64::new(0));
    let worker_progress = progress.clone();
    let mut worker =
        tauri::async_runtime::spawn_blocking(move || refresh_blocking(generation, worker_progress));
    loop {
        let previous = progress.load(Ordering::Relaxed);
        match tokio::time::timeout(STALL_TIMEOUT, &mut worker).await {
            Ok(result) => return result.map_err(|e| e.to_string())?,
            Err(_) if scan_generation() != generation => return Ok(None),
            Err(_) if progress.load(Ordering::Relaxed) == previous => {
                // A blocked filesystem call can finish later. Invalidate only this scan.
                let _ = CANCEL_GENERATION.compare_exchange(
                    generation,
                    generation.wrapping_add(1),
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                );
                logger::log_warn("[Storage overview] 扫描 30 秒没有进展，已取消");
                return Err("STORAGE_SCAN_STALLED".into());
            }
            Err(_) => {}
        }
    }
}

fn refresh_blocking(
    generation: u64,
    progress: Arc<AtomicU64>,
) -> Result<Option<StorageOverview>, String> {
    let _scan = SCAN
        .try_lock()
        .map_err(|_| "Storage scan is already running")?;
    if scan_generation() != generation {
        return Ok(None);
    }
    let root = fs::canonicalize(account::get_data_dir()?).map_err(|error| error.to_string())?;
    let metadata = fs::metadata(&root).map_err(|error| error.to_string())?;
    let mut budget = ScanBudget::new(&metadata, generation);
    budget.progress = progress;
    let started = Instant::now();
    let mut overview = scan(&root, &mut budget);
    if !budget.cancelled() {
        annotate_runtime_packages(&root, &mut overview.runtime_packages);
        overview
            .runtime_packages
            .sort_by_key(|item| std::cmp::Reverse(item.bytes));
    }
    if scan_generation() != generation {
        return Ok(None);
    }
    logger::log_info(&format!(
        "[Storage overview] batches={} elapsed_ms={} incomplete={}",
        budget.progress.load(Ordering::Relaxed) + 1,
        started.elapsed().as_millis(),
        overview.incomplete
    ));
    // A partial first scan is still useful when the page opens again. A complete
    // snapshot remains available if a later pass encounters inaccessible files.
    if !overview.incomplete
        || read_snapshot(&root)
            .ok()
            .flatten()
            .is_none_or(|last| last.incomplete)
    {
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
    fn runtime_packages_are_not_counted_twice_or_treated_as_disposable() {
        let temp = tempfile::tempdir().unwrap();
        // The production scan uses a canonical root. On macOS the temporary
        // directory may start with /var while an existing package resolves to /private/var.
        let canonical = fs::canonicalize(temp.path()).unwrap();
        let root = canonical.as_path();
        let profile = root.join(LEGACY_WORKBUDDY).join("wb-native-old");
        let bundle = root.join("official-codex-runtime/bundle-current");
        let old = root.join("official-codex-runtime/bundle-older");
        let worktree =
            root.join("instances/codex/mine/worktrees/official-codex-runtime/bundle-user");
        let nested = profile.join("packages/dependency/packages");
        for path in [&profile.join("packages"), &nested, &bundle, &old, &worktree] {
            fs::create_dir_all(path).unwrap();
            fs::write(path.join("data"), "payload").unwrap();
        }
        let mut budget = ScanBudget::new(&fs::metadata(root).unwrap(), scan_generation());
        let mut overview = scan(root, &mut budget);
        let entries = &mut overview.runtime_packages;
        assert_eq!(entries.len(), 3);
        match_runtime_references(
            root,
            entries,
            [profile.join("desktop"), bundle.join("data")],
        );
        assert_eq!(entries.iter().filter(|r| r.referenced).count(), 2);
        assert!(!entries.iter().find(|r| r.path == old).unwrap().referenced);
        assert_eq!(
            entries.iter().map(|r| r.bytes).sum::<u64>(),
            overview.locations[0].sizes.runtimes
        );
        assert!(old.exists() && worktree.exists());
    }

    #[test]
    fn cancelled_scan_reports_an_incomplete_result() {
        let root = tempfile::tempdir().unwrap();
        let mut budget = ScanBudget::new(&fs::metadata(root.path()).unwrap(), scan_generation());
        budget.generation = budget.generation.wrapping_add(1);
        let result = scan(root.path(), &mut budget);
        assert!(result.incomplete);
        assert!(result.locations[0].incomplete);
    }

    #[test]
    fn advancing_large_scan_resumes_after_yield_and_counts_hardlinks_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        let file = root.join("original");
        fs::write(&file, "test data").unwrap();
        let mut budget = ScanBudget::new(&fs::metadata(&root).unwrap(), scan_generation());
        budget.batch_started -= STALL_TIMEOUT + Duration::from_secs(1);
        for i in 0..BATCH_ENTRIES + 5 {
            fs::hard_link(&file, root.join(i.to_string())).unwrap();
        }
        let result = scan(&root, &mut budget);
        assert!(!result.incomplete);
        assert!(budget.progress.load(Ordering::Relaxed) >= 2);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(
                result.estimated_bytes,
                fs::metadata(file).unwrap().blocks() * 512
            );
        }
    }
}
