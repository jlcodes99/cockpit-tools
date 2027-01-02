// Normal startup and the early Windows workers must never allocate a console.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod antigravity_plan_status;

fn main() {
    if std::env::args_os().nth(1).as_deref()
        == Some(std::ffi::OsStr::new("--antigravity-plan-status"))
    {
        let _ = antigravity_plan_status::run();
        return;
    }
    #[cfg(windows)]
    if let Some(code) = antigravity_cockpit_tools_lib::try_run_antigravity_background_worker() {
        std::process::exit(code);
    }
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    if let Some(code) = antigravity_cockpit_tools_lib::try_record_antigravity_ssh_host_key_proof() {
        std::process::exit(code);
    }
    if let Some(code) = antigravity_cockpit_tools_lib::try_run_codebuddy_cli() {
        std::process::exit(code);
    }
    #[cfg(target_os = "windows")]
    if let Some(code) = antigravity_cockpit_tools_lib::try_run_codex_package_launcher() {
        std::process::exit(code);
    }
    if let Some(code) = antigravity_cockpit_tools_lib::try_run_codex_cli_resume() {
        std::process::exit(code);
    }
    // Unoptimized Windows builds can exhaust Tokio's default worker stack
    // while activating the API service and checking the desktop proxy.
    #[cfg(all(windows, debug_assertions))]
    let _desktop_runtime = {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_stack_size(16 * 1024 * 1024)
            .build()
            .expect("create desktop runtime");
        tauri::async_runtime::set(runtime.handle().clone());
        runtime
    };
    antigravity_cockpit_tools_lib::run()
}
