use std::{
    ffi::OsStr,
    io,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    process::{self, Command, Stdio},
};

use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{BOOL, GENERIC_ALL, HANDLE},
        Security::SECURITY_ATTRIBUTES,
        System::{
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
                SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            },
            StationsAndDesktops::{CloseDesktop, CreateDesktopW, DESKTOP_CONTROL_FLAGS, HDESK},
            Threading::{GetCurrentProcess, CREATE_NO_WINDOW},
        },
    },
};

pub(super) const RUN_ARG: &str = "--antigravity-background-worker";
pub(super) const PID_MODE: &str = "pid";
pub(super) const DIRECT_MODE: &str = "direct";
const DESKTOP_PREFIX: &str = "CockpitAntigravityBackground-";

struct Desktop(HDESK);

impl Desktop {
    fn create() -> io::Result<Self> {
        let name = format!("{DESKTOP_PREFIX}{}", process::id());
        let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        let attributes = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: std::ptr::null_mut(),
            bInheritHandle: BOOL(1),
        };
        // This worker owns the only inheritable desktop handle. Windows uses it
        // for the CLI and its descendants, including tools that request a console.
        let desktop = unsafe {
            CreateDesktopW(
                PCWSTR(name.as_ptr()),
                PCWSTR::null(),
                None,
                DESKTOP_CONTROL_FLAGS(0),
                GENERIC_ALL.0,
                Some(&attributes),
            )
        }?;
        Ok(Self(desktop))
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        // SAFETY: the worker owns this handle and never attaches to the desktop.
        let _ = unsafe { CloseDesktop(self.0) };
    }
}

fn join_worker_job() -> io::Result<OwnedHandle> {
    // The OS closes this non-inheritable handle when the worker exits or is killed.
    let job = unsafe { CreateJobObjectW(None, PCWSTR::null()) }?;
    // SAFETY: CreateJobObjectW returned a new owned HANDLE.
    let job = unsafe { OwnedHandle::from_raw_handle(job.0) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    let handle = HANDLE(job.as_raw_handle());
    unsafe {
        SetInformationJobObject(
            handle,
            JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            std::mem::size_of_val(&limits) as u32,
        )?;
        // Joining before spawning ensures every descendant is covered, even if
        // its parent exits or the host times out while reading the output.
        AssignProcessToJobObject(handle, GetCurrentProcess())?;
    }
    Ok(job)
}

fn exit_with_error(error: io::Error) -> ! {
    eprintln!("Antigravity background worker: {error}");
    process::exit(1)
}

fn run_on_hidden_desktop(command: &mut Command, report_pid: bool) -> ! {
    let _desktop = Desktop::create().unwrap_or_else(|error| exit_with_error(error));
    let _job = join_worker_job().unwrap_or_else(|error| exit_with_error(error));
    if report_pid {
        // ACP already discards its stderr. Reserve the worker's stderr for the
        // actual CLI PID used to select the current process's identity log.
        command.stderr(Stdio::null());
    }
    let mut child = command
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .unwrap_or_else(|error| exit_with_error(error));
    if report_pid {
        eprintln!("{}", child.id());
    }
    match child.wait() {
        Ok(status) => process::exit(status.code().unwrap_or(1)),
        Err(error) => exit_with_error(error),
    }
}

pub(crate) fn try_run() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(OsStr::new(RUN_ARG)) {
        return None;
    }
    let report_pid = match args.next().as_deref().and_then(OsStr::to_str) {
        Some(PID_MODE) => true,
        Some(DIRECT_MODE) => false,
        _ => return Some(2),
    };
    let Some(binary) = args.next() else {
        return Some(2);
    };
    run_on_hidden_desktop(Command::new(binary).args(args), report_pid);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        process::Stdio,
        time::Duration,
    };
    use windows::Win32::Foundation::WAIT_OBJECT_0;
    use windows::Win32::System::{
        StationsAndDesktops::{GetThreadDesktop, GetUserObjectInformationW, UOI_NAME},
        Threading::{
            GetCurrentThreadId, OpenProcess, WaitForSingleObject, CREATE_NEW_CONSOLE,
            PROCESS_SYNCHRONIZE,
        },
    };

    const STAGE: &str = "COCKPIT_TEST_ANTIGRAVITY_BACKGROUND_DESKTOP_STAGE";

    fn fixture(stage: &str) -> Command {
        let thread = std::thread::current();
        let test = thread.name().unwrap();
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", test, "--nocapture"])
            .env(STAGE, stage);
        command
    }

    fn desktop_name() -> String {
        let mut buffer = [0u16; 256];
        unsafe {
            let desktop = GetThreadDesktop(GetCurrentThreadId()).unwrap();
            GetUserObjectInformationW(
                HANDLE(desktop.0),
                UOI_NAME,
                Some(buffer.as_mut_ptr().cast()),
                std::mem::size_of_val(&buffer) as u32,
                None,
            )
            .unwrap();
        }
        String::from_utf16_lossy(&buffer[..buffer.iter().position(|value| *value == 0).unwrap()])
    }

    #[test]
    fn worker_and_its_console_descendant_use_the_same_private_desktop() {
        match std::env::var(STAGE).as_deref() {
            Ok("worker") => run_on_hidden_desktop(&mut fixture("cli"), false),
            Ok("cli") => {
                let output = fixture("console")
                    .creation_flags(CREATE_NEW_CONSOLE.0)
                    .output()
                    .unwrap();
                assert!(output.status.success(), "{:?}", output);
                let desktop = desktop_name();
                assert!(desktop.starts_with(DESKTOP_PREFIX));
                assert!(
                    String::from_utf8_lossy(&output.stdout).contains(&format!("desktop={desktop}"))
                );
            }
            Ok("console") => println!("desktop={}", desktop_name()),
            _ => {
                let output = fixture("worker")
                    .creation_flags(CREATE_NO_WINDOW.0)
                    .output()
                    .unwrap();
                assert!(output.status.success(), "{:?}", output);
            }
        }
    }

    #[test]
    fn terminating_the_worker_stops_its_cli_process() {
        match std::env::var(STAGE).as_deref() {
            Ok("worker") => run_on_hidden_desktop(&mut fixture("cli"), false),
            Ok("cli") => {
                println!("cli-pid={}", process::id());
                io::stdout().flush().unwrap();
                std::thread::sleep(Duration::from_secs(10));
            }
            _ => {
                let mut worker = fixture("worker")
                    .creation_flags(CREATE_NO_WINDOW.0)
                    .stdout(Stdio::piped())
                    .spawn()
                    .unwrap();
                let pid = BufReader::new(worker.stdout.take().unwrap())
                    .lines()
                    .map_while(Result::ok)
                    .find_map(|line| line.strip_prefix("cli-pid=")?.parse::<u32>().ok())
                    .expect("CLI fixture did not start");
                let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }.unwrap();
                let child = unsafe { OwnedHandle::from_raw_handle(handle.0) };
                worker.kill().unwrap();
                worker.wait().unwrap();
                let outcome = unsafe { WaitForSingleObject(HANDLE(child.as_raw_handle()), 2000) };
                assert_eq!(outcome, WAIT_OBJECT_0, "CLI process outlived its worker");
            }
        }
    }

    #[tokio::test]
    async fn pid_channel_preserves_cli_input_output_and_exit_status() {
        use tokio::io::AsyncWriteExt;

        match std::env::var(STAGE).as_deref() {
            Ok("worker") => run_on_hidden_desktop(&mut fixture("cli"), true),
            Ok("cli") => {
                let mut request = String::new();
                io::stdin().read_line(&mut request).unwrap();
                println!("cli={}:{}", process::id(), request.trim_end());
                eprintln!("CLI diagnostics must not enter the PID channel");
                process::exit(7);
            }
            _ => {
                let mut worker = tokio::process::Command::from(fixture("worker"));
                let mut worker = worker
                    .creation_flags(CREATE_NO_WINDOW.0)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .kill_on_drop(true)
                    .spawn()
                    .unwrap();
                tokio::time::timeout(Duration::from_secs(5), async {
                    let pid = super::super::child_pid(&mut worker).await.unwrap();
                    assert_ne!(Some(pid), worker.id());
                    let mut stdin = worker.stdin.take().unwrap();
                    stdin.write_all(b"initialize\n").await.unwrap();
                    drop(stdin);
                    let output = worker.wait_with_output().await.unwrap();
                    assert_eq!(output.status.code(), Some(7));
                    assert!(String::from_utf8_lossy(&output.stdout)
                        .contains(&format!("cli={pid}:initialize")));
                })
                .await
                .expect("the worker did not forward its CLI streams");
            }
        }
    }
}
