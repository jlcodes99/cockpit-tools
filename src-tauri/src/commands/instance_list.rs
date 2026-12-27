//! Run filesystem and process discovery off the async runtime. Each platform
//! owns a reader. A refresh after an edit must not reuse an already-running
//! scan, but callers waiting behind it can share the next fresh snapshot.

use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use tokio::sync::{Mutex as AsyncMutex, OnceCell};

type Snapshot<T> = OnceCell<Result<Vec<T>, String>>;

pub(super) struct InstanceList<T> {
    active: AsyncMutex<()>,
    queued: Mutex<Weak<Snapshot<T>>>,
}

impl<T: Clone + Send + Sync + 'static> InstanceList<T> {
    pub const fn new() -> Self {
        Self {
            active: AsyncMutex::const_new(()),
            queued: Mutex::new(Weak::new()),
        }
    }

    pub async fn read(
        &'static self,
        platform: &'static str,
        scan: impl FnOnce() -> Result<Vec<T>, String> + Send + 'static,
    ) -> Result<Vec<T>, String> {
        self.read_for(platform, Duration::from_secs(15), scan).await
    }

    async fn read_for(
        &'static self,
        platform: &'static str,
        limit: Duration,
        scan: impl FnOnce() -> Result<Vec<T>, String> + Send + 'static,
    ) -> Result<Vec<T>, String> {
        let queued = {
            let mut slot = self.queued.lock().unwrap_or_else(|err| err.into_inner());
            slot.upgrade().unwrap_or_else(|| {
                let read = Arc::new(OnceCell::new());
                *slot = Arc::downgrade(&read);
                read
            })
        };
        let result = queued.get_or_init(|| async {
            let active = self.active.lock().await;
            *self.queued.lock().unwrap_or_else(|err| err.into_inner()) = Weak::new();
            tokio::task::spawn_blocking(move || {
                // A timed-out caller cannot cancel a blocking OS call. Keep
                // the slot until it exits so polling cannot stack up workers.
                let _active = active;
                scan()
            })
            .await
            .map_err(|error| format!("Instance scan ({platform}): {error}"))?
        });

        match tokio::time::timeout(limit, result).await {
            Ok(snapshot) => snapshot.clone(),
            Err(_) => {
                tracing::warn!("Instance scan timed out: platform={platform}, limit={limit:?}");
                Err("INSTANCE_LIST_TIMEOUT".to_string())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use tokio::sync::oneshot;

    #[test]
    fn one_process_snapshot_keeps_default_and_managed_directories_separate() {
        use crate::modules::{process::resolve_minimax_code_pid_from_entries, zcode_instance};
        use std::path::Path;

        let managed = Path::new("fixture").join("managed");
        let other = Path::new("fixture").join("managed-2");
        let default = Path::new("fixture").join("default");
        let entries = vec![
            (12, None),
            (
                13,
                Some(other.join("electron").to_string_lossy().into_owned()),
            ),
            (
                14,
                Some(managed.join("electron").to_string_lossy().into_owned()),
            ),
        ];
        // A recycled PID from another instance must not win over the path.
        assert_eq!(
            resolve_minimax_code_pid_from_entries(Some(13), None, &entries),
            Some(12)
        );
        assert_eq!(
            resolve_minimax_code_pid_from_entries(Some(13), managed.to_str(), &entries),
            Some(14)
        );
        assert_eq!(
            zcode_instance::resolve_pid_from_entries(None, Some(14), &default, &entries),
            Some(12)
        );
        assert_eq!(
            zcode_instance::resolve_pid_from_entries(Some(&managed), Some(13), &default, &entries),
            Some(14)
        );
        assert_eq!(
            zcode_instance::resolve_pid_from_entries(Some(&other), Some(12), &default, &entries),
            Some(13)
        );
    }

    #[tokio::test]
    async fn queued_reads_share_the_new_snapshot_without_reusing_a_pre_edit_scan() {
        static READER: InstanceList<i32> = InstanceList::new();
        let (started, ready) = oneshot::channel();
        let (resume, wait) = mpsc::channel();
        let old = tokio::spawn(READER.read("fixture", move || {
            started.send(()).unwrap();
            wait.recv_timeout(Duration::from_secs(2)).unwrap();
            Ok(vec![1])
        }));
        ready.await.unwrap();
        let (current, duplicate, ()) = tokio::join!(
            biased;
            READER.read("fixture", || Ok(vec![2])),
            READER.read("fixture", || panic!("duplicate scan")),
            async { resume.send(()).unwrap() }
        );
        assert_eq!(old.await.unwrap().unwrap(), vec![1]);
        assert_eq!(current.unwrap(), vec![2]);
        assert_eq!(duplicate.unwrap(), vec![2]);
        assert_eq!(
            READER.read("fixture", || Ok(vec![3])).await.unwrap(),
            vec![3]
        );
    }

    #[tokio::test]
    async fn a_timeout_never_restarts_the_blocked_worker_and_other_platforms_still_read() {
        static BLOCKED: InstanceList<i32> = InstanceList::new();
        static OTHER: InstanceList<i32> = InstanceList::new();
        let (started, ready) = oneshot::channel();
        let (resume, wait) = mpsc::channel();
        let short = Duration::from_millis(50);
        let task = tokio::spawn(BLOCKED.read_for("blocked", short, move || {
            let _ = started.send(());
            wait.recv_timeout(Duration::from_secs(3)).unwrap();
            Ok(vec![0])
        }));
        ready.await.unwrap();
        assert_eq!(task.await.unwrap().unwrap_err(), "INSTANCE_LIST_TIMEOUT");
        assert_eq!(OTHER.read("other", || Ok(vec![4])).await.unwrap(), vec![4]);
        let second = BLOCKED
            .read_for("blocked", short, || panic!("worker still running"))
            .await;
        assert_eq!(second.unwrap_err(), "INSTANCE_LIST_TIMEOUT");
        resume.send(()).unwrap();
        let error = BLOCKED.read("blocked", || Err("scan failed".into())).await;
        assert_eq!(error.unwrap_err(), "scan failed");
        assert_eq!(
            BLOCKED.read("blocked", || Ok(vec![5])).await.unwrap(),
            vec![5]
        );
    }
}
