use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine};
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};

pub(super) const PROOF_PREFIX: &str = "cockpit-antigravity-ssh-";
pub(super) const PROOF_NONCE_LEN: usize = 24;
pub(super) const PROOF_ARG: &str = "--antigravity-ssh-host-key-proof";

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Destination {
    pub(super) target: String,
    pub(super) port: Option<u16>,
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

pub(super) fn saved_destination(label: &str) -> Option<Destination> {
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

#[derive(Debug)]
pub(super) struct SshRoute {
    pub(super) destination: Destination,
    pub(super) config: Option<PathBuf>,
    pub(super) socks_port: u16,
}

pub(super) fn ssh_route(args: &[OsString]) -> Option<SshRoute> {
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
pub(super) struct SavedWindow {
    pub(super) host: String,
    pub(super) config_file: Option<PathBuf>,
}

#[derive(serde::Deserialize)]
struct SavedWindows {
    version: u8,
    windows: Vec<SavedWindow>,
}

#[cfg(target_os = "windows")]
pub(super) fn same_path(a: &Path, b: &Path) -> bool {
    if a.as_os_str().eq_ignore_ascii_case(b.as_os_str()) {
        return true;
    }
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a.as_os_str().eq_ignore_ascii_case(b.as_os_str()),
        _ => false,
    }
}

#[cfg(not(target_os = "windows"))]
pub(super) fn same_path(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    if let (Ok(a_canon), Ok(b_canon)) = (a.canonicalize(), b.canonicalize()) {
        if a_canon == b_canon {
            return true;
        }
    }
    #[cfg(unix)]
    if let (Ok(a_meta), Ok(b_meta)) = (std::fs::metadata(a), std::fs::metadata(b)) {
        use std::os::unix::fs::MetadataExt;
        return a_meta.dev() == b_meta.dev() && a_meta.ino() == b_meta.ino();
    }
    false
}

pub(super) fn parse_saved_windows(bytes: &[u8]) -> Option<Vec<SavedWindow>> {
    let saved: SavedWindows = serde_json::from_slice(bytes).ok()?;
    (saved.version == 1).then_some(saved.windows)
}

pub(super) fn saved_windows() -> Option<Vec<SavedWindow>> {
    let path = crate::modules::antigravity_paths::legacy_default_user_data_dir()
        .ok()?
        .join("ssh_windows.json");
    parse_saved_windows(&std::fs::read(path).ok()?)
}

pub(super) fn same_config(left: Option<&Path>, right: Option<&Path>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(left), Some(right)) => same_path(left, right),
        _ => false,
    }
}

pub(super) fn match_saved_window(
    route: &SshRoute,
    windows: &[SavedWindow],
) -> Option<(String, String)> {
    let window = windows.iter().find(|window| {
        same_config(window.config_file.as_deref(), route.config.as_deref())
            && saved_destination(&window.host).is_some_and(|dest| dest == route.destination)
    })?;
    let label = match &route.config {
        Some(config) => format!("{} ({})", window.host, config.display()),
        None => window.host.clone(),
    };
    Some((target_id(route, &window.host), label))
}

pub(super) fn target_id(route: &SshRoute, label: &str) -> String {
    let mut digest = Sha256::new();
    digest.update(label.as_bytes());
    digest.update([0]);
    if let Some(config) = &route.config {
        digest.update(config.as_os_str().as_encoded_bytes());
    }
    format!("{:x}", digest.finalize())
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

pub(super) fn has_custom_known_hosts_command(effective: &[u8]) -> bool {
    String::from_utf8_lossy(effective).lines().any(|line| {
        line.split_once(char::is_whitespace)
            .is_some_and(|(key, value)| {
                key.eq_ignore_ascii_case("knownhostscommand")
                    && !value.trim().eq_ignore_ascii_case("none")
            })
    })
}

pub(super) fn is_proof_filename(name: &str) -> bool {
    name.strip_prefix(PROOF_PREFIX).is_some_and(|nonce| {
        nonce.len() == PROOF_NONCE_LEN && nonce.bytes().all(|byte| byte.is_ascii_alphanumeric())
    })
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
    let path = std::env::temp_dir().join(name);
    #[cfg(unix)]
    {
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            return false;
        };
        if !meta.file_type().is_file() {
            return false;
        }
    }
    std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&path)
        .and_then(|mut file| file.write_all(identity.as_bytes()))
        .is_ok()
}

// Quotes the Cockpit executable for OpenSSH KnownHostsCommand (`argv_split`).
// Returns None when the path contains tokens or control characters that could
// alter argument parsing or expansion.
fn quote_known_hosts_exe_windows(exe: &Path) -> Option<String> {
    let exe = exe.to_str()?.replace('\\', "/");
    (!exe.is_empty() && !exe.contains(|c: char| matches!(c, '%' | '"') || c.is_control()))
        .then(|| format!("\"{exe}\""))
}

fn quote_known_hosts_exe_posix(exe: &Path) -> Option<String> {
    let exe = exe.to_str()?;
    if exe.is_empty() || exe.contains(|c: char| c == '%' || c.is_control()) {
        return None;
    }
    let mut quoted = String::with_capacity(exe.len() + 2);
    quoted.push('"');
    for ch in exe.chars() {
        if matches!(ch, '\\' | '"') {
            quoted.push('\\');
        }
        quoted.push(ch);
    }
    quoted.push('"');
    Some(quoted)
}

#[cfg(target_os = "windows")]
fn quote_known_hosts_exe(exe: &Path) -> Option<String> {
    quote_known_hosts_exe_windows(exe)
}

#[cfg(target_os = "macos")]
fn quote_known_hosts_exe(exe: &Path) -> Option<String> {
    quote_known_hosts_exe_posix(exe)
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
use super::Outcome;

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(super) struct ActiveTarget {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) socks_port: u16,
    ssh: PathBuf,
    app: PathBuf,
    route: SshRoute,
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
impl ActiveTarget {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        id: String,
        label: String,
        socks_port: u16,
        ssh: PathBuf,
        app: PathBuf,
        route: SshRoute,
    ) -> Self {
        Self {
            id,
            label,
            socks_port,
            ssh,
            app,
            route,
        }
    }

    fn command(&self) -> tokio::process::Command {
        let mut command = tokio::process::Command::new(&self.ssh);
        #[cfg(target_os = "windows")]
        command.creation_flags(0x0800_0000);
        command.kill_on_drop(true);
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
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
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
        let exe = quote_known_hosts_exe(&exe).ok_or(Outcome::Unavailable)?;
        let name = proof
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| is_proof_filename(name))
            .ok_or(Outcome::Unavailable)?;
        let mut command = self.command();
        command
            .arg("-o")
            .arg(format!(
                "KnownHostsCommand={exe} {PROOF_ARG} {name} {} %I %h %p %r %k %f",
                self.id
            ))
            .arg("--")
            .arg(&self.route.destination.target);
        Ok(command)
    }

    pub(super) fn reopen(&self) -> bool {
        if self.route.config.is_some() {
            return false;
        }
        let mut command = std::process::Command::new(&self.app);
        command.arg(format!("--ssh-host={}", self.label));
        #[cfg(target_os = "macos")]
        {
            command
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            match command.spawn() {
                Ok(mut child) => {
                    let _ = std::thread::Builder::new()
                        .name("antigravity-ssh-reopen-reaper".into())
                        .spawn(move || {
                            let _ = child.wait();
                        });
                    true
                }
                Err(_) => false,
            }
        }
        #[cfg(target_os = "windows")]
        {
            command.spawn().is_ok()
        }
    }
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
    fn matches_the_same_executable_with_different_separators() {
        let executable = std::env::current_exe().unwrap();
        let forward_slashes = executable.to_string_lossy().replace('\\', "/");
        assert!(same_path(&executable, Path::new(&forward_slashes)));
    }

    #[test]
    fn matches_the_actual_target_with_its_explicit_port_and_config() {
        let args = [
            "ssh",
            "-F",
            #[cfg(target_os = "windows")]
            "C:\\ssh\\custom.conf",
            #[cfg(not(target_os = "windows"))]
            "/etc/ssh/custom.conf",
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
    fn parses_ssh_routes_with_aliases_ports_configs_and_ipv6() {
        #[cfg(target_os = "windows")]
        let (space_cfg, unicode_cfg, identity_file) = (
            r"C:\tmp\ssh config.conf",
            r"C:\Users\开发者\我的配置\ssh config.conf",
            r"C:\Users\开发者\.ssh\id_ed25519",
        );
        #[cfg(not(target_os = "windows"))]
        let (space_cfg, unicode_cfg, identity_file) = (
            "/tmp/ssh config.conf",
            "/Users/开发者/我的配置/ssh config.conf",
            "/Users/开发者/.ssh/id_ed25519",
        );
        let parse = |args: &[&str]| ssh_route(&args.iter().map(OsString::from).collect::<Vec<_>>());
        let route = parse(&[
            "ssh",
            "-F",
            space_cfg,
            "-T",
            "-D",
            "127.0.0.1:4000",
            "--",
            "dev@box",
            "sh",
            "-s",
        ])
        .unwrap();
        assert_eq!(route.destination.target, "dev@box");
        assert_eq!(route.socks_port, 4000);
        assert_eq!(route.config.as_deref(), Some(Path::new(space_cfg)));

        let unicode_route = parse(&[
            "ssh",
            "-F",
            unicode_cfg,
            "-i",
            identity_file,
            "-J",
            "bastion.example",
            "-T",
            "-D",
            "127.0.0.1:4002",
            "--",
            "dev-alias",
            "sh",
            "-s",
        ])
        .unwrap();
        assert_eq!(unicode_route.destination.target, "dev-alias");
        assert_eq!(unicode_route.socks_port, 4002);
        assert_eq!(
            unicode_route.config.as_deref(),
            Some(Path::new(unicode_cfg))
        );

        let route = parse(&[
            "ssh",
            "-T",
            "-D",
            "127.0.0.1:4001",
            "-p",
            "2222",
            "--",
            "2001:db8::1",
            "sh",
            "-s",
        ])
        .unwrap();
        assert_eq!(route.destination.target, "2001:db8::1");
        assert_eq!(route.destination.port, Some(2222));
        assert_eq!(
            route.destination,
            saved_destination("[2001:db8::1]:2222").unwrap()
        );
        assert_eq!(
            saved_destination("dev@[2001:db8::1]:2222").unwrap(),
            Destination {
                target: "dev@2001:db8::1".into(),
                port: Some(2222),
            }
        );
        assert_eq!(
            saved_destination("2001:db8::1").unwrap(),
            Destination {
                target: "2001:db8::1".into(),
                port: None,
            }
        );

        assert!(parse(&["ssh", "-D", "127.0.0.1:1", "--", "box", "bash", "-s"]).is_none());
        assert!(parse(&["ssh", "-T", "-D", "localhost:4000", "--", "box", "sh", "-s"]).is_none());
        assert!(parse(&["ssh", "-T", "-D", "127.0.0.1:0", "--", "box", "sh", "-s"]).is_none());
        assert!(parse(&[
            "ssh",
            "-T",
            "-D",
            "127.0.0.1:4000",
            "-p",
            "0",
            "--",
            "box",
            "sh",
            "-s"
        ])
        .is_none());
        assert!(parse(&["ssh", "-T", "--", "box", "sh", "-s"]).is_none());
        assert!(parse(&["ssh", "-T", "-D", "127.0.0.1:4000", "box", "sh", "-s"]).is_none());
        assert!(parse(&[
            "ssh",
            "-F",
            "relative.conf",
            "-T",
            "-D",
            "127.0.0.1:4000",
            "--",
            "box",
            "sh",
            "-s",
        ])
        .is_none());
    }

    #[test]
    fn quotes_known_hosts_command_paths_safely_for_macos_and_windows() {
        assert_eq!(
            quote_known_hosts_exe_posix(Path::new(
                "/Applications/Cockpit Tools.app/Contents/MacOS/cockpit-tools"
            ))
            .as_deref(),
            Some("\"/Applications/Cockpit Tools.app/Contents/MacOS/cockpit-tools\"")
        );
        assert_eq!(
            quote_known_hosts_exe_posix(Path::new(
                "/Users/开发者/应用 App$1/O'Brien\"s\\App/cockpit-tools"
            ))
            .as_deref(),
            Some("\"/Users/开发者/应用 App$1/O'Brien\\\"s\\\\App/cockpit-tools\"")
        );
        assert!(quote_known_hosts_exe_posix(Path::new("/tmp/100%/app")).is_none());
        assert!(quote_known_hosts_exe_posix(Path::new("/tmp/bad\napp")).is_none());
        assert!(quote_known_hosts_exe_posix(Path::new("")).is_none());

        assert_eq!(
            quote_known_hosts_exe_windows(Path::new(
                r"C:\Program Files\Cockpit Tools\cockpit-tools.exe"
            ))
            .as_deref(),
            Some("\"C:/Program Files/Cockpit Tools/cockpit-tools.exe\"")
        );
        assert!(quote_known_hosts_exe_windows(Path::new(r"C:\bad%h\app.exe")).is_none());
        assert!(quote_known_hosts_exe_windows(Path::new("C:\\bad\"quote\\app.exe")).is_none());
    }

    #[test]
    fn matches_saved_windows_and_rejects_unsupported_versions() {
        #[cfg(target_os = "windows")]
        let custom_cfg = r"C:\Users\alice\ssh 配置\config";
        #[cfg(not(target_os = "windows"))]
        let custom_cfg = "/Users/alice/ssh 配置/config";
        let saved_json = serde_json::json!({
            "version": 1,
            "windows": [
                { "host": "dev-box" },
                { "host": "alice@[2001:db8::1]:2222", "configFile": custom_cfg }
            ]
        });
        let windows = parse_saved_windows(&serde_json::to_vec(&saved_json).unwrap()).unwrap();
        assert_eq!(windows.len(), 2);
        assert!(parse_saved_windows(br#"{ "version": 2, "windows": [] }"#).is_none());

        let default_route = ssh_route(
            &[
                "ssh",
                "-T",
                "-D",
                "127.0.0.1:4100",
                "--",
                "dev-box",
                "sh",
                "-s",
            ]
            .map(OsString::from),
        )
        .unwrap();
        let (id, label) = match_saved_window(&default_route, &windows).unwrap();
        assert_eq!(label, "dev-box");
        assert_eq!(id.len(), 64);

        let custom_route = ssh_route(
            &[
                "ssh",
                "-F",
                custom_cfg,
                "-T",
                "-D",
                "127.0.0.1:4101",
                "-p",
                "2222",
                "--",
                "alice@2001:db8::1",
                "sh",
                "-s",
            ]
            .map(OsString::from),
        )
        .unwrap();
        let (custom_id, custom_label) = match_saved_window(&custom_route, &windows).unwrap();
        assert_eq!(
            custom_label,
            format!("alice@[2001:db8::1]:2222 ({custom_cfg})")
        );
        assert_ne!(custom_id, id);

        // Wrong config file must not match.
        let wrong_config = ssh_route(
            &[
                "ssh",
                "-T",
                "-D",
                "127.0.0.1:4101",
                "-p",
                "2222",
                "--",
                "alice@2001:db8::1",
                "sh",
                "-s",
            ]
            .map(OsString::from),
        )
        .unwrap();
        assert!(match_saved_window(&wrong_config, &windows).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn proof_writer_rejects_symlinks_and_respects_case_sensitive_paths() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target.txt");
        std::fs::write(&target, "original").unwrap();
        let link_name = format!("{PROOF_PREFIX}{}", "a".repeat(PROOF_NONCE_LEN));
        let link_path = std::env::temp_dir().join(&link_name);
        let _ = std::fs::remove_file(&link_path);
        std::os::unix::fs::symlink(&target, &link_path).unwrap();
        let id = "a".repeat(64);
        let fingerprint = key(1);
        let written = record_host_key_proof(&[
            &link_name,
            &id,
            "HOSTNAME",
            "host",
            "22",
            "dev",
            "alias",
            &fingerprint,
        ]);
        let _ = std::fs::remove_file(&link_path);
        assert!(!written);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "original");

        let upper = dir.path().join("Config");
        let lower = dir.path().join("config");
        std::fs::write(&upper, "a").unwrap();
        let same_inode = std::fs::metadata(&lower).is_ok();
        assert_eq!(same_path(&upper, &lower), same_inode);
    }

    #[test]
    fn rejects_non_antigravity_commands_and_open_ended_destinations() {
        let args = ["ssh", "-D", "127.0.0.1:1234", "--", "box", "bash", "-s"];
        assert!(ssh_route(&args.map(OsString::from)).is_none());
        assert!(saved_destination("box; echo invalid").is_none());
        assert!(saved_destination("-F").is_none());
        assert!(saved_destination("user@box:0").is_none());
        assert!(saved_destination("ssh://user@box:2222").is_some());
    }
}
