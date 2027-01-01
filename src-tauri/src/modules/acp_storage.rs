//! Storage owned by Cockpit's local ACP gateways. Never walk a Codex home.
use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, Metadata},
    io::{self, ErrorKind, Read},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, LazyLock, Mutex, MutexGuard, Weak,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use super::{
    account, app_lifecycle, background_maintenance,
    instance_storage_cleanup::{is_link, path_has_link_ancestor},
    logger,
};
use serde::Serialize;

const MAX_BYTES: u64 = 1024 * 1024 * 1024;
const RETENTION: Duration = Duration::from_secs(30 * 86400);
const RETIRED: &str = ".acp-retired-";
// Bound the retained preview, not the scan or the number of files per profile.
const MAX_BATCH: usize = 4096;

#[derive(Default)]
struct Access {
    users: usize,
    revision: u64,
}

struct Session {
    dir: PathBuf,
    access: Mutex<Access>,
}

static SESSIONS: LazyLock<Mutex<HashMap<PathBuf, Weak<Session>>>> = LazyLock::new(Default::default);

impl Session {
    fn at(dir: &Path) -> Arc<Self> {
        let mut sessions = SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(session) = sessions.get(dir).and_then(Weak::upgrade) {
            return session;
        }
        let session = Arc::new(Self {
            dir: dir.to_owned(),
            access: Mutex::default(),
        });
        sessions.insert(dir.to_owned(), Arc::downgrade(&session));
        session
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let mut sessions = SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
        if sessions
            .get(&self.dir)
            .is_some_and(|weak| weak.strong_count() == 0)
        {
            sessions.remove(&self.dir);
        }
    }
}

/// Keep a lease for the entire request and another until its child exits.
/// An intervening short-lived lease also invalidates a stale preview.
pub(crate) struct SessionLease(Arc<Session>);

pub(crate) fn protect(dir: &Path) -> SessionLease {
    let session = Session::at(dir);
    let mut access = session.access.lock().unwrap_or_else(|e| e.into_inner());
    access.users += 1;
    access.revision = access.revision.wrapping_add(1);
    drop(access);
    SessionLease(session)
}

impl Drop for SessionLease {
    fn drop(&mut self) {
        self.0
            .access
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .users -= 1;
    }
}

// A scan and a deletion share one worker slot. The frontend gets only a
// one-use ID and sizes, never authorizes a path, and cannot broaden a preview.
static WORK: Mutex<Option<Inventory>> = Mutex::new(None);
static SCAN_GENERATION: AtomicU64 = AtomicU64::new(0);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Preview {
    id: String,
    total_bytes: u64,
    active_bytes: u64,
    runtime_bytes: u64,
    recovery_bytes: u64,
    more: bool,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Removed {
    bytes: u64,
    skipped: bool,
}

#[derive(Default, PartialEq, Eq)]
struct Footprint {
    runtime: u64,
    recovery: u64,
    newest: Option<SystemTime>,
    response: Option<PathBuf>,
}

impl Footprint {
    fn total(&self) -> u64 {
        self.runtime.saturating_add(self.recovery)
    }

    fn record(&mut self, metadata: &Metadata, runtime: bool) -> io::Result<()> {
        self.newest = self.newest.max(Some(metadata.modified()?));
        if metadata.is_file() {
            #[cfg(unix)]
            let bytes = {
                use std::os::unix::fs::MetadataExt;
                metadata.blocks().saturating_mul(512)
            };
            #[cfg(not(unix))]
            let bytes = metadata.len();
            let value = if runtime {
                &mut self.runtime
            } else {
                &mut self.recovery
            };
            *value = value.saturating_add(bytes);
        }
        Ok(())
    }
}

struct Candidate {
    dir: PathBuf,
    session: Arc<Session>,
    revision: u64,
    size: Footprint,
    retired: bool,
}

#[derive(Default)]
struct Inventory {
    data: PathBuf,
    id: String,
    total: u64,
    active: u64,
    more: bool,
    candidates: BTreeMap<(bool, SystemTime, usize), Candidate>,
}

impl Inventory {
    fn preview(&self) -> Preview {
        let mut preview = Preview {
            id: self.id.clone(),
            total_bytes: self.total,
            active_bytes: self.active,
            runtime_bytes: 0,
            recovery_bytes: 0,
            more: self.more,
        };
        for entry in self.candidates.values() {
            preview.runtime_bytes = preview.runtime_bytes.saturating_add(entry.size.runtime);
            preview.recovery_bytes = preview.recovery_bytes.saturating_add(entry.size.recovery);
        }
        preview
    }
}

struct Budget {
    // The gateway keeps the configured path (which may be Cockpit's own
    // migration alias). All filesystem work uses the physical root instead.
    lease_root: PathBuf,
    batch: Instant,
    entries: usize,
    progress: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    generation: Option<u64>,
    auto: bool,
    resource: Option<MutexGuard<'static, ()>>,
    #[cfg(unix)]
    device: u64,
}

impl Budget {
    fn new(data: &Path, auto: bool) -> io::Result<Self> {
        let root = fs::symlink_metadata(data)?;
        if is_link(&root) || !root.is_dir() {
            return Err(io::Error::other("Invalid ACP data directory"));
        }
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Ok(Self {
            lease_root: data.to_owned(),
            batch: Instant::now(),
            entries: 0,
            progress: Arc::default(),
            stop: Arc::default(),
            generation: None,
            auto,
            resource: None,
            #[cfg(unix)]
            device: root.dev(),
        })
    }

    fn step(&mut self) -> io::Result<()> {
        if self.entries >= 256 || self.batch.elapsed() >= background_maintenance::BATCH_TIME {
            self.resource = None;
            self.progress.fetch_add(1, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(if self.auto { 15 } else { 2 }));
            self.entries = 0;
            self.batch = Instant::now();
        }
        if self.stop.load(Ordering::Relaxed)
            || app_lifecycle::is_shutdown_started()
            || self
                .generation
                .is_some_and(|g| SCAN_GENERATION.load(Ordering::Relaxed) != g)
        {
            return Err(io::Error::other("ACP_SCAN_CANCELLED"));
        }
        if self.auto && self.resource.is_none() {
            while self.resource.is_none() {
                self.resource = background_maintenance::try_resource();
                if self.resource.is_none() {
                    if self.stop.load(Ordering::Relaxed)
                        || self.batch.elapsed() > Duration::from_secs(30)
                    {
                        return Err(io::Error::other("STORAGE_SCAN_STALLED"));
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
            }
        }
        self.entries += 1;
        Ok(())
    }

    fn check_volume(&self, metadata: &Metadata) -> io::Result<()> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if metadata.dev() != self.device {
                return Err(io::Error::other("Unexpected ACP mount point"));
            }
        }
        #[cfg(not(unix))]
        let _ = metadata;
        Ok(())
    }
}

fn hash(name: &str) -> bool {
    name.len() == 64
        && name
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

fn directory(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(metadata.is_dir() && !is_link(&metadata)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

// Depth-first iteration bounds open directories and memory even for a profile
// with millions of files. Links inside a retired tree are unlinked, never read.
fn walk(
    path: &Path,
    size: &mut Footprint,
    budget: &mut Budget,
    depth: usize,
    erase: bool,
) -> io::Result<()> {
    budget.step()?;
    if depth > 128 {
        return Err(io::Error::other("ACP directory nesting too deep"));
    }
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    budget.check_volume(&metadata)?;
    if !is_link(&metadata) {
        size.record(&metadata, true)?;
        if metadata.is_dir() {
            for entry in fs::read_dir(path)? {
                walk(&entry?.path(), size, budget, depth + 1, erase)?;
            }
            if erase {
                fs::remove_dir(path)?;
            }
            return Ok(());
        }
    }
    if erase {
        #[cfg(windows)]
        if metadata.is_dir() {
            return fs::remove_dir(path);
        }
        fs::remove_file(path)?;
    }
    Ok(())
}

fn measure(dir: &Path, budget: &mut Budget, retired: bool) -> io::Result<Option<Footprint>> {
    let mut size = Footprint::default();
    if retired {
        walk(dir, &mut size, budget, 0, false)?;
        return Ok(Some(size));
    }
    for entry in fs::read_dir(dir)? {
        budget.step()?;
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)?;
        if is_link(&metadata) {
            return Ok(None);
        }
        if hash(&name) && metadata.is_dir() {
            walk(&path, &mut size, budget, 0, false)?;
        } else if metadata.is_file()
            && matches!(
                &*name,
                "checkpoint.json" | "compaction.key" | "response-index"
            )
        {
            size.record(&metadata, false)?;
            if name == "response-index" && metadata.len() == 64 {
                let mut index = String::new();
                fs::File::open(&path)?.take(65).read_to_string(&mut index)?;
                let responses = dir.parent().unwrap().join("responses");
                if hash(&index) && directory(&responses)? {
                    let reference = responses.join(index);
                    match fs::symlink_metadata(&reference) {
                        Ok(m) if m.is_file() && !is_link(&m) => {
                            size.record(&m, false)?;
                            size.response = Some(reference);
                        }
                        Ok(_) => (),
                        Err(error) if error.kind() == ErrorKind::NotFound => (),
                        Err(error) => return Err(error),
                    }
                }
            }
        } else {
            // Unrecognized files, including a pending atomic write, cannot be retired.
            return Ok(None);
        }
    }
    Ok(Some(size))
}

fn inventory(data: &Path, budget: &mut Budget, now: SystemTime) -> io::Result<Inventory> {
    let mut result = Inventory {
        data: data.to_owned(),
        id: uuid::Uuid::new_v4().to_string(),
        ..Default::default()
    };
    let mut ordinal = 0;
    let mut visit = |gateway: &Path, prefix: &str, budget: &mut Budget| -> io::Result<()> {
        if !directory(gateway)? {
            return Ok(());
        }
        for provider in ["antigravity", "workbuddy", "workbuddy-cli"] {
            let root = gateway.join(format!("{prefix}identity.{provider}-sessions"));
            if !directory(&root)? {
                continue;
            }
            for entry in fs::read_dir(&root)? {
                budget.step()?;
                let entry = entry?;
                let name = entry.file_name();
                let name = name.to_string_lossy();
                let retired = name
                    .strip_prefix(RETIRED)
                    .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok());
                if !(hash(&name) || retired) || !directory(&entry.path())? {
                    continue;
                }
                let dir = entry.path();
                let relative = dir.strip_prefix(data).map_err(io::Error::other)?;
                let session = Session::at(&budget.lease_root.join(relative));
                let (active, revision) = {
                    let access = session.access.lock().unwrap_or_else(|e| e.into_inner());
                    (access.users != 0, access.revision)
                };
                let size = match measure(&dir, budget, retired) {
                    Ok(Some(size)) => size,
                    Ok(None) => continue,
                    Err(e) if e.kind() == ErrorKind::NotFound => continue,
                    Err(e) => return Err(e),
                };
                result.total = result.total.saturating_add(size.total());
                if active
                    || session
                        .access
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .revision
                        != revision
                {
                    result.active = result.active.saturating_add(size.total());
                    continue;
                }
                let Some(newest) = size.newest.or_else(|| retired.then_some(UNIX_EPOCH)) else {
                    continue;
                };
                if budget.auto && !retired && size.runtime == 0 && !expired(newest, now) {
                    continue;
                }
                ordinal += 1;
                // A manual runtime-only pass must keep making progress even
                // when thousands of older checkpoints have no profiles left.
                let recovery_only = !budget.auto && !retired && size.runtime == 0;
                result.candidates.insert(
                    (
                        recovery_only,
                        if retired { UNIX_EPOCH } else { newest },
                        ordinal,
                    ),
                    Candidate {
                        dir,
                        session,
                        revision,
                        size,
                        retired,
                    },
                );
                if result.candidates.len() > MAX_BATCH {
                    result.candidates.pop_last();
                    result.more = true;
                }
            }
        }
        Ok(())
    };
    budget.step()?;
    visit(&data.join("codex_native_api"), "", budget)?;
    let sidecars = data.join("codex_provider_gateway_sidecars");
    if directory(&sidecars)? {
        for entry in fs::read_dir(sidecars)? {
            budget.step()?;
            let entry = entry?;
            if hash(&entry.file_name().to_string_lossy()) {
                visit(&entry.path(), "native-", budget)?;
            }
        }
    }
    Ok(result)
}

fn expired(last_used: SystemTime, now: SystemTime) -> bool {
    now.duration_since(last_used)
        .is_ok_and(|age| age >= RETENTION)
}

impl Candidate {
    // Never hold a registry or session lock during a recursive operation.
    // The acquisition of a lease and the detach of one path are serialized.
    fn retire(
        &mut self,
        path: &Path,
        recovery: bool,
        budget: &mut Budget,
        result: &mut Removed,
    ) -> io::Result<()> {
        budget.step()?;
        if path_has_link_ancestor(path).map_err(io::Error::other)? {
            result.skipped = true;
            return Ok(());
        }
        let reference = self.size.response.as_ref().filter(|_| recovery);
        if let Some(path) = reference {
            if path_has_link_ancestor(path).map_err(io::Error::other)? {
                result.skipped = true;
                return Ok(());
            }
        }
        let trash = self
            .dir
            .with_file_name(format!("{RETIRED}{}", uuid::Uuid::new_v4()));
        {
            let mut access = self
                .session
                .access
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if access.users != 0 || access.revision != self.revision {
                result.skipped = true;
                return Ok(());
            }
            fs::rename(path, &trash)?;
            access.revision = access.revision.wrapping_add(1);
            self.revision = access.revision;
            if let Some(reference) = reference {
                match fs::remove_file(reference) {
                    Ok(()) => (),
                    Err(e) if e.kind() == ErrorKind::NotFound => (),
                    Err(e) => return Err(e),
                }
            }
        }
        let mut removed = Footprint::default();
        walk(&trash, &mut removed, budget, 0, true)?;
        result.bytes = result.bytes.saturating_add(if recovery {
            self.size.total()
        } else {
            removed.total()
        });
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Cleanup {
    Manual { include_recovery: bool },
    Automatic { now: SystemTime, limit: u64 },
}

fn cleanup(inventory: Inventory, mode: Cleanup, budget: &mut Budget) -> io::Result<Removed> {
    let mut result = Removed::default();
    for ((_, last, _), mut entry) in inventory.candidates {
        let recovery = match mode {
            Cleanup::Manual { include_recovery } => include_recovery,
            Cleanup::Automatic { now, limit } => {
                let old = expired(last, now);
                if !old && !entry.retired && inventory.total.saturating_sub(result.bytes) <= limit {
                    continue;
                }
                old
            }
        };
        budget.step()?;
        let dir = entry.dir.clone();
        if path_has_link_ancestor(&dir).map_err(io::Error::other)? || !directory(&dir)? {
            result.skipped = true;
            continue;
        }
        if entry.retired {
            let mut removed = Footprint::default();
            walk(&dir, &mut removed, budget, 0, true)?;
            result.bytes = result.bytes.saturating_add(removed.total());
            continue;
        }
        if !recovery && entry.size.runtime == 0 {
            continue;
        }
        // Recheck the preview against both fresh leases and disk changes. A
        // concurrently refreshed or replaced tree must not inherit consent.
        let changed = {
            let access = entry
                .session
                .access
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            access.users != 0 || access.revision != entry.revision
        };
        if changed || measure(&dir, budget, false)?.as_ref() != Some(&entry.size) {
            result.skipped = true;
            continue;
        }
        if recovery {
            entry.retire(&dir, true, budget, &mut result)?;
        } else {
            for child in fs::read_dir(&dir)? {
                budget.step()?;
                let child = child?;
                if hash(&child.file_name().to_string_lossy()) && directory(&child.path())? {
                    entry.retire(&child.path(), false, budget, &mut result)?;
                }
            }
        }
    }
    Ok(result)
}

async fn run<T: Send + 'static>(
    auto: bool,
    work: impl FnOnce(&Path, &mut Budget, &mut Option<Inventory>) -> io::Result<T> + Send + 'static,
) -> Result<T, String> {
    let stop = Arc::new(AtomicBool::default());
    let progress = Arc::new(AtomicU64::default());
    let worker_progress = progress.clone();
    let worker_stop = stop.clone();
    let mut task = tauri::async_runtime::spawn_blocking(move || {
        let mut slot = WORK.try_lock().map_err(|_| "ACP_STORAGE_BUSY".to_owned())?;
        let configured = account::get_data_dir()?;
        let data = super::data_paths::without_compatibility_alias(&configured);
        let mut budget = Budget::new(&data, auto).map_err(|error| error.to_string())?;
        let data = fs::canonicalize(data).map_err(|error| error.to_string())?;
        budget.lease_root = configured;
        budget.progress = worker_progress;
        budget.stop = worker_stop;
        work(&data, &mut budget, &mut slot).map_err(|error| error.to_string())
    });
    loop {
        let before = progress.load(Ordering::Relaxed);
        match tokio::time::timeout(Duration::from_secs(30), &mut task).await {
            Ok(joined) => return joined.map_err(|error| error.to_string())?,
            Err(_) if progress.load(Ordering::Relaxed) == before => {
                stop.store(true, Ordering::Relaxed);
                logger::log_warn("[ACP storage] 30 秒没有进展，已中断维护任务");
                return Err("STORAGE_SCAN_STALLED".into());
            }
            Err(_) => (),
        }
    }
}

pub(crate) fn cancel_scan() {
    SCAN_GENERATION.fetch_add(1, Ordering::Relaxed);
}

pub(crate) async fn scan() -> Result<Preview, String> {
    let generation = SCAN_GENERATION.load(Ordering::Relaxed);
    run(false, move |data, budget, slot| {
        budget.generation = Some(generation);
        let found = inventory(data, budget, SystemTime::now())?;
        let preview = found.preview();
        *slot = Some(found);
        Ok(preview)
    })
    .await
}

pub(crate) async fn clear(id: String, include_recovery: bool) -> Result<Removed, String> {
    run(false, move |data, budget, slot| {
        let found = slot
            .take_if(|scan| scan.id == id && scan.data == data)
            .ok_or_else(|| io::Error::other("ACP_PREVIEW_EXPIRED"))?;
        cleanup(found, Cleanup::Manual { include_recovery }, budget)
    })
    .await
}

pub(crate) fn start_maintenance() {
    static START: std::sync::Once = std::sync::Once::new();
    START.call_once(|| {
        tauri::async_runtime::spawn(async {
            let mut delay = Duration::from_secs(60);
            loop {
                tokio::time::sleep(delay).await;
                if app_lifecycle::is_shutdown_started() {
                    break;
                }
                delay = Duration::from_secs(6 * 3600);
                let outcome = run(true, |data, budget, _| {
                    let now = SystemTime::now();
                    let found = inventory(data, budget, now)?;
                    let more = found.more;
                    let result = cleanup(
                        found,
                        Cleanup::Automatic {
                            now,
                            limit: MAX_BYTES,
                        },
                        budget,
                    )?;
                    Ok((result.bytes, more))
                })
                .await;
                match outcome {
                    Ok((bytes, more)) if bytes > 0 => {
                        logger::log_info(&format!("[ACP storage] 已清理约 {bytes} 字节"));
                        if more {
                            delay = Duration::from_secs(60);
                        }
                    }
                    Err(e) if e == "ACP_STORAGE_BUSY" => delay = Duration::from_secs(60),
                    Err(e) => logger::log_warn(&format!("[ACP storage] 自动清理失败: {e}")),
                    _ => (),
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, PathBuf, Budget) {
        let temp = tempfile::tempdir().unwrap();
        let data = fs::canonicalize(temp.path()).unwrap();
        let budget = Budget::new(&data, false).unwrap();
        (temp, data, budget)
    }

    fn setup(root: &Path, letter: &str) -> PathBuf {
        let session = root.join(letter.repeat(64));
        let profile = session.join("1".repeat(64)).join("profile");
        fs::create_dir_all(&profile).unwrap();
        fs::write(profile.join("state"), [3; 8192]).unwrap();
        fs::write(session.join("checkpoint.json"), [5; 8192]).unwrap();
        fs::write(session.join("compaction.key"), [7; 128]).unwrap();
        session
    }

    fn scan(data: &Path, budget: &mut Budget) -> Inventory {
        inventory(data, budget, SystemTime::now()).unwrap()
    }

    fn clear_all(data: &Path, budget: &mut Budget) -> Removed {
        cleanup(
            scan(data, budget),
            Cleanup::Manual {
                include_recovery: true,
            },
            budget,
        )
        .unwrap()
    }

    #[test]
    fn preview_is_read_only_and_retains_recovery_unless_explicitly_selected() {
        let (_temp, data, mut budget) = fixture();
        let root = data.join("codex_native_api/identity.workbuddy-sessions");
        let session = setup(&root, "a");
        let profile = session.join("1".repeat(64));
        let response = root.join("responses").join("f".repeat(64));
        fs::create_dir_all(response.parent().unwrap()).unwrap();
        fs::write(&response, "thread").unwrap();
        fs::write(session.join("response-index"), "f".repeat(64)).unwrap();
        let inventory = scan(&data, &mut budget);
        let preview = inventory.preview();
        assert!(preview.runtime_bytes > 0 && preview.recovery_bytes > 0);
        assert_eq!(
            preview.total_bytes,
            preview.runtime_bytes + preview.recovery_bytes
        );
        assert!(profile.exists() && response.exists());
        let removed = cleanup(
            inventory,
            Cleanup::Manual {
                include_recovery: false,
            },
            &mut budget,
        )
        .unwrap();
        assert_eq!(removed.bytes, preview.runtime_bytes);
        assert!(!profile.exists());
        assert!(
            session.join("checkpoint.json").exists() && session.join("compaction.key").exists()
        );
        assert!(response.exists());
        assert_eq!(clear_all(&data, &mut budget).bytes, preview.recovery_bytes);
        assert!(!response.exists() && !session.exists());
    }

    #[test]
    fn leases_cover_process_lifetime_and_invalidate_a_preview_even_after_drop() {
        let (_temp, data, mut budget) = fixture();
        let root = data.join("codex_native_api/identity.antigravity-sessions");
        let session = setup(&root, "a");
        let stale = scan(&data, &mut budget);
        let actor = protect(&session);
        let turn = protect(&session);
        drop(turn);
        let preview = scan(&data, &mut budget).preview();
        assert!(preview.total_bytes > 0);
        assert_eq!(preview.total_bytes, preview.active_bytes);
        assert_eq!(clear_all(&data, &mut budget).bytes, 0);
        drop(actor);
        assert!(
            cleanup(
                stale,
                Cleanup::Manual {
                    include_recovery: true
                },
                &mut budget
            )
            .unwrap()
            .skipped
        );
        assert!(session.exists());
        let second = scan(&data, &mut budget);
        let lease = protect(&session);
        assert!(
            cleanup(
                second,
                Cleanup::Automatic {
                    now: SystemTime::now(),
                    limit: 0
                },
                &mut budget
            )
            .unwrap()
            .skipped
        );
        assert!(session.exists());
        drop(lease);
        assert!(clear_all(&data, &mut budget).bytes > 0);
    }

    #[test]
    fn pressure_drops_oldest_runtime_only_and_expiration_covers_both_gateways() {
        let (_temp, data, mut budget) = fixture();
        let api = data.join("codex_native_api/identity.workbuddy-sessions");
        let sidecar = data
            .join("codex_provider_gateway_sidecars")
            .join("e".repeat(64))
            .join("native-identity.antigravity-sessions");
        let old = setup(&api, "a");
        let future = SystemTime::now() + RETENTION + Duration::from_secs(1);
        let new = setup(&sidecar, "b");
        fs::OpenOptions::new()
            .write(true)
            .open(new.join("checkpoint.json"))
            .unwrap()
            .set_modified(future)
            .unwrap();
        let now = SystemTime::now();
        let preview = scan(&data, &mut budget);
        let limit = preview.total - 1;
        let removed = cleanup(preview, Cleanup::Automatic { now, limit }, &mut budget).unwrap();
        assert!(removed.bytes > 0);
        assert!(!old.join("1".repeat(64)).exists());
        assert!(old.join("checkpoint.json").exists() && new.join("1".repeat(64)).exists());
        assert_eq!(
            cleanup(
                scan(&data, &mut budget),
                Cleanup::Automatic {
                    now,
                    limit: MAX_BYTES
                },
                &mut budget
            )
            .unwrap()
            .bytes,
            0
        );
        assert!(
            cleanup(
                scan(&data, &mut budget),
                Cleanup::Automatic {
                    now: future,
                    limit: MAX_BYTES
                },
                &mut budget
            )
            .unwrap()
            .bytes
                > 0
        );
        assert!(!old.exists() && new.exists());
        let lease = protect(&new);
        let expired = Cleanup::Automatic {
            now: future + RETENTION,
            limit: 0,
        };
        assert_eq!(
            cleanup(scan(&data, &mut budget), expired, &mut budget)
                .unwrap()
                .bytes,
            0
        );
        drop(lease);
        cleanup(scan(&data, &mut budget), expired, &mut budget).unwrap();
        assert!(!new.exists());
    }

    #[test]
    fn skips_unowned_roots_changed_previews_and_unknown_session_entries() {
        let (_temp, data, mut budget) = fixture();
        let other = setup(&data.join("instances/codex/sessions"), "c");
        let unowned = setup(
            &data.join("codex_provider_gateway_sidecars/foo/native-identity.antigravity-sessions"),
            "c",
        );
        let root = data.join("codex_native_api/identity.workbuddy-sessions");
        let changed = setup(&root, "a");
        let unknown = setup(&root, "b");
        fs::write(unknown.join("user-data"), "keep").unwrap();
        let preview = scan(&data, &mut budget);
        assert_eq!(preview.candidates.len(), 1);
        fs::write(changed.join("checkpoint.json"), [9; 65536]).unwrap();
        assert!(
            cleanup(
                preview,
                Cleanup::Manual {
                    include_recovery: true
                },
                &mut budget
            )
            .unwrap()
            .skipped
        );
        assert!(other.exists() && unowned.exists() && changed.exists() && unknown.exists());
    }

    #[test]
    fn cancel_preserves_data_and_interrupted_retirements_finish_on_maintenance() {
        let (_temp, data, mut budget) = fixture();
        let root = data.join("codex_native_api/identity.workbuddy-sessions");
        let live = setup(&root, "a");
        let trash = root.join(format!("{RETIRED}{}", uuid::Uuid::new_v4()));
        fs::rename(setup(&root, "b"), &trash).unwrap();
        for index in 0..300 {
            fs::write(trash.join(index.to_string()), "test").unwrap();
        }
        budget.stop.store(true, Ordering::Relaxed);
        assert!(inventory(&data, &mut budget, SystemTime::now()).is_err());
        assert!(live.exists() && trash.exists());
        budget.stop.store(false, Ordering::Relaxed);
        let snapshot = scan(&data, &mut budget);
        assert!(budget.progress.load(Ordering::Relaxed) > 0);
        cleanup(
            snapshot,
            Cleanup::Automatic {
                now: SystemTime::now(),
                limit: MAX_BYTES,
            },
            &mut budget,
        )
        .unwrap();
        assert!(live.exists() && !trash.exists());
    }

    #[test]
    fn gateway_lease_uses_the_configured_path_even_when_the_root_is_an_alias() {
        let (_temp, data, mut budget) = fixture();
        let root = data.join("codex_native_api/identity.workbuddy-sessions");
        let session = setup(&root, "a");
        budget.lease_root = data.join("logical-alias");
        let logical_session = budget.lease_root.join(session.strip_prefix(&data).unwrap());
        let lease = protect(&logical_session);
        assert_eq!(clear_all(&data, &mut budget).bytes, 0);
        assert!(session.exists());
        drop(lease);
        assert!(clear_all(&data, &mut budget).bytes > 0);
        assert!(!session.exists());
    }

    #[cfg(unix)]
    #[test]
    fn never_follows_profile_or_gateway_links() {
        use std::os::unix::fs::symlink;
        let (_temp, data, mut budget) = fixture();
        let outside = data.join("other");
        let original = setup(&outside, "a");
        let api = data.join("codex_native_api");
        let session = setup(&api.join("identity.antigravity-sessions"), "b");
        symlink(&outside, api.join("identity.workbuddy-sessions")).unwrap();
        symlink(&outside, session.join("1".repeat(64)).join("link")).unwrap();
        assert!(clear_all(&data, &mut budget).bytes > 0);
        assert!(!session.exists() && original.join("checkpoint.json").exists());
    }
}
