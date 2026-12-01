use super::SshTarget;
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use sysinfo::{Process, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[derive(Debug, PartialEq, Eq)]
struct Destination {
    target: String,
    port: Option<u16>,
}

fn valid_target(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 240
        && value
            .split('@')
            .all(|part| !part.is_empty() && !part.starts_with('-'))
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._@:%[]-".contains(&byte))
}

fn host_and_port(host: &str) -> Option<(&str, Option<u16>)> {
    if let Some(bracketed) = host.strip_prefix('[') {
        let (name, suffix) = bracketed.split_once(']')?;
        return if suffix.is_empty() {
            Some((name, None))
        } else {
            Some((name, Some(suffix.strip_prefix(':')?.parse().ok()?)))
        };
    }
    if host.matches(':').count() == 1 {
        let (name, port) = host.split_once(':')?;
        return Some((name, Some(port.parse().ok()?)));
    }
    Some((host, None))
}

fn saved_destination(label: &str) -> Option<Destination> {
    let label = label.strip_prefix("ssh://").unwrap_or(label);
    if !valid_target(label) {
        return None;
    }
    let (user, host) = label.rsplit_once('@').unwrap_or(("", label));
    let (name, port) = host_and_port(host)?;
    let target = if user.is_empty() {
        name.to_owned()
    } else {
        format!("{}@{name}", user.replace("%40", "@"))
    };
    (valid_target(&target) && port != Some(0)).then_some(Destination { target, port })
}

struct SshRoute {
    destination: Destination,
    config: Option<PathBuf>,
    socks_port: u16,
}

fn ssh_route(args: &[OsString]) -> Option<SshRoute> {
    let args = args
        .iter()
        .map(|arg| arg.to_str())
        .collect::<Option<Vec<_>>>()?;
    let separator = args.iter().position(|arg| *arg == "--")?;
    let [target, "sh", "-s"] = args.get(separator + 1..)? else {
        return None;
    };
    if !valid_target(target) {
        return None;
    }
    route_from_options(target, args.get(1..separator)?)
}

fn route_from_options(target: &str, options: &[&str]) -> Option<SshRoute> {
    let value = |flag| {
        options
            .windows(2)
            .find(|pair| pair[0] == flag)
            .map(|pair| pair[1])
    };
    let socks_port = value("-D")?.strip_prefix("127.0.0.1:")?.parse().ok()?;
    let port = value("-p").map(str::parse::<u16>).transpose().ok()?;
    let config = value("-F").map(PathBuf::from);
    if socks_port == 0 || port == Some(0) || config.as_deref().is_some_and(|p| !p.is_absolute()) {
        return None;
    }
    Some(SshRoute {
        destination: Destination {
            target: target.to_string(),
            port,
        },
        config,
        socks_port,
    })
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedWindow {
    host: String,
    config_file: Option<PathBuf>,
}

#[derive(serde::Deserialize)]
struct SavedWindows {
    version: u8,
    windows: Vec<SavedWindow>,
}

fn same_path(a: &Path, b: &Path) -> bool {
    if a.as_os_str().eq_ignore_ascii_case(b.as_os_str()) {
        return true;
    }
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a.as_os_str().eq_ignore_ascii_case(b.as_os_str()),
        _ => false,
    }
}

fn saved_windows() -> Option<Vec<SavedWindow>> {
    let path = crate::modules::antigravity_paths::legacy_default_user_data_dir()
        .ok()?
        .join("ssh_windows.json");
    let saved: SavedWindows = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    (saved.version == 1).then_some(saved.windows)
}

fn same_config(left: Option<&Path>, right: Option<&Path>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(left), Some(right)) => same_path(left, right),
        _ => false,
    }
}

pub(super) struct ActiveTarget {
    pub(super) view: SshTarget,
    pub(super) socks_port: u16,
    ssh: PathBuf,
    app: PathBuf,
    route: SshRoute,
}

impl ActiveTarget {
    pub(super) fn command(&self) -> tokio::process::Command {
        let mut command = tokio::process::Command::new(&self.ssh);
        if let Some(config) = &self.route.config {
            command.arg("-F").arg(config);
        }
        if let Some(port) = self.route.destination.port {
            command.arg("-p").arg(port.to_string());
        }
        command.arg("-T");
        for option in [
            "StrictHostKeyChecking=yes",
            "BatchMode=yes",
            "NumberOfPasswordPrompts=0",
            "ClearAllForwardings=yes",
            "ForwardAgent=no",
            "ForwardX11=no",
            "PermitLocalCommand=no",
            "RemoteCommand=none",
            "ControlMaster=no",
            "ControlPath=none",
            "ConnectTimeout=7",
        ] {
            command.arg("-o").arg(option);
        }
        command
            .arg("--")
            .arg(&self.route.destination.target)
            .creation_flags(0x0800_0000);
        command
    }

    pub(super) fn reopen(&self) -> bool {
        self.route.config.is_none()
            && std::process::Command::new(&self.app)
                .arg(format!("--ssh-host={}", self.view.label))
                .spawn()
                .is_ok()
    }
}

fn target_id(route: &SshRoute, label: &str) -> String {
    let mut digest = Sha256::new();
    digest.update(label.as_bytes());
    digest.update([0]);
    if let Some(config) = &route.config {
        digest.update(config.as_os_str().as_encoded_bytes());
    }
    format!("{:x}", digest.finalize())
}

pub(super) fn active_targets() -> Vec<ActiveTarget> {
    let Some(app) = crate::modules::process::detect_antigravity_legacy_exec_path() else {
        return Vec::new();
    };
    let Some(windows) = saved_windows() else {
        return Vec::new();
    };
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::Always)
            .with_cmd(UpdateKind::Always),
    );
    let mut targets: Vec<_> = system
        .processes()
        .values()
        .filter_map(|process| target_for_process(process, &system, &app, &windows))
        .collect();
    targets.sort_by(|left, right| {
        left.view
            .label
            .cmp(&right.view.label)
            .then(left.view.id.cmp(&right.view.id))
    });
    targets.dedup_by(|left, right| left.view.id == right.view.id);
    targets
}

fn target_for_process(
    process: &Process,
    system: &System,
    app: &Path,
    windows: &[SavedWindow],
) -> Option<ActiveTarget> {
    let ssh = process.exe()?;
    let parent = system.process(process.parent()?)?;
    if !ssh.file_name()?.eq_ignore_ascii_case("ssh.exe") || !same_path(parent.exe()?, app) {
        return None;
    }
    let route = ssh_route(process.cmd())?;
    let window = windows.iter().find(|window| {
        same_config(window.config_file.as_deref(), route.config.as_deref())
            && saved_destination(&window.host).is_some_and(|dest| dest == route.destination)
    })?;
    let label = match &route.config {
        Some(config) => format!("{} ({})", window.host, config.display()),
        None => window.host.clone(),
    };
    Some(ActiveTarget {
        view: SshTarget {
            id: target_id(&route, &window.host),
            label,
        },
        socks_port: route.socks_port,
        ssh: ssh.to_owned(),
        app: app.to_owned(),
        route,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_same_windows_executable_with_different_separators() {
        let executable = std::env::current_exe().unwrap();
        let forward_slashes = executable.to_string_lossy().replace('\\', "/");
        assert!(same_path(&executable, Path::new(&forward_slashes)));
    }

    #[test]
    fn matches_the_actual_target_with_its_explicit_port_and_config() {
        let args = [
            "ssh",
            "-F",
            "C:\\ssh\\custom.conf",
            "-T",
            "-D",
            "127.0.0.1:1234",
            "-p",
            "2222",
            "--",
            "user@box",
            "sh",
            "-s",
        ];
        let route = ssh_route(&args.map(OsString::from)).unwrap();
        assert_eq!(
            route.destination,
            saved_destination("user@box:2222").unwrap()
        );
        assert_ne!(route.destination, saved_destination("user@box").unwrap());
        assert_eq!(route.socks_port, 1234);
        assert_ne!(
            target_id(&route, "user@box:2222"),
            target_id(
                &SshRoute {
                    config: None,
                    ..route
                },
                "user@box:2222"
            )
        );
    }

    #[test]
    fn rejects_non_antigravity_commands_and_open_ended_destinations() {
        let args = ["ssh", "-D", "127.0.0.1:1234", "--", "box", "bash", "-s"];
        assert!(ssh_route(&args.map(OsString::from)).is_none());
        assert!(saved_destination("box; echo invalid").is_none());
        assert!(saved_destination("-F").is_none());
    }
}
