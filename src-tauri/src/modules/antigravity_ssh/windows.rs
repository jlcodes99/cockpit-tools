use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine};
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;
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
    pub(super) id: String,
    pub(super) label: String,
    pub(super) socks_port: u16,
    ssh: PathBuf,
    app: PathBuf,
    route: SshRoute,
}

impl ActiveTarget {
    pub(super) fn command(&self, diagnostics: &Path) -> tokio::process::Command {
        let mut command = tokio::process::Command::new(&self.ssh);
        if let Some(config) = &self.route.config {
            command.arg("-F").arg(config);
        }
        if let Some(port) = self.route.destination.port {
            command.arg("-p").arg(port.to_string());
        }
        // -E keeps local OpenSSH diagnostics apart from untrusted remote stderr.
        command.arg("-T").arg("-v").arg("-E").arg(diagnostics);
        for option in [
            "StrictHostKeyChecking=yes",
            "FingerprintHash=sha256",
            "UpdateHostKeys=no",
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
                .arg(format!("--ssh-host={}", self.label))
                .spawn()
                .is_ok()
    }
}

// Both records come from the same OpenSSH process that runs the remote helper.
// Hostname/port/user are effective after config expansion. For host certificates
// OpenSSH reports the leaf public key fingerprint, not just the issuing CA.
pub(super) fn connection_identity(target_id: &str, diagnostics: &[u8]) -> Option<String> {
    let log = String::from_utf8_lossy(diagnostics);
    let mut lines = log.lines();
    let destination = lines.find_map(|line| line.strip_prefix("debug1: Authenticating to "))?;
    let (host_port, user) = destination.split_once(" as '")?;
    let (host, port) = host_port.rsplit_once(':')?;
    if host.is_empty() || port.parse::<u16>().ok()? == 0 || user.strip_suffix('\'')?.is_empty() {
        return None;
    }
    let key = lines.find_map(|line| {
        line.strip_prefix("debug1: Server host key: ")
            .or_else(|| line.strip_prefix("debug1: Server host certificate: "))
    })?;
    let mut parts = key.split_ascii_whitespace();
    let _algorithm = parts.next()?;
    let fingerprint = parts
        .next()?
        .trim_end_matches(',')
        .strip_prefix("SHA256:")?;
    let fingerprint = STANDARD_NO_PAD.decode(fingerprint).ok()?;
    if fingerprint.len() != 32 {
        return None;
    }
    let mut digest = Sha256::new();
    digest.update(target_id.as_bytes());
    digest.update([0]);
    digest.update(destination.as_bytes());
    digest.update([0]);
    digest.update(fingerprint);
    Some(format!("{:x}", digest.finalize()))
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
        .filter(|target| {
            TcpStream::connect_timeout(
                &SocketAddr::from((Ipv4Addr::LOCALHOST, target.socks_port)),
                Duration::from_millis(100),
            )
            .is_ok()
        })
        .collect();
    targets.sort_by(|left, right| left.label.cmp(&right.label).then(left.id.cmp(&right.id)));
    targets.dedup_by(|left, right| left.id == right.id);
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
        id: target_id(&route, &window.host),
        label,
        socks_port: route.socks_port,
        ssh: ssh.to_owned(),
        app: app.to_owned(),
        route,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session_log(host: &str, port: u16, user: &str, key: u8) -> String {
        let fingerprint = STANDARD_NO_PAD.encode([key; 32]);
        format!(
            "debug1: Authenticating to {host}:{port} as '{user}'\r\n\
             debug1: Server host key: ssh-ed25519 SHA256:{fingerprint}\r\n"
        )
    }

    #[test]
    fn persistent_identity_binds_effective_host_user_port_config_and_host_key() {
        let config = Some(PathBuf::from("C:\\ssh\\config"));
        let route = SshRoute {
            destination: saved_destination("build-box").unwrap(),
            config: config.clone(),
            socks_port: 4100,
        };
        let id = target_id(&route, "build-box");
        let log = session_log("build.example", 2222, "dev", 1);
        let identity = connection_identity(&id, log.as_bytes()).unwrap();
        let reconnected = SshRoute {
            socks_port: 5200,
            ..route
        };
        assert_eq!(
            connection_identity(&target_id(&reconnected, "build-box"), log.as_bytes()),
            Some(identity.clone()),
        );

        let different_route = SshRoute {
            config: None,
            ..reconnected
        };
        assert_ne!(id, target_id(&different_route, "build-box"));
        assert_ne!(
            connection_identity(&target_id(&different_route, "build-box"), log.as_bytes()),
            Some(identity.clone()),
        );
        for changed in [
            session_log("new.example", 2222, "dev", 1),
            session_log("build.example", 22, "dev", 1),
            session_log("build.example", 2222, "other", 1),
            session_log("build.example", 2222, "dev", 2),
        ] {
            assert_ne!(
                connection_identity(&id, changed.as_bytes()),
                Some(identity.clone())
            );
        }
    }

    #[test]
    fn requires_the_negotiated_leaf_key_and_effective_destination() {
        let key = STANDARD_NO_PAD.encode([3; 32]);
        let cert = format!(
            "debug1: Authenticating to box:22 as 'user'\n\
             debug1: Server host certificate: ssh-ed25519-cert-v01@openssh.com SHA256:{key}, serial 1 ID test CA ssh-ed25519 SHA256:unused\n"
        );
        let plain = session_log("box", 22, "user", 3);
        assert_eq!(
            connection_identity("id", cert.as_bytes()),
            connection_identity("id", plain.as_bytes())
        );
        assert!(connection_identity("id", plain.lines().last().unwrap().as_bytes()).is_none());
        assert!(connection_identity("id", plain.lines().next().unwrap().as_bytes()).is_none());
        assert!(connection_identity("id", plain.replace(&key, "invalid").as_bytes()).is_none());
    }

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
