//! In-memory snapshots for native routing. A new request still resolves its
//! own key scope, runtime overlays, restrictions, quota and scheduler state.
use super::CodexAccount;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Instant, SystemTime};

const MAX_ENTRIES: usize = 1024;
const MAX_SOURCE_BYTES: u64 = 32 * 1024 * 1024;

#[derive(PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: SystemTime,
    #[cfg(unix)]
    file: (u64, u64, i64, i64),
    #[cfg(windows)]
    created: u64,
}

fn stamp(path: &Path) -> std::io::Result<Stamp> {
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    #[cfg(windows)]
    use std::os::windows::fs::MetadataExt;
    let metadata = path.metadata()?;
    Ok(Stamp {
        len: metadata.len(),
        modified: metadata.modified()?,
        #[cfg(unix)]
        file: (
            metadata.dev(),
            metadata.ino(),
            metadata.ctime(),
            metadata.ctime_nsec(),
        ),
        #[cfg(windows)]
        created: metadata.creation_time(),
    })
}

fn revision(path: &Path, tombstone: &Path) -> Option<(Stamp, Option<Stamp>)> {
    let marker = match stamp(tombstone) {
        Ok(stamp) => Some(stamp),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return None,
    };
    Some((stamp(path).ok()?, marker))
}

type Snapshot = Arc<OnceLock<Option<CodexAccount>>>;

struct Entry {
    revision: (Stamp, Option<Stamp>),
    value: Snapshot,
    used: Instant,
}

#[derive(Default)]
struct Cache {
    entries: HashMap<PathBuf, Entry>,
    bytes: u64,
    last_sweep: Option<Instant>,
}

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Default::default);

impl Cache {
    fn remove(&mut self, path: &Path) {
        if let Some(entry) = self.entries.remove(path) {
            self.bytes -= entry.revision.0.len;
        }
    }

    fn slot(&mut self, path: &Path, stamp: (Stamp, Option<Stamp>)) -> Snapshot {
        if let Some(entry) = self
            .entries
            .get_mut(path)
            .filter(|entry| entry.revision == stamp)
        {
            entry.used = Instant::now();
            return entry.value.clone();
        }
        self.remove(path);
        let value = Snapshot::default();
        let bytes = stamp.0.len;
        if bytes > MAX_SOURCE_BYTES {
            return value;
        }
        // Keep a working set for repeated requests. For pools larger than the
        // cache, don't evict every preceding member on every sequential pass.
        if self.entries.len() >= MAX_ENTRIES || self.bytes + bytes > MAX_SOURCE_BYTES {
            if self
                .last_sweep
                .is_some_and(|time| time.elapsed().as_secs() < 60)
            {
                return value;
            }
            self.last_sweep = Some(Instant::now());
            let expired: Vec<_> = self
                .entries
                .iter()
                .filter(|(_, entry)| entry.used.elapsed().as_secs() >= 60)
                .map(|(path, _)| path.clone())
                .collect();
            for path in expired {
                self.remove(&path);
            }
            if self.entries.len() >= MAX_ENTRIES || self.bytes + bytes > MAX_SOURCE_BYTES {
                return value;
            }
        }
        self.entries.insert(
            path.to_owned(),
            Entry {
                revision: stamp,
                value: value.clone(),
                used: Instant::now(),
            },
        );
        self.bytes += bytes;
        value
    }
}

pub(super) fn invalidate(path: &Path) {
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).remove(path);
}

pub(super) fn read(
    path: &Path,
    tombstone: &Path,
    mut load: impl FnMut() -> Option<CodexAccount>,
) -> Option<CodexAccount> {
    let Some(stamp) = revision(path, tombstone) else {
        invalidate(path);
        return load();
    };
    let slot = CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .slot(path, stamp);
    // No disk or keychain I/O under the shared map lock. Concurrent cold
    // requests share one decode for this particular account and revision.
    let value = slot.get_or_init(&mut load);
    if value.is_none() {
        let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if cache
            .entries
            .get(path)
            .is_some_and(|entry| Arc::ptr_eq(&entry.value, &slot))
        {
            cache.remove(path);
        }
    }
    value.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn routing_cache_shares_a_cold_read_and_never_caches_failure_or_deletion() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("account");
        let marker = temp.path().join("deleted");
        std::fs::write(&path, "original").unwrap();
        let calls = AtomicUsize::new(0);
        let load = || {
            read(&path, &marker, || {
                calls.fetch_add(1, Ordering::Relaxed);
                if marker.exists() {
                    return None;
                }
                let id = std::fs::read_to_string(&path).ok()?;
                Some(CodexAccount::new(
                    id,
                    "test@example.invalid".into(),
                    crate::models::codex::CodexTokens {
                        access_token: "access".into(),
                        refresh_token: None,
                        id_token: "id".into(),
                    },
                ))
            })
        };
        assert!(read(&path, &marker, || None).is_none());
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| assert_eq!(load().unwrap().id, "original"));
            }
        });
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        std::fs::write(&path, "rotated").unwrap();
        assert_eq!(load().unwrap().id, "rotated");
        std::fs::write(&marker, "deleted").unwrap();
        assert!(load().is_none());
        std::fs::remove_file(&marker).unwrap();
        assert_eq!(load().unwrap().id, "rotated");
        std::fs::remove_file(&path).unwrap();
        assert!(load().is_none());
    }
}
