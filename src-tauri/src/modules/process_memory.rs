//! Windows memory pressure and working-set management for the host and its main WebView.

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
    fn trim_idle_process_memory_does_not_panic() {
        trim_idle_process_memory();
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
