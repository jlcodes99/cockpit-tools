//! Shared by the two Windows launchers. Never log proxy values or JSON bodies.
use crate::modules::logger::{log_info, log_warn};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
    thread,
    time::{Duration, Instant},
};
use winreg::{enums::*, transaction::Transaction, types::ToRegValue, RegKey, RegValue};

const CACHE: &str = "plugins/cache/openai-bundled/unified-computer-use";
const KEYS: [&str; 3] = ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"];
const HTTPS: &str = "HTTPS_PROXY";
const APP_KEY: &str = r"Software\Cockpit Tools";
const JOURNAL: &str = "SkydiveProxy";

struct Proxy {
    url: String,
    bypass: String,
    http: bool,
}

fn internet_server(raw: &str) -> Option<String> {
    // WinINet's https= selects the destination protocol, not a TLS proxy.
    for protocol in ["http", "https"] {
        for entry in raw.split(';').map(str::trim) {
            let address = match entry.split_once('=') {
                Some((key, value)) if key.trim().eq_ignore_ascii_case(protocol) => value.trim(),
                None if !raw.contains([';', '=']) => entry,
                _ => continue,
            };
            let host_port = address.strip_prefix("http://").unwrap_or(address);
            if host_port.contains(['/', '@', '?', '#', '\\'])
                || host_port.contains(char::is_whitespace)
            {
                continue;
            }
            let Some((_, port)) = host_port.rsplit_once(':') else {
                continue;
            };
            if !port.parse::<u16>().is_ok_and(|p| p > 0) {
                continue;
            }
            let candidate = format!("http://{host_port}");
            if url::Url::parse(&candidate).is_ok_and(|u| u.has_host()) {
                return Some(candidate);
            }
        }
    }
    None
}

fn system_proxy() -> Option<String> {
    let settings = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
        .ok()?;
    if settings.get_value::<u32, _>("ProxyEnable").ok()? != 1 {
        return None;
    }
    internet_server(&settings.get_value::<String, _>("ProxyServer").ok()?)
}

fn resolve(pairs: &[(&str, String)], fallback: impl FnOnce() -> Option<String>) -> Option<Proxy> {
    let mut values = pairs
        .iter()
        .filter(|(k, v)| !v.trim().is_empty() && KEYS.iter().any(|key| key.eq_ignore_ascii_case(k)))
        .map(|(_, v)| v.trim());
    let url = match values.next() {
        Some(first) if values.all(|v| v == first) => first.to_owned(),
        Some(_) => return None,
        None => fallback()?,
    };
    let parsed = url::Url::parse(&url).ok()?;
    if !parsed.has_host()
        || !url.contains("://")
        || parsed.port() == Some(0)
        || !matches!(
            parsed.scheme(),
            "http" | "https" | "socks" | "socks4" | "socks5" | "socks5h"
        )
    {
        return None;
    }
    let bypass = pairs
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("NO_PROXY"))
        .map(|(_, v)| v.as_str())
        .collect::<Vec<_>>()
        .join(",");
    Some(Proxy {
        url,
        bypass,
        http: parsed.scheme() == "http",
    })
}

fn patch(doc: &mut Value, proxy: &Proxy) -> bool {
    let Some(server) = doc
        .pointer_mut("/mcpServers/cua_repl")
        .and_then(Value::as_object_mut)
    else {
        return false;
    };
    if server.get("enabled") == Some(&Value::Bool(false))
        || server.get("disabled") == Some(&Value::Bool(true))
    {
        return false;
    }
    let Some(env) = server
        .entry("env")
        .or_insert_with(|| json!({}))
        .as_object_mut()
    else {
        return false;
    };
    let mut bypass = Vec::new();
    for (key, value) in env.iter() {
        if KEYS.iter().any(|k| k.eq_ignore_ascii_case(key)) && value != "" && value != &proxy.url {
            return false;
        }
        if key.eq_ignore_ascii_case("NO_PROXY") {
            let Some(list) = value.as_str() else {
                return false;
            };
            bypass.push(list);
        }
    }
    bypass.extend([&proxy.bypass, "localhost,127.0.0.1,::1"]);
    let mut merged: Vec<&str> = Vec::new();
    for host in bypass
        .into_iter()
        .flat_map(|list| list.split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !merged.iter().any(|s| s.eq_ignore_ascii_case(host)) {
            merged.push(host)
        }
    }
    let no_proxy = merged.join(",");
    let mut changed = false;
    for (key, value) in KEYS
        .map(|k| (k, proxy.url.as_str()))
        .into_iter()
        .chain([("NO_PROXY", no_proxy.as_str())])
        .chain(proxy.http.then_some(("NODE_USE_ENV_PROXY", "1")))
    {
        if env.get(key).and_then(Value::as_str) != Some(value) {
            env.insert(key.into(), Value::String(value.into()));
            changed = true;
        }
    }
    changed
}

fn restore(path: &Path, proxy: &Proxy) -> io::Result<()> {
    let original = fs::read(path)?;
    let Ok(mut doc) = serde_json::from_slice::<Value>(&original) else {
        return Ok(());
    };
    if !patch(&mut doc, proxy) {
        return Ok(());
    }
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    serde_json::to_writer_pretty(&mut temp, &doc)?;
    // A concurrent package refresh may have changed the command or other fields.
    if fs::read(path)? == original {
        temp.persist(path).map_err(|e| e.error)?;
        log_info(&format!(
            "[Codex CUA Proxy] Restored proxy env in {}",
            path.display()
        ));
    }
    Ok(())
}

type Watches = HashMap<PathBuf, Arc<()>>;
static WATCHES: LazyLock<Mutex<Watches>> = LazyLock::new(Default::default);

fn watch(home: &Path, proxy: Option<Proxy>, lifetime: Duration) {
    let root = home.join(CACHE);
    // The plugin directory may appear only after the first launch.
    let key = fs::canonicalize(home).unwrap_or_else(|_| home.to_owned());
    let token = Arc::new(());
    let mut active = WATCHES.lock().unwrap_or_else(|e| e.into_inner());
    active.remove(&key);
    let Some(proxy) = proxy else { return };
    let mut warned = false;
    let mut scan = move || {
        let Ok(versions) = fs::read_dir(&root) else {
            return;
        };
        for version in versions.flatten() {
            if !version.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let path = version.path().join(".mcp.json");
            if let Err(e) = restore(&path, &proxy) {
                if !warned && e.kind() != io::ErrorKind::NotFound {
                    log_warn(&format!(
                        "[Codex CUA Proxy] Cannot update {} ({:?})",
                        path.display(),
                        e.kind()
                    ));
                    warned = true;
                }
            }
        }
    };
    scan();
    active.insert(key.clone(), token.clone());
    let worker_key = key.clone();
    if thread::Builder::new()
        .name("codex-cua-proxy".into())
        .spawn(move || {
            let start = Instant::now();
            loop {
                thread::sleep(Duration::from_millis(50));
                let mut active = WATCHES.lock().unwrap_or_else(|e| e.into_inner());
                if !active
                    .get(&worker_key)
                    .is_some_and(|t| Arc::ptr_eq(t, &token))
                {
                    break;
                }
                if start.elapsed() >= lifetime {
                    active.remove(&worker_key);
                    break;
                }
                scan();
            }
        })
        .is_err()
    {
        active.remove(&key);
        log_warn("[Codex CUA Proxy] Cannot start watcher");
    }
}

#[derive(Default)]
struct State {
    owner: Option<fs::File>,
    monitoring: bool,
}
static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

// The only original state we may take over is an absent value. Store a
// fingerprint of the exact REG_SZ bytes, never another copy of credentials.
#[derive(Serialize, Deserialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
enum Snapshot {
    AbsentV1 {
        pid: std::num::NonZeroU32,
        sha256: [u8; 32],
    },
}

impl Snapshot {
    fn new(raw: &RegValue) -> Self {
        Self::AbsentV1 {
            pid: std::process::id().try_into().unwrap(),
            sha256: Sha256::digest(&raw.bytes).into(),
        }
    }

    fn matches(&self, raw: &RegValue) -> bool {
        let Self::AbsentV1 { sha256, .. } = self;
        raw.vtype == REG_SZ && *sha256 == <[u8; 32]>::from(Sha256::digest(&raw.bytes))
    }

    fn encode(&self) -> io::Result<RegValue> {
        Ok(RegValue {
            vtype: REG_BINARY,
            bytes: serde_json::to_vec(self)?,
        })
    }
}

#[derive(Debug, PartialEq)]
enum Action {
    Set(Snapshot),
    Delete,
    Keep,
    Disown,
}

fn decide(owned: Option<&Snapshot>, requested: Option<&str>, current: Option<&RegValue>) -> Action {
    match (owned, requested, current) {
        (None, Some(url), None) => Action::Set(Snapshot::new(&url.to_reg_value())),
        (Some(snapshot), request, Some(raw)) if snapshot.matches(raw) => {
            if request.is_none() {
                Action::Delete
            } else {
                Action::Keep
            }
        }
        _ => Action::Disown,
    }
}

fn optional<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn decode(raw: &RegValue) -> io::Result<Snapshot> {
    if raw.vtype != REG_BINARY {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(serde_json::from_slice(&raw.bytes)?)
}

// Both writes commit together, even if the host dies during startup or cleanup.
// No WM_SETTINGCHANGE. Return true only while a managed value remains.
fn update(root: &RegKey, requested: Option<&str>) -> io::Result<bool> {
    let tx = Transaction::new()?;
    let access = KEY_QUERY_VALUE | KEY_SET_VALUE;
    let app = optional(root.open_subkey_transacted_with_flags(APP_KEY, &tx, access))?;
    let snapshot = match &app {
        Some(k) => optional(k.get_raw_value(JOURNAL))?
            .as_ref()
            .map(decode)
            .transpose()?,
        None => None,
    };
    if snapshot.is_none() && requested.is_none() {
        return Ok(false);
    }
    let key = root.open_subkey_transacted_with_flags("Environment", &tx, access)?;
    let current = optional(key.get_raw_value(HTTPS))?;
    let action = decide(snapshot.as_ref(), requested, current.as_ref());
    match &action {
        Action::Set(record) => {
            let app = match app {
                Some(key) => key,
                None => {
                    root.create_subkey_transacted_with_flags(APP_KEY, &tx, access)?
                        .0
                }
            };
            app.set_raw_value(JOURNAL, &record.encode()?)?;
            key.set_value(HTTPS, &requested.unwrap())?;
        }
        Action::Keep => return Ok(true),
        Action::Delete | Action::Disown => {
            if snapshot.is_none() {
                log_info("[Skydive Proxy] Preserving existing user HTTPS_PROXY");
                return Ok(false);
            }
            if action == Action::Delete {
                key.delete_value(HTTPS)?;
            }
            app.unwrap().delete_value(JOURNAL)?;
        }
    }
    drop(key);
    tx.commit()?;
    log_info(match action {
        Action::Set(_) => "[Skydive Proxy] Set user HTTPS_PROXY",
        Action::Delete => "[Skydive Proxy] Removed managed HTTPS_PROXY",
        _ => "[Skydive Proxy] Preserved external change and retired snapshot",
    });
    Ok(matches!(action, Action::Set(_)))
}

// Both the Electron desktop and its console backend may be named Codex.exe.
// Only exclude a confirmed console image. An inaccessible image is ambiguous.
fn console_image(path: &Path) -> io::Result<bool> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = fs::File::open(path)?;
    let mut dos = [0; 64];
    file.read_exact(&mut dos)?;
    if &dos[..2] != b"MZ" {
        return Ok(false);
    }
    let offset = u32::from_le_bytes(dos[60..64].try_into().unwrap());
    file.seek(SeekFrom::Start(offset.into()))?;
    let mut pe = [0; 94];
    file.read_exact(&mut pe)?;
    Ok(&pe[..4] == b"PE\0\0"
        && matches!(u16::from_le_bytes([pe[24], pe[25]]), 0x10b | 0x20b)
        && u16::from_le_bytes([pe[92], pe[93]]) == 3)
}

fn desktop_idle() -> bool {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut system = System::new();
    if system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet),
    ) == 0
    {
        return false;
    }
    system.processes().values().all(|p| {
        let name = p.name().to_string_lossy();
        if name.eq_ignore_ascii_case("ChatGPT.exe") {
            return false;
        }
        if !name.eq_ignore_ascii_case("codex.exe") {
            return true;
        }
        p.exe()
            .is_some_and(|path| console_image(path).unwrap_or(false))
    })
}

// HKCU is shared by all profiles. Use a per-user location independent of
// CODEX_HOME. Windows releases both locks on process death, even on PID reuse.
fn lock_file(dir: &Path, name: &str) -> io::Result<fs::File> {
    fs::create_dir_all(dir)?;
    fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join(name))
}

fn lock_dir() -> io::Result<PathBuf> {
    Ok(dirs::data_local_dir()
        .ok_or(io::ErrorKind::NotFound)?
        .join("Cockpit Tools"))
}

fn exclusive(dir: &Path, name: &str) -> io::Result<Option<fs::File>> {
    let file = lock_file(dir, name)?;
    match FileExt::try_lock_exclusive(&file) {
        Ok(()) => Ok(Some(file)),
        Err(e) if e.raw_os_error() == fs2::lock_contended_error().raw_os_error() => Ok(None),
        Err(e) => Err(e),
    }
}

const OWNER: &str = "skydive-owner.lock";
const LAUNCH: &str = "skydive-launch.lock";

fn manage(
    state: &mut State,
    dir: &Path,
    request: Option<&str>,
    idle: impl FnOnce() -> bool,
    apply: impl FnOnce(Option<&str>) -> io::Result<bool>,
) -> io::Result<()> {
    if state.owner.is_none() {
        let Some(owner) = exclusive(dir, OWNER)? else {
            return Ok(());
        };
        state.owner = Some(owner);
    }
    let _guard = if request.is_none() {
        // Another launcher can be between preparing its proxy and spawning
        // Electron, including in a separate CLI process.
        let Some(guard) = exclusive(dir, LAUNCH)? else {
            return Ok(());
        };
        if !idle() {
            return Ok(());
        }
        Some(guard)
    } else {
        None
    };
    if !apply(request)? {
        state.owner = None;
    }
    Ok(())
}

fn reconcile_registry(state: &mut State, request: Option<&str>) -> io::Result<()> {
    let root = RegKey::predef(HKEY_CURRENT_USER);
    // Fast path only. The transaction re-reads the journal under both locks.
    if state.owner.is_none() && request.is_none() {
        let Some(app) = optional(root.open_subkey(APP_KEY))? else {
            return Ok(());
        };
        if optional(app.get_raw_value(JOURNAL))?.is_none() {
            return Ok(());
        }
    }
    manage(state, &lock_dir()?, request, desktop_idle, |url| {
        update(&root, url)
    })
}

fn reconcile(request: Option<&str>) {
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if reconcile_registry(&mut state, request).is_err() {
        log_warn("[Skydive Proxy] Cannot reconcile user HTTPS_PROXY");
    }
    if state.owner.is_some() && !state.monitoring {
        state.monitoring = thread::Builder::new()
            .name("skydive-proxy".into())
            .spawn(|| loop {
                thread::sleep(Duration::from_secs(5));
                cleanup();
                let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
                if state.owner.is_none() {
                    state.monitoring = false;
                    break;
                }
            })
            .is_ok();
        if !state.monitoring {
            log_warn("[Skydive Proxy] Cannot start cleanup monitor");
        }
    }
}

pub(crate) fn cleanup() {
    reconcile(None);
}

pub(crate) struct Cleanup;
impl Drop for Cleanup {
    fn drop(&mut self) {
        cleanup()
    }
}

pub(crate) struct Launch(Option<fs::File>);
impl Drop for Launch {
    fn drop(&mut self) {
        drop(self.0.take());
        cleanup();
    }
}

pub(crate) fn prepare(home: Option<&Path>, pairs: &[(&str, String)], inherit: bool) -> Launch {
    // Library callers may launch directly without running either startup hook.
    // Recover before taking the shared launch lock, even for direct launches.
    cleanup();
    let proxy = resolve(pairs, || if inherit { system_proxy() } else { None });
    let launch = lock_dir().and_then(|dir| {
        let file = lock_file(&dir, LAUNCH)?;
        FileExt::lock_shared(&file)?;
        Ok(file)
    });
    if launch.is_err() {
        log_warn("[Skydive Proxy] Cannot guard launch, skipping registry write");
    } else if let Some(p) = proxy.as_ref().filter(|p| p.http) {
        reconcile(Some(&p.url));
    }
    if let Some(home) = home
        .map(Path::to_owned)
        .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join(".codex")))
    {
        watch(&home, proxy, Duration::from_secs(45));
    }
    Launch(launch.ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    const HTTP: &str = "http://127.0.0.1:10808";

    fn proxy(url: &str) -> Proxy {
        resolve(
            &[
                ("HTTPS_PROXY", url.into()),
                ("NO_PROXY", "internal,localhost".into()),
            ],
            || panic!("unexpected fallback"),
        )
        .unwrap()
    }

    #[test]
    fn fills_missing_env_and_is_idempotent() {
        let mut doc = json!({"mcpServers":{"cua_repl":{"command":"node"},"other":{}}});
        assert!(patch(&mut doc, &proxy(HTTP)));
        let server = &doc["mcpServers"]["cua_repl"];
        assert_eq!(server["command"], "node");
        assert_eq!(doc["mcpServers"]["other"], json!({}));
        for key in KEYS {
            assert_eq!(server["env"][key], HTTP)
        }
        assert_eq!(server["env"]["NODE_USE_ENV_PROXY"], "1");
        assert_eq!(
            server["env"]["NO_PROXY"],
            "internal,localhost,127.0.0.1,::1"
        );
        let original = doc.clone();
        assert!(!patch(&mut doc, &proxy(HTTP)));
        assert_eq!(original, doc);
    }

    #[test]
    fn preserves_bypass_and_other_fields() {
        let mut doc = json!({"mcpServers":{"cua_repl":{"env":{"HTTP_PROXY":HTTP,"NO_PROXY":"local,INTERNAL","CUSTOM":"yes"}}}});
        assert!(patch(&mut doc, &proxy(HTTP)));
        let env = &doc["mcpServers"]["cua_repl"]["env"];
        assert_eq!(env["NO_PROXY"], "local,INTERNAL,localhost,127.0.0.1,::1");
        assert_eq!(env["CUSTOM"], "yes");
    }

    #[test]
    fn conflicts_disabled_and_invalid_configs_remain_untouched() {
        for server in [
            json!({"env":{"https_proxy":"http://other:8000"}}),
            json!({"env":{"ALL_PROXY":"socks5://other:8888"}}),
            json!({"enabled":false}),
            json!({"disabled":true}),
            json!({"env":[]}),
            Value::Null,
        ] {
            let mut doc = json!({"mcpServers":{"cua_repl":server}});
            let original = doc.clone();
            assert!(!patch(&mut doc, &proxy(HTTP)));
            assert_eq!(original, doc);
        }
    }

    #[test]
    fn node_opt_in_is_http_only() {
        for scheme in ["socks5", "socks5h", "https"] {
            let mut doc = json!({"mcpServers":{"cua_repl":{}}});
            let p = proxy(&format!("{scheme}://localhost:1080"));
            assert!(patch(&mut doc, &p));
            let env = &doc["mcpServers"]["cua_repl"]["env"];
            assert_eq!(env["HTTPS_PROXY"], p.url);
            assert!(env.get("NODE_USE_ENV_PROXY").is_none());
        }
    }

    #[test]
    fn wininet_and_fallback_validation() {
        for invalid in [
            "",
            "socks=localhost:1080",
            "socks5://localhost:1080",
            "host:0",
            "localhost:99999",
            "http=host:81/a",
            "http=host",
        ] {
            assert_eq!(internet_server(invalid), None);
        }
        for raw in [
            "127.0.0.1:10808",
            HTTP,
            "socks=x:10;https=x:11;http=127.0.0.1:10808",
        ] {
            assert_eq!(internet_server(raw).as_deref(), Some(HTTP));
        }
        assert_eq!(
            resolve(&[], || internet_server("https=[::1]:10808"))
                .unwrap()
                .url,
            "http://[::1]:10808"
        );
        assert!(resolve(&[], || None).is_none());
    }

    #[test]
    fn distinguishes_console_from_gui_and_unknown_images() {
        let temp = tempfile::NamedTempFile::new().unwrap();
        assert!(console_image(temp.path()).is_err());
        let mut bytes = [0; 158];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[60] = 64;
        bytes[64..68].copy_from_slice(b"PE\0\0");
        bytes[88..90].copy_from_slice(&0x20bu16.to_le_bytes());
        for subsystem in [2, 3] {
            bytes[156] = subsystem;
            fs::write(temp.path(), bytes).unwrap();
            assert_eq!(console_image(temp.path()).unwrap(), subsystem == 3);
        }
    }

    #[test]
    fn registry_ownership_and_external_changes() {
        let ours = HTTP.to_reg_value();
        let other = "http://other:88".to_reg_value();
        let record = Snapshot::new(&ours);
        assert_eq!(
            decide(None, Some(HTTP), None),
            Action::Set(Snapshot::new(&ours))
        );
        for value in [&ours, &other] {
            assert_eq!(decide(None, Some(HTTP), Some(value)), Action::Disown);
            assert_eq!(decide(None, None, Some(value)), Action::Disown);
        }
        assert_eq!(decide(Some(&record), Some(HTTP), Some(&ours)), Action::Keep);
        assert_eq!(decide(Some(&record), None, Some(&ours)), Action::Delete);
        assert_eq!(decide(Some(&record), None, Some(&other)), Action::Disown);
        assert_eq!(decide(Some(&record), None, None), Action::Disown);
        let mut changed_type = HTTP.to_reg_value();
        changed_type.vtype = REG_EXPAND_SZ;
        assert_eq!(
            decide(Some(&record), None, Some(&changed_type)),
            Action::Disown
        );
    }

    #[test]
    fn journal_round_trip_rejects_corruption_and_does_not_duplicate_credentials() {
        let raw = "http://user:example@localhost:80".to_reg_value();
        let snapshot = Snapshot::new(&raw);
        let mut stored = snapshot.encode().unwrap();
        assert!(!String::from_utf8_lossy(&stored.bytes).contains("example"));
        assert_eq!(decode(&stored).unwrap(), snapshot);
        stored.vtype = REG_SZ;
        assert!(decode(&stored).is_err());
        stored.vtype = REG_BINARY;
        stored.bytes.pop();
        assert!(decode(&stored).is_err());
        stored.bytes = br#"{"AbsentV2":{}}"#.to_vec();
        assert!(decode(&stored).is_err());
    }

    #[test]
    fn recovery_waits_for_live_owner_pending_launch_and_running_desktop() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let live = exclusive(dir, OWNER).unwrap().unwrap();
        let mut state = State::default();
        let blocked = |_: Option<&str>| -> io::Result<bool> { panic!("unexpected registry write") };
        manage(&mut state, dir, None, || true, blocked).unwrap();
        assert!(state.owner.is_none());
        drop(live);
        let launch = lock_file(dir, LAUNCH).unwrap();
        FileExt::lock_shared(&launch).unwrap();
        manage(&mut state, dir, None, || true, blocked).unwrap();
        assert!(state.owner.is_some());
        drop(launch);
        manage(&mut state, dir, None, || false, blocked).unwrap();
        assert!(exclusive(dir, OWNER).unwrap().is_none());
        manage(
            &mut state,
            dir,
            None,
            || true,
            |url| {
                assert!(url.is_none());
                assert!(exclusive(dir, LAUNCH)?.is_none());
                Ok(false)
            },
        )
        .unwrap();
        assert!(state.owner.is_none());
        assert!(exclusive(dir, OWNER).unwrap().is_some());
    }

    #[test]
    fn recovery_retries_failed_transaction_without_relinquishing_ownership() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::default();
        assert!(manage(
            &mut state,
            dir.path(),
            None,
            || true,
            |_| Err(io::ErrorKind::PermissionDenied.into())
        )
        .is_err());
        assert!(state.owner.is_some());
        manage(&mut state, dir.path(), None, || true, |_| Ok(false)).unwrap();
        assert!(state.owner.is_none());
    }

    #[test]
    fn process_exit_without_drop_allows_recovery_from_serialized_snapshot() {
        const CHILD: &str = "COCKPIT_TEST_SKYDIVE_CRASH_DIR";
        if let Some(dir) = std::env::var_os(CHILD) {
            let dir = Path::new(&dir);
            let mut state = State::default();
            manage(
                &mut state,
                dir,
                Some(HTTP),
                || panic!(),
                |url| {
                    let Action::Set(snapshot) = decide(None, url, None) else {
                        panic!()
                    };
                    fs::write(dir.join("journal"), snapshot.encode()?.bytes)?;
                    Ok(true)
                },
            )
            .unwrap();
            // Skip destructors as on a crashed host. Never touch real HKCU.
            std::process::exit(17);
        }
        let dir = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg(std::thread::current().name().unwrap())
            .env(CHILD, dir.path())
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(17));
        let mut state = State::default();
        manage(
            &mut state,
            dir.path(),
            None,
            || true,
            |request| {
                let snapshot = decode(&RegValue {
                    vtype: REG_BINARY,
                    bytes: fs::read(dir.path().join("journal"))?,
                })?;
                assert_eq!(
                    decide(Some(&snapshot), request, Some(&HTTP.to_reg_value())),
                    Action::Delete
                );
                Ok(false)
            },
        )
        .unwrap();
        assert!(state.owner.is_none());
    }

    #[test]
    #[ignore = "requires write access to a disposable HKCU Software test key"]
    fn isolated_registry_transaction_round_trip() {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let path = format!(r"Software\CockpitProxyTest-{}", uuid::Uuid::new_v4());
        let (root, disposition) = hkcu.create_subkey(&path).unwrap();
        assert_eq!(disposition, REG_CREATED_NEW_KEY);
        struct RemoveTestKey<'a>(&'a RegKey, &'a str);
        impl Drop for RemoveTestKey<'_> {
            fn drop(&mut self) {
                self.0.delete_subkey_all(self.1).unwrap();
            }
        }
        let _cleanup = RemoveTestKey(&hkcu, &path);
        let env = root.create_subkey("Environment").unwrap().0;
        assert!(update(&root, Some(HTTP)).unwrap());
        assert_eq!(env.get_value::<String, _>(HTTPS).unwrap(), HTTP);
        assert!(!update(&root, None).unwrap());
        assert!(optional(env.get_raw_value(HTTPS)).unwrap().is_none());
        let app = root.open_subkey(APP_KEY).unwrap();
        assert!(optional(app.get_raw_value(JOURNAL)).unwrap().is_none());
        assert!(update(&root, Some(HTTP)).unwrap());
        env.set_value(HTTPS, &"user").unwrap();
        assert!(!update(&root, None).unwrap());
        assert_eq!(env.get_value::<String, _>(HTTPS).unwrap(), "user");
        assert!(optional(app.get_raw_value(JOURNAL)).unwrap().is_none());
    }

    #[test]
    fn restores_atomic_rewrite_in_multiple_versions_and_cancels() {
        let home = tempfile::tempdir().unwrap();
        let original = br#"{"mcpServers":{"cua_repl":{}}}"#;
        let paths = ["v1", "v2"].map(|version| {
            let dir = home.path().join(CACHE).join(version);
            fs::create_dir_all(&dir).unwrap();
            let path = dir.join(".mcp.json");
            fs::write(&path, original).unwrap();
            path
        });
        watch(home.path(), Some(proxy(HTTP)), Duration::from_secs(5));
        for path in &paths {
            assert!(fs::read_to_string(path).unwrap().contains(HTTP));
            let temp = tempfile::NamedTempFile::new_in(path.parent().unwrap()).unwrap();
            fs::write(temp.path(), original).unwrap();
            temp.persist(path).unwrap();
        }
        let start = Instant::now();
        while paths
            .iter()
            .any(|p| !fs::read_to_string(p).unwrap().contains(HTTP))
        {
            assert!(start.elapsed() < Duration::from_secs(3));
            thread::sleep(Duration::from_millis(20));
        }
        watch(home.path(), None, Duration::ZERO);
        fs::write(&paths[0], original).unwrap();
        thread::sleep(Duration::from_millis(125));
        assert_eq!(fs::read(&paths[0]).unwrap(), original);
    }
}
