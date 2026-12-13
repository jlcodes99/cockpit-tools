use std::{io, path::Path};
use tokio::process::Command;

#[cfg(not(windows))]
use std::process::Stdio;
#[cfg(not(windows))]
pub(super) use tokio::process::Child;
#[cfg(windows)]
pub(super) use windows::worker::Child;

#[cfg(windows)]
#[path = "antigravity_background_windows.rs"]
pub(crate) mod windows;

pub(super) fn command(binary: &Path) -> io::Result<Command> {
    build_command(binary, false)
}

/// ACP checks the identity of the CLI process, so request its PID from the worker.
pub(super) fn command_with_pid(binary: &Path) -> io::Result<Command> {
    build_command(binary, true)
}

fn build_command(binary: &Path, report_pid: bool) -> io::Result<Command> {
    #[cfg(windows)]
    {
        let mut command = Command::new(std::env::current_exe()?);
        command
            .arg(windows::RUN_ARG)
            .arg(if report_pid {
                windows::PID_MODE
            } else {
                windows::DIRECT_MODE
            })
            .arg(windows::shared_desktop_name())
            .arg(binary);
        Ok(command)
    }
    #[cfg(not(windows))]
    {
        let mut command = Command::new(binary);
        command.stderr(if report_pid {
            Stdio::null()
        } else {
            Stdio::piped()
        });
        Ok(command)
    }
}

pub(super) enum Input {
    Null,
    Piped,
}

pub(super) async fn spawn(command: Command, input: Input) -> io::Result<Child> {
    #[cfg(windows)]
    {
        // Creating a process can stall on OS checks. If the caller times out,
        // dropping the result still terminates the worker and its job.
        tokio::task::spawn_blocking(move || {
            windows::ensure_shared_desktop()?;
            windows::worker::spawn(command.as_std(), input)
        })
        .await?
    }
    #[cfg(not(windows))]
    {
        let mut command = command;
        command
            .stdin(match input {
                Input::Null => Stdio::null(),
                Input::Piped => Stdio::piped(),
            })
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
    }
}

pub(super) async fn child_pid(child: &mut Child) -> io::Result<u32> {
    #[cfg(windows)]
    {
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};

        let stderr = child.stderr.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let mut line = String::new();
        // A u32 PID, optional CR and newline. Never wait beyond the caller's
        // existing cancellation or deadline, and never read the protocol stdout.
        BufReader::new(stderr).take(12).read_line(&mut line).await?;
        line.strip_suffix('\n')
            .and_then(|line| line.trim_end_matches('\r').parse::<u32>().ok())
            .filter(|pid| *pid != 0)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Antigravity worker did not report a CLI PID",
                )
            })
    }
    #[cfg(not(windows))]
    {
        child.id().ok_or_else(|| io::ErrorKind::NotFound.into())
    }
}

// A timed out or cancelled probe never returns to child.wait(). Keep ownership
// through termination and reap only this child, never another component's PID.
#[cfg(unix)]
pub(super) struct ProbeChild(Option<Child>);

#[cfg(unix)]
impl ProbeChild {
    pub(super) fn new(child: Child) -> Self {
        Self(Some(child))
    }

    pub(super) fn child(&mut self) -> &mut Child {
        self.0.as_mut().expect("probe owns its child until drop")
    }
}

#[cfg(unix)]
impl Drop for ProbeChild {
    fn drop(&mut self) {
        let Some(mut child) = self.0.take() else {
            return;
        };
        if child.id().is_none() || matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        let _ = child.start_kill();
        tokio::spawn(async move {
            if let Err(error) = child.wait().await {
                crate::modules::logger::log_warn(&format!("[agy] wait: {error}"));
            }
        });
    }
}

#[cfg(all(test, unix))]
mod probe_tests {
    use super::*;
    use tokio::time::{sleep, timeout, Duration};

    #[tokio::test]
    async fn probe_reaps_cancelled_and_timed_out_children_without_stealing_other_statuses() {
        let mut other = Command::new("/bin/sh")
            .args(["-c", "exit 7"])
            .spawn()
            .unwrap();
        let mut pids = Vec::new();
        for i in 0..8 {
            let child = Command::new("/bin/sleep")
                .arg("20")
                .kill_on_drop(true)
                .spawn()
                .unwrap();
            pids.push(child.id().unwrap() as i32);
            let mut owned = ProbeChild::new(child);
            if i % 2 == 0 {
                assert!(timeout(Duration::from_millis(3), async move {
                    owned.child().wait().await
                })
                .await
                .is_err());
            } else {
                let job = tokio::spawn(async move { owned.child().wait().await });
                job.abort();
                assert!(job.await.unwrap_err().is_cancelled());
            }
        }
        timeout(Duration::from_secs(3), async {
            // Signal zero checks process existence without reaping zombies.
            while pids.iter().any(|pid| unsafe { libc::kill(*pid, 0) == 0 }) {
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(other.wait().await.unwrap().code(), Some(7));
    }
}
