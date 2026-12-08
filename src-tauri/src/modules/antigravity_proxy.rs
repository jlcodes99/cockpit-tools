//! Antigravity client exits. The encrypted store owns credentials; commands expose metadata only.
//! Runtime projections are token-free and are never written into the Codex account store.
use super::{
    account, atomic_write, codex_proxy_catalog as catalog, codex_proxy_catalog_binding as binding,
    secure_account_storage,
};
use crate::models::{
    account::Account,
    codex::{CodexAccount, CodexTokens},
};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs::OpenOptions,
    path::PathBuf,
    sync::{Arc, LazyLock, Mutex},
    time::Duration,
};

const PREFIX: &str = "__antigravity_proxy__:";
const FILE: &str = "antigravity-proxy-routes.json";
const STORAGE: &str = "ANTIGRAVITY_PROXY_STORAGE";
const STALE: &str = "ANTIGRAVITY_PROXY_STALE";
const MAX_BYTES: u64 = 8 * 1024 * 1024;
static WRITES: Mutex<()> = Mutex::new(());
static LOCKS: LazyLock<Mutex<BTreeMap<String, Arc<tokio::sync::Mutex<()>>>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));
static IO: LazyLock<Arc<tokio::sync::Semaphore>> =
    LazyLock::new(|| Arc::new(tokio::sync::Semaphore::new(4)));

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Setting {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    snapshot: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reference: Option<super::codex_unified_proxy::Reference>,
    /// Direct upstream URL including optional userinfo. Stored encrypted, never returned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    direct: Option<String>,
    /// Explicit "no proxy" tombstone. Distinct from an empty setting, which follows the global proxy.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    disabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(default)]
    revision: u64,
}
#[derive(Serialize, Deserialize)]
struct Store {
    #[serde(default = "store_version")]
    version: u32,
    targets: BTreeMap<String, Setting>,
}
fn store_version() -> u32 {
    2
}
impl Default for Store {
    fn default() -> Self {
        Self {
            version: store_version(),
            targets: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub account_id: String,
    pub binding: Option<Value>,
    pub error: Option<String>,
    pub legacy_bound: bool,
    /// Redacted summary of a pre-store URL so the dialog can prefill host/port for migration.
    pub legacy: Option<Value>,
    pub disabled: bool,
    pub direct: bool,
}

/// Resolved launch exit. `Entry` is the credential-free loopback listener; `Legacy` keeps the
/// pre-existing env-only URL path for accounts saved by older versions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchProxy {
    Follow,
    Direct,
    Entry(u16),
    Legacy(String),
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dependency {
    pub target_id: String,
    pub name: String,
}

fn normalize_id(raw: &str) -> Result<String, String> {
    let id = raw.trim();
    if id.is_empty()
        || id.len() > 256
        || id.contains(['/', '\\', ':'])
        || matches!(id, "." | "..")
        || id.chars().any(char::is_control)
    {
        return Err("PROXY_ACCOUNT_UNSUPPORTED".into());
    }
    Ok(id.to_owned())
}
pub fn route_target(id: &str) -> Option<&str> {
    id.strip_prefix(PREFIX)
}
pub fn route_id(id: &str) -> String {
    format!("{PREFIX}{id}")
}
pub(crate) fn route_lock(id: &str) -> Arc<tokio::sync::Mutex<()>> {
    LOCKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(id.to_owned())
        .or_default()
        .clone()
}
fn path() -> Result<PathBuf, String> {
    Ok(account::get_data_dir().map_err(|_| STORAGE)?.join(FILE))
}
fn read() -> Result<Store, String> {
    let path = path()?;
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Store::default()),
        Ok(meta) if meta.is_file() && meta.len() <= MAX_BYTES => (),
        _ => return Err(STORAGE.into()),
    }
    let key = path
        .parent()
        .ok_or(STORAGE)?
        .join("secure-account-storage.key");
    let store: Store =
        secure_account_storage::read_account_file_readonly(&path, &key).map_err(|_| STORAGE)?;
    if !matches!(store.version, 1 | 2) || store.targets.len() > 1024 {
        return Err(STORAGE.into());
    }
    for (id, setting) in &store.targets {
        normalize_id(id).map_err(|_| STORAGE)?;
        if setting.snapshot.is_some() && setting.direct.is_some() {
            return Err(STORAGE.into());
        }
        if setting.disabled && (setting.snapshot.is_some() || setting.direct.is_some()) {
            return Err(STORAGE.into());
        }
        // Only resource bindings can become stale; a lone error is not a valid record.
        if setting.error.is_some() && setting.snapshot.is_none() {
            return Err(STORAGE.into());
        }
        match (&setting.snapshot, &setting.reference) {
            (Some(raw), Some(reference)) => {
                let decoded = binding::decode(raw).map_err(|_| STORAGE)?;
                if decoded.source_id != reference.source_id || decoded.item_id != reference.item_id
                {
                    return Err(STORAGE.into());
                }
            }
            (None, None) => (),
            _ => return Err(STORAGE.into()),
        }
        if let Some(raw) = &setting.direct {
            validate_stored_direct(raw).map_err(|_| STORAGE)?;
        }
    }
    Ok(store)
}
fn mutate<T>(change: impl FnOnce(&mut Store) -> Result<T, String>) -> Result<T, String> {
    let _write = WRITES.lock().map_err(|_| STORAGE)?;
    let path = path()?;
    let parent = path.parent().ok_or(STORAGE)?;
    std::fs::create_dir_all(parent).map_err(|_| STORAGE)?;
    let lock_path = parent.join("antigravity-proxy-routes.lock");
    if lock_path.is_symlink() {
        return Err(STORAGE.into());
    }
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)
        .map_err(|_| STORAGE)?;
    lock.try_lock_exclusive().map_err(|_| "CATALOG_BUSY")?;
    let mut store = read()?;
    store.version = store_version();
    let result = change(&mut store)?;
    if store.targets.len() > 1024 {
        return Err(STORAGE.into());
    }
    let encrypted =
        secure_account_storage::serialize_account_file("antigravity-proxy-routes", &store)
            .map_err(|_| STORAGE)?;
    if encrypted.len() as u64 > MAX_BYTES {
        return Err(STORAGE.into());
    }
    atomic_write::write_secret_string_atomic(&path, &encrypted).map_err(|_| STORAGE)?;
    Ok(result)
}
async fn io<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let permit = tokio::time::timeout(Duration::from_secs(3), IO.clone().acquire_owned())
        .await
        .map_err(|_| "PROXY_RUNTIME_READ_TIMEOUT")?
        .map_err(|_| STORAGE)?;
    tokio::time::timeout(
        Duration::from_secs(10),
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            work()
        }),
    )
    .await
    .map_err(|_| "PROXY_RUNTIME_READ_TIMEOUT")?
    .map_err(|_| STORAGE.to_string())?
}
fn read_index() -> Result<crate::models::account::AccountIndex, String> {
    use super::antigravity_account_index_store::{AccountIndexStore, IndexRead};
    let store = AccountIndexStore::new(account::get_data_dir().map_err(|_| STORAGE)?);
    match store.load().map_err(|_| STORAGE)? {
        IndexRead::Active(index) | IndexRead::Legacy(index) => Ok(index),
        IndexRead::Missing => Ok(crate::models::account::AccountIndex::default()),
        IndexRead::InvalidLegacy(_) => Err(STORAGE.into()),
    }
}
fn checked_account(id: &str) -> Result<Account, String> {
    normalize_id(id)?;
    // Read-only membership lookup: never acquire the index write lock while holding
    // the proxy store lock (account deletion acquires those locks in the opposite order).
    // An orphan detail file is not proof of ownership after deletion.
    if !read_index()?.accounts.iter().any(|a| a.id == id) {
        return Err("PROXY_ACCOUNT_UNSUPPORTED".into());
    }
    account::load_account(id).map_err(|_| "PROXY_ACCOUNT_UNSUPPORTED".into())
}
async fn stored(id: &str) -> Result<(Account, Option<Setting>), String> {
    let id = normalize_id(id)?;
    io(move || Ok((checked_account(&id)?, read()?.targets.remove(&id)))).await
}
async fn check_reference(setting: &Setting) -> Result<(), String> {
    if setting.error.is_some() {
        return Err(STALE.into());
    }
    if let Some(reference) = &setting.reference {
        if !catalog::reference_exists(&reference.source_id, &reference.item_id).await? {
            return Err(STALE.into());
        }
    }
    Ok(())
}
fn view(
    id: String,
    legacy_url: Option<&str>,
    setting: Option<&Setting>,
    error: Option<String>,
) -> View {
    let binding = match setting {
        Some(Setting {
            snapshot: Some(snapshot),
            ..
        }) => binding::summary(snapshot),
        Some(Setting {
            direct: Some(url), ..
        }) => direct_summary(url),
        _ => None,
    };
    let legacy = setting
        .is_none()
        .then(|| legacy_url.and_then(direct_summary))
        .flatten();
    View {
        account_id: id,
        direct: matches!(
            setting,
            Some(Setting {
                direct: Some(_),
                ..
            })
        ),
        binding,
        error,
        legacy_bound: setting.is_none() && legacy_url.is_some(),
        legacy,
        disabled: setting.is_some_and(|setting| setting.disabled),
    }
}

const DIRECT_INVALID: &str = "ANTIGRAVITY_PROXY_DIRECT_INVALID";
const DIRECT_AUTH_INVALID: &str = "ANTIGRAVITY_PROXY_DIRECT_AUTH_INVALID";
const ENTRY_UNAVAILABLE: &str = "ANTIGRAVITY_PROXY_ENTRY_UNAVAILABLE";

/// True when the user typed a port. `url` drops ports equal to the scheme default (`:80`,
/// `:443`), so the parsed URL alone cannot distinguish `http://h:80` from `http://h`.
fn explicit_port(input: &str) -> bool {
    let Some((_, rest)) = input.trim().split_once("://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host_port = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let port = if host_port.starts_with('[') {
        host_port.split_once("]:").map(|(_, port)| port)
    } else {
        host_port.rsplit_once(':').map(|(_, port)| port)
    };
    port.is_some_and(|port| {
        !port.is_empty()
            && port.bytes().all(|byte| byte.is_ascii_digit())
            && port.parse::<u16>().is_ok_and(|port| port > 0)
    })
}

fn check_direct_auth(url: &url::Url) -> Result<(), String> {
    if url.username().is_empty() && url.password().is_some() {
        return Err(DIRECT_AUTH_INVALID.into());
    }
    Ok(())
}

/// Account-level direct exits require an explicit port and a username whenever a password exists.
/// The generic Codex normalizer intentionally allows implied ports for API bindings; a client
/// egress must not silently become port 80.
pub(crate) fn normalize_direct_exit(input: &str) -> Result<String, String> {
    let normalized =
        super::codex_account_proxy::normalize_direct_proxy(input).map_err(|_| DIRECT_INVALID)?;
    if !explicit_port(input) {
        return Err(DIRECT_INVALID.into());
    }
    check_direct_auth(&url::Url::parse(&normalized).map_err(|_| DIRECT_INVALID)?)?;
    Ok(normalized)
}

/// Stored values are already normalized, so a default port may have been elided.
fn validate_stored_direct(raw: &str) -> Result<(), String> {
    let normalized =
        super::codex_account_proxy::normalize_direct_proxy(raw).map_err(|_| DIRECT_INVALID)?;
    check_direct_auth(&url::Url::parse(&normalized).map_err(|_| DIRECT_INVALID)?)
}

/// `keep_password` reuses the saved credential for fields the user left blank: no username
/// reuses both, a username without password reuses only the password.
/// Only merges when the destination host still matches the saved host so credentials never leak across servers.
fn merge_saved_credentials(normalized: &str, saved: Option<&str>) -> Result<String, String> {
    let Some(saved) = saved.and_then(|raw| url::Url::parse(raw).ok()) else {
        return Ok(normalized.to_owned());
    };
    if saved.username().is_empty() {
        return Ok(normalized.to_owned());
    }
    let mut url = url::Url::parse(normalized).map_err(|_| DIRECT_INVALID)?;
    if !saved
        .host_str()
        .zip(url.host_str())
        .is_some_and(|(left, right)| left.eq_ignore_ascii_case(right))
    {
        return Ok(normalized.to_owned());
    }
    // Both values stay percent-encoded: `set_username`/`set_password` never re-encode `%`.
    if url.username().is_empty() {
        url.set_username(saved.username())
            .map_err(|_| DIRECT_INVALID)?;
        url.set_password(saved.password())
            .map_err(|_| DIRECT_INVALID)?;
    } else if url.password().is_none_or(str::is_empty) {
        url.set_password(saved.password())
            .map_err(|_| DIRECT_INVALID)?;
    }
    let merged = url.to_string();
    validate_stored_direct(&merged)?;
    Ok(merged)
}

/// Public metadata only: scheme, host, port and whether credentials exist.
fn direct_summary(raw: &str) -> Option<Value> {
    let url = url::Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https" | "socks5" | "socks5h") {
        return None;
    }
    Some(serde_json::json!({
        "protocol": url.scheme().to_uppercase(),
        "server": url.host_str()?,
        "port": url.port_or_known_default()?,
        "hasAuth": !url.username().is_empty(),
    }))
}
pub async fn get(account_id: String) -> Result<View, String> {
    let id = normalize_id(&account_id)?;
    let (account, setting) = stored(&id).await?;
    let error = match &setting {
        Some(s) => check_reference(s).await.err(),
        None => None,
    };
    let legacy = account
        .egress_proxy_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    Ok(view(id, legacy, setting.as_ref(), error))
}
pub async fn list() -> Result<Vec<View>, String> {
    let ids = io(|| {
        Ok(read_index()?
            .accounts
            .into_iter()
            .map(|a| a.id)
            .collect::<Vec<_>>())
    })
    .await?;
    let mut views = Vec::with_capacity(ids.len());
    for id in ids {
        views.push(get(id).await?);
    }
    Ok(views)
}

/// Serializes the user-visible binding plus its T3 projection, separately from
/// the shorter runtime route lock used inside bind/clear.
pub(crate) async fn t3_configuration_guard(id: &str)
    -> Result<tokio::sync::OwnedMutexGuard<()>, String> {
    let id = normalize_id(id)?;
    tokio::time::timeout(Duration::from_secs(10),
        route_lock(&format!("__antigravity_t3_sync__:{id}")).lock_owned())
        .await.map_err(|_| "CATALOG_BUSY".into())
}

pub(crate) struct T3BindingCheckpoint(Option<Setting>, Option<String>);

pub(crate) async fn t3_binding_checkpoint(id: &str) -> Result<T3BindingCheckpoint, String> {
    let (account, setting) = stored(id).await?;
    Ok(T3BindingCheckpoint(setting, account.egress_proxy_url))
}

/// Failed first-time T3 projection must not leave a newly-selected account proxy
/// committed while that provider still has its old, unproxied environment.
pub(crate) async fn restore_t3_binding(
    id: &str, checkpoint: T3BindingCheckpoint,
) -> Result<(), String> {
    let _switch = account::try_begin_antigravity_switch(&account::ANTIGRAVITY_SWITCH_GATE)?;
    let id = normalize_id(id)?;
    let T3BindingCheckpoint(previous, legacy_url) = checkpoint;
    if let Some(setting) = &previous { check_reference(setting).await?; }
    let runtime_id = route_id(&id);
    let snapshot = previous.as_ref()
        .and_then(|setting| setting.direct.clone().or_else(|| setting.snapshot.clone()));
    let candidate = super::codex_proxy_runtime::prepare_client_binding(
        &runtime_id, snapshot.as_deref(),
    ).await?;
    let guard = tokio::time::timeout(Duration::from_secs(10), route_lock(&runtime_id).lock_owned())
        .await.map_err(|_| "CATALOG_BUSY")?;
    let write_id = id.clone();
    let guard = io(move || {
        mutate(|store| {
            checked_account(&write_id)?;
            if let Some(mut setting) = previous {
                setting.revision = store.targets.get(&write_id)
                    .map_or(1, |saved| saved.revision.wrapping_add(1));
                store.targets.insert(write_id, setting);
            } else { store.targets.remove(&write_id); }
            Ok(())
        })?;
        Ok(guard)
    }).await?;
    super::codex_proxy_runtime::publish_client_binding(
        &runtime_id, snapshot.as_deref(), candidate,
    ).await?;
    drop(guard);
    if legacy_url.is_some() {
        io(move || {
            account::update_account_fields(&id, |account| {
                account.egress_proxy_url = legacy_url;
                Ok(())
            }).map(|_| ())
        }).await?;
    }
    Ok(())
}

pub async fn bind(
    account_id: String,
    source_id: String,
    item_id: String,
    selections: BTreeMap<String, String>,
    group_id: Option<String>,
) -> Result<View, String> {
    // Serialize a new binding with the cross-account no-restart safety check:
    // it must not become configured between that check and credential injection.
    let _switch = account::try_begin_antigravity_switch(&account::ANTIGRAVITY_SWITCH_GATE)?;
    let id = normalize_id(&account_id)?;
    stored(&id).await?;
    let _source = catalog::SourceGuard::new(source_id.clone())?;
    let snapshot = catalog::snapshot_with_group(
        source_id.clone(),
        item_id,
        selections.clone(),
        group_id.clone(),
    )
    .await?;
    let decoded = binding::decode(&snapshot)?;
    let reference = super::codex_unified_proxy::Reference {
        source_id,
        source_name: decoded.source_name,
        item_id: decoded.item_id,
        group_id,
        name: decoded.name,
        selections,
    };
    let runtime_id = route_id(&id);
    let candidate =
        super::codex_proxy_runtime::prepare_client_binding(&runtime_id, Some(&snapshot)).await?;
    let guard = tokio::time::timeout(
        Duration::from_secs(10),
        route_lock(&runtime_id).lock_owned(),
    )
    .await
    .map_err(|_| "CATALOG_BUSY")?;
    // Install before the durable write: listener failures leave the previous binding intact.
    super::codex_proxy_desktop_router::ensure_account_entry(&runtime_id)
        .await
        .map_err(|_| ENTRY_UNAVAILABLE)?;
    let setting = Setting {
        snapshot: Some(snapshot.clone()),
        reference: Some(reference),
        direct: None,
        disabled: false,
        error: None,
        revision: 0,
    };
    let write_id = id.clone();
    let returned = setting.clone();
    let guard = io(move || {
        mutate(|store| {
            checked_account(&write_id)?;
            let mut setting = setting;
            setting.revision = store
                .targets
                .get(&write_id)
                .map_or(1, |s| s.revision.wrapping_add(1));
            store.targets.insert(write_id, setting);
            Ok(())
        })?;
        Ok(guard)
    })
    .await?;
    super::codex_proxy_runtime::publish_client_binding(&runtime_id, Some(&snapshot), candidate)
        .await?;
    drop(guard);
    clear_legacy_url(&id).await;
    Ok(view(id, None, Some(&returned), None))
}
/// Bind a direct upstream (HTTP/HTTPS/SOCKS5/SOCKS5H, optional username and password).
/// No engine is required: the stable loopback entry terminates upstream authentication.
/// `keep_password` reuses the saved direct credential (or the legacy URL's) for blank fields.
pub async fn bind_direct(
    account_id: String,
    url: String,
    keep_password: bool,
) -> Result<View, String> {
    let _switch = account::try_begin_antigravity_switch(&account::ANTIGRAVITY_SWITCH_GATE)?;
    let id = normalize_id(&account_id)?;
    let (account, current) = stored(&id).await?;
    let mut normalized = normalize_direct_exit(&url)?;
    if keep_password {
        let saved = match &current {
            Some(setting) => setting.direct.clone(),
            None => account.egress_proxy_url.clone(),
        };
        normalized = merge_saved_credentials(&normalized, saved.as_deref())?;
    }
    let runtime_id = route_id(&id);
    let candidate =
        super::codex_proxy_runtime::prepare_client_binding(&runtime_id, Some(&normalized)).await?;
    let guard = tokio::time::timeout(
        Duration::from_secs(10),
        route_lock(&runtime_id).lock_owned(),
    )
    .await
    .map_err(|_| "CATALOG_BUSY")?;
    super::codex_proxy_desktop_router::ensure_account_entry(&runtime_id)
        .await
        .map_err(|_| ENTRY_UNAVAILABLE)?;
    let setting = Setting {
        direct: Some(normalized.clone()),
        disabled: false,
        revision: 0,
        ..Default::default()
    };
    let write_id = id.clone();
    let returned = setting.clone();
    let guard = io(move || {
        mutate(|store| {
            checked_account(&write_id)?;
            let mut setting = setting;
            setting.revision = store
                .targets
                .get(&write_id)
                .map_or(1, |s| s.revision.wrapping_add(1));
            store.targets.insert(write_id, setting);
            Ok(())
        })?;
        Ok(guard)
    })
    .await?;
    super::codex_proxy_runtime::publish_client_binding(&runtime_id, Some(&normalized), candidate)
        .await?;
    drop(guard);
    clear_legacy_url(&id).await;
    Ok(view(id, None, Some(&returned), None))
}

/// `disabled=false` restores "follow the global proxy"; `disabled=true` forces a direct launch.
/// Both write a tombstone so stale credential refreshes cannot resurrect a legacy URL.
pub async fn set_mode(account_id: String, disabled: bool) -> Result<View, String> {
    // Forcing direct makes the account "managed" for the no-restart check, exactly like a new
    // binding, so it must not race that check. Following the global proxy only ever relaxes it.
    let _switch = if disabled {
        Some(account::try_begin_antigravity_switch(
            &account::ANTIGRAVITY_SWITCH_GATE,
        )?)
    } else {
        None
    };
    let id = normalize_id(&account_id)?;
    stored(&id).await?;
    let runtime_id = route_id(&id);
    let candidate = super::codex_proxy_runtime::prepare_client_binding(&runtime_id, None).await?;
    let guard = tokio::time::timeout(
        Duration::from_secs(10),
        route_lock(&runtime_id).lock_owned(),
    )
    .await
    .map_err(|_| "CATALOG_BUSY")?;
    let write_id = id.clone();
    let guard = io(move || {
        mutate(|store| {
            checked_account(&write_id)?;
            let revision = store
                .targets
                .get(&write_id)
                .map_or(1, |s| s.revision.wrapping_add(1));
            store.targets.insert(
                write_id,
                Setting {
                    disabled,
                    revision,
                    ..Default::default()
                },
            );
            Ok(())
        })?;
        Ok(guard)
    })
    .await?;
    super::codex_proxy_runtime::publish_client_binding(&runtime_id, None, candidate).await?;
    drop(guard);
    clear_legacy_url(&id).await;
    Ok(view(
        id,
        None,
        Some(&Setting {
            disabled,
            ..Default::default()
        }),
        None,
    ))
}
pub async fn clear(account_id: String) -> Result<View, String> {
    set_mode(account_id, false).await
}

/// After the encrypted store owns the exit, drop the plaintext-field copy from the account file.
/// Best effort: the store record already shadows the legacy URL, so a failure is harmless.
async fn clear_legacy_url(id: &str) {
    let id = id.to_owned();
    let result =
        io(move || account::clear_legacy_egress_proxy_url(&id).map_err(|_| STORAGE.into())).await;
    if result.is_err() {
        super::logger::log_warn("[AntigravityProxy] 旧版出口字段清理失败（已被加密存储覆盖）");
    }
}

fn projection(id: &str, raw: Option<String>, disabled: bool) -> CodexAccount {
    let mut account = CodexAccount::new(
        route_id(id),
        "antigravity-proxy@local.invalid".into(),
        CodexTokens {
            access_token: String::new(),
            refresh_token: None,
            id_token: String::new(),
        },
    );
    // Follow must leave the unified Cockpit proxy available as the next fallback;
    // only an explicit direct mode fences that fallback.
    account.egress_proxy_disabled = disabled;
    account.egress_proxy_url = raw;
    account
}
pub(crate) async fn load_route(id: &str) -> Result<CodexAccount, String> {
    let (account, setting) = stored(id).await?;
    let Some(setting) = setting else {
        let legacy = account
            .egress_proxy_url
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        return Ok(projection(id, legacy, false));
    };
    check_reference(&setting).await?;
    if setting.disabled {
        return Ok(projection(id, None, true));
    }
    Ok(projection(
        id,
        setting.direct.clone().or(setting.snapshot),
        false,
    ))
}
pub(crate) async fn is_forced_direct(account_id: &str) -> Result<bool, String> {
    Ok(stored(account_id).await?.1.is_some_and(|setting| setting.disabled))
}

pub async fn has_managed_binding(account_id: &str) -> Result<bool, String> {
    let (_, setting) = stored(account_id).await?;
    // Forced direct differs from following the global proxy, so switching needs a restart too.
    Ok(setting.is_some_and(|setting| {
        setting.snapshot.is_some()
            || setting.direct.is_some()
            || setting.error.is_some()
            || setting.disabled
    }))
}

/// Resolve the Cockpit-wide unified exit for an account that follows the default policy.
/// The runtime returns either a credential-free loopback entry or an explicitly direct URL.
async fn unified_proxy_url(account_id: &str) -> Result<Option<String>, String> {
    super::codex_proxy_runtime::ensure(&route_id(account_id))
        .await
        .map_err(|err| {
            if err == "PROXY_ENTRY_PORT_UNAVAILABLE" {
                ENTRY_UNAVAILABLE.to_string()
            } else {
                err
            }
        })
}

/// Resolve how a new client process should leave the host. Errors are returned instead of
/// falling back to a direct connection, so a broken binding never silently changes the exit.
pub async fn launch_proxy(account_id: &str) -> Result<LaunchProxy, String> {
    let (account, setting) = stored(account_id).await?;
    let Some(setting) = setting else {
        let legacy = account
            .egress_proxy_url
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(super::codex_account_proxy::normalize_direct_proxy)
            .transpose()?;
        return Ok(match legacy {
            Some(url) => LaunchProxy::Legacy(url),
            None => match unified_proxy_url(&account.id).await? {
                Some(url) => LaunchProxy::Legacy(url),
                None => LaunchProxy::Follow,
            },
        });
    };
    check_reference(&setting).await?;
    if setting.disabled {
        return Ok(LaunchProxy::Direct);
    }
    if setting.snapshot.is_none() && setting.direct.is_none() {
        return Ok(match unified_proxy_url(&account.id).await? {
            Some(url) => LaunchProxy::Legacy(url),
            None => LaunchProxy::Follow,
        });
    }
    let id = route_id(&account.id);
    super::codex_proxy_runtime::desktop_target(&id)
        .await?
        .ok_or(STALE)?;
    let port = super::codex_proxy_desktop_router::ensure(&id)
        .await
        .map_err(|err| {
            if err == "PROXY_ENTRY_PORT_UNAVAILABLE" {
                ENTRY_UNAVAILABLE.to_string()
            } else {
                err
            }
        })?
        .ok_or(STALE)?;
    // HTTP CONNECT is supported by both the Go CLI and the desktop's proxy environment.
    Ok(LaunchProxy::Entry(port))
}

/// How host-side requests leave for one account, after the binding has been validated.
#[derive(Debug, PartialEq, Eq)]
enum HostRoute {
    /// No record or a follow setting: try the Cockpit-wide unified exit, then caller defaults.
    Default,
    /// Forced direct: ignore every inherited proxy.
    NoProxy,
    /// Resource or direct exit: use the account's stable loopback entry.
    Entry,
}
fn host_route(setting: Option<&Setting>) -> HostRoute {
    match setting {
        Some(setting) if setting.disabled => HostRoute::NoProxy,
        Some(setting) if setting.snapshot.is_some() || setting.direct.is_some() => HostRoute::Entry,
        _ => HostRoute::Default,
    }
}

/// Host-side requests (quota, token refresh) share the account's stable entry.
/// Unbound accounts keep the caller's defaults so the process-level global proxy still applies.
pub async fn client_builder(
    account_id: &str,
    builder: reqwest::ClientBuilder,
) -> Result<reqwest::ClientBuilder, String> {
    let id = normalize_id(account_id)?;
    let (account, setting) = stored(&id).await?;
    if let Some(setting) = &setting {
        check_reference(setting).await?;
    }
    match host_route(setting.as_ref()) {
        HostRoute::Default => {
            let has_legacy = account
                .egress_proxy_url
                .as_deref()
                .is_some_and(|value| !value.trim().is_empty());
            if !has_legacy {
                if let Some(proxy) = unified_proxy_url(&id).await? {
                    let proxy = reqwest::Proxy::all(proxy).map_err(|_| "PROXY_INVALID_URL")?;
                    return Ok(builder.no_proxy().proxy(proxy));
                }
            }
            crate::utils::http::apply_platform_proxy(builder, "antigravity")
        }
        HostRoute::NoProxy => Ok(builder.no_proxy()),
        HostRoute::Entry => {
            let entry = super::codex_proxy_runtime::ensure(&route_id(&id))
                .await
                .map_err(|err| {
                    if err == "PROXY_ENTRY_PORT_UNAVAILABLE" {
                        ENTRY_UNAVAILABLE.to_string()
                    } else {
                        err
                    }
                })?
                .ok_or(ENTRY_UNAVAILABLE)?;
            let proxy = reqwest::Proxy::all(entry).map_err(|_| "PROXY_INVALID_URL")?;
            Ok(builder.no_proxy().proxy(proxy))
        }
    }
}

/// Shared-default HTTP client routed through the account's exit. Errors never fall back.
pub async fn http_client(account_id: &str, timeout_secs: u64) -> Result<reqwest::Client, String> {
    client_builder(account_id, reqwest::Client::builder().timeout(Duration::from_secs(timeout_secs)))
        .await?
        .build()
        .map_err(|_| "ANTIGRAVITY_PROXY_CLIENT_FAILED".to_string())
}

pub(super) fn http_client_for_launch_proxy(
    launch_proxy: &LaunchProxy,
    timeout_secs: u64,
) -> Result<reqwest::Client, String> {
    let builder = reqwest::Client::builder().timeout(Duration::from_secs(timeout_secs));
    let builder = match launch_proxy {
        LaunchProxy::Follow => crate::utils::http::apply_platform_proxy(builder, "antigravity")?,
        LaunchProxy::Direct => builder.no_proxy(),
        LaunchProxy::Entry(port) => builder.no_proxy().proxy(
            reqwest::Proxy::all(format!("http://127.0.0.1:{port}")).map_err(|_| "PROXY_INVALID_URL")?,
        ),
        LaunchProxy::Legacy(url) => builder.no_proxy().proxy(
            reqwest::Proxy::all(url.as_str()).map_err(|_| "PROXY_INVALID_URL")?,
        ),
    };
    builder.build().map_err(|_| "ANTIGRAVITY_PROXY_CLIENT_FAILED".into())
}

pub async fn dependencies(source_id: &str) -> Result<Vec<Dependency>, String> {
    let source_id = source_id.to_owned();
    io(move || {
        let settings = read()?
            .targets
            .into_iter()
            .filter(|(_, s)| {
                s.reference
                    .as_ref()
                    .is_some_and(|r| r.source_id == source_id)
            })
            .collect::<Vec<_>>();
        if settings.is_empty() {
            return Ok(Vec::new());
        }
        let index = read_index()?;
        let names: BTreeMap<_, _> = index
            .accounts
            .into_iter()
            .map(|a| (a.id, a.name.unwrap_or(a.email)))
            .collect();
        Ok(settings
            .into_iter()
            .filter_map(|(id, _)| {
                names.get(&id).map(|name| Dependency {
                    target_id: route_id(&id),
                    name: format!("Antigravity · {name}"),
                })
            })
            .collect())
    })
    .await
}
/// Refresh checks identity only. Saved credentials and policy members never change implicitly.
pub async fn resync_source(source_id: &str, removed: bool) -> Result<(), String> {
    let source_id = source_id.to_owned();
    let source_for_read = source_id.clone();
    let settings = io(move || {
        Ok(read()?
            .targets
            .into_iter()
            .filter(|(_, s)| {
                s.reference
                    .as_ref()
                    .is_some_and(|r| r.source_id == source_for_read)
            })
            .collect::<Vec<_>>())
    })
    .await?;
    for (id, setting) in settings {
        let reference = setting.reference.as_ref().ok_or(STORAGE)?;
        let missing =
            removed || !catalog::reference_exists(&reference.source_id, &reference.item_id).await?;
        if !missing {
            continue;
        }
        let runtime_id = route_id(&id);
        let guard = route_lock(&runtime_id).lock_owned().await;
        let candidate =
            super::codex_proxy_runtime::prepare_client_binding(&runtime_id, None).await?;
        let write_id = id.clone();
        let revision = setting.revision;
        let (guard, changed) = io(move || {
            let changed = mutate(|store| {
                if let Some(current) = store
                    .targets
                    .get_mut(&write_id)
                    .filter(|s| s.revision == revision)
                {
                    current.error = Some(STALE.into());
                    current.revision = current.revision.wrapping_add(1);
                    return Ok(true);
                }
                Ok(false)
            })?;
            Ok((guard, changed))
        })
        .await?;
        if changed {
            // Do not remove the slot: a concurrently prepared candidate may already
            // reference it. Replacing its owner lease preserves old in-flight streams.
            super::codex_proxy_runtime::publish_client_binding(&runtime_id, None, candidate)
                .await?;
        }
        drop(guard);
    }
    Ok(())
}
/// Called after account index removal; remaining detail files no longer prove membership.
pub(crate) fn account_deleted(account_id: &str) -> Result<(), String> {
    super::codex_proxy_runtime::release_deleted_account(&route_id(account_id));
    if !path()?.try_exists().map_err(|_| STORAGE)? {
        return Ok(());
    }
    mutate(|store| {
        store.targets.remove(account_id);
        Ok(())
    })
}

#[cfg(test)]
#[path = "antigravity_proxy_tests.rs"]
mod regression_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reserved_identity_is_distinct_and_rejects_path_injection() {
        assert_eq!(route_target(&route_id("a")), Some("a"));
        assert_ne!(
            route_id("a"),
            super::super::codex_client_proxy::route_id("a")
        );
        for id in ["", "../x", "a/b", "a\\b", "a:b", "\n"] {
            assert!(normalize_id(id).is_err());
        }
    }
    #[test]
    fn token_free_projection_leaves_unified_fallback_for_follow() {
        let account = projection("example", None, false);
        assert!(account.tokens.access_token.is_empty());
        assert!(account.tokens.id_token.is_empty());
        assert!(account.tokens.refresh_token.is_none());
        assert!(!account.egress_proxy_disabled);
    }
    #[test]
    fn tombstone_hides_legacy_bound_state() {
        let default = Setting::default();
        assert!(view("a".into(), Some("http://legacy.invalid:1"), None, None).legacy_bound);
        let cleared = view(
            "a".into(),
            Some("http://legacy.invalid:1"),
            Some(&default),
            None,
        );
        assert!(!cleared.legacy_bound);
        assert!(cleared.binding.is_none());
    }
    #[test]
    fn view_never_serializes_snapshot_or_legacy_url() {
        let setting = Setting {
            snapshot: Some("http://user:TOPSECRET@proxy.invalid:8080".into()),
            ..Default::default()
        };
        let json = serde_json::to_string(&view(
            "a".into(),
            Some("http://legacy.invalid:1"),
            Some(&setting),
            Some(STALE.into()),
        ))
        .unwrap();
        for secret in ["TOPSECRET", "proxy.invalid", "snapshot", "http://"] {
            assert!(!json.contains(secret));
        }
    }
}
