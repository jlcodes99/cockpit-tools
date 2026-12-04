use super::Outcome;
use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine};
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::io::Write;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use sysinfo::{Process, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

pub(super) const PROOF_PREFIX: &str = "cockpit-antigravity-ssh-";
pub(super) const PROOF_NONCE_LEN: usize = 24;
const PROOF_ARG: &str = "--antigravity-ssh-host-key-proof";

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
    fn command(&self) -> tokio::process::Command {
        let mut command = tokio::process::Command::new(&self.ssh);
        command.creation_flags(0x0800_0000).kill_on_drop(true);
        if let Some(config) = &self.route.config {
            command.arg("-F").arg(config);
        }
        if let Some(port) = self.route.destination.port {
            command.arg("-p").arg(port.to_string());
        }
        command.arg("-T");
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
    }

    pub(super) async fn command_with_host_proof(
        &self,
        proof: &Path,
    ) -> Result<tokio::process::Command, Outcome> {
        // A custom command could return a revocation. Don't replace one.
        let effective = self
            .command()
            .arg("-G")
            .arg("--")
            .arg(&self.route.destination.target)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .await
            .map_err(|_| Outcome::Unavailable)?;
        if !effective.status.success() {
            return Err(Outcome::Unavailable);
        }
        if has_custom_known_hosts_command(&effective.stdout) {
            return Err(Outcome::IdentityChanged);
        }

        let exe = std::env::current_exe().map_err(|_| Outcome::Unavailable)?;
        let exe = exe.to_str().ok_or(Outcome::Unavailable)?.replace('\\', "/");
        let name = proof
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| is_proof_filename(name))
            .ok_or(Outcome::Unavailable)?;
        let mut command = self.command();
        command
            .arg("-o")
            .arg(format!(
                "KnownHostsCommand=\"{exe}\" {PROOF_ARG} {name} {} %I %h %p %r %k %f",
                self.id
            ))
            .arg("--")
            .arg(&self.route.destination.target);
        Ok(command)
    }

    pub(super) fn reopen(&self) -> bool {
        self.route.config.is_none()
            && std::process::Command::new(&self.app)
                .arg(format!("--ssh-host={}", self.label))
                .spawn()
                .is_ok()
    }
}

fn has_custom_known_hosts_command(effective: &[u8]) -> bool {
    String::from_utf8_lossy(effective).lines().any(|line| {
        line.split_once(char::is_whitespace)
            .is_some_and(|(key, value)| {
                key.eq_ignore_ascii_case("knownhostscommand")
                    && !value.trim().eq_ignore_ascii_case("none")
            })
    })
}

fn is_proof_filename(name: &str) -> bool {
    name.strip_prefix(PROOF_PREFIX).is_some_and(|nonce| {
        nonce.len() == PROOF_NONCE_LEN && nonce.bytes().all(|byte| byte.is_ascii_alphanumeric())
    })
}

fn connection_identity(
    target_id: &str,
    host: &str,
    port: &str,
    user: &str,
    alias: &str,
    fingerprint: &str,
) -> Option<String> {
    let fingerprint = STANDARD_NO_PAD
        .decode(fingerprint.strip_prefix("SHA256:")?)
        .ok()?;
    let port = port.parse::<u16>().ok()?;
    if fingerprint.len() != 32
        || port == 0
        || [host, user, alias].iter().any(|value| value.is_empty())
        || target_id.len() != 64
        || !target_id.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return None;
    }
    let mut digest = Sha256::new();
    for value in [target_id, host, user, alias] {
        digest.update(value.as_bytes());
        digest.update([0]);
    }
    digest.update(port.to_be_bytes());
    digest.update(fingerprint);
    Some(format!("{:x}", digest.finalize()))
}

// OpenSSH supplies these values during host-key verification, before it runs
// the remote helper. The callback emits no known_hosts entries, so OpenSSH
// still applies its normal trust and revocation checks.
pub(crate) fn try_record_host_key_proof() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != PROOF_ARG {
        return None;
    }
    let args: Vec<_> = args.collect();
    let args: Option<Vec<_>> = args.iter().map(|arg| arg.to_str()).collect();
    Some(if args.is_some_and(|args| record_host_key_proof(&args)) {
        0
    } else {
        1
    })
}

fn record_host_key_proof(args: &[&str]) -> bool {
    let [name, id, invocation, host, port, user, alias, fingerprint] = args else {
        return false;
    };
    match *invocation {
        "ORDER" | "ADDRESS" => return true,
        "HOSTNAME" if is_proof_filename(name) => {}
        _ => return false,
    }
    let Some(identity) = connection_identity(id, host, port, user, alias, fingerprint) else {
        return false;
    };
    std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(std::env::temp_dir().join(name))
        .and_then(|mut file| file.write_all(identity.as_bytes()))
        .is_ok()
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

    fn key(byte: u8) -> String {
        format!("SHA256:{}", STANDARD_NO_PAD.encode([byte; 32]))
    }

    #[test]
    fn persistent_identity_binds_effective_host_user_port_config_alias_and_key() {
        let route = SshRoute {
            destination: saved_destination("build-box").unwrap(),
            config: Some(PathBuf::from("C:\\ssh\\config")),
            socks_port: 4100,
        };
        let id = target_id(&route, "build-box");
        let identity = |id: &str, host: &str, port: &str, user: &str, alias: &str, key: &str| {
            connection_identity(id, host, port, user, alias, key).unwrap()
        };
        let original = identity(&id, "build.example", "2222", "dev", "build-box", &key(1));
        let reconnected = SshRoute {
            socks_port: 5200,
            ..route
        };
        assert_eq!(
            identity(
                &target_id(&reconnected, "build-box"),
                "build.example",
                "2222",
                "dev",
                "build-box",
                &key(1)
            ),
            original,
        );
        let different_route = SshRoute {
            config: None,
            ..reconnected
        };
        for changed in [
            identity(
                &target_id(&different_route, "build-box"),
                "build.example",
                "2222",
                "dev",
                "build-box",
                &key(1),
            ),
            identity(&id, "new.example", "2222", "dev", "build-box", &key(1)),
            identity(&id, "build.example", "22", "dev", "build-box", &key(1)),
            identity(&id, "build.example", "2222", "other", "build-box", &key(1)),
            identity(&id, "build.example", "2222", "dev", "other-alias", &key(1)),
            identity(&id, "build.example", "2222", "dev", "build-box", &key(2)),
        ] {
            assert_ne!(changed, original);
        }
    }

    #[test]
    fn proof_requires_host_key_check_and_preserves_an_existing_trust_command() {
        let file = tempfile::Builder::new()
            .prefix(PROOF_PREFIX)
            .rand_bytes(PROOF_NONCE_LEN)
            .tempfile()
            .unwrap()
            .into_temp_path();
        let name = file.file_name().unwrap().to_str().unwrap();
        let id = "a".repeat(64);
        let fingerprint = key(1);
        let mut args = [
            name,
            &id,
            "ORDER",
            "host",
            "22",
            "dev",
            "alias",
            &fingerprint,
        ];
        assert!(record_host_key_proof(&args));
        assert!(std::fs::read_to_string(&file).unwrap().is_empty());
        args[2] = "HOSTNAME";
        args[7] = "not-a-fingerprint";
        assert!(!record_host_key_proof(&args));
        args[7] = &fingerprint;
        assert!(record_host_key_proof(&args));
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            connection_identity(&id, "host", "22", "dev", "alias", &fingerprint).unwrap()
        );
        args[0] = "../known_hosts";
        assert!(!record_host_key_proof(&args));
        assert!(has_custom_known_hosts_command(
            b"hostname box\nknownhostscommand verify-host %h\n"
        ));
        assert!(!has_custom_known_hosts_command(
            b"hostname box\nknownhostscommand none\n"
        ));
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
