//! Shared by the two Windows launchers. Never log proxy values or JSON bodies.
use crate::modules::logger::{log_info, log_warn};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
    thread,
    time::{Duration, Instant},
};
#[cfg(windows)]
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

const CACHE: &str = "plugins/cache/openai-bundled/unified-computer-use";
const KEYS: [&str; 3] = ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"];
// The ownership record is written atomically with the env overrides. It contains
// only lengths and fingerprints, never a second copy of a URL or credentials.
const OWNER: &str = "COCKPIT_CUA_PROXY_V1";
const MANAGED_KEYS: [&str; 5] = [
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "NODE_USE_ENV_PROXY",
];

struct Proxy {
    urls: ProxyUrls,
    bypass: String,
    node: Option<String>,
}

type ProxyUrls = [Option<String>; 3];

fn internet_server(raw: &str) -> Option<ProxyUrls> {
    // WinINet's https= selects the destination protocol, not a TLS proxy.
    let address = |value: &str| {
        let host_port = value.trim().strip_prefix("http://").unwrap_or(value.trim());
        if host_port.contains(['/', '@', '?', '#', '\\']) || host_port.contains(char::is_whitespace)
        {
            return None;
        }
        let (_, port) = host_port.rsplit_once(':')?;
        if !port.parse::<u16>().is_ok_and(|p| p > 0) {
            return None;
        }
        let url = format!("http://{host_port}");
        url::Url::parse(&url)
            .is_ok_and(|u| u.has_host())
            .then_some(url)
    };
    if !raw.contains([';', '=']) {
        let url = address(raw)?;
        return Some(KEYS.map(|_| Some(url.clone())));
    }
    let mut urls = [None, None, None];
    for (scheme, value) in raw.split(';').filter_map(|s| s.split_once('=')) {
        if scheme.trim().eq_ignore_ascii_case("http") {
            urls[0] = address(value);
        } else if scheme.trim().eq_ignore_ascii_case("https") {
            urls[1] = address(value);
        }
    }
    urls.iter().any(Option::is_some).then_some(urls)
}

#[cfg(windows)]
fn system_proxy() -> Option<ProxyUrls> {
    let settings = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
        .ok()?;
    if settings.get_value::<u32, _>("ProxyEnable").ok()? != 1 {
        return None;
    }
    internet_server(&settings.get_value::<String, _>("ProxyServer").ok()?)
}

fn resolve(
    pairs: &[(&str, String)],
    fallback: impl FnOnce() -> Option<ProxyUrls>,
) -> Option<Proxy> {
    let get = |name: &str| {
        pairs
            .iter()
            .find(|(k, v)| k.eq_ignore_ascii_case(name) && !v.trim().is_empty())
            .map(|(_, v)| v.trim().to_owned())
    };
    let mut urls = KEYS.map(get);
    if urls.iter().all(Option::is_none) {
        urls = fallback()?;
    }
    let mut http_only = true;
    for url in urls.iter().flatten() {
        let parsed = url::Url::parse(url).ok()?;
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
        http_only &= parsed.scheme() == "http";
    }
    let bypass = pairs
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("NO_PROXY"))
        .map(|(_, v)| v.as_str())
        .collect::<Vec<_>>()
        .join(",");
    Some(Proxy {
        urls,
        bypass,
        node: get("NODE_USE_ENV_PROXY").or_else(|| http_only.then(|| "1".to_owned())),
    })
}

#[derive(Default, Serialize, Deserialize)]
struct Applied {
    created_env: bool,
    // Per managed field: fingerprint after writing, and original prefix length if present.
    entries: std::collections::BTreeMap<String, (String, Option<usize>)>,
}

fn fingerprint(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}

fn patch(doc: &mut Value, proxy: Option<&Proxy>) -> bool {
    let Some(server) = doc
        .pointer_mut("/mcpServers/cua_repl")
        .and_then(Value::as_object_mut)
    else {
        return false;
    };
    let mut env = match server.get("env") {
        None => serde_json::Map::new(),
        Some(Value::Object(map)) => map.clone(),
        _ => return false,
    };
    let mut created_env = !server.contains_key("env");
    if let Some(marker) = env.remove(OWNER) {
        let Some(applied) = marker
            .as_str()
            .and_then(|s| serde_json::from_str::<Applied>(s).ok())
        else {
            return false;
        };
        created_env = applied.created_env;
        // Never erase a setting that the user or a plugin update has subsequently changed.
        for (key, (hash, prefix)) in applied.entries {
            if !MANAGED_KEYS
                .iter()
                .any(|name| name.eq_ignore_ascii_case(&key))
            {
                continue;
            }
            let Some(value) = env.get(&key).and_then(Value::as_str) else {
                continue;
            };
            if fingerprint(value) != hash {
                continue;
            }
            if let Some(len) = prefix {
                if let Some(before) = value.get(..len) {
                    env.insert(key, Value::String(before.into()));
                }
            } else {
                env.remove(&key);
            }
        }
    }
    let enabled = server.get("enabled") != Some(&Value::Bool(false))
        && server.get("disabled") != Some(&Value::Bool(true));
    let conflict = env.iter().any(|(key, value)| {
        if let Some(idx) = KEYS.iter().position(|name| name.eq_ignore_ascii_case(key)) {
            return value != "" && proxy.and_then(|p| p.urls[idx].as_deref()) != value.as_str();
        }
        key.eq_ignore_ascii_case("NO_PROXY") && !value.is_string()
    });
    if let Some(proxy) = proxy.filter(|_| enabled && !conflict) {
        let mut applied = Applied {
            created_env,
            ..Default::default()
        };
        for (name, url) in KEYS.into_iter().zip(&proxy.urls) {
            let Some(url) = url else { continue };
            let key = env
                .keys()
                .find(|k| k.eq_ignore_ascii_case(name))
                .cloned()
                .unwrap_or_else(|| name.into());
            let previous = env.get(&key).and_then(Value::as_str);
            if previous != Some(url.as_str()) {
                applied
                    .entries
                    .insert(key.clone(), (fingerprint(url), previous.map(str::len)));
                env.insert(key, Value::String(url.clone()));
            }
        }
        let no_proxy_key = env
            .keys()
            .find(|k| k.eq_ignore_ascii_case("NO_PROXY"))
            .cloned()
            .unwrap_or_else(|| "NO_PROXY".into());
        let mut bypass = env
            .get(&no_proxy_key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let before_len = env.contains_key(&no_proxy_key).then_some(bypass.len());
        for host in proxy
            .bypass
            .split(',')
            .chain(["localhost", "127.0.0.1", "::1"])
            .map(str::trim)
        {
            if host.is_empty()
                || bypass
                    .split(',')
                    .any(|s| s.trim().eq_ignore_ascii_case(host))
            {
                continue;
            }
            if !bypass.is_empty() {
                bypass.push(',');
            }
            bypass.push_str(host);
        }
        if before_len != Some(bypass.len()) {
            applied
                .entries
                .insert(no_proxy_key.clone(), (fingerprint(&bypass), before_len));
            env.insert(no_proxy_key, Value::String(bypass));
        }
        if let Some(node) = &proxy.node {
            if !env
                .keys()
                .any(|k| k.eq_ignore_ascii_case("NODE_USE_ENV_PROXY"))
            {
                applied
                    .entries
                    .insert("NODE_USE_ENV_PROXY".into(), (fingerprint(node), None));
                env.insert("NODE_USE_ENV_PROXY".into(), Value::String(node.clone()));
            }
        }
        if !applied.entries.is_empty() {
            env.insert(
                OWNER.into(),
                Value::String(serde_json::to_string(&applied).unwrap()),
            );
        }
    }
    if created_env && env.is_empty() {
        return server.remove("env").is_some();
    }
    if server.get("env").and_then(Value::as_object) == Some(&env) {
        return false;
    }
    server.insert("env".into(), Value::Object(env));
    true
}

fn restore(path: &Path, proxy: Option<&Proxy>) -> io::Result<()> {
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
        log_info("[Codex CUA Proxy] Updated plugin proxy settings");
    }
    Ok(())
}

// Serialize only scans for the same profile. A new launch supersedes its previous watcher.
type Watches = HashMap<PathBuf, Arc<Mutex<u64>>>;
static WATCHES: LazyLock<Mutex<Watches>> = LazyLock::new(Default::default);

fn watch(home: &Path, proxy: Option<Proxy>, lifetime: Duration) {
    let root = home.join(CACHE);
    let key = fs::canonicalize(home).unwrap_or_else(|_| home.to_owned());
    let generation = {
        let mut active = WATCHES.lock().unwrap_or_else(|e| e.into_inner());
        active.retain(|_, v| Arc::strong_count(v) > 1);
        active.entry(key).or_default().clone()
    };
    let mut warned = false;
    let mut stamps = HashMap::new();
    let mut scan = move || {
        let Ok(versions) = fs::read_dir(&root) else {
            return;
        };
        for version in versions.flatten() {
            if !version.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let path = version.path().join(".mcp.json");
            let stamp = fs::metadata(&path)
                .ok()
                .and_then(|m| Some((m.modified().ok()?, m.len())));
            if stamp.is_some() && stamps.get(&path) == stamp.as_ref() {
                continue;
            }
            match restore(&path, proxy.as_ref()) {
                Ok(()) => {
                    if let Some(stamp) = stamp {
                        stamps.insert(path, stamp);
                    }
                }
                Err(e) if !warned && e.kind() != io::ErrorKind::NotFound => {
                    log_warn(&format!(
                        "[Codex CUA Proxy] Cannot update plugin ({:?})",
                        e.kind()
                    ));
                    warned = true;
                }
                _ => {}
            }
        }
    };
    let token = {
        let mut current = generation.lock().unwrap_or_else(|e| e.into_inner());
        *current += 1;
        scan();
        *current
    };
    if lifetime.is_zero() {
        return;
    }
    if thread::Builder::new()
        .name("codex-cua-proxy".into())
        .spawn(move || {
            let start = Instant::now();
            while start.elapsed() < lifetime {
                // The desktop rewrites the plugin immediately before spawning it.
                thread::sleep(Duration::from_millis(50));
                let current = generation.lock().unwrap_or_else(|e| e.into_inner());
                if *current != token {
                    break;
                }
                scan();
            }
        })
        .is_err()
    {
        log_warn("[Codex CUA Proxy] Cannot start watcher");
    }
}

#[cfg(windows)]
pub(crate) fn prepare(home: Option<&Path>, pairs: &[(&str, String)], inherit: bool) {
    let proxy = resolve(pairs, || if inherit { system_proxy() } else { None });
    if let Some(home) = home
        .map(Path::to_owned)
        .or_else(|| dirs::home_dir().map(|p| p.join(".codex")))
    {
        let lifetime = if proxy.is_some() {
            Duration::from_secs(45)
        } else {
            Duration::ZERO
        };
        watch(&home, proxy, lifetime);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const HTTP: &str = "http://127.0.0.1:10808";

    fn proxy(url: &str) -> Proxy {
        resolve(
            &[
                ("HTTP_PROXY", url.into()),
                ("HTTPS_PROXY", url.into()),
                ("ALL_PROXY", url.into()),
                ("NO_PROXY", "internal,localhost".into()),
            ],
            || panic!("unexpected fallback"),
        )
        .unwrap()
    }

    #[test]
    fn fills_missing_env_and_is_idempotent() {
        let mut doc = json!({"mcpServers":{"cua_repl":{"command":"node"},"other":{}}});
        assert!(patch(&mut doc, Some(&proxy(HTTP))));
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
        assert!(!patch(&mut doc, Some(&proxy(HTTP))));
        assert_eq!(original, doc);
    }

    #[test]
    fn preserves_bypass_and_other_fields() {
        let mut doc = json!({"mcpServers":{"cua_repl":{"env":{"HTTP_PROXY":HTTP,"NO_PROXY":"local,INTERNAL","CUSTOM":"yes"}}}});
        assert!(patch(&mut doc, Some(&proxy(HTTP))));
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
            assert!(!patch(&mut doc, Some(&proxy(HTTP))));
            assert_eq!(original, doc);
        }
    }

    #[test]
    fn node_opt_in_is_http_only() {
        for scheme in ["socks5", "socks5h", "https"] {
            let mut doc = json!({"mcpServers":{"cua_repl":{}}});
            let p = proxy(&format!("{scheme}://localhost:1080"));
            assert!(patch(&mut doc, Some(&p)));
            let env = &doc["mcpServers"]["cua_repl"]["env"];
            assert_eq!(env["HTTPS_PROXY"], p.urls[1].as_deref().unwrap());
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
        for raw in ["127.0.0.1:10808", HTTP] {
            assert_eq!(
                internet_server(raw).unwrap(),
                KEYS.map(|_| Some(HTTP.to_owned()))
            );
        }
        let split = internet_server("socks=x:10;https=x:11;http=127.0.0.1:10808").unwrap();
        assert_eq!(
            split,
            [Some(HTTP.to_owned()), Some("http://x:11".into()), None]
        );
        assert_eq!(
            resolve(&[], || internet_server("https=[::1]:10808"))
                .unwrap()
                .urls[1]
                .as_deref()
                .unwrap(),
            "http://[::1]:10808"
        );
        assert!(resolve(&[], || None).is_none());
    }

    #[test]
    fn changing_or_disabling_only_replaces_our_own_overrides() {
        let mut doc = json!({"mcpServers":{"cua_repl":{"env":{"no_proxy":"intranet","OTHER":"x","https_proxy":""}}}});
        let original = doc.clone();
        assert!(patch(&mut doc, Some(&proxy(HTTP))));
        let other = "http://127.0.0.1:9010";
        assert!(patch(&mut doc, Some(&proxy(other))));
        let env = &doc["mcpServers"]["cua_repl"]["env"];
        assert_eq!(env["https_proxy"], other);
        assert_eq!(env["HTTP_PROXY"], other);
        assert!(!env[OWNER].as_str().unwrap().contains(other));
        assert!(patch(&mut doc, None));
        assert_eq!(doc, original);
        assert!(!patch(&mut doc, None));

        assert!(patch(&mut doc, Some(&proxy(HTTP))));
        doc["mcpServers"]["cua_repl"]["env"]["https_proxy"] = json!("http://manual:9090");
        assert!(patch(&mut doc, Some(&proxy(other))));
        let env = &doc["mcpServers"]["cua_repl"]["env"];
        assert_eq!(env["https_proxy"], "http://manual:9090");
        assert!(env.get("HTTP_PROXY").is_none());
        assert!(env.get(OWNER).is_none());
    }

    #[test]
    fn managed_connect_and_socks_keep_their_protocols_and_node_setting() {
        let socks = "socks5h://127.0.0.1:10808";
        let mixed = resolve(
            &[
                ("HTTP_PROXY", socks.into()),
                ("HTTPS_PROXY", HTTP.into()),
                ("ALL_PROXY", socks.into()),
                ("NODE_USE_ENV_PROXY", "0".into()),
            ],
            || None,
        )
        .unwrap();
        let mut doc = json!({"mcpServers":{"cua_repl":{}}});
        let original = doc.clone();
        assert!(patch(&mut doc, Some(&mixed)));
        let env = &doc["mcpServers"]["cua_repl"]["env"];
        assert_eq!(env["NODE_USE_ENV_PROXY"], "0");
        assert_eq!(env["HTTP_PROXY"], socks);
        assert_eq!(env["HTTPS_PROXY"], HTTP);
        assert!(patch(&mut doc, None));
        assert_eq!(doc, original);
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
        for p in &paths {
            assert_eq!(
                serde_json::from_slice::<Value>(&fs::read(p).unwrap()).unwrap(),
                serde_json::from_slice::<Value>(original).unwrap()
            );
        }
        fs::write(&paths[0], original).unwrap();
        thread::sleep(Duration::from_millis(320));
        assert_eq!(fs::read(&paths[0]).unwrap(), original);
    }
}
