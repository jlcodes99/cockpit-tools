use std::io::{Error, ErrorKind};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, MutexGuard};

const EXIT_FLOW_IDLE: u8 = 0;
const EXIT_FLOW_DRAINING: u8 = 1;
const EXIT_FLOW_READY: u8 = 2;

static SHUTDOWN_STARTED: AtomicBool = AtomicBool::new(false);
static EXIT_FLOW_STATE: AtomicU8 = AtomicU8::new(EXIT_FLOW_IDLE);
static PROCESS_SPAWN_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitRequestDecision {
    KeepAliveInTray,
    BeginDrainAndPreventExit,
    PreventExitWhileDraining,
    ProceedExitWithCleanup,
    ProceedExitAlreadyCleaned,
}

pub struct ProcessSpawnGuard {
    _guard: MutexGuard<'static, ()>,
}

fn lock_process_spawn() -> MutexGuard<'static, ()> {
    PROCESS_SPAWN_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn is_shutdown_started() -> bool {
    SHUTDOWN_STARTED.load(Ordering::SeqCst)
}

pub fn begin_shutdown() -> bool {
    let _spawn_guard = lock_process_spawn();
    let first = !SHUTDOWN_STARTED.swap(true, Ordering::SeqCst);
    if first {
        crate::modules::ssh_server::close_api_service_tunnels();
    }
    first
}

#[cfg(target_os = "windows")]
fn cancel_system_shutdown() {
    let _spawn_guard = lock_process_spawn();
    SHUTDOWN_STARTED.store(false, Ordering::SeqCst);
}

pub fn acquire_process_spawn_guard(program: &str) -> std::io::Result<ProcessSpawnGuard> {
    let guard = lock_process_spawn();
    if !process_spawn_allowed(is_shutdown_started()) {
        return Err(Error::new(
            ErrorKind::Interrupted,
            format!("系统正在关闭，已取消启动 {}", program),
        ));
    }
    Ok(ProcessSpawnGuard { _guard: guard })
}

#[cfg(target_os = "windows")]
pub fn install_system_shutdown_listener() -> Result<(), String> {
    use std::sync::mpsc::sync_channel;

    let (shutdown_tx, shutdown_rx) = sync_channel::<()>(1);
    std::thread::Builder::new()
        .name("cockpit-system-shutdown-cleanup".to_string())
        .spawn(move || {
            if shutdown_rx.recv().is_ok() {
                crate::modules::logger::log_info(
                    "[Lifecycle] Windows 正在关闭，停止后台注入并禁止创建新子进程",
                );
                crate::modules::codex_app_injection::stop_all();
                crate::modules::t3code_app_injection::stop_all();
                crate::modules::antigravity_composer_status::stop_all();
                crate::modules::codex_proxy_engine::shutdown_all();
            }
        })
        .map_err(|error| format!("启动 Windows 关机清理线程失败: {}", error))?;

    std::thread::Builder::new()
        .name("cockpit-system-shutdown-listener".to_string())
        .spawn(move || {
            if let Err(error) = run_windows_shutdown_message_loop(shutdown_tx) {
                crate::modules::logger::log_warn(&format!(
                    "[Lifecycle] Windows 关机监听退出: {}",
                    error
                ));
            }
        })
        .map_err(|error| format!("启动 Windows 关机监听线程失败: {}", error))?;

    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn install_system_shutdown_listener() -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "windows")]
fn run_windows_shutdown_message_loop(
    shutdown_tx: std::sync::mpsc::SyncSender<()>,
) -> Result<(), String> {
    use std::ffi::c_void;
    use std::sync::OnceLock;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW,
        TranslateMessage, MSG, WM_ENDSESSION, WM_QUERYENDSESSION, WNDCLASSW, WS_EX_TOOLWINDOW,
        WS_OVERLAPPED,
    };

    static SHUTDOWN_TX: OnceLock<std::sync::mpsc::SyncSender<()>> = OnceLock::new();

    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            WM_QUERYENDSESSION => {
                begin_shutdown();
                LRESULT(1)
            }
            WM_ENDSESSION if wparam.0 != 0 => {
                begin_shutdown();
                if let Some(sender) = SHUTDOWN_TX.get() {
                    let _ = sender.try_send(());
                }
                LRESULT(0)
            }
            WM_ENDSESSION => {
                cancel_system_shutdown();
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
        }
    }

    SHUTDOWN_TX
        .set(shutdown_tx)
        .map_err(|_| "Windows 关机监听已初始化".to_string())?;

    let class_name = format!("CockpitToolsShutdownListener-{}\0", std::process::id())
        .encode_utf16()
        .collect::<Vec<_>>();
    let window_name = "Cockpit Tools Shutdown Listener\0"
        .encode_utf16()
        .collect::<Vec<_>>();

    unsafe {
        let module = GetModuleHandleW(None)
            .map_err(|error| format!("读取 Windows 模块句柄失败: {}", error))?;
        let instance = HINSTANCE(module.0);
        let window_class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        if RegisterClassW(&window_class) == 0 {
            return Err(format!(
                "注册 Windows 关机监听窗口失败: {}",
                std::io::Error::last_os_error()
            ));
        }

        let _window = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(window_name.as_ptr()),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            instance,
            None::<*const c_void>,
        )
        .map_err(|error| format!("创建 Windows 关机监听窗口失败: {}", error))?;

        let mut message = MSG::default();
        loop {
            let result = GetMessageW(&mut message, None, 0, 0);
            if result.0 == -1 {
                return Err(format!(
                    "读取 Windows 关机消息失败: {}",
                    std::io::Error::last_os_error()
                ));
            }
            if !result.as_bool() {
                break;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    Ok(())
}

fn decide_exit_request_for_state(
    state: &AtomicU8,
    keep_alive_in_tray: bool,
    shutdown_started: bool,
    native_api_running: bool,
) -> ExitRequestDecision {
    if !shutdown_started && keep_alive_in_tray && state.load(Ordering::SeqCst) == EXIT_FLOW_IDLE {
        return ExitRequestDecision::KeepAliveInTray;
    }
    loop {
        match state.load(Ordering::SeqCst) {
            EXIT_FLOW_DRAINING => return ExitRequestDecision::PreventExitWhileDraining,
            EXIT_FLOW_READY => return ExitRequestDecision::ProceedExitAlreadyCleaned,
            EXIT_FLOW_IDLE => {
                let next = if native_api_running {
                    EXIT_FLOW_DRAINING
                } else {
                    EXIT_FLOW_READY
                };
                if state
                    .compare_exchange(EXIT_FLOW_IDLE, next, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
                {
                    return if native_api_running {
                        ExitRequestDecision::BeginDrainAndPreventExit
                    } else {
                        ExitRequestDecision::ProceedExitWithCleanup
                    };
                }
            }
            _ => return ExitRequestDecision::ProceedExitAlreadyCleaned,
        }
    }
}

pub fn handle_exit_request(
    keep_alive_in_tray: bool,
    native_api_running: bool,
) -> ExitRequestDecision {
    decide_exit_request_for_state(
        &EXIT_FLOW_STATE,
        keep_alive_in_tray,
        is_shutdown_started(),
        native_api_running,
    )
}

pub fn mark_exit_drain_complete() {
    let _ = EXIT_FLOW_STATE.compare_exchange(
        EXIT_FLOW_DRAINING,
        EXIT_FLOW_READY,
        Ordering::SeqCst,
        Ordering::SeqCst,
    );
}

fn process_spawn_allowed(shutdown_started: bool) -> bool {
    !shutdown_started
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_keep_alive_only_applies_before_shutdown_starts() {
        let state = AtomicU8::new(EXIT_FLOW_IDLE);
        assert_eq!(
            decide_exit_request_for_state(&state, true, false, true),
            ExitRequestDecision::KeepAliveInTray
        );
        assert_eq!(state.load(Ordering::SeqCst), EXIT_FLOW_IDLE);
    }

    #[test]
    fn destroying_last_window_during_gateway_drain_keeps_preventing_exit_until_ready() {
        let state = AtomicU8::new(EXIT_FLOW_IDLE);
        // 1. User requests quit while native API is running -> transition to Draining.
        assert_eq!(
            decide_exit_request_for_state(&state, false, false, true),
            ExitRequestDecision::BeginDrainAndPreventExit
        );
        // 2. Tearing down the last WebviewWindow makes Wry fire a second ExitRequested -> must keep draining.
        assert_eq!(
            decide_exit_request_for_state(&state, false, true, true),
            ExitRequestDecision::PreventExitWhileDraining
        );
        // 3. Gateway drain finishes -> transition to Ready and allow final app.exit(0) without re-running cleanup.
        let _ = state.compare_exchange(
            EXIT_FLOW_DRAINING,
            EXIT_FLOW_READY,
            Ordering::SeqCst,
            Ordering::SeqCst,
        );
        assert_eq!(
            decide_exit_request_for_state(&state, false, true, false),
            ExitRequestDecision::ProceedExitAlreadyCleaned
        );
    }

    #[test]
    fn direct_exit_without_native_api_runs_cleanup_once() {
        let state = AtomicU8::new(EXIT_FLOW_IDLE);
        assert_eq!(
            decide_exit_request_for_state(&state, false, false, false),
            ExitRequestDecision::ProceedExitWithCleanup
        );
        assert_eq!(
            decide_exit_request_for_state(&state, false, true, false),
            ExitRequestDecision::ProceedExitAlreadyCleaned
        );
    }
}
