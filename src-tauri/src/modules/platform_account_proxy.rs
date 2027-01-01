//! Bindings for provider accounts whose native account files do not own proxy settings.
use super::{
    account, atomic_write, automation, codex_account, codex_proxy_catalog as catalog,
    codex_proxy_catalog_binding as binding, codex_proxy_runtime as runtime, secure_account_storage,
};
use crate::models::codex::{CodexAccount, CodexTokens};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::OpenOptions,
    future::Future,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};

const PREFIX: &str = "__platform_account_proxy__:";
const STORAGE: &str = "PROXY_ACCOUNT_STORAGE";
const STALE: &str = "PROXY_ACCOUNT_STALE";
const FILE: &str = "platform-account-proxies.json";
const PLATFORMS: &[&str] = &[
    "claude",
    "zed",
    "github-copilot",
    "windsurf",
    "kiro",
    "cursor",
    "grok",
    #[cfg(target_os = "macos")]
    super::tray_layout::PLATFORM_GEMINI_DESKTOP,
    "codebuddy",
    "qoder",
    "zcode",
    "trae",
    "trae_solo",
    "workbuddy_ai",
    "minimaxcode",
];

#[derive(Clone, Deserialize, Serialize)]
struct Setting {
    snapshot: String,
}

type Settings = BTreeMap<String, Setting>;
type FileStamp = (SystemTime, u64);
static CACHE: Mutex<Option<(PathBuf, FileStamp, Arc<Settings>)>> = Mutex::new(None);
static WRITES: Mutex<()> = Mutex::new(());

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct View {
    account_id: String,
    binding: Option<serde_json::Value>,
    error: Option<String>,
    legacy_bound: bool,
}

fn target(platform: &str, id: &str) -> Result<String, String> {
    if !PLATFORMS.contains(&platform)
        || id.is_empty()
        || id.trim() != id
        || matches!(id, "." | "..")
        || id.contains(['/', '\\', ':'])
        || id.chars().any(char::is_control)
    {
        return Err("PROXY_ACCOUNT_UNSUPPORTED".into());
    }
    Ok(format!("{platform}:{id}"))
}

async fn check_account(platform: &str, id: &str) -> Result<(), String> {
    if automation::proxy_account_matches_scope(platform, id).await? {
        Ok(())
    } else {
        Err("PROXY_ACCOUNT_UNSUPPORTED".into())
    }
}

fn has_account_regions(platform: &str) -> bool {
    matches!(platform, "zcode" | "minimaxcode")
}

pub(crate) fn is_route(id: &str) -> bool {
    id.starts_with(PREFIX)
}

fn path() -> Result<PathBuf, String> {
    Ok(account::get_data_dir().map_err(|_| STORAGE)?.join(FILE))
}

fn read(path: &Path) -> Result<Arc<Settings>, String> {
    let metadata = match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Arc::default()),
        Ok(meta) if meta.is_file() => meta,
        _ => return Err(STORAGE.into()),
    };
    let stamp = (metadata.modified().map_err(|_| STORAGE)?, metadata.len());
    if let Some((saved_path, saved_stamp, settings)) = &*CACHE.lock().map_err(|_| STORAGE)? {
        if saved_path == path && *saved_stamp == stamp {
            return Ok(settings.clone());
        }
    }
    let key = path.with_file_name("secure-account-storage.key");
    let settings: Arc<Settings> = Arc::new(
        secure_account_storage::read_account_file_readonly(path, &key).map_err(|_| STORAGE)?,
    );
    *CACHE.lock().map_err(|_| STORAGE)? = Some((path.to_owned(), stamp, settings.clone()));
    Ok(settings)
}

fn update(key: String, setting: Option<Setting>) -> Result<(), String> {
    let _writer = WRITES.lock().map_err(|_| STORAGE)?;
    let path = path()?;
    std::fs::create_dir_all(path.parent().ok_or(STORAGE)?).map_err(|_| STORAGE)?;
    let lock_path = path.with_extension("lock");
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
    let mut settings = read(&path)?.as_ref().clone();
    if let Some(setting) = setting {
        settings.insert(key, setting);
    } else if settings.remove(&key).is_none() {
        return Ok(());
    }
    let encrypted =
        secure_account_storage::serialize_account_file("platform-account-proxies", &settings)
            .map_err(|_| STORAGE)?;
    atomic_write::write_secret_string_atomic(&path, &encrypted).map_err(|_| STORAGE)?;
    *CACHE.lock().map_err(|_| STORAGE)? = None;
    Ok(())
}

async fn blocking<T: Send + 'static>(
    operation: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(operation)
        .await
        .map_err(|_| STORAGE.to_owned())?
}

async fn setting(key: String) -> Result<Option<Setting>, String> {
    blocking(move || Ok(read(&path()?)?.get(&key).cloned())).await
}

async fn check_reference(setting: &Setting) -> Result<(), String> {
    let decoded = binding::decode(&setting.snapshot).map_err(|_| STALE)?;
    if !catalog::reference_exists(&decoded.source_id, &decoded.item_id).await? {
        return Err(STALE.into());
    }
    Ok(())
}

async fn view(id: String, setting: Option<Setting>) -> View {
    let error = match &setting {
        Some(saved) => check_reference(saved).await.err(),
        None => None,
    };
    View {
        account_id: id,
        binding: setting
            .as_ref()
            .and_then(|saved| binding::summary(&saved.snapshot)),
        error,
        legacy_bound: false,
    }
}

pub(crate) async fn list(platform: String) -> Result<Vec<View>, String> {
    let prefix = format!(
        "{}:",
        target(&platform, "list")?.split_once(':').ok_or(STORAGE)?.0
    );
    let records = blocking(move || {
        Ok(read(&path()?)?
            .iter()
            .filter_map(|(key, value)| {
                key.strip_prefix(&prefix)
                    .map(|id| (id.to_owned(), value.clone()))
            })
            .collect::<Vec<_>>())
    })
    .await?;
    let mut views = Vec::with_capacity(records.len());
    for (id, setting) in records {
        if has_account_regions(&platform)
            && !automation::proxy_account_matches_scope(&platform, &id).await?
        {
            continue;
        }
        views.push(view(id, Some(setting)).await);
    }
    Ok(views)
}

pub(crate) async fn get(platform: String, id: String) -> Result<View, String> {
    let key = target(&platform, &id)?;
    check_account(&platform, &id).await?;
    Ok(view(id, setting(key).await?).await)
}

pub(crate) async fn save(
    platform: String,
    id: String,
    snapshot: Option<String>,
) -> Result<View, String> {
    let key = target(&platform, &id)?;
    check_account(&platform, &id).await?;
    let route_id = format!("{PREFIX}{key}");
    let candidate = runtime::prepare_client_binding(&route_id, snapshot.as_deref()).await?;
    let _guard = tokio::time::timeout(
        Duration::from_secs(10),
        codex_account::codex_token_lock_for(&route_id).lock_owned(),
    )
    .await
    .map_err(|_| "CATALOG_BUSY")?;
    check_account(&platform, &id).await?;
    let saved = snapshot.clone().map(|snapshot| Setting { snapshot });
    let value = saved.clone();
    blocking(move || update(key, value)).await?;
    runtime::publish_client_binding(&route_id, snapshot.as_deref(), candidate).await?;
    Ok(view(id, saved).await)
}

pub(crate) async fn load_route(route_id: &str) -> Result<CodexAccount, String> {
    let key = route_id
        .strip_prefix(PREFIX)
        .ok_or("PROXY_ACCOUNT_UNSUPPORTED")?;
    let (platform, id) = key.split_once(':').ok_or("PROXY_ACCOUNT_UNSUPPORTED")?;
    let key = target(platform, id)?;
    let saved = setting(key).await?;
    let mut route = CodexAccount::new(
        route_id.to_owned(),
        "platform-proxy@local.invalid".to_owned(),
        CodexTokens {
            access_token: String::new(),
            id_token: String::new(),
            refresh_token: None,
        },
    );
    if let Some(saved) = saved {
        if has_account_regions(platform) {
            if !automation::proxy_account_matches_scope(platform, id).await? {
                route.egress_proxy_disabled = true;
                return Ok(route);
            }
        } else {
            check_account(platform, id).await?;
        }
        check_reference(&saved).await?;
        route.egress_proxy_url = Some(saved.snapshot);
    } else {
        route.egress_proxy_disabled = true;
    }
    Ok(route)
}

pub(crate) async fn url(platform: &str, id: &str) -> Result<Option<String>, String> {
    if !PLATFORMS.contains(&platform) {
        return Ok(None);
    }
    let route_id = format!("{PREFIX}{}", target(platform, id)?);
    runtime::ensure(&route_id).await
}

tokio::task_local! {
    static ACCOUNT_PROXY: reqwest::Proxy;
    static CLIENT_PROXY_URL: String;
}

/// Resolve the account exit before mutating a binding or closing the running
/// client. Initialization and the final launch must use the same exit.
#[derive(Clone)]
pub(crate) struct PreparedLaunch {
    platform: &'static str,
    account_id: Option<String>,
    proxy: Option<String>,
}

impl PreparedLaunch {
    pub(crate) async fn prepare(platform: &'static str, id: Option<&str>) -> Result<Self, String> {
        let proxy = launch_url(platform, id).await?;
        Ok(Self { platform, account_id: id.map(str::to_owned), proxy })
    }

    pub(crate) async fn for_binding(
        prepared: Option<Self>, platform: &'static str, id: Option<&str>,
    ) -> Result<Self, String> {
        match prepared {
            Some(launch) if launch.platform == platform && launch.account_id.as_deref() == id => Ok(launch),
            Some(_) => Err("PROXY_BINDING_CHANGED".into()),
            None => Self::prepare(platform, id).await,
        }
    }

    pub(crate) async fn with_requests<T>(
        &self, operation: impl Future<Output = Result<T, String>>,
    ) -> Result<T, String> {
        match self.proxy.as_deref() {
            Some(url) => ACCOUNT_PROXY.scope(proxy_for_url(url)?, operation).await,
            None => operation.await,
        }
    }

    pub(crate) async fn run_blocking<T: Send + 'static>(
        self, start: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        tokio::task::spawn_blocking(move || self.run(start))
            .await.map_err(|error| error.to_string())?
    }

    pub(crate) fn run<T>(&self, start: impl FnOnce() -> T) -> T {
        with_launch_proxy(self.proxy.clone(), start)
    }
}

#[cfg(test)]
#[tokio::test]
async fn prepared_launch_uses_the_same_exit_only_for_the_prepared_binding() {
    for platform in ["kiro", "codebuddy", "github-copilot", "windsurf", "zed", "zcode", "trae", "trae_solo", "minimaxcode"] {
        let launch = PreparedLaunch {
            platform, account_id: Some("target".into()),
            proxy: Some("socks5h://127.0.0.1:9876".into()),
        };
        assert!(PreparedLaunch::for_binding(Some(launch.clone()), platform, Some("other")).await.is_err());
        assert!(PreparedLaunch::for_binding(Some(launch.clone()), platform, None).await.is_err());
        let launch = PreparedLaunch::for_binding(Some(launch), platform, Some("target")).await.unwrap();
        assert_eq!(launch.run(launch_proxy_url), launch.proxy);
        launch.with_requests(async { assert!(proxy().is_some()); Ok(()) }).await.unwrap();
        assert!(proxy().is_none());
        assert_eq!(launch.run(launch_proxy_url), launch.proxy);
        let from_worker = launch.clone().run_blocking(|| Ok(launch_proxy_url())).await.unwrap();
        assert_eq!(from_worker, launch.proxy);
        assert_eq!(launch_proxy_url(), None);
    }
}

pub(crate) async fn launch<T>(
    platform: &str,
    account_id: Option<&str>,
    start: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    with_launch_proxy(launch_url(platform, account_id).await?, start)
}

pub(crate) async fn launch_url(platform: &str, id: Option<&str>) -> Result<Option<String>, String> {
    match id {
        Some(id) => Ok(url(platform, id).await?.map(|entry| client_entry_url(platform, entry))),
        None => Ok(None),
    }
}

fn client_entry_url(platform: &str, entry: String) -> String {
    // WorkBuddy AI's Node agent accepts only HTTP(S). The same local listener
    // supports HTTP CONNECT and SOCKS5, independent of the bound upstream.
    if platform == "workbuddy_ai" {
        if let Some(port) = entry.strip_prefix("socks5h://127.0.0.1:") {
            return format!("http://127.0.0.1:{port}");
        }
    }
    entry
}

pub(crate) fn with_launch_proxy<T>(url: Option<String>, start: impl FnOnce() -> T) -> T {
    match url {
        Some(url) => CLIENT_PROXY_URL.sync_scope(url, start),
        None => start(),
    }
}

pub(crate) fn launch_proxy_url() -> Option<String> {
    CLIENT_PROXY_URL
        .try_with(Clone::clone)
        .ok()
        .filter(|url| !url.is_empty())
}

pub(crate) fn without_launch_proxy<T>(start: impl FnOnce() -> T) -> T {
    CLIENT_PROXY_URL.sync_scope(String::new(), start)
}

pub(crate) fn launch_environment() -> Vec<(&'static str, String)> {
    launch_proxy_url().map_or_else(Vec::new, |url| {
        super::process::account_proxy_env_pairs(&url)
    })
}

pub(crate) async fn with_route<T>(
    platform: &str,
    id: &str,
    operation: impl Future<Output = Result<T, String>>,
) -> Result<T, String> {
    let Some(proxy) = request_proxy(platform, id).await? else {
        return operation.await;
    };
    ACCOUNT_PROXY.scope(proxy, operation).await
}

pub(crate) async fn with_route_error<T, E>(
    platform: &str,
    id: &str,
    operation: impl Future<Output = Result<T, E>>,
) -> Result<T, E>
where
    E: From<String>,
{
    let Some(proxy) = request_proxy(platform, id).await.map_err(E::from)? else {
        return operation.await;
    };
    ACCOUNT_PROXY.scope(proxy, operation).await
}

pub(crate) async fn request_proxy(
    platform: &str,
    id: &str,
) -> Result<Option<reqwest::Proxy>, String> {
    let Some(proxy_url) = url(platform, id).await? else {
        return Ok(None);
    };
    proxy_for_url(&proxy_url).map(Some)
}

fn proxy_for_url(proxy_url: &str) -> Result<reqwest::Proxy, String> {
    let socks_url = proxy_url.replacen("http://", "socks5h://", 1);
    reqwest::Proxy::all(&socks_url)
        .map_err(|_| "PROXY_INVALID_URL".to_owned())
}

pub(crate) fn qoder_request_proxy(
    platform: String,
    account_id: String,
) -> std::pin::Pin<Box<dyn Future<Output = Result<Option<reqwest::Proxy>, String>> + Send>> {
    Box::pin(async move { request_proxy(&platform, &account_id).await })
}

pub(crate) fn proxy() -> Option<reqwest::Proxy> {
    ACCOUNT_PROXY.try_with(Clone::clone).ok()
}

pub(crate) async fn dependencies(
    source: &str,
) -> Result<Vec<super::codex_client_proxy::Dependency>, String> {
    let source = source.to_owned();
    let references: Vec<String> = blocking(move || {
        Ok(read(&path()?)?
            .iter()
            .filter(|(_, saved)| binding::belongs_to_source(&saved.snapshot, &source))
            .map(|(key, _)| key.clone())
            .collect())
    })
    .await?;

    let mut dependencies = Vec::with_capacity(references.len());
    for key in references {
        let Some((platform, id)) = key.split_once(':') else {
            continue;
        };
        if target(platform, id).is_err()
            || (has_account_regions(platform)
                && !automation::proxy_account_matches_scope(platform, id).await?)
        {
            continue;
        }
        dependencies.push(super::codex_client_proxy::Dependency {
            target_id: format!("{PREFIX}{key}"),
            name: key,
        });
    }
    Ok(dependencies)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workbuddy_ai_launch_uses_http_on_the_same_account_entry() {
        let entry = "socks5h://127.0.0.1:51588";
        for platform in ["workbuddy", "codebuddy", "cursor"] {
            assert_eq!(client_entry_url(platform, entry.into()), entry);
        }
        let url = client_entry_url("workbuddy_ai", entry.into());
        let env = with_launch_proxy(Some(url), launch_environment);
        for name in [
            "http_proxy",
            "HTTP_PROXY",
            "https_proxy",
            "HTTPS_PROXY",
            "all_proxy",
            "ALL_PROXY",
        ] {
            assert!(env.contains(&(name, "http://127.0.0.1:51588".to_string())));
        }
        assert!(with_launch_proxy(None, launch_environment).is_empty());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn gemini_desktop_uses_a_distinct_account_route() {
        let id = "69e4c456-da0d-40a4-87b2-984a29f4627a";
        let gemini = target("gemini_desktop", id).unwrap();
        assert_eq!(gemini, format!("gemini_desktop:{id}"));
        assert_ne!(gemini, target("zed", id).unwrap());
        assert!(is_route(&format!("{PREFIX}{gemini}")));
        assert!(target("gemini_desktop", "../other-account").is_err());
    }
}
