// Normal startup and the early Windows workers must never allocate a console.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    if let Some(code) = run_installed_cli() {
        return code;
    }
    #[cfg(windows)]
    if let Some(code) = antigravity_cockpit_tools_lib::try_run_antigravity_background_worker() {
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
    antigravity_cockpit_tools_lib::run();
    ExitCode::SUCCESS
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn run_installed_cli() -> Option<ExitCode> {
    use std::ffi::{OsStr, OsString};
    use std::process::Termination;

    let mut args = std::env::args_os();
    let executable = args.next()?;
    let alias = cfg!(target_os = "macos")
        && std::path::Path::new(&executable).file_name() == Some(OsStr::new("cockpit-cli"));
    if !alias && args.next().as_deref() != Some(OsStr::new("--cockpit-cli")) {
        return None;
    }

    #[cfg(target_os = "windows")]
    unsafe {
        use windows::Win32::System::Console::{
            AttachConsole, SetConsoleCtrlHandler, ATTACH_PARENT_PROCESS,
        };
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        let _ = SetConsoleCtrlHandler(None, false);
    }

    let args = std::iter::once(OsString::from("cockpit-cli")).chain(args);
    Some(cockpit_cli::run(args).report())
}
