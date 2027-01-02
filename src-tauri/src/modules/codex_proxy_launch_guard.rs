//! Optional country gate for launches initiated inside Cockpit only.
use super::process::CodexLaunchProxy;
#[cfg(target_os = "macos")]
#[path = "codex_proxy_macos_system.rs"]
mod macos_system;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

const UNKNOWN: &str = "PROXY_COUNTRY_UNAVAILABLE";
const STORAGE: &str = "PROXY_COUNTRY_STORAGE";
const DAMAGED: &str = "PROXY_COUNTRY_POLICY_DAMAGED";
const MAX_POLICY_BYTES: usize = 1024 * 1024;
const ENDPOINT: &str = "https://chatgpt.com/cdn-cgi/trace";
static POLICY_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn system_proxy_for_probe() -> Result<Option<String>, String> {
    #[cfg(target_os = "macos")]
    return macos_system::proxy_for_url(ENDPOINT);
    #[cfg(not(target_os = "macos"))]
    Ok(super::codex_local_access::system_proxy_url_for_target(ENDPOINT))
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CountryPolicy {
    pub expected_country: Option<String>,
}

fn country_valid(value: &str) -> bool {
    value.len() == 2
        && value.bytes().all(|b| b.is_ascii_uppercase())
        && serde_json::from_str::<Vec<String>>(include_str!(
            "../../../src/data/codexCountryCodes.json"
        ))
        .is_ok_and(|codes| codes.iter().any(|code| code == value))
}
pub(crate) fn normalize_country_code(value: &str) -> Result<String, String> {
    let normalized = value.trim().to_ascii_uppercase();
    if !country_valid(&normalized) {
        return Err("PROXY_COUNTRY_INVALID".into());
    }
    Ok(normalized)
}
pub(crate) fn policy_key(account: &str) -> Result<String, String> {
    let account = account.trim();
    if account.is_empty() || account.len() > 256 || account.chars().any(char::is_control) {
        return Err(STORAGE.into());
    }
    Ok(
        super::codex_instance::parse_provider_gateway_bind_account_id(account)
            .unwrap_or_else(|| account.into()),
    )
}
fn policy_path() -> Result<PathBuf, String> {
    Ok(super::account::get_data_dir()
        .map_err(|_| STORAGE)?
        .join("codex-proxy-country.json"))
}
fn read_policies(path: &Path) -> Result<BTreeMap<String, String>, String> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Ok(m) if m.is_file() && !m.file_type().is_symlink() => {
            if m.len() > MAX_POLICY_BYTES as u64 {
                return Err(DAMAGED.into());
            }
        }
        _ => return Err(STORAGE.into()),
    }
    let raw = std::fs::read_to_string(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::InvalidData {
            DAMAGED
        } else {
            STORAGE
        }
    })?;
    super::secure_account_storage::deserialize_encrypted_snapshot(&raw).map_err(|_| DAMAGED.into())
}
pub fn policy(account: &str) -> Result<CountryPolicy, String> {
    let _lock = POLICY_LOCK.lock().map_err(|_| STORAGE)?;
    let key = policy_key(account)?;
    selected_policy(read_policies(&policy_path()?)?, &key)
}

fn selected_policy(
    mut policies: BTreeMap<String, String>,
    account: &str,
) -> Result<CountryPolicy, String> {
    let expected_country = policies.remove(account);
    if expected_country
        .as_deref()
        .is_some_and(|country| !country_valid(country))
    {
        return Err("PROXY_COUNTRY_INVALID".into());
    }
    Ok(CountryPolicy { expected_country })
}
pub fn save_policy(account: &str, expected: Option<String>) -> Result<CountryPolicy, String> {
    let expected = expected
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty());
    if expected.as_deref().is_some_and(|s| !country_valid(s)) {
        return Err("PROXY_COUNTRY_INVALID".into());
    }
    let _lock = POLICY_LOCK.lock().map_err(|_| STORAGE)?;
    let path = policy_path()?;
    let mut policies = read_policies(&path)?;
    let key = policy_key(account)?;
    if let Some(country) = &expected {
        if policies.len() >= 4096 && !policies.contains_key(&key) {
            return Err(STORAGE.into());
        }
        policies.insert(key, country.clone());
    } else {
        policies.remove(&key);
    }
    let raw =
        super::secure_account_storage::serialize_account_file("codex-proxy-country", &policies)
            .map_err(|_| STORAGE)?;
    if raw.len() > MAX_POLICY_BYTES {
        return Err(STORAGE.into());
    }
    super::atomic_write::write_secret_string_atomic(&path, &raw).map_err(|_| STORAGE)?;
    invalidate_report(account);
    Ok(CountryPolicy {
        expected_country: expected,
    })
}
pub fn reset_damaged_policies() -> Result<(), String> {
    let _lock = POLICY_LOCK.lock().map_err(|_| STORAGE)?;
    if backup_damaged_policies(&policy_path()?)? {
        super::logger::log_info(
            "[Codex Country Check] unreadable policy snapshot backed up and reset",
        );
        if let Ok(mut checks) = CHECKS.lock() {
            checks.clear();
        }
    }
    Ok(())
}

fn backup_damaged_policies(path: &Path) -> Result<bool, String> {
    match read_policies(path) {
        // Another dialog may already have recovered the store. Keep its work.
        Ok(_) => return Ok(false),
        Err(error) if error == DAMAGED => (),
        Err(error) => return Err(error),
    }
    let backup = path.with_file_name(format!(
        "codex-proxy-country.unreadable-{}.json",
        uuid::Uuid::new_v4()
    ));
    std::fs::rename(path, backup).map_err(|_| STORAGE)?;
    Ok(true)
}

pub(crate) fn parse_country(body: &[u8]) -> Result<String, String> {
    let text = std::str::from_utf8(body).map_err(|_| UNKNOWN)?;
    let mut found = text.lines().filter_map(|line| line.strip_prefix("loc="));
    let country = found.next().filter(|c| country_valid(c)).ok_or(UNKNOWN)?;
    if found.next().is_some() {
        return Err(UNKNOWN.into());
    }
    Ok(country.to_owned())
}
fn compare_country(expected: &str, actual: &str) -> Result<(), String> {
    if expected == actual {
        Ok(())
    } else {
        Err(format!("PROXY_COUNTRY_MISMATCH:{expected}:{actual}"))
    }
}
fn probe_client(proxy: Option<&str>, bypass: Option<&str>) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(12));
    if let Some(proxy) = proxy {
        let route = reqwest::Proxy::all(proxy)
            .map_err(|_| "PROXY_COUNTRY_ROUTE_UNKNOWN")?
            .no_proxy(bypass.and_then(reqwest::NoProxy::from_string));
        builder = builder.proxy(route);
    }
    builder.build().map_err(|_| UNKNOWN.into())
}
async fn query_country(client: &reqwest::Client, endpoint: &str) -> Result<String, String> {
    parse_country(&query_trace(client, endpoint).await?)
}

pub(crate) async fn query_trace(
    client: &reqwest::Client,
    endpoint: &str,
) -> Result<Vec<u8>, String> {
    let mut response = client.get(endpoint).send().await.map_err(|_| UNKNOWN)?;
    if !response.status().is_success() {
        return Err(UNKNOWN.into());
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| UNKNOWN)? {
        if body.len() + chunk.len() > 16384 {
            return Err(UNKNOWN.into());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}
pub(crate) async fn preflight_launch(
    app: Option<&tauri::AppHandle>,
    account: Option<&str>,
    home: &Path,
    switch_check: Option<&RecordedCheck>,
) -> Result<Option<RecordedCheck>, String> {
    run_check(app, account, home, "launch", None, switch_check).await
}
fn route_for_check(
    account: &str,
    home: &Path,
    proxy: &CodexLaunchProxy,
) -> Result<(Option<String>, Option<String>, &'static str), String> {
    Ok(match proxy {
        CodexLaunchProxy::Managed(port) => {
            proxy.dotenv_overrides()?;
            let bypass = super::codex_protocol::merge_local_no_proxy(
                &super::config::get_codex_proxy_direct_hosts().join(","),
            );
            (
                Some(format!("http://127.0.0.1:{port}")),
                Some(bypass),
                "account",
            )
        }
        CodexLaunchProxy::Direct => (None, None, "direct"),
        CodexLaunchProxy::Inherit | CodexLaunchProxy::ClientDefaults => {
            let mut env = super::process::proxy_environment_for_check(proxy);
            let local = super::codex_proxy_dotenv::preview_proxy_variables(home, account, proxy)?;
            env.extend(local.clone());
            let explicit_key = ["https_proxy", "all_proxy"]
                .into_iter()
                .find(|k| env.get(*k).is_some_and(|v| !v.trim().is_empty()));
            let explicit = explicit_key.and_then(|k| env.get(k)).cloned();
            let source = if explicit_key.is_some_and(|k| local.contains_key(k)) {
                "env"
            } else {
                "environment"
            };
            if explicit.is_some() {
                (explicit, env.get("no_proxy").cloned(), source)
            } else {
                let route = system_proxy_for_probe()?;
                let source = if route.is_some() { "system" } else { "network" };
                (route, env.get("no_proxy").cloned(), source)
            }
        }
    })
}
include!("codex_proxy_country_reports.rs");
pub async fn check_projected_launch(
    app: &tauri::AppHandle,
    account: Option<&str>,
    home: &Path,
    proxy: &CodexLaunchProxy,
) -> Result<(), String> {
    // Always probe the actual projected route, even after a successful switch.
    run_check(Some(app), account, home, "launch", Some(proxy), None).await?;
    verify_profile(home, account.unwrap_or("__client__"), proxy).await
}

async fn verify_profile(home: &Path, account: &str, proxy: &CodexLaunchProxy) -> Result<(), String> {
    let (home, account, proxy) = (home.to_path_buf(), account.to_owned(), proxy.clone());
    tokio::task::spawn_blocking(move || super::codex_proxy_dotenv::verify(&home, &account, &proxy))
        .await
        .map_err(|_| "PROXY_ENV_STORAGE")?
}
pub async fn verify_or_stop(
    home: &Path,
    account: &str,
    pid: u32,
    proxy: &CodexLaunchProxy,
) -> Result<(), String> {
    if let Err(error) = verify_profile(home, account, proxy).await {
        tokio::task::spawn_blocking(move || super::process::close_pid(pid, 5))
            .await
            .map_err(|_| "PROXY_LAUNCH_STOP_FAILED")?
            .map_err(|_| "PROXY_LAUNCH_STOP_FAILED")?;
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
#[path = "codex_proxy_country_recovery_tests.rs"]
mod recovery_tests;
