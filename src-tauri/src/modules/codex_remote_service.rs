//! Capability discovery for a user-configured Cockpit endpoint. Never follows
//! redirects with credentials. Cached descriptors contain no API keys.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
    time::Duration,
};

pub(crate) fn local_service_id(created_at: i64) -> String {
    format!("cockpit-{created_at}")
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KeyQuery {
    pub start_at: Option<i64>,
    pub end_at: Option<i64>,
    pub before_time: Option<i64>,
    pub before_id: Option<i64>,
    pub page_size: Option<u32>,
    pub model: Option<String>,
    pub success: Option<bool>,
    pub kind: Option<String>,
    pub thread_id: Option<String>,
    pub instance_id: Option<String>,
    pub installation_id: Option<String>,
    pub service_tier: Option<String>,
}

pub async fn key_data(
    base: &str,
    key: &str,
    resource: &str,
    query: &KeyQuery,
) -> Result<Value, String> {
    if !matches!(resource, "stats" | "requests" | "session") {
        return Err("COCKPIT_REMOTE_QUERY_INVALID".into());
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|_| "COCKPIT_REMOTE_CLIENT_FAILED")?;
    let mut url = endpoint(base, resource)?;
    let value = serde_json::to_value(query).map_err(|_| "COCKPIT_REMOTE_QUERY_INVALID")?;
    for (name, value) in value.as_object().into_iter().flatten() {
        if !value.is_null() {
            url.query_pairs_mut().append_pair(
                name,
                &value
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| value.to_string()),
            );
        }
    }
    tokio::time::timeout(Duration::from_secs(5), get_json(&client, url, key))
        .await
        .map_err(|_| "COCKPIT_REMOTE_UNREACHABLE")??
        .ok_or_else(|| "COCKPIT_REMOTE_USAGE_UNAVAILABLE".into())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    pub product: String,
    pub protocol_version: u32,
    pub service_id: String,
    pub service_name: String,
    pub key_label: String,
    pub status: String,
    pub models: Vec<String>,
    #[serde(default)]
    pub model_catalog: Option<Value>,
    #[serde(default)]
    pub catalog_revision: Option<String>,
    #[serde(default)]
    pub key_views_version: u32,
    pub capabilities: Capabilities,
    pub image_models: Vec<String>,
    pub token_limit: Option<u64>,
    pub token_used: u64,
    pub budget: Value,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub responses: bool,
    pub images: bool,
    pub image_edits: bool,
    pub hosted_images: bool,
    pub usage: bool,
    pub websockets: bool,
}

/// Display-only relays never become routing connections. Only these public
/// fields may reach the on-disk descriptor and the injected renderer.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Statusline {
    product: String,
    protocol_version: u32,
    pub service_id: String,
    service_name: String,
    #[serde(default)]
    pub key_views_version: u32,
    quota_display: QuotaDisplay,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct QuotaDisplay {
    balance_usd: Option<f64>,
    five_hour_remaining_percent: Option<f64>,
    weekly_remaining_percent: Option<f64>,
    five_hour_resets_at: Option<i64>,
    weekly_resets_at: Option<i64>,
    plan_name: Option<String>,
}

fn parse_statusline(value: Value) -> Option<Statusline> {
    let view: Statusline = serde_json::from_value(value).ok()?;
    let q = &view.quota_display;
    let percents = [q.five_hour_remaining_percent, q.weekly_remaining_percent];
    (view.product == "cockpit-statusline"
        && view.protocol_version == 1
        && !view.service_id.trim().is_empty()
        && !view.service_name.trim().is_empty()
        && (q.balance_usd.is_some() || percents.iter().any(Option::is_some))
        // A relay may sum the remaining capacity of multiple accounts.
        && percents.into_iter().flatten().all(|n| n >= 0.0))
    .then_some(view)
}

#[derive(Clone)]
struct Cached {
    statusline: Option<Statusline>,
    value: Option<Connection>,
    checked: std::time::Instant,
}
static CACHE: LazyLock<Mutex<HashMap<String, Cached>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static FLIGHTS: LazyLock<Mutex<HashMap<String, std::sync::Weak<tokio::sync::Mutex<()>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn fingerprint(base: &str, key: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(base.trim().trim_end_matches('/').as_bytes());
    hash.update([0]);
    hash.update(key.trim().as_bytes());
    format!("{:x}", hash.finalize())
}

fn cache_path(id: &str) -> Option<std::path::PathBuf> {
    Some(
        super::account::get_data_dir()
            .ok()?
            .join("codex_remote_services")
            .join(format!("{id}.json")),
    )
}

pub fn endpoint(base: &str, resource: &str) -> Result<reqwest::Url, String> {
    let mut url = reqwest::Url::parse(base.trim()).map_err(|_| "PROVIDER_BASE_URL_INVALID")?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("PROVIDER_BASE_URL_INVALID".into());
    }
    let path = url.path().trim_end_matches('/');
    let path = if path.is_empty() {
        format!("/v1/cockpit/{resource}")
    } else if path.ends_with("/v1") {
        format!("{path}/cockpit/{resource}")
    } else {
        format!("{path}/v1/cockpit/{resource}")
    };
    url.set_path(&path);
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

fn valid(value: &Connection) -> bool {
    value.product == "cockpit-tools"
        && value.protocol_version == 1
        && !value.service_id.is_empty()
        && value.budget["policy"].is_object()
        && matches!(
            value
                .budget
                .pointer("/policy/period")
                .and_then(Value::as_str),
            Some("lifetime" | "daily" | "weekly" | "monthly")
        )
        && value.budget["usedMicrousd"].as_u64().is_some()
        && value.models.len() <= 4096
        && value.image_models.len() <= 4096
        && value
            .models
            .iter()
            .chain(&value.image_models)
            .all(|id| !id.is_empty() && id.len() <= 200 && !id.chars().any(char::is_whitespace))
}

pub fn cached(base: &str, key: &str) -> Option<Connection> {
    let id = fingerprint(base, key);
    if let Some(entry) = CACHE.lock().ok()?.get(&id) {
        return entry.value.clone();
    }
    let descriptor = cache_path(&id)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let (value, statusline) = decode_descriptor(descriptor);
    if let Ok(mut cache) = CACHE.lock() {
        cache.insert(
            id,
            Cached {
                value: value.clone(),
                statusline,
                checked: std::time::Instant::now() - Duration::from_secs(301),
            },
        );
    }
    value
}

fn decode_descriptor(raw: Option<Value>) -> (Option<Connection>, Option<Statusline>) {
    match raw {
        Some(v) if v["product"] == "cockpit-statusline" => (None, parse_statusline(v)),
        Some(v) => (serde_json::from_value(v).ok().filter(valid), None),
        None => (None, None),
    }
}

pub(crate) fn statusline(base: &str, key: &str) -> Option<Statusline> {
    CACHE
        .lock()
        .ok()?
        .get(&fingerprint(base, key))?
        .statusline
        .clone()
}

pub(crate) fn account_statusline(
    account: &crate::models::codex::CodexAccount,
) -> Option<Statusline> {
    account
        .api_base_url
        .as_deref()
        .zip(account.openai_api_key.as_deref())
        .and_then(|(base, key)| statusline(base, key))
}

pub fn cached_memory(base: &str, key: &str) -> Option<Connection> {
    CACHE
        .lock()
        .ok()?
        .get(&fingerprint(base, key))?
        .value
        .clone()
}

pub(crate) fn is_known(base: &str, key: &str) -> bool {
    CACHE.lock().ok().is_some_and(|cache| {
        cache
            .get(&fingerprint(base, key))
            .is_some_and(|entry| entry.value.is_some())
    })
}

pub(crate) fn is_known_account(account: &crate::models::codex::CodexAccount) -> bool {
    account
        .api_base_url
        .as_deref()
        .zip(account.openai_api_key.as_deref())
        .is_some_and(|(base, key)| is_known(base, key))
}

pub fn for_routing_account(account: &crate::models::codex::CodexAccount) -> Option<Connection> {
    cached_memory(
        account.api_base_url.as_deref()?,
        account.openai_api_key.as_deref()?,
    )
}

pub fn for_account(account: &crate::models::codex::CodexAccount) -> Option<Connection> {
    cached(
        account.api_base_url.as_deref()?,
        account.openai_api_key.as_deref()?,
    )
}

async fn get_json(
    client: &reqwest::Client,
    url: reqwest::Url,
    key: &str,
) -> Result<Option<Value>, String> {
    let mut response = client
        .get(url)
        .bearer_auth(key)
        .send()
        .await
        .map_err(|_| "COCKPIT_REMOTE_UNREACHABLE")?;
    if matches!(response.status().as_u16(), 404 | 405) {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(format!(
            "COCKPIT_REMOTE_HTTP_{}",
            response.status().as_u16()
        ));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "COCKPIT_REMOTE_READ_FAILED")?
    {
        if body.len() + chunk.len() > 1024 * 1024 {
            return Err("COCKPIT_REMOTE_RESPONSE_TOO_LARGE".into());
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|_| "COCKPIT_REMOTE_INVALID_RESPONSE".into())
}

pub async fn discover(base: &str, key: &str, force: bool) -> Result<Option<Connection>, String> {
    // Outages of an optional display endpoint must not block the provider's
    // own usage lookup. The footer receives the error through display_snapshot.
    match discover_descriptor(base, key, force).await {
        Err(_) if statusline(base, key).is_some() => Ok(None),
        result => result,
    }
}

async fn discover_descriptor(
    base: &str,
    key: &str,
    force: bool,
) -> Result<Option<Connection>, String> {
    let id = fingerprint(base, key);
    let flight = {
        let mut flights = FLIGHTS.lock().map_err(|_| "COCKPIT_REMOTE_BUSY")?;
        flights.retain(|_, value| value.strong_count() > 0);
        let flight = flights
            .get(&id)
            .and_then(std::sync::Weak::upgrade)
            .unwrap_or_else(|| Arc::new(tokio::sync::Mutex::new(())));
        flights.insert(id.clone(), Arc::downgrade(&flight));
        flight
    };
    let _guard = match flight.try_lock() {
        Ok(guard) => guard,
        Err(_) => return Ok(cached_memory(base, key)),
    };
    let known = CACHE
        .lock()
        .map_err(|_| "COCKPIT_REMOTE_BUSY")?
        .contains_key(&id);
    let previous = if known {
        cached_memory(base, key)
    } else {
        let (base, key) = (base.to_owned(), key.to_owned());
        tokio::task::spawn_blocking(move || cached(&base, &key))
            .await
            .map_err(|_| "COCKPIT_REMOTE_CACHE_FAILED")?
    };
    if !force {
        let entry = CACHE
            .lock()
            .map_err(|_| "COCKPIT_REMOTE_BUSY")?
            .get(&id)
            .cloned();
        if let Some(entry) = entry.filter(|entry| {
            entry.checked.elapsed()
                < Duration::from_secs(if entry.value.is_some() || entry.statusline.is_some() {
                    30
                } else {
                    300
                })
        }) {
            return Ok(entry.value);
        }
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(4))
        .build()
        .map_err(|_| "COCKPIT_REMOTE_CLIENT_FAILED")?;
    let result = tokio::time::timeout(
        Duration::from_secs(4),
        get_json(&client, endpoint(base, "connection")?, key),
    )
    .await;
    let previous_display = statusline(base, key);
    let unsupported = matches!(&result, Ok(Ok(None)));
    let (value, display) = match result {
        Ok(Ok(raw)) => decode_descriptor(raw),
        _ if previous.is_some() || previous_display.is_some() => {
            return Err("COCKPIT_REMOTE_UNREACHABLE".into())
        }
        _ => (None, None),
    };
    if !unsupported && previous_display.is_some() && display.is_none() && value.is_none() {
        return Err("COCKPIT_REMOTE_INVALID_RESPONSE".into());
    }
    {
        let mut cache = CACHE.lock().map_err(|_| "COCKPIT_REMOTE_BUSY")?;
        if cache.len() >= 1024 {
            cache.retain(|_, entry| entry.checked.elapsed() < Duration::from_secs(300));
        }
        cache.insert(
            id.clone(),
            Cached {
                value: value.clone(),
                statusline: display.clone(),
                checked: std::time::Instant::now(),
            },
        );
    }
    if value.is_some() || display.is_some() || previous_display.is_some() {
        let connection = value.clone();
        tokio::task::spawn_blocking(move || {
            if let Some(path) = cache_path(&id) {
                if unsupported {
                    return match std::fs::remove_file(path) {
                        Ok(()) => Ok(()),
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                        Err(e) => Err(e.to_string()),
                    };
                }
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
                }
                let text = match display {
                    Some(view) => serde_json::to_string(&view),
                    None => serde_json::to_string(&connection),
                }
                .map_err(|error| error.to_string())?;
                super::atomic_write::write_string_atomic(&path, &text)?;
            }
            Ok::<_, String>(())
        })
        .await
        .map_err(|_| "COCKPIT_REMOTE_CACHE_FAILED")??;
    }
    Ok(value)
}

/// Only display consumers accept both kinds of descriptor. Discovery for
/// routing, model lists and provider configuration still returns Connection only.
pub(crate) async fn display_snapshot(base: &str, key: &str, force: bool) -> Result<Value, String> {
    let connection = discover_descriptor(base, key, force).await?;
    match connection {
        Some(connection) => serde_json::to_value(connection),
        None => {
            serde_json::to_value(statusline(base, key).ok_or("COCKPIT_REMOTE_USAGE_UNAVAILABLE")?)
        }
    }
    .map_err(|_| "COCKPIT_REMOTE_INVALID_RESPONSE".to_string())
}

pub async fn usage(base: &str, key: &str, range: &str) -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(4))
        .build()
        .map_err(|_| "COCKPIT_REMOTE_CLIENT_FAILED")?;
    let mut url = endpoint(base, "usage")?;
    url.query_pairs_mut().append_pair("range", range);
    tokio::time::timeout(Duration::from_secs(4), get_json(&client, url, key))
        .await
        .map_err(|_| "COCKPIT_REMOTE_UNREACHABLE")??
        .ok_or_else(|| "COCKPIT_REMOTE_USAGE_UNAVAILABLE".into())
}

#[cfg(test)]
pub(crate) fn cache_test_statusline(base: &str, key: &str, raw: Value) {
    CACHE.lock().unwrap().insert(
        fingerprint(base, key),
        Cached {
            value: None,
            statusline: Some(parse_statusline(raw).unwrap()),
            checked: std::time::Instant::now(),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn descriptor() -> Value {
        json!({"product":"cockpit-statusline","protocolVersion":1,"serviceId":"relay-test",
            "serviceName":"Private Pool","quotaDisplay":{"balanceUsd":0,"weeklyRemainingPercent":90},
            "models":["unexpected"],"apiKey":"must-not-persist"})
    }

    #[test]
    fn display_descriptor_is_not_a_routing_connection() {
        let (connection, display) = decode_descriptor(Some(descriptor()));
        assert!(connection.is_none());
        let public = serde_json::to_value(display.unwrap()).unwrap();
        assert!(public.get("apiKey").is_none() && public.get("models").is_none());
        assert_eq!(public["quotaDisplay"]["balanceUsd"], 0.0);
        assert_eq!(public["keyViewsVersion"], 0);
        assert!(decode_descriptor(Some(public)).1.is_some());
        for quota in [
            json!({}),
            json!({"weeklyRemainingPercent":-1}),
            json!({"fiveHourRemainingPercent":-1}),
        ] {
            let mut raw = descriptor();
            raw["quotaDisplay"] = quota;
            assert!(decode_descriptor(Some(raw)).1.is_none());
        }
        let mut raw = descriptor();
        raw["protocolVersion"] = json!(2);
        assert!(decode_descriptor(Some(raw)).1.is_none());
    }

    #[test]
    fn statusline_preserves_combined_pool_percentages_without_a_balance() {
        let mut raw = descriptor();
        raw["quotaDisplay"] = json!({
            "fiveHourRemainingPercent": 180,
            "weeklyRemainingPercent": 240,
        });
        let (_, view) = decode_descriptor(Some(raw));
        let public = serde_json::to_value(view.unwrap()).unwrap();
        assert_eq!(public["quotaDisplay"]["fiveHourRemainingPercent"], 180.0);
        assert_eq!(public["quotaDisplay"]["weeklyRemainingPercent"], 240.0);
    }

    #[tokio::test]
    async fn display_cache_is_scoped_to_url_and_key_without_gateway_capabilities() {
        let base = "https://relay.invalid/pool/v1";
        let key = "test-display-only";
        let id = fingerprint(base, key);
        cache_test_statusline(base, key, descriptor());
        assert!(!is_known(base, key));
        assert!(discover(base, key, false).await.unwrap().is_none());
        assert!(statusline(base, "other").is_none());
        assert!(statusline("https://other.invalid/v1", key).is_none());
        assert_eq!(
            display_snapshot(base, key, false).await.unwrap()["serviceName"],
            "Private Pool"
        );
        CACHE.lock().unwrap().remove(&id);
    }
}
