//! Preserve per-host results and stop queued writes when a switch is superseded.
use super::SshServer;
use futures_util::{stream, StreamExt};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, Weak};
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

// Serialize updates to the same remote profile, including duplicate saved
// entries. Never hold the registry lock over an SSH connection.
type Profile = (String, u16, String, String);
static PROFILES: LazyLock<Mutex<HashMap<Profile, Weak<AsyncMutex<()>>>>> =
    LazyLock::new(Mutex::default);
pub(super) const PARALLEL_HOSTS: usize = 4;

pub(super) async fn lock(server: &SshServer) -> OwnedMutexGuard<()> {
    let key = (
        server.host.to_ascii_lowercase(),
        server.port,
        server.username.clone(),
        server.codex_home.trim_end_matches('/').to_string(),
    );
    lock_profile(key).await
}

async fn lock_profile(key: Profile) -> OwnedMutexGuard<()> {
    let lock = {
        let mut locks = PROFILES.lock().unwrap_or_else(|e| e.into_inner());
        locks.retain(|_, lock| lock.strong_count() != 0);
        locks.get(&key).and_then(Weak::upgrade).unwrap_or_else(|| {
            let lock = Arc::new(AsyncMutex::new(()));
            locks.insert(key, Arc::downgrade(&lock));
            lock
        })
    };
    lock.lock_owned().await
}

pub(super) async fn run<R, F: std::future::Future<Output = R>>(
    targets: Vec<SshServer>,
    is_current: impl Fn() -> bool,
    current_target: impl Fn(&SshServer) -> Result<Option<SshServer>, String>,
    sync: impl Fn(SshServer) -> F,
    mut publish: impl FnMut(R),
) -> Vec<(SshServer, String)> {
    let mut jobs = stream::iter(targets)
        .map(|server| async {
            let _guard = lock(&server).await;
            if !is_current() {
                return Ok(None);
            }
            // The preceding writer may have verified a fresh daemon while
            // this request waited. Reuse that receipt, not the queued copy.
            match current_target(&server) {
                Ok(None) => Ok(None),
                Ok(Some(latest)) => Ok(Some(sync(latest).await)),
                Err(error) => Err((server, error)),
            }
        })
        .buffer_unordered(PARALLEL_HOSTS);
    let mut failures = Vec::new();
    // Drain dispatched operations even if another host fails its selection check.
    while let Some(result) = jobs.next().await {
        match result {
            Ok(Some(result)) if is_current() => publish(result),
            Err(error) => failures.push(error),
            _ => {}
        }
    }
    failures
}

#[tokio::test]
async fn slow_host_does_not_lock_another_host_or_allow_parallel_writes_to_itself() {
    use tokio::time::{timeout, Duration};
    let profile = |host: &str| (host.to_string(), 22, "test".into(), "~/.codex".into());
    let first = lock_profile(profile("a")).await;
    let other = timeout(Duration::from_secs(1), lock_profile(profile("b")))
        .await
        .unwrap();
    assert!(
        timeout(Duration::from_millis(20), lock_profile(profile("a")))
            .await
            .is_err()
    );
    drop((first, other));
    let _next = timeout(Duration::from_secs(1), lock_profile(profile("a")))
        .await
        .unwrap();
}
