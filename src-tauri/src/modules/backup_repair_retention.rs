// Only successful automatic Quick repairs participate. Older manifests do not
// identify their origin; the existing explicit behavior-cleanup action owns them.
use super::*;
use crate::modules::{codex_session_visibility as visibility, logger};
use std::collections::BTreeSet;
use std::ffi::OsStr;

const KEEP: usize = 3;
const COMPLETE: &str = "auto-quick-complete.json";
type PendingSnapshots = std::collections::BTreeMap<PathBuf, Vec<(PathBuf, Stamp)>>;
static QUEUE: Mutex<Option<PendingSnapshots>> = Mutex::new(None);

#[derive(serde::Serialize, serde::Deserialize)]
struct Stamp {
    completed_at: i64,
    home: PathBuf,
    files: u64,
    bytes: u64,
}

fn usage(path: &Path) -> UsageAccumulator {
    let mut map = HashMap::new();
    scan_tree(path, "repair", &mut map, 0);
    map.remove("repair").unwrap_or_default()
}

static CLEANUP: Mutex<()> = Mutex::new(());

pub(super) fn automatic(name: &str) -> bool {
    name.starts_with("backup-auto-") && visibility::is_session_visibility_repair_backup(name)
}

fn plain_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !m.is_symlink())
}

fn valid_scope(scope: &Path) -> bool {
    scope
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.len() == 32 && n.bytes().all(|b| b.is_ascii_hexdigit()))
        && plain_dir(scope)
        && scope
            .parent()
            .is_some_and(|p| plain_dir(p) && p.parent().is_some_and(plain_dir))
}

fn completed(path: &Path) -> Option<(i64, PathBuf, UsageAccumulator)> {
    let name = path.file_name()?.to_str()?;
    if !automatic(name) || !plain_dir(path) {
        return None;
    }
    let marker = path.join(COMPLETE);
    let meta = fs::symlink_metadata(&marker).ok()?;
    if !meta.is_file() || meta.len() > 65536 {
        return None;
    }
    let stamp: Stamp = serde_json::from_slice(&fs::read(marker).ok()?).ok()?;
    // A missing or truncated database must not displace a usable restore point.
    let current = usage(path);
    if current.file_count != stamp.files.checked_add(1)?
        || current.size_bytes != stamp.bytes.checked_add(meta.len())?
    {
        return None;
    }
    let home = stamp.home;
    if !home.is_absolute()
        || path.parent()?.file_name()?.to_str()? != scope_for_path(&home)
        || !fs::symlink_metadata(path.join("manifest.json"))
            .is_ok_and(|m| m.is_file() && m.len() > 0)
    {
        return None;
    }
    Some((stamp.completed_at, home, current))
}

// Bounded memory even when a scope contains years of unrelated backups.
fn visit_expired(
    scope: &Path,
    mut visit: impl FnMut(&Path) -> Result<(), String>,
) -> Result<(), String> {
    if !valid_scope(scope) {
        return Ok(());
    }
    let mut newest = BTreeSet::new();
    for (i, entry) in fs::read_dir(scope).map_err(|e| e.to_string())?.enumerate() {
        if i % 32 == 31 {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let entry = entry.map_err(|e| e.to_string())?;
        if !entry
            .file_name()
            .to_string_lossy()
            .starts_with("backup-auto-")
        {
            continue;
        }
        let path = entry.path();
        let Some((time, home, _)) = completed(&path) else {
            continue;
        };
        if visibility::repair_pending(&home) {
            return Ok(());
        }
        newest.insert((time, path));
        if newest.len() > KEEP {
            if let Some((_, old)) = newest.pop_first() {
                visit(&old)?;
            }
        }
    }
    Ok(())
}

fn process_scope(
    scope: &Path,
    clean: bool,
    result: &mut BackupCleanupResult,
) -> Result<(), String> {
    // This lock is never acquired by the repair or launch path.
    let _cleanup = if clean {
        Some(CLEANUP.lock().map_err(|e| e.to_string())?)
    } else {
        None
    };
    visit_expired(scope, |path| {
        let Some((_, home, bytes)) = completed(path) else {
            return Ok(());
        };
        if clean {
            if visibility::repair_pending(&home) {
                return Ok(());
            }
            ensure_backup_write_available()?;
            fs::remove_dir_all(path).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        result.deleted_directory_count += 1;
        result.deleted_file_count += bytes.file_count;
        result.deleted_size_bytes += bytes.size_bytes;
        Ok(())
    })
}

pub(super) fn all(root: &Path, clean: bool) -> Result<BackupCleanupResult, String> {
    let mut result = BackupCleanupResult::default();
    let codex = root.join(BEHAVIOR_DIR_NAME).join("codex");
    if !plain_dir(&codex) {
        return Ok(result);
    }
    for entry in fs::read_dir(codex).map_err(|e| e.to_string())? {
        let scope = entry.map_err(|e| e.to_string())?.path();
        process_scope(&scope, clean, &mut result)?;
    }
    if result.deleted_directory_count > 0 {
        result.sources.push("codex".into());
    }
    Ok(result)
}

fn mark(path: &Path, mut stamp: Stamp) -> Result<(), String> {
    let snapshot = usage(path);
    stamp.files = snapshot.file_count;
    stamp.bytes = snapshot.size_bytes;
    let bytes = serde_json::to_vec(&stamp).map_err(|e| e.to_string())?;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path.join(COMPLETE))
        .and_then(|mut file| file.write_all(&bytes))
        .map_err(|e| e.to_string())
}

pub(crate) fn finish(path: &Path, home: &Path) {
    if !path
        .file_name()
        .and_then(OsStr::to_str)
        .is_some_and(automatic)
    {
        return;
    }
    let Some(scope) = path.parent().map(Path::to_owned) else {
        return;
    };
    let Some(completed_at) = chrono::Utc::now().timestamp_nanos_opt() else {
        return;
    };
    let stamp = Stamp {
        completed_at,
        home: home.into(),
        files: 0,
        bytes: 0,
    };
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let running = queue.is_some();
    queue
        .get_or_insert_with(PendingSnapshots::new)
        .entry(scope)
        .or_default()
        .push((path.into(), stamp));
    drop(queue);
    if running {
        return;
    }
    tauri::async_runtime::spawn_blocking(move || loop {
        let (scope, batch) = {
            let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
            let Some(batch) = queue.as_mut().and_then(PendingSnapshots::pop_first) else {
                *queue = None;
                return;
            };
            batch
        };
        if !valid_scope(&scope) {
            continue;
        }
        for (path, stamp) in batch {
            if plain_dir(&path) {
                if let Err(e) = mark(&path, stamp) {
                    logger::log_warn(&format!("[Codex] repair backup marker: {e}"));
                }
            }
        }
        if let Err(e) = process_scope(&scope, true, &mut BackupCleanupResult::default()) {
            logger::log_warn(&format!("[Codex] repair backup cleanup: {e}"));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn snapshot(root: &Path, home: &Path, time: i64) -> PathBuf {
        let dir = root
            .join("behavior/codex")
            .join(scope_for_path(home))
            .join(format!("backup-auto-{time}-session-visibility-repair"));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("manifest.json"), b"{}").unwrap();
        mark(
            &dir,
            Stamp {
                completed_at: time,
                home: home.into(),
                files: 0,
                bytes: 0,
            },
        )
        .unwrap();
        dir
    }
    #[test]
    fn repair_retention_counts_only_expired_completed_snapshots_per_instance() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let mut expected = 0;
        for id in ["one", "two"] {
            let home = root.join(id);
            for t in [4, 2, 3, 5, 1] {
                let path = snapshot(root, &home, t);
                if t <= 2 {
                    expected += directory_size(&path);
                }
            }
            let active = snapshot(root, &home, 6);
            fs::remove_file(active.join(COMPLETE)).unwrap();
            let broken = snapshot(root, &home, 7);
            fs::remove_file(broken.join("manifest.json")).unwrap();
            let scope = active.parent().unwrap();
            fs::create_dir(scope.join("backup-old-session-visibility-repair")).unwrap();
            fs::create_dir(scope.join("backup-deep-session-visibility-repair")).unwrap();
        }
        assert_eq!(all(root, false).unwrap().deleted_size_bytes, expected);
        let report = all(root, true).unwrap();
        assert_eq!(report.deleted_directory_count, 4);
        assert_eq!(report.deleted_size_bytes, expected);
        assert_eq!(all(root, true).unwrap().deleted_directory_count, 0);
        for id in ["one", "two"] {
            let scope = root
                .join("behavior/codex")
                .join(scope_for_path(&root.join(id)));
            for t in 1..=7 {
                assert_eq!(
                    scope
                        .join(format!("backup-auto-{t}-session-visibility-repair"))
                        .exists(),
                    t > 2
                );
            }
            assert!(scope.join("backup-old-session-visibility-repair").exists());
            assert!(scope.join("backup-deep-session-visibility-repair").exists());
        }
        let mut usage = HashMap::new();
        scan_managed_root(root, &mut usage);
        assert!(usage["codexRepair"].size_bytes > 0);
        assert!(!usage.contains_key("codex"));
    }

    #[test]
    fn repair_retention_skips_pending_recovery_and_other_cleanup_preserves_automatic_snapshots() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        fs::create_dir(&home).unwrap();
        let journal = home.join(".cockpit-local-project-recovery.json");
        fs::write(&journal, b"pending").unwrap();
        let mut paths = Vec::new();
        for time in 0..5 {
            paths.push(snapshot(root.path(), &home, time));
        }
        assert_eq!(all(root.path(), true).unwrap().deleted_directory_count, 0);
        cleanup_managed_behavior_backups_at_root(root.path(), false).unwrap();
        assert!(paths.iter().all(|path| path.exists()));
        fs::remove_file(journal).unwrap();
        assert_eq!(all(root.path(), true).unwrap().deleted_directory_count, 2);
    }

    #[test]
    fn background_completion_keeps_three_and_rejects_incomplete_or_unmarked_backups() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        fs::create_dir(&home).unwrap();
        let scope = root
            .path()
            .join("behavior/codex")
            .join(scope_for_path(&home));
        let manual = scope.join("backup-manual-session-visibility-repair");
        fs::create_dir_all(&manual).unwrap();
        finish(&manual, &home);
        assert!(!manual.join(COMPLETE).exists());
        let truncated = snapshot(root.path(), &home, i64::MAX);
        fs::write(truncated.join("manifest.json"), b"{").unwrap();
        let mut paths = Vec::new();
        for i in 0..12 {
            let path = scope.join(format!("backup-auto-{i}-session-visibility-repair"));
            fs::create_dir(&path).unwrap();
            fs::write(path.join("manifest.json"), b"{}").unwrap();
            finish(&path, &home);
            paths.push(path);
        }
        for _ in 0..500 {
            if QUEUE.lock().unwrap().is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(QUEUE.lock().unwrap().is_none());
        assert!(truncated.is_dir());
        assert!(manual.is_dir());
        for (i, path) in paths.iter().enumerate() {
            assert_eq!(path.exists(), i >= 9);
        }
    }
}
