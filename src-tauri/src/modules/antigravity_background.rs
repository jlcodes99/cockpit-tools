use std::{io, path::Path, process::Stdio};
use tokio::process::{Child, Command};

#[cfg(windows)]
#[path = "antigravity_background_windows.rs"]
pub(crate) mod windows;

pub(super) fn command(binary: &Path) -> io::Result<Command> {
    build_command(binary, false)
}

/// ACP checks the identity of the CLI process, so request its PID from the worker.
pub(super) fn command_with_pid(binary: &Path) -> io::Result<Command> {
    let mut command = build_command(binary, true)?;
    #[cfg(windows)]
    command.stderr(Stdio::piped());
    #[cfg(not(windows))]
    command.stderr(Stdio::null());
    Ok(command)
}

fn build_command(binary: &Path, report_pid: bool) -> io::Result<Command> {
    #[cfg(windows)]
    {
        let mut command = Command::new(std::env::current_exe()?);
        command
            .creation_flags(0x0800_0000)
            .arg(windows::RUN_ARG)
            .arg(if report_pid {
                windows::PID_MODE
            } else {
                windows::DIRECT_MODE
            })
            .arg(windows::shared_desktop_name()?)
            .arg(binary);
        Ok(command)
    }
    #[cfg(not(windows))]
    {
        let _ = report_pid;
        Ok(Command::new(binary))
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
