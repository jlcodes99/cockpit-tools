//! Host memory pressure, working-set management, and native main-window visibility sync.

/// Lower the WebView2 memory target while the window is hidden or minimized.
/// The controller remains active for frontend timers that refresh account quotas.
#[cfg(target_os = "windows")]
pub(crate) fn sync_main_webview_memory_target<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use tauri::{Emitter, EventTarget, Manager};
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{IsIconic, IsWindowVisible},
    };
    use windows_core::Interface;

    static LAST_VISIBLE: AtomicBool = AtomicBool::new(true);
    static LAST_APPLIED_TARGET: std::sync::Mutex<Option<(usize, bool)>> =
        std::sync::Mutex::new(None);
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    // Wry holds its window ID lock while running with_webview on the UI thread.
    // A subscribed JS listener makes emit_to evaluate a script and take that
    // same lock. Publish visibility before entering the controller callback.
    let _ = app.run_on_main_thread(move || {
        // Query the native window on the WebView thread. A queued resize can be
        // processed after the user has already restored or hidden the window.
        let Ok(handle) = window.hwnd() else { return };
        let hwnd = HWND(handle.0);
        let hwnd_key = hwnd.0 as usize;
        // SAFETY: hwnd is the native handle of the main window on this UI thread.
        let visible = unsafe { !IsIconic(hwnd).as_bool() && IsWindowVisible(hwnd).as_bool() };
        if visible != LAST_VISIBLE.load(Ordering::Relaxed)
            && window
                .emit_to(
                    EventTarget::webview_window("main"),
                    "main-window-content-visibility",
                    visible,
                )
                .is_ok()
        {
            LAST_VISIBLE.store(visible, Ordering::Relaxed);
        }
        if LAST_APPLIED_TARGET
            .lock()
            .is_ok_and(|guard| *guard == Some((hwnd_key, visible)))
        {
            return;
        }
        let _ = window.with_webview(move |webview| {
            // SAFETY: Wry provides the live controller on its owning UI thread.
            unsafe {
                let (target, label) = if visible {
                    (COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL, "normal")
                } else {
                    (COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, "low")
                };
                let Ok(webview) = webview.controller().CoreWebView2() else {
                    return;
                };
                // Older installed WebView2 runtimes may not expose this interface.
                let Ok(webview) = webview.cast::<ICoreWebView2_19>() else {
                    return;
                };
                let mut current = COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL;
                if webview.MemoryUsageTargetLevel(&mut current).is_ok() && current != target {
                    match webview.SetMemoryUsageTargetLevel(target) {
                        Ok(()) => {
                            if let Ok(mut guard) = LAST_APPLIED_TARGET.lock() {
                                *guard = Some((hwnd_key, visible));
                            }
                            super::logger::log_info(&format!(
                                "[Memory] Main WebView2 memory target: {label}"
                            ));
                        }
                        Err(error) => super::logger::log_warn(&format!(
                            "[Memory] Failed to set the main WebView2 memory target: {error}"
                        )),
                    }
                } else if let Ok(mut guard) = LAST_APPLIED_TARGET.lock() {
                    *guard = Some((hwnd_key, visible));
                }
            }
        });
    });
}

/// Publish native main-window visibility changes on macOS (`hide`, miniaturize, `Cmd+H`).
/// `WKWebView` frequently keeps `document.hidden == false` while its `NSWindow` is ordered out
/// to the menu bar tray or miniaturized, which otherwise leaves UI-only timers polling in the background.
#[cfg(target_os = "macos")]
pub(crate) fn sync_main_webview_memory_target<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    macos_visibility::sync(app);
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub(crate) fn sync_main_webview_memory_target<R: tauri::Runtime>(_app: &tauri::AppHandle<R>) {}

pub(crate) fn reset_main_webview_visibility_cache() {
    #[cfg(target_os = "macos")]
    macos_visibility::reset_cache();
}

#[cfg(target_os = "macos")]
mod macos_visibility {
    use objc2::rc::Retained;
    use objc2::{define_class, msg_send, sel, DefinedClass as _, MainThreadOnly};
    use objc2_app_kit::{
        NSApplication, NSApplicationDidHideNotification, NSApplicationDidUnhideNotification,
        NSWindow, NSWindowDidChangeOcclusionStateNotification,
        NSWindowDidDeminiaturizeNotification, NSWindowDidMiniaturizeNotification,
    };
    use objc2_foundation::{MainThreadMarker, NSNotification, NSNotificationCenter, NSObject};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Mutex, Once};
    use tauri::{Emitter, EventTarget, Manager};

    static LAST_PUBLISHED: Mutex<Option<(usize, bool)>> = Mutex::new(None);
    static MAIN_NS_WINDOW_KEY: AtomicUsize = AtomicUsize::new(0);
    static NOTIFICATION_SYNC_QUEUED: AtomicBool = AtomicBool::new(false);

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "CockpitMainWindowVisibilityObserver"]
        struct VisibilityObserver;

        impl VisibilityObserver {
            #[unsafe(method(handleVisibilityNotification:))]
            fn handle_visibility_notification(&self, notification: &NSNotification) {
                if crate::modules::app_lifecycle::is_shutdown_started() {
                    return;
                }
                let is_window_notification =
                    notification.name().to_string().starts_with("NSWindow");
                let sender_key = notification
                    .object()
                    .map(|obj| Retained::as_ptr(&obj) as usize);
                if !should_handle_macos_notification(
                    is_window_notification,
                    sender_key,
                    MAIN_NS_WINDOW_KEY.load(Ordering::Acquire),
                ) {
                    return;
                }
                if let Some(app) = crate::get_app_handle() {
                    queue_deferred_sync(app.clone());
                }
            }
        }
    );

    impl VisibilityObserver {
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(());
            // SAFETY: NSObject `-init` takes no arguments and returns an initialized instance.
            unsafe { msg_send![super(this), init] }
        }
    }

    pub(super) fn macos_main_window_content_visible(
        app_hidden: bool,
        window_visible: bool,
        window_miniaturized: bool,
    ) -> bool {
        !app_hidden && window_visible && !window_miniaturized
    }

    pub(super) fn should_handle_macos_notification(
        is_window_notification: bool,
        sender_key: Option<usize>,
        tracked_main_key: usize,
    ) -> bool {
        if !is_window_notification {
            return true;
        }
        // Ignore child windows (floating cards, OAuth popups, previews) once the main NSWindow is known.
        match (tracked_main_key, sender_key) {
            (0, _) => true,
            (main_key, Some(sender)) => sender == main_key,
            (_, None) => true,
        }
    }

    pub(super) fn try_claim_deferred_sync(flag: &AtomicBool) -> bool {
        flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    /// `NSNotificationCenter` delivers notifications synchronously on the main thread, and Wry's
    /// `run_on_main_thread` executes inline when already on the main thread. Hop through an async
    /// worker task so we never re-enter Wry's `WindowsStore` `RefCell` during window close/teardown.
    fn queue_deferred_sync(app: tauri::AppHandle) {
        if !try_claim_deferred_sync(&NOTIFICATION_SYNC_QUEUED) {
            return;
        }
        tauri::async_runtime::spawn(async move {
            let target = app.clone();
            if app
                .run_on_main_thread(move || {
                    NOTIFICATION_SYNC_QUEUED.store(false, Ordering::Release);
                    sync_on_main_thread(&target);
                })
                .is_err()
            {
                NOTIFICATION_SYNC_QUEUED.store(false, Ordering::Release);
            }
        });
    }

    pub(super) fn reset_cache() {
        MAIN_NS_WINDOW_KEY.store(0, Ordering::Release);
        if let Ok(mut guard) = LAST_PUBLISHED.lock() {
            *guard = None;
        }
    }

    fn ensure_observers(mtm: MainThreadMarker) {
        static REGISTER: Once = Once::new();
        REGISTER.call_once(|| {
            let observer = VisibilityObserver::new(mtm);
            let center = NSNotificationCenter::defaultCenter();
            let selector = sel!(handleVisibilityNotification:);
            // Occlusion notifications act as a reliable wakeup hook after `orderOut:` / `makeKeyAndOrderFront:`,
            // while visibility itself intentionally matches `isVisible && !isMiniaturized && !app.isHidden`
            // so partially overlapped side-by-side windows keep updating on multi-window desktops.
            // SAFETY: `observer` is leaked below so its address stays valid for the process lifetime,
            // and `handleVisibilityNotification:` matches the single-NSNotification selector signature.
            unsafe {
                for name in [
                    NSWindowDidMiniaturizeNotification,
                    NSWindowDidDeminiaturizeNotification,
                    NSWindowDidChangeOcclusionStateNotification,
                    NSApplicationDidHideNotification,
                    NSApplicationDidUnhideNotification,
                ] {
                    center.addObserver_selector_name_object(&observer, selector, Some(name), None);
                }
            }
            std::mem::forget(observer);
        });
    }

    fn sync_on_main_thread<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
        if crate::modules::app_lifecycle::is_shutdown_started() {
            return;
        }
        let Some(mtm) = MainThreadMarker::new() else {
            super::super::logger::log_warn(
                "[Memory] macOS visibility sync skipped outside the main thread",
            );
            return;
        };
        ensure_observers(mtm);
        let Some(window) = app.get_webview_window("main") else {
            return;
        };
        let Ok(raw_ns_window) = window.ns_window() else {
            return;
        };
        let window_key = raw_ns_window as usize;
        MAIN_NS_WINDOW_KEY.store(window_key, Ordering::Release);
        // SAFETY: `raw_ns_window` is the live `NSWindow*` owned by this Tauri window on the main thread.
        let Some(ns_window) = (unsafe { raw_ns_window.cast::<NSWindow>().as_ref() }) else {
            return;
        };
        let ns_app = NSApplication::sharedApplication(mtm);
        let visible = macos_main_window_content_visible(
            ns_app.isHidden(),
            ns_window.isVisible(),
            ns_window.isMiniaturized(),
        );
        if LAST_PUBLISHED
            .lock()
            .is_ok_and(|guard| *guard == Some((window_key, visible)))
        {
            return;
        }
        if window
            .emit_to(
                EventTarget::webview_window("main"),
                "main-window-content-visibility",
                visible,
            )
            .is_ok()
        {
            if let Ok(mut guard) = LAST_PUBLISHED.lock() {
                *guard = Some((window_key, visible));
            }
        }
    }

    pub(super) fn sync<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
        if crate::modules::app_lifecycle::is_shutdown_started() {
            return;
        }
        let app_for_thread = app.clone();
        let _ = app.run_on_main_thread(move || {
            sync_on_main_thread(&app_for_thread);
        });
    }
}

/// Defer optional work before Windows exhausts system-wide commit capacity.
#[cfg(target_os = "windows")]
pub(super) fn remaining_commit_bytes() -> Option<usize> {
    use windows::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};

    let size = std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32;
    let mut info = PERFORMANCE_INFORMATION {
        cb: size,
        ..Default::default()
    };
    // SAFETY: info is writable and size is the exact size of the Win32 structure.
    if unsafe { GetPerformanceInfo(&mut info, size) }.is_err() || info.PageSize == 0 {
        return None;
    }
    Some(
        info.CommitLimit
            .saturating_sub(info.CommitTotal)
            .saturating_mul(info.PageSize),
    )
}

/// Defer optional work before Windows exhausts system-wide commit capacity.
#[cfg(target_os = "windows")]
pub(crate) fn background_work_allowed() -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};

    static PAUSED: AtomicBool = AtomicBool::new(false);
    let Some(remaining) = remaining_commit_bytes() else {
        return !PAUSED.load(Ordering::Relaxed);
    };
    let changed = PAUSED.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |paused| {
        let next = pause_for_commit(remaining, paused);
        (next != paused).then_some(next)
    });
    match changed {
        Ok(false) => {
            super::logger::log_warn(
                "[Memory] Windows commit pressure: pausing optional background work",
            );
            false
        }
        Ok(true) => {
            super::logger::log_info(
                "[Memory] Windows commit recovered: resuming optional background work",
            );
            true
        }
        Err(paused) => !paused,
    }
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn background_work_allowed() -> bool {
    true
}

#[cfg(target_os = "windows")]
fn pause_for_commit(remaining: usize, paused: bool) -> bool {
    const MIB: usize = 1024 * 1024;
    remaining < if paused { 512 * MIB } else { 256 * MIB }
}

/// Trim process working set when possible. Safe no-op on unsupported platforms.
pub fn trim_idle_process_memory() {
    #[cfg(target_os = "windows")]
    {
        windows_trim_working_set();
    }
    #[cfg(target_os = "macos")]
    {
        // No stable public API equivalent to EmptyWorkingSet; leave as no-op.
    }
    #[cfg(target_os = "linux")]
    {
        // Hint only — malloc_trim is glibc-specific and optional.
        // SAFETY: malloc_trim is a best-effort glibc extension.
        #[cfg(target_env = "gnu")]
        unsafe {
            extern "C" {
                fn malloc_trim(pad: usize) -> i32;
            }
            let _ = malloc_trim(0);
        }
    }
}

#[cfg(target_os = "windows")]
fn windows_trim_working_set() {
    use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
    use windows::Win32::System::Threading::GetCurrentProcess;

    // SAFETY: EmptyWorkingSet on current process is a documented best-effort API.
    unsafe {
        let handle = GetCurrentProcess();
        let _ = EmptyWorkingSet(handle);
    }
}

#[cfg(test)]
mod tests {
    use super::trim_idle_process_memory;

    #[test]
    fn trim_idle_process_memory_does_not_panic() {
        trim_idle_process_memory();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_visibility_and_notification_coalescing_behave_as_expected() {
        use super::macos_visibility::{
            macos_main_window_content_visible, should_handle_macos_notification,
            try_claim_deferred_sync,
        };
        use std::sync::atomic::{AtomicBool, Ordering};

        assert!(macos_main_window_content_visible(false, true, false));
        assert!(!macos_main_window_content_visible(true, true, false));
        assert!(!macos_main_window_content_visible(false, false, false));
        assert!(!macos_main_window_content_visible(false, true, true));
        assert!(!macos_main_window_content_visible(true, false, true));

        // App-level notifications always pass; window notifications filter out non-main windows.
        assert!(should_handle_macos_notification(
            false,
            Some(0x2000),
            0x1000
        ));
        assert!(should_handle_macos_notification(true, Some(0x1000), 0x1000));
        assert!(!should_handle_macos_notification(
            true,
            Some(0x2000),
            0x1000
        ));
        assert!(should_handle_macos_notification(true, Some(0x2000), 0));

        // Coalesce burst notifications until the queued main-thread task resets the flag.
        let flag = AtomicBool::new(false);
        assert!(try_claim_deferred_sync(&flag));
        assert!(!try_claim_deferred_sync(&flag));
        flag.store(false, Ordering::Release);
        assert!(try_claim_deferred_sync(&flag));
    }

    // The dispatcher lock belongs to Wry. A mock Rust event listener cannot
    // reproduce the synchronous script evaluation that caused the tray freeze.
    #[cfg(windows)]
    #[test]
    #[ignore = "opens an isolated WebView2 window on an interactive Windows desktop"]
    fn webview_listener_receives_hide_and_restore_without_deadlock() {
        use std::{sync::mpsc, time::Duration};
        use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

        let (tx, rx) = mpsc::channel();
        let ui = std::thread::spawn(move || {
            let data = tempfile::tempdir().unwrap();
            let webview_dir = data.path().join("webview");
            let mut context = crate::create_app_context();
            context.config_mut().app.windows.clear();
            context.config_mut().build.dev_url = None;
            let app = tauri::Builder::default()
                .any_thread()
                .setup(move |app| {
                    WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                        .data_directory(webview_dir)
                        .inner_size(320., 160.)
                        .on_web_resource_request(|_, response| {
                            *response.status_mut() = tauri::http::StatusCode::OK;
                            response.headers_mut().insert("content-type", "text/html".parse().unwrap());
                            *response.body_mut() = std::borrow::Cow::Borrowed(b"<!doctype html><title>Visibility test</title>");
                        })
                        .initialization_script(r#"
                          window.addEventListener('DOMContentLoaded', async () => {
                            const api = window.__TAURI_INTERNALS__;
                            await api.invoke('plugin:event|listen', {
                              event: 'main-window-content-visibility',
                              target: {kind: 'WebviewWindow', label: 'main'},
                              handler: api.transformCallback(e => api.invoke(e.payload ? 'shown' : 'hidden'))
                            });
                            await api.invoke('begin');
                          }, {once: true});
                        "#)
                        .build()?;
                    Ok(())
                })
                .invoke_handler(move |invoke| {
                    let window = invoke.message.webview();
                    let app = window.app_handle();
                    match invoke.message.command() {
                        "begin" => {
                            let main = app.get_webview_window("main").unwrap();
                            app.run_on_main_thread(move || {
                                main.hide().unwrap();
                                super::sync_main_webview_memory_target(main.app_handle());
                                main.show().unwrap();
                                super::sync_main_webview_memory_target(main.app_handle());
                            }).unwrap();
                        }
                        "hidden" => tx.send(false).unwrap(),
                        "shown" => {
                            tx.send(true).unwrap();
                            app.exit(0);
                        }
                        _ => return false,
                    }
                    invoke.resolver.resolve(());
                    true
                })
                .build(context)
                .unwrap();
            app.run_return(|_, _| {})
        });
        for expected in [false, true] {
            assert_eq!(rx.recv_timeout(Duration::from_secs(15)), Ok(expected));
        }
        assert_eq!(ui.join().unwrap(), 0);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn commit_pressure_pauses_and_requires_headroom_to_resume() {
        use super::pause_for_commit;

        let mib = 1024 * 1024;
        assert!(pause_for_commit(0, false));
        assert!(pause_for_commit(255 * mib, false));
        assert!(!pause_for_commit(256 * mib, false));
        assert!(pause_for_commit(300 * mib, true));
        assert!(!pause_for_commit(512 * mib, true));
    }
}
