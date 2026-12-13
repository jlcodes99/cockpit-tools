use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Command;

// pkexec replaces itself with the authorized command. Observe only our child:
// another apt/dpkg process (e.g. unattended upgrades) is not evidence of approval.
async fn wait_for_exec(pid: u32, installer: &str) {
    let comm = format!("/proc/{pid}/comm");
    loop {
        if tokio::fs::read_to_string(&comm)
            .await
            .is_ok_and(|name| name.trim_end() == installer)
        {
            return;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

// PackageKit uses a daemon, so pkcon's PID never turns into the installer.
// Read its plain C-locale status stream, keeping the output for error reporting.
async fn read_packagekit(
    stream: impl AsyncRead + Unpin,
    progress: &mut impl FnMut(&str),
) -> std::io::Result<Vec<u8>> {
    let mut reader = BufReader::new(stream);
    let mut stdout = Vec::new();
    let mut installing = false;
    loop {
        let start = stdout.len();
        if reader.read_until(b'\n', &mut stdout).await? == 0 {
            return Ok(stdout);
        }
        let line = String::from_utf8_lossy(&stdout[start..]);
        let Some(status) = line.strip_prefix("Status:").map(str::trim) else {
            continue;
        };
        if !installing
            && matches!(
                status,
                "Installing packages" | "Installing updates" | "Committing changes"
            )
        {
            installing = true;
            progress("installing");
        }
    }
}

fn authorization_error(
    installer: &str,
    code: Option<i32>,
    stdout: &[u8],
    stderr: &[u8],
) -> Option<&'static str> {
    if installer != "pkcon" {
        return match code {
            Some(126) => Some("UPDATE_CANCELED_BY_USER"),
            // pkexec also returns 127 if the requested binary is absent.
            Some(127)
                if installer == "apt"
                    && String::from_utf8_lossy(stderr)
                        .lines()
                        .any(|line| line.starts_with("Cannot run program apt:")) =>
            {
                None
            }
            Some(127) => Some("System authorization failed"),
            _ => None,
        };
    }
    // Non-interactive pkcon -y may return not-authorized without ever
    // prompting. Allow pkexec to request authorization in that case.
    for stream in [stdout, stderr] {
        for line in String::from_utf8_lossy(stream).lines() {
            let line = line.to_ascii_lowercase();
            if line.starts_with("the transaction failed: transaction-cancelled,")
                || line.starts_with("status:") && line[7..].trim() == "cancelling"
            {
                return Some("UPDATE_CANCELED_BY_USER");
            }
            if line.starts_with("the transaction failed: not-authorized,")
                || line.starts_with("fatal error:") && line.contains("authenticat")
            {
                if line.contains("timed out") || line.contains("timeout") {
                    return Some("System authorization timed out");
                }
                if line.contains("cancelled") || line.contains("canceled") {
                    return Some("UPDATE_CANCELED_BY_USER");
                }
            }
        }
    }
    None
}

async fn wait_for_pkexec<T>(
    result: impl std::future::Future<Output = T>,
    authorized: impl std::future::Future<Output = ()>,
    progress: &mut impl FnMut(&str),
) -> T {
    tokio::pin!(result);
    tokio::select! {
        biased;
        output = &mut result => output,
        _ = authorized => {
            progress("installing");
            result.await
        }
    }
}

pub(super) async fn install(package: &Path, mut progress: impl FnMut(&str)) -> Result<(), String> {
    let mut attempts = Vec::new();
    for (installer, args) in [
        ("pkcon", &["--plain", "-y", "install-local"][..]),
        ("apt", &["apt", "install", "-y"][..]),
        ("dpkg", &["dpkg", "-i"][..]),
    ] {
        progress("auth_required");
        let packagekit = installer == "pkcon";
        let mut command = Command::new(if packagekit { "pkcon" } else { "pkexec" });
        command.env("LC_ALL", "C");
        if !packagekit {
            // This GUI has no terminal in which to answer a text prompt.
            command.arg("--disable-internal-agent");
        }
        let mut child = match command
            .args(args)
            .arg(package)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(error) => {
                attempts.push(format!("{installer}: spawn failed: {error}"));
                continue;
            }
        };
        let output = if packagekit {
            let stdout = child.stdout.take().expect("piped pkcon stdout");
            let (result, bytes) = tokio::join!(
                child.wait_with_output(),
                read_packagekit(stdout, &mut progress)
            );
            let mut output = result.map_err(|error| format!("pkcon: {error}"))?;
            output.stdout = bytes.map_err(|error| format!("pkcon stdout: {error}"))?;
            output
        } else {
            let pid = child.id().expect("newly spawned pkexec");
            wait_for_pkexec(
                child.wait_with_output(),
                wait_for_exec(pid, installer),
                &mut progress,
            )
            .await
            .map_err(|error| format!("pkexec {installer}: {error}"))?
        };
        if output.status.success() {
            return Ok(());
        }
        // A dismissed prompt is a terminal choice. Do not prompt again with
        // the next installer, or retry after losing track of a running command.
        if let Some(reason) = authorization_error(
            installer,
            output.status.code(),
            &output.stdout,
            &output.stderr,
        ) {
            return Err(reason.to_owned());
        }
        let error = super::format_command_output(&output);
        if output.status.code().is_none() {
            return Err(format!("{installer}: {error}"));
        }
        attempts.push(format!("{installer}: {error}"));
    }
    Err(format!(
        "Failed to install .deb update package. Attempts: {}",
        attempts.join(" | ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::{pending, ready};
    use tokio::time::sleep;

    #[tokio::test]
    async fn packagekit_requires_real_install_status() {
        let mut phases = Vec::new();
        let waiting = b"Status: \tWaiting for authentication\nStatus: \tRunning\nPackage: Installing updates\n";
        let bytes = read_packagekit(&waiting[..], &mut |phase| phases.push(phase.to_owned()))
            .await
            .unwrap();
        assert_eq!(bytes, waiting);
        assert!(phases.is_empty());
        let started = b"Status: \tInstalling packages\nStatus: \tCommitting changes\n";
        read_packagekit(&started[..], &mut |phase| phases.push(phase.to_owned()))
            .await
            .unwrap();
        assert_eq!(phases, ["installing"]);
    }

    #[tokio::test(start_paused = true)]
    async fn slow_authorization_is_not_an_install_or_a_deadline() {
        let mut phases = Vec::new();
        let result = wait_for_pkexec(
            async {
                sleep(Duration::from_secs(601)).await;
                126
            },
            pending(),
            &mut |phase| phases.push(phase.to_owned()),
        )
        .await;
        assert_eq!(result, 126);
        assert!(phases.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn starts_only_after_exec_and_waits_for_completion() {
        let mut phases = Vec::new();
        let result = wait_for_pkexec(
            async {
                sleep(Duration::from_secs(700)).await;
                0
            },
            sleep(Duration::from_secs(40)),
            &mut |phase| phases.push(phase.to_owned()),
        )
        .await;
        assert_eq!(result, 0);
        assert_eq!(phases, ["installing"]);
        // If a fast command has already exited, skip a stale install notification.
        phases.clear();
        wait_for_pkexec(ready(()), ready(()), &mut |phase| {
            phases.push(phase.to_owned())
        })
        .await;
        assert!(phases.is_empty());
    }

    #[test]
    fn dismissed_or_denied_pkexec_stops_but_missing_apt_can_fall_back() {
        for installer in ["apt", "dpkg"] {
            assert_eq!(
                authorization_error(installer, Some(126), b"", b""),
                Some("UPDATE_CANCELED_BY_USER")
            );
            assert_eq!(
                authorization_error(installer, Some(127), b"", b"Not authorized"),
                Some("System authorization failed")
            );
        }
        assert_eq!(
            authorization_error(
                "apt",
                Some(127),
                b"",
                b"Cannot run program apt: No such file or directory"
            ),
            None
        );
        assert_eq!(authorization_error("apt", Some(100), b"", b""), None);
    }

    #[test]
    fn packagekit_cancellation_is_distinct_from_noninteractive_denial_and_timeouts() {
        let failure = |stdout| authorization_error("pkcon", Some(7), stdout, b"");
        assert_eq!(
            failure(b"The transaction failed: not-authorized, Failed to obtain authentication."),
            None
        );
        assert_eq!(
            failure(b"Failed to contact PackageKit: Timeout was reached"),
            None
        );
        assert_eq!(failure(b"Fatal error: /path/cancelled/file.deb"), None);
        assert_eq!(
            failure(
                b"The transaction failed: transaction-cancelled, The transaction was cancelled"
            ),
            Some("UPDATE_CANCELED_BY_USER")
        );
        assert_eq!(failure(b"The transaction failed: not-authorized, The authentication was cancelled due to a timeout."), Some("System authorization timed out"));
    }
}
