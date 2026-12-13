//! Windows memory pressure and working-set management for the host and its main WebView.

/// Lower the WebView2 memory target while the window is hidden or minimized.
/// The controller remains active for frontend timers that refresh account quotas.
#[cfg(target_os = "windows")]
pub(crate) fn sync_main_webview_memory_target<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    // Read visibility, notify the frontend and update WebView2 in order on the UI thread.
    let ui_app = app.clone();
    if let Err(error) = app.run_on_main_thread(move || sync_main_webview_on_ui_thread(&ui_app)) {
        super::logger::log_warn(&format!(
            "[Memory] Failed to schedule WebView update: {error}"
        ));
    }
}

#[cfg(target_os = "windows")]
fn sync_main_webview_on_ui_thread<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use std::sync::atomic::AtomicBool;
    use tauri::{Emitter, EventTarget, Manager};
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{IsIconic, IsWindowVisible},
    };

    static LAST_VISIBLE: AtomicBool = AtomicBool::new(true);
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let Ok(handle) = window.hwnd() else {
        return;
    };
    let hwnd = HWND(handle.0 as _);
    // SAFETY: hwnd is the current main window's handle on its owning UI thread.
    let visible = unsafe { !IsIconic(hwnd).as_bool() && IsWindowVisible(hwnd).as_bool() };
    sync_visibility_and_memory(
        &LAST_VISIBLE,
        visible,
        |value| {
            app.emit_to(
                EventTarget::webview_window("main"),
                "main-window-content-visibility",
                value,
            )
            .is_ok()
        },
        |value| set_webview_memory_target(&window, value),
    );
}

#[cfg(any(target_os = "windows", test))]
fn sync_visibility_and_memory(
    last_visible: &std::sync::atomic::AtomicBool,
    visible: bool,
    notify: impl FnOnce(bool) -> bool,
    update_webview: impl FnOnce(bool),
) {
    use std::sync::atomic::Ordering;

    // Wry holds its window ID mutex during a synchronous with_webview callback.
    // Finish emitting first: eval_script would otherwise lock the same mutex again.
    if visible != last_visible.load(Ordering::Relaxed) && notify(visible) {
        last_visible.store(visible, Ordering::Relaxed);
    }
    update_webview(visible);
}

#[cfg(target_os = "windows")]
fn set_webview_memory_target<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>, visible: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows_core::Interface;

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
                    Ok(()) => super::logger::log_info(&format!(
                        "[Memory] Main WebView2 memory target: {label}"
                    )),
                    Err(error) => super::logger::log_warn(&format!(
                        "[Memory] Failed to set the main WebView2 memory target: {error}"
                    )),
                }
            }
        }
    });
}

/// Defer optional work before Windows exhausts system-wide commit capacity.
#[cfg(target_os = "windows")]
pub(crate) fn background_work_allowed() -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};

    static PAUSED: AtomicBool = AtomicBool::new(false);
    let size = std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32;
    let mut info = PERFORMANCE_INFORMATION {
        cb: size,
        ..Default::default()
    };
    // SAFETY: info is writable and size is the exact size of the Win32 structure.
    if unsafe { GetPerformanceInfo(&mut info, size) }.is_err() || info.PageSize == 0 {
        return !PAUSED.load(Ordering::Relaxed);
    }
    let remaining = info
        .CommitLimit
        .saturating_sub(info.CommitTotal)
        .saturating_mul(info.PageSize);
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
    fn visibility_changes_are_published_before_entering_the_webview() {
        use std::cell::RefCell;
        use std::sync::atomic::AtomicBool;

        let last_visible = AtomicBool::new(true);
        let calls = RefCell::new(Vec::new());
        for visible in [false, false, true] {
            super::sync_visibility_and_memory(
                &last_visible,
                visible,
                |value| {
                    calls.borrow_mut().push(("notify", value));
                    true
                },
                |value| calls.borrow_mut().push(("webview", value)),
            );
        }
        assert_eq!(
            calls.into_inner(),
            [
                ("notify", false),
                ("webview", false),
                ("webview", false),
                ("notify", true),
                ("webview", true),
            ]
        );
    }

    #[test]
    fn failed_notification_is_retried_without_skipping_the_memory_update() {
        use std::sync::atomic::{AtomicBool, Ordering};

        let last_visible = AtomicBool::new(true);
        let mut updates = Vec::new();
        for success in [false, true] {
            super::sync_visibility_and_memory(
                &last_visible,
                false,
                |_| success,
                |visible| updates.push(visible),
            );
            assert_eq!(last_visible.load(Ordering::Relaxed), !success);
        }
        assert_eq!(updates, [false, false]);
    }

    #[test]
    fn trim_idle_process_memory_does_not_panic() {
        trim_idle_process_memory();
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
