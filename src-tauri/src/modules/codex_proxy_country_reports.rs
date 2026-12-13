// Live country evidence; never log proxy URLs, credentials or IP addresses.
use sha2::{Digest, Sha256};
use std::sync::LazyLock;
use tauri::Emitter;
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CountryCheck {
    pub check_id: String,
    pub account_id: String,
    pub scope: String,
    pub expected_country: Option<String>,
    pub actual_country: Option<String>,
    pub status: String,
    pub checked_at: i64,
    pub elapsed_ms: u64,
    pub source: String,
    pub reason: Option<String>,
    pub stale: bool,
}
#[derive(Clone)]
pub(crate) struct RecordedCheck {
    result: CountryCheck,
    home: PathBuf,
    route: Option<CheckedRoute>,
}
static CHECKS: LazyLock<Mutex<BTreeMap<String, Vec<RecordedCheck>>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));
pub(crate) fn invalidate_report(account: &str) {
    if let Ok(key) = policy_key(account) {
        if let Ok(mut checks) = CHECKS.lock() {
            checks.remove(&key);
        }
    }
}
#[derive(Clone, PartialEq)]
struct CheckedRoute {
    proxy: CodexLaunchProxy,
    signature: String,
}

impl RecordedCheck {
    // Only the caller that just completed a switch can pass its receipt. Never
    // use the report history as a cache for a later launch or a manual check.
    fn matches_preflight(&self, account: &str, home: &Path, route: &CheckedRoute) -> bool {
        self.result.status == "passed"
            && self.result.scope == "launch"
            && self.result.account_id == account
            && self.home == home
            && self.route.as_ref() == Some(route)
    }
}

async fn current_route(
    account: &str,
    home: &Path,
    proxy: &CodexLaunchProxy,
    expected: Option<&str>,
) -> Result<((Option<String>, Option<String>, &'static str), CheckedRoute), String> {
    let local_account = account.to_owned();
    let local_home = home.to_owned();
    let local_proxy = proxy.clone();
    let settings = tokio::task::spawn_blocking(move || {
        route_for_check(&local_account, &local_home, &local_proxy)
    })
    .await
    .map_err(|_| STORAGE)??;
    let route = if account == "__client__" {
        None
    } else {
        let stored = if super::codex_instance::is_api_service_bind_account_id(account) {
            super::codex_client_proxy::load_route(account).await?
        } else {
            let stored = super::codex_proxy_runtime::load_stored(account).await?;
            if stored.is_api_key_auth() {
                super::codex_client_proxy::load_route(account).await?
            } else {
                stored
            }
        };
        Some(
            tokio::task::spawn_blocking(move || {
                Ok::<_, String>((
                    super::codex_account_proxy::configured_url(&stored)?
                        .map(std::borrow::Cow::into_owned),
                    stored.egress_proxy_disabled,
                    stored.egress_proxy_client_defaults,
                ))
            })
            .await
            .map_err(|_| STORAGE)??,
        )
    };
    // The local port stays fixed when a node changes, so include the effective
    // account binding as well as the HTTP route actually sent to the probe.
    let checked = CheckedRoute {
        proxy: proxy.clone(),
        signature: country_route_signature(
            expected,
            settings.0.as_deref(),
            settings.1.as_deref(),
            route.as_ref(),
        )?,
    };
    Ok((settings, checked))
}

fn country_route_signature(
    expected: Option<&str>,
    endpoint: Option<&str>,
    bypass: Option<&str>,
    binding: Option<&(Option<String>, bool, bool)>,
) -> Result<String, String> {
    let material =
        serde_json::to_vec(&(expected, endpoint, bypass, binding)).map_err(|_| STORAGE)?;
    Ok(format!("{:x}", Sha256::digest(material)))
}

async fn read_policy(account: &str) -> Result<CountryPolicy, String> {
    let account = account.to_owned();
    tokio::task::spawn_blocking(move || policy(&account))
        .await
        .map_err(|_| STORAGE)?
}

fn record_check(
    app: Option<&tauri::AppHandle>,
    result: &CountryCheck,
    home: &Path,
    route: Option<&CheckedRoute>,
) {
    let account_hash = format!("{:x}", Sha256::digest(result.account_id.as_bytes()));
    let line = format!("[Codex Country Check] check_id={} account={} scope={} status={} source={} expected={} actual={} elapsed_ms={} reason={}",
        result.check_id, &account_hash[..12], result.scope, result.status, result.source,
        result.expected_country.as_deref().unwrap_or("-"), result.actual_country.as_deref().unwrap_or("-"),
        result.elapsed_ms, result.reason.as_deref().unwrap_or("-"));
    if result.status == "blocked" {
        super::logger::log_warn(&line);
    } else {
        super::logger::log_info(&line);
    }
    if let Ok(mut checks) = CHECKS.lock() {
        if checks.len() >= 128 && !checks.contains_key(&result.account_id) {
            checks.clear();
        }
        let records = checks.entry(result.account_id.clone()).or_default();
        if let Some(item) = records
            .iter_mut()
            .find(|item| item.result.check_id == result.check_id)
        {
            *item = RecordedCheck {
                result: result.clone(),
                home: home.into(),
                route: route.cloned(),
            };
        } else {
            records.push(RecordedCheck {
                result: result.clone(),
                home: home.into(),
                route: route.cloned(),
            });
            if records.len() > 12 {
                records.remove(0);
            }
        }
    }
    if let Some(app) = app {
        let _ = app.emit("codex:country-check", result);
    }
}
struct CountryCheckGuard {
    app: Option<tauri::AppHandle>,
    result: CountryCheck,
    home: PathBuf,
    route: Option<CheckedRoute>,
    started: std::time::Instant,
    completed: bool,
}
impl Drop for CountryCheckGuard {
    fn drop(&mut self) {
        if self.completed {
            return;
        }
        self.result.status = "blocked".into();
        self.result.reason = Some(UNKNOWN.into());
        self.result.elapsed_ms = self.started.elapsed().as_millis().min(u64::MAX as u128) as u64;
        record_check(
            self.app.as_ref(),
            &self.result,
            &self.home,
            self.route.as_ref(),
        );
    }
}
pub async fn recent_checks(account: &str) -> Result<Vec<CountryCheck>, String> {
    let key = policy_key(account)?;
    let items = CHECKS
        .lock()
        .map_err(|_| STORAGE)?
        .get(&key)
        .cloned()
        .unwrap_or_default();
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let expected = read_policy(&key)
        .await
        .map(|policy| policy.expected_country);
    let mut signatures: Vec<(PathBuf, CodexLaunchProxy, Option<String>)> = Vec::new();
    let mut results = Vec::with_capacity(items.len());
    for item in items {
        let mut result = item.result;
        if let (Ok(expected), Some(route)) = (&expected, item.route) {
            let index = signatures
                .iter()
                .position(|(path, proxy, _)| path == &item.home && proxy == &route.proxy);
            let index = if let Some(index) = index {
                index
            } else {
                let signature = current_route(&key, &item.home, &route.proxy, expected.as_deref())
                    .await
                    .ok()
                    .map(|(_, route)| route.signature);
                signatures.push((item.home, route.proxy, signature));
                signatures.len() - 1
            };
            result.stale = signatures[index].2.as_ref() != Some(&route.signature);
        } else if expected.is_err() {
            result.stale = true;
        }
        results.push(result);
    }
    Ok(results)
}

async fn run_check(
    app: Option<&tauri::AppHandle>,
    bound: Option<&str>,
    home: &Path,
    scope: &str,
    prepared_proxy: Option<&CodexLaunchProxy>,
    switch_check: Option<&RecordedCheck>,
) -> Result<Option<RecordedCheck>, String> {
    if !cfg!(any(windows, target_os = "macos")) {
        return Ok(None);
    }
    let account = policy_key(bound.unwrap_or("__client__"))?;
    let expected = read_policy(&account).await?.expected_country;
    if expected.is_none() && scope == "launch" {
        super::logger::log_info("[Codex Country Check] status=skipped reason=disabled");
        return Ok(None);
    }
    let started = std::time::Instant::now();
    let mut result = CountryCheck {
        check_id: uuid::Uuid::new_v4().to_string(),
        account_id: account.clone(),
        scope: scope.into(),
        expected_country: expected.clone(),
        actual_country: None,
        status: "checking".into(),
        checked_at: chrono::Utc::now().timestamp_millis(),
        elapsed_ms: 0,
        source: "unknown".into(),
        reason: None,
        stale: false,
    };
    let switch_check = switch_check.filter(|_| scope == "launch" && prepared_proxy.is_none());
    if switch_check.is_none() {
        record_check(app, &result, home, None);
    }
    let mut guard = CountryCheckGuard {
        app: app.cloned(),
        result: result.clone(),
        home: home.into(),
        route: None,
        started,
        completed: false,
    };
    let checked = async {
        let resolved;
        let proxy = match prepared_proxy {
            Some(proxy) => proxy,
            None => {
                resolved =
                    super::codex_instance::resolve_egress_proxy_for_bind_account(bound).await?;
                &resolved
            }
        };
        let ((route, bypass, source), checked) =
            current_route(&account, home, proxy, expected.as_deref()).await?;
        if let Some(previous) = switch_check {
            if previous.matches_preflight(&account, home, &checked) {
                return Ok(Some(previous.clone()));
            }
            record_check(app, &result, home, None);
        }
        result.source = source.into();
        guard.result = result.clone();
        guard.route = Some(checked.clone());
        let client = probe_client(route.as_deref(), bypass.as_deref())?;
        let actual =
            tokio::time::timeout(Duration::from_secs(15), query_country(&client, ENDPOINT))
                .await
                .map_err(|_| UNKNOWN)??;
        result.actual_country = Some(actual.clone());
        let current_expected = read_policy(&account).await?.expected_country;
        let (_, current) =
            current_route(&account, home, proxy, current_expected.as_deref()).await?;
        if current.signature != checked.signature {
            return Err("PROXY_COUNTRY_CHANGED".into());
        }
        if let Some(expected) = expected.as_deref() {
            compare_country(expected, &actual)?;
        }
        Ok::<_, String>(None)
    }
    .await;
    guard.completed = true;
    if let Ok(Some(previous)) = checked {
        return Ok(Some(previous));
    }
    result.elapsed_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
    result.status = if checked.is_ok() { "passed" } else { "blocked" }.into();
    result.reason = checked.as_ref().err().map(|error| {
        if error.starts_with("PROXY_COUNTRY_")
            && error.len() < 96
            && error
                .bytes()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_' || c == b':')
        {
            error.clone()
        } else {
            "PROXY_COUNTRY_ROUTE_UNKNOWN".into()
        }
    });
    record_check(app, &result, home, guard.route.as_ref());
    checked.map(|_| Some(RecordedCheck {
        result,
        home: home.into(),
        route: guard.route.take(),
    }))
}
pub async fn check_now(
    app: &tauri::AppHandle,
    account: &str,
    home: &Path,
) -> Result<CountryCheck, String> {
    run_check(Some(app), Some(account), home, "manual", None, None)
        .await?
        .map(|record| record.result)
        .ok_or_else(|| UNKNOWN.into())
}
