//! Account-specific proxy assignments, staged outside CODEX_HOME until launch.
use super::{atomic_write, codex_proxy_dotenv, codex_proxy_launch_guard, secure_account_storage};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path, sync::Mutex};
const STORAGE: &str = "PROXY_ENV_STORAGE";
const INVALID: &str = "PROXY_ENV_INVALID";
const MAX_STORE_BYTES: usize = 4 * 1024 * 1024;
static WRITES: Mutex<()> = Mutex::new(());
pub const NAMES: [&str; 4] = ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "NO_PROXY"];

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvView {
    pub document: String,
    pub source: String,
    pub revision: String,
    pub recognition_failed: bool,
}
#[derive(Default, Serialize, Deserialize)]
struct Store {
    accounts: BTreeMap<String, String>,
}
fn path() -> Result<std::path::PathBuf, String> {
    Ok(super::account::get_data_dir()
        .map_err(|_| STORAGE)?
        .join("codex-proxy-env.json"))
}
fn read() -> Result<Store, String> {
    let path = path()?;
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Store::default()),
        Ok(m) if m.is_file() && !m.file_type().is_symlink() && m.len() <= MAX_STORE_BYTES as u64 => (),
        _ => return Err(STORAGE.into()),
    }
    let raw = std::fs::read_to_string(path).map_err(|_| STORAGE)?;
    let store: Store =
        secure_account_storage::deserialize_encrypted_snapshot(&raw).map_err(|_| STORAGE)?;
    if store.accounts.values().any(|s| s.len() > 16384) {
        return Err(STORAGE.into());
    }
    Ok(store)
}
pub(crate) fn saved_document(account: &str) -> Result<Option<String>, String> {
    let _lock = WRITES.lock().map_err(|_| STORAGE)?;
    Ok(read()?
        .accounts
        .get(&codex_proxy_launch_guard::policy_key(account)?)
        .cloned())
}
fn revision(value: &Option<String>) -> String {
    format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(value).unwrap_or_default())
    )
}
pub(crate) fn format_variables(variables: &BTreeMap<String, String>) -> String {
    NAMES
        .iter()
        .filter_map(|name| {
            variables
                .get(&name.to_ascii_lowercase())
                .map(|value| format!("{name}='{value}'\n"))
        })
        .collect()
}
pub(crate) fn normalize_document(document: &str) -> Result<String, String> {
    if document.len() > 16384 {
        return Err(INVALID.into());
    }
    let mut seen = std::collections::BTreeSet::new();
    for line in document.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let name = line
            .strip_prefix("export ")
            .unwrap_or(line)
            .split_once('=')
            .ok_or(INVALID)?
            .0
            .trim()
            .to_ascii_uppercase();
        if !NAMES.contains(&name.as_str()) || !seen.insert(name) {
            return Err(INVALID.into());
        }
    }
    let variables = codex_proxy_dotenv::parse_proxy_variables(document).map_err(|_| INVALID)?;
    for (name, value) in &variables {
        if value.len() > 4096 || value.contains(['\'', '"']) {
            return Err(INVALID.into());
        }
        if name == "no_proxy" || value.is_empty() {
            continue;
        }
        let url = url::Url::parse(value).map_err(|_| INVALID)?;
        if !matches!(url.scheme(), "http" | "https" | "socks5" | "socks5h")
            || url.host_str().is_none()
            || !matches!(url.path(), "" | "/")
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(INVALID.into());
        }
    }
    Ok(format_variables(&variables))
}
pub(crate) fn save(account: &str, document: &str, previous_revision: &str) -> Result<(), String> {
    let document = normalize_document(document)?;
    {
        let _lock = WRITES.lock().map_err(|_| STORAGE)?;
        let mut store = read()?;
        let key = codex_proxy_launch_guard::policy_key(account)?;
        if revision(&store.accounts.get(&key).cloned()) != previous_revision {
            return Err("PROXY_ENV_CHANGED".into());
        }
        store.accounts.insert(key, document);
        let raw = secure_account_storage::serialize_account_file("codex-proxy-env", &store)
            .map_err(|_| STORAGE)?;
        if raw.len() > MAX_STORE_BYTES {
            return Err(STORAGE.into());
        }
        atomic_write::write_secret_string_atomic(&path()?, &raw).map_err(|_| STORAGE)?;
    }
    codex_proxy_launch_guard::invalidate_report(account);
    super::t3code_provider_bindings::schedule_codex_proxy_sync();
    Ok(())
}
pub(crate) fn view(account: &str, home: &Path) -> Result<EnvView, String> {
    let saved = saved_document(account)?;
    let rev = revision(&saved);
    if let Some(document) = saved {
        let document = normalize_document(&document).map_err(|_| STORAGE)?;
        return Ok(EnvView {
            document,
            source: "saved".into(),
            revision: rev,
            recognition_failed: false,
        });
    }
    let original = match codex_proxy_dotenv::preview_proxy_variables(
        home,
        account,
        &super::process::CodexLaunchProxy::ClientDefaults,
    ) {
        Ok(original) => original,
        Err(_) => {
            return Ok(EnvView {
                document: String::new(),
                source: "unknown".into(),
                revision: rev,
                recognition_failed: true,
            })
        }
    };
    if !original.is_empty() {
        return Ok(EnvView {
            document: format_variables(&original),
            source: "env".into(),
            revision: rev,
            recognition_failed: false,
        });
    }
    let environment = super::process::proxy_environment_for_check(
        &super::process::CodexLaunchProxy::ClientDefaults,
    );
    let (document, source, recognition_failed) = if environment.values().any(|v| !v.is_empty()) {
        (format_variables(&environment), "environment", false)
    } else {
        match codex_proxy_launch_guard::system_proxy_for_probe() {
            Ok(Some(url)) => (
                format!("HTTP_PROXY='{url}'\nHTTPS_PROXY='{url}'\n"),
                "system",
                false,
            ),
            Ok(None) => (String::new(), "none", false),
            Err(_) => (String::new(), "unknown", true),
        }
    };
    Ok(EnvView {
        document,
        source: source.into(),
        revision: rev,
        recognition_failed,
    })
}
