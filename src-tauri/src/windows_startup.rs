//! Serialize cold launches until Tauri has finished creating the initial windows.
//!
//! tauri-plugin-single-instance 2.4.1 publishes its mutex before its IPC window.
//! A second process in that gap can miss FindWindowW and continue into setup.
//! Even once the IPC window exists, WebView2 can pump WM_COPYDATA during creation.
//! Leave argument forwarding and the lifetime lock to the plugin after Ready.

use windows::core::{Error, Owned, Result, HSTRING};
use windows::Win32::Foundation::{HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::System::Threading::{
    CreateMutexExW, ReleaseMutex, WaitForSingleObject, MUTEX_MODIFY_STATE,
    SYNCHRONIZATION_SYNCHRONIZE,
};

#[must_use]
pub(crate) struct StartupGuard(Owned<HANDLE>);

/// Only a timeout proves another launch is still holding the lock.
pub(crate) fn acquire(identifier: &str) -> Result<Option<StartupGuard>> {
    acquire_with_timeout(identifier, 15_000)
}

fn open_mutex(identifier: &str) -> Result<Owned<HANDLE>> {
    let name = HSTRING::from(format!(r"Local\{identifier}-startup"));
    let access = SYNCHRONIZATION_SYNCHRONIZE | MUTEX_MODIFY_STATE;
    // SAFETY: CreateMutexExW returns a non-inheritable handle owned by this call.
    unsafe { Ok(Owned::new(CreateMutexExW(None, &name, 0, access.0)?)) }
}

fn acquire_with_timeout(identifier: &str, timeout_ms: u32) -> Result<Option<StartupGuard>> {
    let mutex = open_mutex(identifier)?;
    // SAFETY: mutex stays open throughout the wait. An abandoned mutex also grants
    // ownership: a forwarding process may exit inside the plugin without running Drop.
    match unsafe { WaitForSingleObject(*mutex, timeout_ms) } {
        WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Some(StartupGuard(mutex))),
        WAIT_TIMEOUT => Ok(None),
        _ => Err(Error::from_win32()),
    }
}

impl Drop for StartupGuard {
    fn drop(&mut self) {
        // SAFETY: HANDLE is !Send, so the acquiring thread releases ownership
        // before Owned closes the handle.
        let released = unsafe { ReleaseMutex(*self.0) };
        debug_assert!(
            released.is_ok(),
            "failed to release startup mutex: {released:?}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn concurrent_launch_waits_for_ready_and_can_retry_after_timeout() {
        let id = format!("cockpit-startup-test-{}", std::process::id());
        let first = acquire(&id).unwrap().unwrap();
        thread::scope(|scope| {
            scope
                .spawn(|| assert!(acquire_with_timeout(&id, 0).unwrap().is_none()))
                .join()
                .unwrap();
            drop(first);
            scope
                .spawn(|| assert!(acquire_with_timeout(&id, 0).unwrap().is_some()))
                .join()
                .unwrap();
        });
    }

    #[test]
    fn a_forwarder_exiting_without_drop_does_not_block_the_next_launch() {
        let id = format!("cockpit-forwarder-test-{}", std::process::id());
        // Keep the kernel object alive after its owner thread exits.
        let _keep_alive = open_mutex(&id).unwrap();
        let owner_id = id.clone();
        thread::spawn(move || {
            let mutex = open_mutex(&owner_id).unwrap();
            // Close the handle and exit the thread without releasing ownership.
            assert_eq!(unsafe { WaitForSingleObject(*mutex, 0) }, WAIT_OBJECT_0);
        })
        .join()
        .unwrap();
        assert!(acquire(&id).unwrap().is_some());
    }
}
