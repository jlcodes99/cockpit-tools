use std::io;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const EXIT_GRACE: Duration = Duration::from_secs(1);

pub(super) struct Helper {
    pub child: Child,
    #[cfg(windows)]
    job: Option<windows_job::Job>,
}

impl Helper {
    pub(super) fn spawn(command: &mut Command, probe: bool) -> io::Result<Self> {
        if probe {
            configure(command);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            use windows::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED};
            let mut flags = CREATE_NO_WINDOW.0;
            if probe {
                flags |= CREATE_SUSPENDED.0;
            }
            command.creation_flags(flags);
        }
        #[cfg(not(windows))]
        let child = command.spawn()?;
        #[cfg(windows)]
        let mut child = command.spawn()?;
        #[cfg(windows)]
        let job = if probe {
            // Keep Electron suspended until the job is ready. Otherwise a
            // renderer spawned during attachment can escape the job.
            let job = match windows_job::Job::attach(&child) {
                Ok(job) => Some(job),
                Err(error) => {
                    // A restrictive parent job may disallow nested jobs. Keep the
                    // existing taskkill /T path for a live, owned process in that case.
                    crate::modules::logger::log_warn(&format!(
                        "[Claude Auth] Cannot attach probe job: {error}"
                    ));
                    None
                }
            };
            if let Err(error) = windows_job::resume_initial_thread(&child) {
                // The initial thread has never run and cannot own descendants.
                let _ = child.kill();
                let _ = confirm_exit(&mut child, || Ok(false));
                return Err(error);
            }
            job
        } else {
            None
        };
        Ok(Self {
            child,
            #[cfg(windows)]
            job,
        })
    }

    pub(super) fn stop_probe(&mut self) -> io::Result<()> {
        #[cfg(windows)]
        {
            if let Some(job) = &self.job {
                if job.active()? {
                    job.terminate()?;
                }
                return confirm_exit(&mut self.child, || job.active());
            }
        }
        stop(&mut self.child)
    }
}

pub(super) fn configure(command: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // A hidden probe owns its group, including Electron's helper processes.
        command.process_group(0);
    }
    #[cfg(not(unix))]
    let _ = command;
}

#[cfg(unix)]
fn signal_group(group: libc::pid_t, signal: libc::c_int) -> io::Result<bool> {
    // The group ID was set to the probe child's PID at spawn.
    if unsafe { libc::kill(-group, signal) } == 0 {
        return Ok(true);
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::ESRCH) {
        Ok(false)
    } else {
        Err(error)
    }
}

#[cfg(unix)]
pub(super) fn stop(child: &mut Child) -> io::Result<()> {
    let group = libc::pid_t::try_from(child.id()).map_err(io::Error::other)?;
    // Darwin can return EPERM for a group containing only an unreaped zombie.
    // A finished leader can also have live helpers, so check the group as well.
    if child.try_wait()?.is_some() && !signal_group(group, 0)? {
        return Ok(());
    }
    if let Err(error) = signal_group(group, libc::SIGTERM) {
        if child.try_wait()?.is_some() && !signal_group(group, 0)? {
            return Ok(());
        }
        return Err(error);
    }
    if wait_for_exit(child, || signal_group(group, 0))? {
        return Ok(());
    }
    signal_group(group, libc::SIGKILL)?;
    confirm_exit(child, || signal_group(group, 0))
}

#[cfg(windows)]
pub(super) fn stop(child: &mut Child) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    if child.try_wait()?.is_none() {
        let pid = child.id().to_string();
        let mut command = Command::new("taskkill");
        command
            .args(["/PID", &pid, "/T", "/F"])
            .creation_flags(0x08000000);
        let killed = crate::modules::process_timeout::output_with_timeout(&mut command, EXIT_GRACE);
        if !killed.is_ok_and(|output| output.status.success()) && child.try_wait()?.is_none() {
            child.kill()?;
        }
        confirm_exit(child, || Ok(false))?;
    }
    // Without the job, even successful taskkill cannot account for descendants
    // whose parent already exited. Leave this directory to guarded maintenance.
    Err(io::Error::other("Could not verify the untracked Claude probe tree"))
}

#[cfg(not(any(unix, windows)))]
pub(super) fn stop(child: &mut Child) -> io::Result<()> {
    child.kill()?;
    confirm_exit(child, || Ok(false))
}

#[cfg(windows)]
mod windows_job {
    use super::*;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows::{
        core::PCWSTR,
        Win32::{
            Foundation::HANDLE,
            System::{
                JobObjects::*,
                Threading::{
                    GetProcessIdOfThread, OpenThread, ResumeThread,
                    THREAD_QUERY_LIMITED_INFORMATION, THREAD_SUSPEND_RESUME,
                },
            },
        },
    };

    // std::process::Child retains only the process handle. Tool Help exposes
    // the initial thread of the freshly created, still suspended process.
    #[repr(C)]
    #[derive(Default)]
    struct ThreadEntry {
        size: u32,
        usage: u32,
        id: u32,
        process_id: u32,
        base_priority: i32,
        priority_delta: i32,
        flags: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> HANDLE;
        fn Thread32First(snapshot: HANDLE, entry: *mut ThreadEntry) -> i32;
        fn Thread32Next(snapshot: HANDLE, entry: *mut ThreadEntry) -> i32;
    }

    pub(super) fn resume_initial_thread(child: &Child) -> io::Result<()> {
        const TH32CS_SNAPTHREAD: u32 = 0x00000004;
        // SAFETY: the snapshot is owned by this function and the THREADENTRY32
        // buffer is initialized with its ABI size before every call.
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        if snapshot.is_invalid() {
            return Err(io::Error::last_os_error());
        }
        let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot.0) };
        let handle = HANDLE(snapshot.as_raw_handle());
        let mut entry = ThreadEntry::default();
        entry.size = std::mem::size_of::<ThreadEntry>() as u32;
        let mut available = unsafe { Thread32First(handle, &mut entry) };
        while available != 0 {
            if entry.process_id == child.id() {
                // SAFETY: check ownership again on the opened handle before
                // resuming. The snapshot alone cannot rule out thread ID reuse.
                let raw = unsafe {
                    OpenThread(THREAD_QUERY_LIMITED_INFORMATION | THREAD_SUSPEND_RESUME, false, entry.id)?
                };
                let thread = unsafe { OwnedHandle::from_raw_handle(raw.0) };
                let thread_handle = HANDLE(thread.as_raw_handle());
                if unsafe { GetProcessIdOfThread(thread_handle) } != child.id() {
                    return Err(io::Error::other("Claude probe thread owner changed"));
                }
                return match unsafe { ResumeThread(thread_handle) } {
                    1 => Ok(()),
                    u32::MAX => Err(io::Error::last_os_error()),
                    _ => Err(io::Error::other("Unexpected Claude probe thread suspension state")),
                };
            }
            entry.size = std::mem::size_of::<ThreadEntry>() as u32;
            available = unsafe { Thread32Next(handle, &mut entry) };
        }
        Err(io::Error::last_os_error())
    }

    // Electron can exit before its renderer. Keep a handle to the whole probe
    // tree, independent of the leader's PID, even after an early exit.
    pub(super) struct Job(OwnedHandle);
    impl Job {
        pub(super) fn attach(child: &Child) -> io::Result<Self> {
            // SAFETY: this unnamed job is non-inheritable and uniquely owned.
            let job = unsafe { CreateJobObjectW(None, PCWSTR::null()) }?;
            let job = Self(unsafe { OwnedHandle::from_raw_handle(job.0) });
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: the handles remain owned and the information class
            // matches the layout and size of the supplied limits.
            unsafe {
                SetInformationJobObject(
                    HANDLE(job.0.as_raw_handle()),
                    JobObjectExtendedLimitInformation,
                    std::ptr::from_ref(&limits).cast(),
                    std::mem::size_of_val(&limits) as u32,
                )?;
                AssignProcessToJobObject(
                    HANDLE(job.0.as_raw_handle()),
                    HANDLE(child.as_raw_handle()),
                )?;
            }
            Ok(job)
        }
        pub(super) fn active(&self) -> io::Result<bool> {
            let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
            // SAFETY: info is writable storage of the requested class.
            unsafe {
                QueryInformationJobObject(
                    HANDLE(self.0.as_raw_handle()),
                    JobObjectBasicAccountingInformation,
                    std::ptr::from_mut(&mut info).cast(),
                    std::mem::size_of_val(&info) as u32,
                    None,
                )?;
            }
            Ok(info.ActiveProcesses != 0)
        }
        pub(super) fn terminate(&self) -> io::Result<()> {
            // SAFETY: this job contains only the hidden helper and its descendants.
            unsafe { TerminateJobObject(HANDLE(self.0.as_raw_handle()), 1)? };
            Ok(())
        }
    }
}

#[cfg(all(test, windows))]
#[test]
fn desktop_probe_windows_untracked_exit_cannot_authorize_cleanup() {
    use std::os::windows::process::CommandExt;
    let mut child = Command::new("cmd.exe")
        .args(["/D", "/C", "exit /b 0"])
        .creation_flags(0x08000000)
        .spawn()
        .unwrap();
    child.wait().unwrap();
    let mut helper = Helper { child, job: None };
    assert!(helper.stop_probe().is_err());
}

#[cfg(all(test, windows))]
#[test]
fn desktop_probe_windows_reaps_exited_and_running_helpers() {
    for script in ["exit /b 0", "ping -n 30 127.0.0.1 >nul"] {
        let mut command = Command::new("cmd.exe");
        command.args(["/D", "/C", script]);
        let mut helper = Helper::spawn(&mut command, true).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        let result = helper.stop_probe();
        assert!(helper.child.try_wait().unwrap().is_some());
        if let Some(job) = helper.job {
            result.unwrap();
            assert!(!job.active().unwrap());
        } else {
            assert!(result.is_err());
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn desktop_probe_reaps_a_helper_that_finished_before_cleanup() {
        let mut command = Command::new("/bin/sh");
        command
            .args(["-c", "exit 0"])
            .stdout(std::process::Stdio::piped());
        configure(&mut command);
        let mut child = command.spawn().unwrap();
        // EOF happens when the helper exits without waiting on its process handle.
        io::copy(&mut child.stdout.take().unwrap(), &mut io::sink()).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        let result = stop(&mut child);
        let status = child.wait().unwrap();
        assert!(status.success());
        result.unwrap();
    }

    #[test]
    fn desktop_probe_still_stops_descendants_after_leader_exit() {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "sleep 30 & exit 0"]);
        configure(&mut command);
        let mut child = command.spawn().unwrap();
        let group = child.id() as libc::pid_t;
        child.wait().unwrap();
        assert!(signal_group(group, 0).unwrap());
        stop(&mut child).unwrap();
        assert!(!signal_group(group, 0).unwrap());
    }

    #[test]
    fn desktop_probe_stops_and_reaps_electron_process_tree_before_cleanup() {
        let probe = tempfile::tempdir().unwrap();
        let ready = probe.path().join("child-pid");
        let mut command = Command::new("/bin/sh");
        command
            .args([
                "-c",
                "sleep 60 & child=$!; trap 'wait \"$child\"; exit 0' TERM; printf '%s' \"$child\" > \"$1\"; wait \"$child\"",
                "probe",
            ])
            .arg(&ready);
        configure(&mut command);
        let mut helper = command.spawn().unwrap();
        let group = helper.id() as libc::pid_t;
        let deadline = Instant::now() + EXIT_GRACE;
        while !ready.is_file() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let started = ready.is_file();
        stop(&mut helper).unwrap();
        assert!(started);
        assert!(!signal_group(group, 0).unwrap());
        probe.close().unwrap();
    }

    #[test]
    fn desktop_probe_escalates_when_child_does_not_handle_term() {
        use std::os::unix::process::ExitStatusExt;
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "trap '' TERM; echo ready; exec sleep 60"]);
        command.stdout(std::process::Stdio::piped());
        configure(&mut command);
        let mut helper = command.spawn().unwrap();
        use std::io::BufRead;
        let mut stdout = std::io::BufReader::new(helper.stdout.take().unwrap());
        let mut ready = String::new();
        stdout.read_line(&mut ready).unwrap();
        stop(&mut helper).unwrap();
        assert_eq!(ready.trim(), "ready");
        assert_eq!(
            helper.try_wait().unwrap().unwrap().signal(),
            Some(libc::SIGKILL)
        );
    }
}

fn wait_for_exit(
    child: &mut Child,
    mut descendants_remain: impl FnMut() -> io::Result<bool>,
) -> io::Result<bool> {
    let deadline = Instant::now() + EXIT_GRACE;
    loop {
        if child.try_wait()?.is_some() && !descendants_remain()? {
            return Ok(true);
        }
        if Instant::now() >= deadline {
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn confirm_exit(
    child: &mut Child,
    descendants_remain: impl FnMut() -> io::Result<bool>,
) -> io::Result<()> {
    if wait_for_exit(child, descendants_remain)? {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Claude probe is still running",
        ))
    }
}
