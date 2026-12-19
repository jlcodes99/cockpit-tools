//! Keeps re-entrant window requests out of WebView creation.
//!
//! On Windows, wry pumps window messages while it waits for WebView2, so another
//! request to open a window can run in the middle of that wait. The usual one is
//! a second launch, which the single-instance plugin delivers as `WM_COPYDATA`.
//! Creating a window there never completes: the main thread hangs, and every
//! later launch then blocks on the hung process.
use std::sync::{Mutex, MutexGuard};

type Request = Box<dyn FnOnce() + Send>;

static CREATIONS: Creations = Creations::new();

struct Creations(Mutex<State>);

struct State {
    active: usize,
    request: Option<Request>,
}

impl Creations {
    const fn new() -> Self {
        Self(Mutex::new(State {
            active: 0,
            request: None,
        }))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn begin(&'static self) -> CreationGuard {
        self.state().active += 1;
        CreationGuard(self)
    }

    fn defer(&self, request: impl FnOnce() + Send + 'static) -> bool {
        let mut state = self.state();
        if state.active == 0 {
            return false;
        }
        // Every request opens the main window, so repeated ones collapse into one.
        state.request = Some(Box::new(request));
        true
    }
}

/// Marks a WebView creation as running until it is dropped.
#[must_use]
pub struct CreationGuard(&'static Creations);

impl Drop for CreationGuard {
    fn drop(&mut self) {
        let request = {
            let mut state = self.0.state();
            state.active -= 1;
            if state.active == 0 {
                state.request.take()
            } else {
                None
            }
        };
        if let Some(request) = request {
            request();
        }
    }
}

pub fn begin() -> CreationGuard {
    CREATIONS.begin()
}

/// Keep `request` until the running creation ends. Returns `false`, without
/// keeping it, when no WebView is being created.
pub fn defer(request: impl FnOnce() + Send + 'static) -> bool {
    CREATIONS.defer(request)
}

#[cfg(test)]
mod tests {
    use super::Creations;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn requests_wait_for_the_outermost_creation_and_collapse() {
        static CREATIONS: Creations = Creations::new();
        static OPENED: AtomicUsize = AtomicUsize::new(0);
        let open = || {
            OPENED.fetch_add(1, Ordering::SeqCst);
        };

        assert!(!CREATIONS.defer(open));
        let startup = CREATIONS.begin();
        assert!(CREATIONS.defer(open));
        drop(CREATIONS.begin());
        assert!(CREATIONS.defer(open));
        assert_eq!(OPENED.load(Ordering::SeqCst), 0);

        drop(startup);
        assert_eq!(OPENED.load(Ordering::SeqCst), 1);
        assert!(!CREATIONS.defer(open));
        drop(CREATIONS.begin());
        assert_eq!(OPENED.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_failed_creation_still_releases_the_request() {
        static CREATIONS: Creations = Creations::new();
        static OPENED: AtomicUsize = AtomicUsize::new(0);
        fn create() -> Result<(), &'static str> {
            let _creation = CREATIONS.begin();
            assert!(CREATIONS.defer(|| {
                // A retry may create the window again, so the lock must be free here.
                drop(CREATIONS.begin());
                OPENED.fetch_add(1, Ordering::SeqCst);
            }));
            Err("WebView2 unavailable")
        }
        assert!(create().is_err());
        assert_eq!(OPENED.load(Ordering::SeqCst), 1);
    }
}
