use std::{
    ffi::{OsStr, OsString},
    fs::File,
    io,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::Path,
    process::{self, Command, Stdio},
    sync::Mutex,
    thread,
};

use windows::{
    core::{PCWSTR, PWSTR},
    Win32::{
        Foundation::{SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT, WAIT_OBJECT_0},
        System::{
            Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE},
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
                SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            },
            StationsAndDesktops::{
                CloseDesktop, CreateDesktopW, OpenDesktopW, DESKTOP_CONTROL_FLAGS,
                DESKTOP_CREATEWINDOW, DESKTOP_READOBJECTS, HDESK,
            },
            Threading::{
                CreateProcessW, GetCurrentProcess, GetExitCodeProcess, WaitForSingleObject,
                CREATE_NO_WINDOW, INFINITE, PROCESS_INFORMATION, STARTF_USESTDHANDLES,
                STARTUPINFOW,
            },
        },
    },
};

#[path = "antigravity_background_worker.rs"]
pub(super) mod worker;

pub(super) const RUN_ARG: &str = "--antigravity-background-worker";
pub(super) const PID_MODE: &str = "pid";
pub(super) const DIRECT_MODE: &str = "direct";
const SCRIPT_PID_MODE: &str = "script-pid";
const SCRIPT_DIRECT_MODE: &str = "script-direct";
const DESKTOP_PREFIX: &str = "CockpitAntigravityBackground-";
static SHARED_DESKTOP_READY: Mutex<bool> = Mutex::new(false);

pub(super) fn shared_desktop_name() -> String {
    format!("{DESKTOP_PREFIX}{}", process::id())
}

pub(super) fn ensure_shared_desktop() -> io::Result<()> {
    let mut ready = SHARED_DESKTOP_READY
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if *ready {
        return Ok(());
    }

    // Creating a desktop can associate it with the calling thread, so keep
    // creation off threads used by the GUI or async runtime.
    thread::Builder::new()
        .spawn(|| -> io::Result<()> {
            let name = shared_desktop_name();
            let wide_name = wide(OsStr::new(&name));
            // Keep this non-inheritable handle open until the host exits so
            // the desktop survives even when no workers are running.
            let _desktop = unsafe {
                CreateDesktopW(
                    PCWSTR(wide_name.as_ptr()),
                    PCWSTR::null(),
                    None,
                    DESKTOP_CONTROL_FLAGS(0),
                    DESKTOP_CREATEWINDOW.0,
                    None,
                )
            }?;
            Ok(())
        })?
        .join()
        .map_err(|_| io::Error::other("Antigravity desktop setup thread panicked"))??;
    *ready = true;
    Ok(())
}

fn wide(name: &OsStr) -> Vec<u16> {
    name.encode_wide().chain(Some(0)).collect()
}

struct Desktop(HDESK);

impl Desktop {
    fn open(name: &[u16]) -> io::Result<Self> {
        // Keep the desktop available if the host exits while this worker runs.
        let desktop = unsafe {
            OpenDesktopW(
                PCWSTR(name.as_ptr()),
                DESKTOP_CONTROL_FLAGS(0),
                false,
                DESKTOP_READOBJECTS.0,
            )
        }?;
        Ok(Self(desktop))
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        // SAFETY: this handle is owned here and the worker never attaches to it.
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

fn append_quoted_arg(command_line: &mut Vec<u16>, arg: &OsStr) {
    const QUOTE: u16 = b'"' as u16;
    const BACKSLASH: u16 = b'\\' as u16;
    command_line.push(QUOTE);
    let mut backslashes = 0;
    for unit in arg.encode_wide() {
        if unit == BACKSLASH {
            backslashes += 1;
            continue;
        }
        // Double the backslashes before a quote, then escape that quote.
        if unit == QUOTE {
            command_line.extend(std::iter::repeat_n(BACKSLASH, backslashes + 1));
        }
        command_line.extend(std::iter::repeat_n(BACKSLASH, backslashes));
        command_line.push(unit);
        backslashes = 0;
    }
    command_line.extend(std::iter::repeat_n(BACKSLASH, backslashes * 2));
    command_line.push(QUOTE);
}

fn command_line(
    binary: &OsStr,
    args: impl IntoIterator<Item = impl AsRef<OsStr>>,
) -> io::Result<Vec<u16>> {
    let mut command_line = Vec::new();
    append_quoted_arg(&mut command_line, binary);
    for arg in args {
        command_line.push(b' ' as u16);
        append_quoted_arg(&mut command_line, arg.as_ref());
    }
    if command_line.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    command_line.push(0);
    Ok(command_line)
}

fn spawn_cli(
    desktop: &mut [u16],
    binary: &OsStr,
    args: impl IntoIterator<Item = OsString>,
    report_pid: bool,
) -> io::Result<(OwnedHandle, u32)> {
    let application = wide(binary);
    let mut command_line = command_line(binary, args)?;

    if std::env::var_os("COCKPIT_PLAN_TERMINAL").is_some() {
        return spawn_plan_terminal(desktop, &application, &mut command_line);
    }
    let stdin = unsafe { GetStdHandle(STD_INPUT_HANDLE) }.ok();
    let stdout = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) }.ok();
    // The ACP worker keeps stderr for the PID and discards CLI diagnostics.
    let stderr = (!report_pid)
        .then(|| unsafe { GetStdHandle(STD_ERROR_HANDLE) }.ok())
        .flatten();
    let null = if stdin.is_none() || stdout.is_none() || stderr.is_none() {
        let file = File::options().read(true).write(true).open("NUL")?;
        unsafe {
            SetHandleInformation(
                HANDLE(file.as_raw_handle()),
                HANDLE_FLAG_INHERIT.0,
                HANDLE_FLAG_INHERIT,
            )
        }?;
        Some(file)
    } else {
        None
    };
    let null_handle = null
        .as_ref()
        .map_or(HANDLE::default(), |file| HANDLE(file.as_raw_handle()));
    let startup = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        // Explicitly assign the desktop. Inheriting a desktop handle alone
        // does not always place the CLI and its console children there.
        lpDesktop: PWSTR(desktop.as_mut_ptr()),
        dwFlags: STARTF_USESTDHANDLES,
        hStdInput: stdin.unwrap_or(null_handle),
        hStdOutput: stdout.unwrap_or(null_handle),
        hStdError: stderr.unwrap_or(null_handle),
        ..Default::default()
    };
    let mut child = PROCESS_INFORMATION::default();
    unsafe {
        CreateProcessW(
            PCWSTR(application.as_ptr()),
            PWSTR(command_line.as_mut_ptr()),
            None,
            None,
            true,
            CREATE_NO_WINDOW,
            None,
            PCWSTR::null(),
            &startup,
            &mut child,
        )?;
        drop(OwnedHandle::from_raw_handle(child.hThread.0));
        Ok((
            OwnedHandle::from_raw_handle(child.hProcess.0),
            child.dwProcessId,
        ))
    }
}

// The statusLine callback only runs with a terminal. Reuse the hidden
// worker's pipes and kill-on-close job so no console window is shown.
fn spawn_plan_terminal(
    desktop: &mut [u16],
    application: &[u16],
    command_line: &mut [u16],
) -> io::Result<(OwnedHandle, u32)> {
    use windows::Win32::System::{
        Console::{ClosePseudoConsole, CreatePseudoConsole, COORD, HPCON},
        Threading::{
            DeleteProcThreadAttributeList, InitializeProcThreadAttributeList,
            UpdateProcThreadAttribute, EXTENDED_STARTUPINFO_PRESENT, LPPROC_THREAD_ATTRIBUTE_LIST,
            PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, STARTUPINFOEXW,
        },
    };
    let mut size = 0;
    unsafe {
        let _ = InitializeProcThreadAttributeList(Default::default(), 1, 0, &mut size);
    }
    if size == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut storage = vec![0usize; size.div_ceil(size_of::<usize>())];
    let list = LPPROC_THREAD_ATTRIBUTE_LIST(storage.as_mut_ptr().cast());
    let startup = STARTUPINFOEXW {
        StartupInfo: STARTUPINFOW {
            cb: size_of::<STARTUPINFOEXW>() as u32,
            lpDesktop: PWSTR(desktop.as_mut_ptr()),
            ..Default::default()
        },
        lpAttributeList: list,
    };
    let mut child = PROCESS_INFORMATION::default();
    // SAFETY: startup data and the attribute list live through CreateProcessW.
    // This single-use worker owns the console for its entire lifetime.
    unsafe {
        let input = GetStdHandle(STD_INPUT_HANDLE)?;
        let output = GetStdHandle(STD_OUTPUT_HANDLE)?;
        InitializeProcThreadAttributeList(list, 1, 0, &mut size)?;
        let mut console = None;
        let created = CreatePseudoConsole(COORD { X: 134, Y: 40 }, input, output, 0)
            .and_then(|pty| {
                console = Some(pty);
                UpdateProcThreadAttribute(
                    list,
                    0,
                    PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                    Some(pty.0 as *const _),
                    size_of::<HPCON>(),
                    None,
                    None,
                )
            })
            .and_then(|_| {
                CreateProcessW(
                    PCWSTR(application.as_ptr()),
                    PWSTR(command_line.as_mut_ptr()),
                    None,
                    None,
                    false,
                    CREATE_NO_WINDOW | EXTENDED_STARTUPINFO_PRESENT,
                    None,
                    PCWSTR::null(),
                    &startup.StartupInfo,
                    &mut child,
                )
            });
        DeleteProcThreadAttributeList(list);
        if let Err(error) = created {
            if let Some(pty) = console {
                ClosePseudoConsole(pty);
            }
            return Err(error.into());
        }
        drop(OwnedHandle::from_raw_handle(child.hThread.0));
        Ok((
            OwnedHandle::from_raw_handle(child.hProcess.0),
            child.dwProcessId,
        ))
    }
}

fn run_on_hidden_desktop(
    name: &OsStr,
    binary: &OsStr,
    args: impl IntoIterator<Item = OsString>,
    report_pid: bool,
) -> ! {
    let mut name = wide(name);
    let _desktop = Desktop::open(&name).unwrap_or_else(|error| exit_with_error(error));
    let _job = join_worker_job().unwrap_or_else(|error| exit_with_error(error));
    let is_script = Path::new(binary)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"));
    let (child, pid) = if is_script {
        // Run Rust's batch-file launcher inside the assigned desktop so it
        // handles cmd.exe quoting and reports the same process PID as before.
        let relay = std::env::current_exe().unwrap_or_else(|error| exit_with_error(error));
        let mode = if report_pid {
            SCRIPT_PID_MODE
        } else {
            SCRIPT_DIRECT_MODE
        };
        let relay_args = [RUN_ARG.into(), mode.into(), binary.to_owned()];
        spawn_cli(
            &mut name,
            relay.as_os_str(),
            relay_args.into_iter().chain(args),
            false,
        )
    } else {
        spawn_cli(&mut name, binary, args, report_pid)
    }
    .unwrap_or_else(|error| exit_with_error(error));
    if report_pid && !is_script {
        eprintln!("{pid}");
    }
    wait_for_cli(child);
}

fn run_script(binary: &OsStr, args: impl Iterator<Item = OsString>, report_pid: bool) -> ! {
    let mut command = Command::new(binary);
    command.args(args).creation_flags(CREATE_NO_WINDOW.0);
    if report_pid {
        command.stderr(Stdio::null());
    }
    let child = command
        .spawn()
        .unwrap_or_else(|error| exit_with_error(error));
    if report_pid {
        eprintln!("{}", child.id());
    }
    wait_for_cli(child.into());
}

fn wait_for_cli(child: OwnedHandle) -> ! {
    let child = HANDLE(child.as_raw_handle());
    if unsafe { WaitForSingleObject(child, INFINITE) } != WAIT_OBJECT_0 {
        exit_with_error(io::Error::last_os_error());
    }
    let mut status = 0;
    unsafe { GetExitCodeProcess(child, &mut status) }
        .unwrap_or_else(|error| exit_with_error(error.into()));
    process::exit(status as i32);
}

pub(crate) fn try_run() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(OsStr::new(RUN_ARG)) {
        return None;
    }
    let mode = args.next();
    let mode = mode.as_deref().and_then(OsStr::to_str);
    let report_pid = match mode {
        Some(PID_MODE | SCRIPT_PID_MODE) => true,
        Some(DIRECT_MODE | SCRIPT_DIRECT_MODE) => false,
        _ => return Some(2),
    };
    if matches!(mode, Some(SCRIPT_PID_MODE | SCRIPT_DIRECT_MODE)) {
        let Some(binary) = args.next() else {
            return Some(2);
        };
        run_script(&binary, args, report_pid);
    }
    let Some(name) = args.next() else {
        return Some(2);
    };
    let Some(binary) = args.next() else {
        return Some(2);
    };
    run_on_hidden_desktop(&name, &binary, args, report_pid);
}

#[cfg(test)]
mod tests {
    use super::super::{spawn, Input};
    use super::*;
    use std::{io::Write, time::Duration};
    use tokio::io::{AsyncBufReadExt, BufReader};
    use windows::Win32::System::{
        StationsAndDesktops::{GetThreadDesktop, GetUserObjectInformationW, UOI_NAME},
        Threading::{GetCurrentThreadId, OpenProcess, CREATE_NEW_CONSOLE, PROCESS_SYNCHRONIZE},
    };

    const STAGE: &str = "COCKPIT_TEST_ANTIGRAVITY_BACKGROUND_DESKTOP_STAGE";
    const FIXTURE_DESKTOP: &str = "COCKPIT_TEST_ANTIGRAVITY_BACKGROUND_DESKTOP_NAME";
    const FIXTURE_ARGUMENT: &str = "测试 with a \\\"quote and a trailing slash\\";

    fn fixture(stage: &str) -> Command {
        let thread = std::thread::current();
        let test = thread.name().unwrap();
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", test, "--nocapture", "--include-ignored"])
            .env(STAGE, stage);
        command
    }

    async fn worker_fixture(input: Input) -> worker::Child {
        let mut worker = fixture("worker");
        worker.env(FIXTURE_DESKTOP, shared_desktop_name());
        spawn(worker.into(), input).await.unwrap()
    }

    #[tokio::test]
    async fn worker_startup_suppresses_feedback_and_preserves_the_launch_context() {
        use windows::Win32::System::Threading::{GetStartupInfoW, STARTF_FORCEOFFFEEDBACK};
        if std::env::var(STAGE).as_deref() == Ok("startup") {
            let mut info = STARTUPINFOW::default();
            unsafe { GetStartupInfoW(&mut info) };
            assert!(info.dwFlags.contains(STARTF_FORCEOFFFEEDBACK));
            assert!(info.dwFlags.contains(STARTF_USESTDHANDLES));
            assert_eq!(std::env::args_os().last().unwrap(), FIXTURE_ARGUMENT);
            assert_eq!(std::env::var("COCKPIT_FIXTURE_ENV").unwrap(), "测试=value");
            assert!(std::env::var_os("PATH").is_none());
            assert!(Path::new("cwd-marker").is_file());
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        File::create(dir.path().join("cwd-marker")).unwrap();
        let mut command = fixture("startup");
        command
            .args(["--skip", FIXTURE_ARGUMENT])
            .current_dir(dir.path())
            .env("COCKPIT_FIXTURE_ENV", "测试=value")
            .env_remove("Path");
        let output = spawn(command.into(), Input::Null)
            .await
            .unwrap()
            .wait_with_output()
            .await
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    }

    fn run_worker_fixture(report_pid: bool) -> ! {
        let name = std::env::var_os(FIXTURE_DESKTOP).unwrap();
        // Only the test for this worker runs in the fixture process.
        std::env::set_var(STAGE, "cli");
        let mut cli = fixture("cli");
        cli.args(["--skip", FIXTURE_ARGUMENT]);
        run_on_hidden_desktop(
            &name,
            cli.get_program(),
            cli.get_args().map(OsStr::to_owned),
            report_pid,
        );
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

    #[tokio::test]
    async fn sequential_and_parallel_workers_share_a_private_desktop_with_their_descendants() {
        assert_worker_desktop_reuse(CREATE_NO_WINDOW.0).await;
    }

    #[tokio::test]
    #[ignore = "creates a console and requires an isolated Windows runner"]
    async fn forced_console_descendant_uses_the_private_desktop() {
        assert_worker_desktop_reuse(CREATE_NEW_CONSOLE.0).await;
    }

    async fn assert_worker_desktop_reuse(descendant_flags: u32) {
        match std::env::var(STAGE).as_deref() {
            Ok("worker") => run_worker_fixture(false),
            Ok("cli") => {
                let output = fixture("descendant")
                    .creation_flags(descendant_flags)
                    .output()
                    .unwrap();
                assert!(output.status.success(), "{:?}", output);
                let desktop = desktop_name();
                assert!(desktop.starts_with(DESKTOP_PREFIX));
                assert!(
                    String::from_utf8_lossy(&output.stdout).contains(&format!("desktop={desktop}"))
                );
                println!("desktop={desktop}");
                // Keep the fixture alive while its caller holds stdin open.
                io::stdin().read_line(&mut String::new()).unwrap();
            }
            Ok("descendant") => println!("desktop={}", desktop_name()),
            _ => {
                let caller_desktop = desktop_name();
                let shared_name = shared_desktop_name();
                assert_ne!(shared_name, caller_desktop);
                assert_eq!(desktop_name(), caller_desktop);
                let marker = format!("desktop={shared_name}");

                let output = worker_fixture(Input::Null)
                    .await
                    .wait_with_output()
                    .await
                    .unwrap();
                assert!(output.status.success(), "{output:?}");
                let stdout = String::from_utf8_lossy(&output.stdout);
                assert!(stdout.lines().any(|line| line == marker), "{stdout}");
                // No worker is running. The host still holds the desktop open.
                drop(Desktop::open(&wide(OsStr::new(&shared_name))).unwrap());

                let (a, b) =
                    tokio::join!(worker_fixture(Input::Piped), worker_fixture(Input::Piped));
                let mut workers = [a, b];
                // Observe both CLIs before allowing either one to exit.
                for worker in &mut workers {
                    let mut lines = BufReader::new(worker.stdout.as_mut().unwrap()).lines();
                    loop {
                        let line = lines
                            .next_line()
                            .await
                            .unwrap()
                            .expect("CLI exited before ready");
                        if line == marker {
                            break;
                        }
                    }
                }
                for worker in workers {
                    let output =
                        tokio::time::timeout(Duration::from_secs(5), worker.wait_with_output())
                            .await
                            .expect("another worker kept stdin open")
                            .unwrap();
                    assert!(output.status.success(), "{output:?}");
                }
            }
        }
    }

    #[tokio::test]
    async fn terminating_the_worker_stops_its_cli_process() {
        match std::env::var(STAGE).as_deref() {
            Ok("worker") => run_worker_fixture(false),
            Ok("cli") => {
                println!("cli-pid={}", process::id());
                io::stdout().flush().unwrap();
                std::thread::sleep(Duration::from_secs(10));
            }
            _ => {
                let mut worker = worker_fixture(Input::Null).await;
                let mut lines = BufReader::new(worker.stdout.take().unwrap()).lines();
                let pid = loop {
                    let line = lines
                        .next_line()
                        .await
                        .unwrap()
                        .expect("CLI fixture did not start");
                    if let Some(pid) = line.strip_prefix("cli-pid=") {
                        break pid.parse::<u32>().unwrap();
                    }
                };
                let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }.unwrap();
                let child = unsafe { OwnedHandle::from_raw_handle(handle.0) };
                drop(worker);
                let outcome = unsafe { WaitForSingleObject(HANDLE(child.as_raw_handle()), 2000) };
                assert_eq!(outcome, WAIT_OBJECT_0, "CLI process outlived its worker");
            }
        }
    }

    #[tokio::test]
    async fn pid_channel_preserves_cli_input_output_and_exit_status() {
        use tokio::io::AsyncWriteExt;

        match std::env::var(STAGE).as_deref() {
            Ok("worker") => run_worker_fixture(true),
            Ok("cli") => {
                assert_eq!(std::env::args_os().last().unwrap(), FIXTURE_ARGUMENT);
                let mut request = String::new();
                io::stdin().read_line(&mut request).unwrap();
                println!("cli={}:{}", process::id(), request.trim_end());
                eprintln!("CLI diagnostics must not enter the PID channel");
                process::exit(7);
            }
            _ => {
                let mut worker = worker_fixture(Input::Piped).await;
                tokio::time::timeout(Duration::from_secs(5), async {
                    let pid = super::super::child_pid(&mut worker).await.unwrap();
                    assert_ne!(pid, worker.id());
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
