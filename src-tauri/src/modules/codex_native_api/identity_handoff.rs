//! Per-database handoff fence for work that can outlive its async waiter.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, LazyLock, Mutex, Weak,
    },
};

static HANDOFFS: LazyLock<Mutex<HashMap<PathBuf, Weak<AtomicBool>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(crate) struct HandoffGuard(Arc<AtomicBool>);

impl Drop for HandoffGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Callers use the same identity path as `handoff_scope`, without filesystem
/// scans or canonicalization. Move this guard into the actual blocking worker.
pub(crate) fn begin_handoff(path: &Path) -> Result<HandoffGuard, String> {
    let mut registry = HANDOFFS
        .lock()
        .map_err(|_| "API continuity handoff: identity fence is unavailable".to_owned())?;
    registry.retain(|_, work| work.strong_count() != 0);
    let work = match registry.get(path).and_then(Weak::upgrade) {
        Some(work) => {
            work.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .map_err(|_| "API continuity handoff: identity state is busy".to_owned())?;
            work
        }
        None => {
            let work = Arc::new(AtomicBool::new(true));
            registry.insert(path.to_owned(), Arc::downgrade(&work));
            work
        }
    };
    Ok(HandoffGuard(work))
}
