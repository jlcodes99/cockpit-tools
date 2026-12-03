//! Preserve profile-wide loopback routes across ordinary OAuth writes.
//! Codex Web GPT launcher routes also need their local integration record.

use crate::models::codex::CodexAccount;
use serde_json::Value;
use std::io::Read;
use std::path::Path;

const MANAGED_ROUTE_COMMENT: &str =
    "# Managed by codex-chatgpt-web: Responses use the local bridge; Voice stays on ChatGPT.";
const MAX_CONFIG_BYTES: u64 = 256 * 1024;
const MAX_JOURNAL_BYTES: u64 = 64 * 1024;

fn read_bounded(path: &Path, limit: u64) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > limit {
        return None;
    }
    let mut content = String::new();
    file.take(limit + 1).read_to_string(&mut content).ok()?;
    (content.len() as u64 <= limit).then_some(content)
}

fn ordinary_oauth_auth(auth: &Value) -> bool {
    if auth.get("auth_mode").and_then(Value::as_str) != Some("chatgpt")
        || auth.get("OPENAI_API_KEY").is_some_and(|key| !key.is_null())
        || auth.get("agent_identity").is_some_and(|key| !key.is_null())
        || auth
            .get("personal_access_token")
            .is_some_and(|key| !key.is_null())
    {
        return false;
    }
    ["id_token", "access_token", "refresh_token"]
        .iter()
        .all(|key| {
            auth.get("tokens")
                .and_then(|tokens| tokens.get(key))
                .and_then(Value::as_str)
                .is_some_and(|token| !token.trim().is_empty())
        })
}

fn is_loopback_bridge_url(raw: &str) -> bool {
    if raw.split_once("://").is_none_or(|(_, rest)| {
        rest.split('/')
            .next()
            .is_some_and(|authority| authority.contains('@'))
    }) {
        return false;
    }
    let Ok(url) = url::Url::parse(raw) else {
        return false;
    };
    let loopback = match url.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        Some(url::Host::Domain(host)) => host.eq_ignore_ascii_case("localhost"),
        None => false,
    };
    url.scheme() == "http"
        && loopback
        && url.port().is_some()
        && url.path() == "/v1"
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
}

fn configured_loopback_endpoint(config_path: &Path) -> Option<(String, bool)> {
    let content = read_bounded(config_path, MAX_CONFIG_BYTES)?;
    let has_integration_marker = content
        .lines()
        .any(|line| line.trim() == MANAGED_ROUTE_COMMENT);
    let doc = crate::modules::codex_config_format::read_codex_config_doc_from_str(&content).ok()?;
    // A selected custom provider owns its endpoint. A top-level override
    // left beside it is not the route used by this OAuth profile.
    if doc
        .get("model_provider")
        .is_some_and(|item| item.as_str().map(str::trim) != Some("openai"))
    {
        return None;
    }
    let endpoint = doc.get("openai_base_url")?.as_str()?.trim();
    if !is_loopback_bridge_url(endpoint) {
        return None;
    }
    Some((endpoint.to_owned(), has_integration_marker))
}

fn matching_bridge_journal(config_path: &Path, journal_path: &Path, endpoint: &str) -> Option<()> {
    let journal: Value =
        serde_json::from_str(&read_bounded(journal_path, MAX_JOURNAL_BYTES)?).ok()?;
    if journal.get("active").and_then(Value::as_bool) != Some(true)
        || journal.get("installed")?.get("openai_base_url")?.as_str()? != endpoint
    {
        return None;
    }
    let journal_config = Path::new(journal.get("configPath")?.as_str()?);
    if !journal_config.is_absolute()
        || std::fs::canonicalize(journal_config).ok()? != std::fs::canonicalize(config_path).ok()?
    {
        return None;
    }
    Some(())
}

pub(super) fn preserved_url(
    profile: &Path,
    incoming: &CodexAccount,
    existing_auth: Option<&Value>,
) -> Option<String> {
    let journal = dirs::home_dir()
        .map(|home| home.join(".codex-chatgpt-web/codex/integration-journal.json"));
    preserved_url_at(profile, incoming, existing_auth, journal.as_deref())
}

fn preserved_url_at(
    profile: &Path,
    incoming: &CodexAccount,
    existing_auth: Option<&Value>,
    journal: Option<&Path>,
) -> Option<String> {
    if incoming.is_api_key_auth()
        || incoming.is_agent_identity_auth()
        || incoming.is_web_session_auth()
        || incoming.tokens.access_token.trim().is_empty()
        || incoming.tokens.id_token.trim().is_empty()
        || incoming
            .tokens
            .refresh_token
            .as_deref()
            .is_none_or(|token| token.trim().is_empty())
        || !existing_auth.is_some_and(ordinary_oauth_auth)
    {
        return None;
    }
    let config_path = profile.join("config.toml");
    let (endpoint, has_integration_marker) = configured_loopback_endpoint(&config_path)?;
    let has_matching_journal = journal.is_some_and(|path| {
        matching_bridge_journal(&config_path, path, &endpoint).is_some()
    });
    // Marked launcher routes require a journal. A launcher with a matching
    // journal but missing marker also remains subject to that policy.
    (has_integration_marker == has_matching_journal).then_some(endpoint)
}
