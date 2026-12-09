//! Stamp the canonical Windows taskbar `System.AppUserModel.ID` (`com.google.antigravity`)
//! onto top-level windows of the default Antigravity Desktop main instance launched by Cockpit.
//!
//! Direct `Antigravity.exe` launches preserve Cockpit's loopback CDP attachment (Quota Capsule /
//! localization) and per-account proxy environment, while new Electron builds leave the window's
//! explicit `AppUserModelID` property empty unless launched through a shortcut carrying an AppID.
//! Filling `PKEY_AppUserModel_ID` when empty allows Windows taskbar pinned shortcuts with
//! `com.google.antigravity` (including custom proxy launcher shortcuts) to group the window
//! without disturbing isolated secondary multi-instances.

#[cfg(any(target_os = "windows", test))]
pub(crate) const DEFAULT_ANTIGRAVITY_DESKTOP_APP_USER_MODEL_ID: &str = "com.google.antigravity";

#[cfg(any(target_os = "windows", test))]
const CHROMIUM_MAIN_WINDOW_CLASS: &str = "Chrome_WidgetWin_1";
#[cfg(any(target_os = "windows", test))]
const WIN32_WS_CHILD: u32 = 0x4000_0000;
#[cfg(any(target_os = "windows", test))]
const WIN32_WS_EX_TOOLWINDOW: u32 = 0x0000_0080;

#[cfg(any(target_os = "windows", test))]
pub(crate) fn should_assign_default_desktop_app_user_model_id(
    user_data_dir: &str,
    is_isolated: bool,
) -> bool {
    user_data_dir.trim().is_empty() && !is_isolated
}

#[cfg(any(target_os = "windows", test))]
pub(crate) fn is_taskbar_main_window_candidate(
    is_visible: bool,
    has_owner: bool,
    style: u32,
    ex_style: u32,
    class_name: &str,
) -> bool {
    if has_owner
        || (style & WIN32_WS_CHILD) != 0
        || (ex_style & WIN32_WS_EX_TOOLWINDOW) != 0
    {
        return false;
    }
    is_visible || class_name == CHROMIUM_MAIN_WINDOW_CLASS
}

#[cfg(any(target_os = "windows", test))]
pub(crate) fn needs_app_user_model_id_stamp(existing: Option<&str>) -> bool {
    existing.map(str::trim).unwrap_or("").is_empty()
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    use windows::core::{GUID, PROPVARIANT};
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RPC_E_CHANGED_MODE};
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::PropertiesSystem::{
        IPropertyStore, PSCoerceToCanonicalValue, SHGetPropertyStoreForWindow, PROPERTYKEY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindow, GetWindowLongPtrW, GetWindowThreadProcessId,
        IsWindowVisible, GWL_EXSTYLE, GWL_STYLE, GW_OWNER,
    };

    use super::{
        is_taskbar_main_window_candidate, needs_app_user_model_id_stamp,
        DEFAULT_ANTIGRAVITY_DESKTOP_APP_USER_MODEL_ID,
    };

    /// `System.AppUserModel.ID` (`{9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3}, 5`).
    const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
        pid: 5,
    };

    const WATCH_TIMEOUT: Duration = Duration::from_secs(20);
    const FAST_POLL_WINDOW: Duration = Duration::from_secs(5);
    const FAST_POLL_INTERVAL: Duration = Duration::from_millis(50);
    const STEADY_POLL_INTERVAL: Duration = Duration::from_millis(150);
    const POST_VISIBLE_SETTLE: Duration = Duration::from_secs(2);

    static WATCHER_GENERATION: AtomicU64 = AtomicU64::new(0);

    struct ComApartmentGuard {
        should_uninit: bool,
    }

    impl ComApartmentGuard {
        fn init() -> Option<Self> {
            let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            if hr.is_ok() {
                Some(Self { should_uninit: true })
            } else if hr == RPC_E_CHANGED_MODE {
                Some(Self { should_uninit: false })
            } else {
                None
            }
        }
    }

    impl Drop for ComApartmentGuard {
        fn drop(&mut self) {
            if self.should_uninit {
                unsafe { CoUninitialize() };
            }
        }
    }

    #[derive(Default)]
    struct StampScanOutcome {
        stamped_count: usize,
        visible_confirmed_count: usize,
    }

    pub(crate) fn schedule_default_desktop_window_aumid(initial_pid: u32) {
        if initial_pid == 0 {
            return;
        }
        let generation = WATCHER_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
        let _ = thread::Builder::new()
            .name("ag-desktop-aumid".into())
            .spawn(move || watch_and_stamp_default_desktop_windows(initial_pid, generation));
    }

    fn watch_and_stamp_default_desktop_windows(initial_pid: u32, generation: u64) {
        let Some(_com) = ComApartmentGuard::init() else {
            return;
        };
        let started = Instant::now();
        let mut target_pid = initial_pid;
        let mut resolved_handoff = false;
        let mut visible_ready_since: Option<Instant> = None;
        let mut logged_stamp = false;

        while started.elapsed() < WATCH_TIMEOUT {
            if WATCHER_GENERATION.load(Ordering::Acquire) != generation
                || crate::modules::app_lifecycle::is_shutdown_started()
            {
                break;
            }

            if !crate::modules::process::is_pid_running(target_pid) {
                if !resolved_handoff {
                    resolved_handoff = true;
                    // `--reuse-window` can hand off from a short-lived launcher stub to the
                    // running default desktop main process (`user_data_dir = None`).
                    if let Some(main_pid) =
                        crate::modules::process::resolve_antigravity_legacy_pid(None, None)
                    {
                        target_pid = main_pid;
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }

            let outcome = stamp_eligible_windows_for_pid(
                target_pid,
                DEFAULT_ANTIGRAVITY_DESKTOP_APP_USER_MODEL_ID,
            );
            if outcome.stamped_count > 0 && !logged_stamp {
                crate::modules::logger::log_info(&format!(
                    "[Antigravity] 已为默认桌面主实例窗口补写 AppUserModelID={} (pid={})",
                    DEFAULT_ANTIGRAVITY_DESKTOP_APP_USER_MODEL_ID, target_pid
                ));
                logged_stamp = true;
            }

            if outcome.visible_confirmed_count > 0 {
                let since = *visible_ready_since.get_or_insert_with(Instant::now);
                if since.elapsed() >= POST_VISIBLE_SETTLE {
                    break;
                }
            } else {
                visible_ready_since = None;
            }

            let poll_interval = if started.elapsed() < FAST_POLL_WINDOW {
                FAST_POLL_INTERVAL
            } else {
                STEADY_POLL_INTERVAL
            };
            thread::sleep(poll_interval);
        }
    }

    fn stamp_eligible_windows_for_pid(pid: u32, app_user_model_id: &str) -> StampScanOutcome {
        struct EnumContext<'a> {
            pid: u32,
            app_user_model_id: &'a str,
            outcome: StampScanOutcome,
        }

        unsafe extern "system" fn visit(window: HWND, lparam: LPARAM) -> BOOL {
            let ctx = unsafe { &mut *(lparam.0 as *mut EnumContext<'_>) };
            let mut owner_pid = 0;
            unsafe { GetWindowThreadProcessId(window, Some(&mut owner_pid)) };
            if owner_pid != ctx.pid {
                return BOOL::from(true);
            }

            let is_visible = unsafe { IsWindowVisible(window) }.as_bool();
            let has_owner = unsafe { GetWindow(window, GW_OWNER) }
                .is_ok_and(|owner| !owner.is_invalid());
            let style = unsafe { GetWindowLongPtrW(window, GWL_STYLE) } as u32;
            let ex_style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32;
            let class_name = window_class_name(window);

            if !is_taskbar_main_window_candidate(
                is_visible,
                has_owner,
                style,
                ex_style,
                &class_name,
            ) {
                return BOOL::from(true);
            }

            match ensure_window_app_user_model_id(window, ctx.app_user_model_id) {
                Ok(stamped) => {
                    if stamped {
                        ctx.outcome.stamped_count += 1;
                    }
                    if is_visible {
                        ctx.outcome.visible_confirmed_count += 1;
                    }
                }
                Err(_) => {}
            }
            BOOL::from(true)
        }

        let mut ctx = EnumContext {
            pid,
            app_user_model_id,
            outcome: StampScanOutcome::default(),
        };
        let _ = unsafe {
            EnumWindows(
                Some(visit),
                LPARAM(&mut ctx as *mut EnumContext<'_> as isize),
            )
        };
        ctx.outcome
    }

    fn window_class_name(window: HWND) -> String {
        let mut buf = [0u16; 128];
        let len = unsafe { GetClassNameW(window, &mut buf) };
        if len <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..len as usize])
    }

    pub(super) fn read_window_app_user_model_id(window: HWND) -> Result<Option<String>, String> {
        let store: IPropertyStore =
            unsafe { SHGetPropertyStoreForWindow(window) }.map_err(|e| e.to_string())?;
        let value = unsafe { store.GetValue(&PKEY_APP_USER_MODEL_ID) }.map_err(|e| e.to_string())?;
        if value.is_empty() {
            return Ok(None);
        }
        let text = value.to_string();
        if text.trim().is_empty() {
            Ok(None)
        } else {
            Ok(Some(text))
        }
    }

    pub(super) fn ensure_window_app_user_model_id(
        window: HWND,
        app_user_model_id: &str,
    ) -> Result<bool, String> {
        let store: IPropertyStore =
            unsafe { SHGetPropertyStoreForWindow(window) }.map_err(|e| e.to_string())?;
        let existing = unsafe { store.GetValue(&PKEY_APP_USER_MODEL_ID) }
            .ok()
            .filter(|v| !v.is_empty())
            .map(|v| v.to_string());
        if !needs_app_user_model_id_stamp(existing.as_deref()) {
            return Ok(false);
        }

        let mut propvar = PROPVARIANT::from(app_user_model_id);
        let _ = unsafe { PSCoerceToCanonicalValue(&PKEY_APP_USER_MODEL_ID, &mut propvar) };
        unsafe {
            store
                .SetValue(&PKEY_APP_USER_MODEL_ID, &propvar)
                .map_err(|e| e.to_string())?;
            store.Commit().map_err(|e| e.to_string())?;
        }
        Ok(true)
    }

    #[cfg(test)]
    mod win32_tests {
        use super::*;
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::HINSTANCE;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, HMENU, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
        };

        #[test]
        fn stamps_empty_window_app_user_model_id_and_preserves_existing_explicit_id() {
            let _com = ComApartmentGuard::init().expect("COM apartment init");
            let class_name: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let title: Vec<u16> = "CockpitAumidTest\0".encode_utf16().collect();
            let hwnd = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(class_name.as_ptr()),
                    PCWSTR(title.as_ptr()),
                    WS_OVERLAPPEDWINDOW,
                    0,
                    0,
                    120,
                    80,
                    HWND::default(),
                    HMENU::default(),
                    HINSTANCE::default(),
                    None,
                )
            }
            .expect("create hidden test window");

            struct WindowCleanup(HWND);
            impl Drop for WindowCleanup {
                fn drop(&mut self) {
                    let _ = unsafe { DestroyWindow(self.0) };
                }
            }
            let _cleanup = WindowCleanup(hwnd);

            assert_eq!(read_window_app_user_model_id(hwnd).unwrap(), None);
            assert!(
                ensure_window_app_user_model_id(hwnd, DEFAULT_ANTIGRAVITY_DESKTOP_APP_USER_MODEL_ID)
                    .unwrap()
            );
            assert_eq!(
                read_window_app_user_model_id(hwnd).unwrap().as_deref(),
                Some(DEFAULT_ANTIGRAVITY_DESKTOP_APP_USER_MODEL_ID)
            );
            // Second pass must be a no-op and preserve any non-empty explicit AppUserModelID.
            assert!(!ensure_window_app_user_model_id(hwnd, "other.explicit.appid").unwrap());
            assert_eq!(
                read_window_app_user_model_id(hwnd).unwrap().as_deref(),
                Some(DEFAULT_ANTIGRAVITY_DESKTOP_APP_USER_MODEL_ID)
            );
        }
    }
}

#[cfg(target_os = "windows")]
pub(crate) use windows_impl::schedule_default_desktop_window_aumid;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_default_unisolated_desktop_launch_receives_canonical_aumid() {
        assert!(should_assign_default_desktop_app_user_model_id("", false));
        assert!(should_assign_default_desktop_app_user_model_id("   ", false));
        assert!(!should_assign_default_desktop_app_user_model_id(
            r"C:\Users\tester\AppData\Local\CockpitTools\ag-instance-1",
            false
        ));
        assert!(!should_assign_default_desktop_app_user_model_id("", true));
        assert!(!should_assign_default_desktop_app_user_model_id(
            r"C:\Users\tester\AppData\Local\CockpitTools\ag-instance-1",
            true
        ));
    }

    #[test]
    fn taskbar_window_filter_accepts_visible_or_preshow_chromium_top_level_windows_only() {
        // Pre-show Electron BrowserWindow (`Chrome_WidgetWin_1`) before `ShowWindow`
        assert!(is_taskbar_main_window_candidate(
            false,
            false,
            0x00CF_0000,
            0,
            "Chrome_WidgetWin_1"
        ));
        // Visible top-level application window regardless of class name
        assert!(is_taskbar_main_window_candidate(
            true,
            false,
            0x00CF_0000,
            0,
            "CustomMainWindowClass"
        ));
        // Hidden helper windows (`Chrome_WidgetWin_0`, IME, DDE) must be ignored
        assert!(!is_taskbar_main_window_candidate(
            false,
            false,
            0,
            0,
            "Chrome_WidgetWin_0"
        ));
        // Owned popups, child windows, and tool windows must not be stamped
        assert!(!is_taskbar_main_window_candidate(
            true,
            true,
            0x00CF_0000,
            0,
            "Chrome_WidgetWin_1"
        ));
        assert!(!is_taskbar_main_window_candidate(
            true,
            false,
            WIN32_WS_CHILD,
            0,
            "Chrome_WidgetWin_1"
        ));
        assert!(!is_taskbar_main_window_candidate(
            true,
            false,
            0x00CF_0000,
            WIN32_WS_EX_TOOLWINDOW,
            "Chrome_WidgetWin_1"
        ));
    }

    #[test]
    fn stamp_predicate_only_fills_missing_or_blank_app_user_model_ids() {
        assert!(needs_app_user_model_id_stamp(None));
        assert!(needs_app_user_model_id_stamp(Some("")));
        assert!(needs_app_user_model_id_stamp(Some("   ")));
        assert!(!needs_app_user_model_id_stamp(Some(
            DEFAULT_ANTIGRAVITY_DESKTOP_APP_USER_MODEL_ID
        )));
        assert!(!needs_app_user_model_id_stamp(Some("custom.pinned.id")));
    }
}
