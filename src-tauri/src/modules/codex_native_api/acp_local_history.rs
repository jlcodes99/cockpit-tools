//! Only a Cockpit-managed local Codex profile can contribute prior messages.
//! The caller's API key, routing permissions and protocol IDs remain unchanged.
use super::{contract::ServiceError, server::AppState};
use aes_gcm::{
    aead::{rand_core::RngCore, Aead, KeyInit, OsRng, Payload},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, LazyLock},
    time::Duration,
};
use tokio::sync::Semaphore;

mod permissions;
mod rollout;

// The token suffix also makes the desktop diagnostics sanitizer redact it.
pub(crate) const PROFILE_HEADER: &str = "x-cockpit-local-profile-token";
const PREFIX: &str = "v1.";
const GRANT_ERROR: &str = "ACP_LOCAL_PROFILE_GRANT_UNAVAILABLE";

fn api_dir() -> Result<PathBuf, String> {
    Ok(crate::modules::account::get_data_dir()?.join("codex_native_api"))
}

fn cipher(root: &Path, create: bool) -> Result<Aes256Gcm, String> {
    let path = root.join("local-profile.key");
    if create && !path.exists() {
        let mut key = [0; 32];
        OsRng.fill_bytes(&mut key);
        crate::modules::atomic_write::write_secret_string_atomic_if_absent(
            &path,
            &URL_SAFE_NO_PAD.encode(key),
        )?;
    }
    let key = std::fs::read(path).map_err(|_| GRANT_ERROR)?;
    let key = URL_SAFE_NO_PAD.decode(key).map_err(|_| GRANT_ERROR)?;
    Aes256Gcm::new_from_slice(&key).map_err(|_| GRANT_ERROR.into())
}

// The path comes exclusively from our takeover transaction. Never accept a
// path, directory name, client instance ID or caller-selected root as proof.
pub(crate) fn profile_grant(
    profile: &Path,
    api_key: &str,
    existing: Option<&str>,
) -> Result<String, String> {
    seal(&cipher(&api_dir()?, true)?, profile, api_key, existing)
}

fn seal(
    cipher: &Aes256Gcm,
    home: &Path,
    api_key: &str,
    existing: Option<&str>,
) -> Result<String, String> {
    if let Some(grant) = existing.filter(|v| unseal(cipher, v, api_key).as_deref() == Some(home)) {
        return Ok(grant.to_owned());
    }
    let mut nonce = [0; 12];
    OsRng.fill_bytes(&mut nonce);
    let encrypted = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: home.to_str().ok_or(GRANT_ERROR)?.as_bytes(),
                aad: api_key.as_bytes(),
            },
        )
        .map_err(|_| GRANT_ERROR)?;
    let mut payload = nonce.to_vec();
    payload.extend(encrypted);
    Ok(format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(payload)))
}

fn unseal(cipher: &Aes256Gcm, grant: &str, api_key: &str) -> Option<PathBuf> {
    let data = URL_SAFE_NO_PAD.decode(grant.strip_prefix(PREFIX)?).ok()?;
    if data.len() <= 28 || api_key.is_empty() {
        return None;
    }
    let home = cipher
        .decrypt(
            Nonce::from_slice(&data[..12]),
            Payload {
                msg: &data[12..],
                aad: api_key.as_bytes(),
            },
        )
        .ok()?;
    let home = PathBuf::from(String::from_utf8(home).ok()?);
    home.is_absolute().then_some(home)
}

fn attached(home: &Path, grant: &str, bearer: &str) -> Option<()> {
    // The usual config loader also runs file repairs. Recovery is read-only.
    let config = std::fs::read_to_string(home.join("config.toml")).ok()?;
    let doc = crate::modules::codex_config_format::read_codex_config_doc_from_str(&config).ok()?;
    let name = doc.get("model_provider")?.as_str()?;
    if name != "codex_local_access" {
        return None;
    }
    let provider = doc.get("model_providers")?.get(name)?;
    let base = url::Url::parse(provider.get("base_url")?.as_str()?).ok()?;
    (matches!(base.scheme(), "http" | "https")
        && matches!(base.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
        && provider.get("experimental_bearer_token")?.as_str()? == bearer
        && provider
            .get("http_headers")?
            .get(PROFILE_HEADER)?
            .as_str()?
            == grant)
        .then_some(())
}

fn local_credentials(
    peer: Option<std::net::IpAddr>,
    headers: &axum::http::HeaderMap,
) -> Option<(&str, &str)> {
    // Forwarded and instance headers are caller-controlled. Only the accepted
    // socket establishes locality, including after a WebSocket upgrade.
    if !peer?.is_loopback() {
        return None;
    }
    let grant = headers.get(PROFILE_HEADER)?.to_str().ok()?;
    if !grant.starts_with(PREFIX) {
        return None;
    }
    let (scheme, bearer) = headers
        .get("authorization")?
        .to_str()
        .ok()?
        .split_once(' ')?;
    scheme
        .eq_ignore_ascii_case("bearer")
        .then_some((grant, bearer.trim()))
}

pub(super) async fn resolve(
    state: &AppState,
    peer: Option<std::net::IpAddr>,
    headers: &axum::http::HeaderMap,
    body: &Value,
) -> Option<LocalProfile> {
    let (grant, bearer) = local_credentials(peer, headers)?;
    let (thread, turn) = super::identity::acp_ids(headers, body).ok()?;
    let requests_full_access = super::identity::canonical_metadata(headers, body).ok()?
        .as_ref().is_some_and(permissions::requests_full_access);
    let grant = grant.to_owned();
    let bearer = bearer.to_owned();
    let host = state.host.clone();
    super::blocking::run_prepared(state, move || {
        let validate = || {
            let root = api_dir().ok()?;
            let home = unseal(&cipher(&root, false).ok()?, &grant, &bearer)?;
            if !host.permits_acp_profile(&home) {
                return None;
            }
            attached(&home, &grant, &bearer)?;
            let mut local = LocalProfile::new(home, root);
            local.thread = thread;
            local.turn = turn;
            local.requests_full_access = requests_full_access;
            Some(local)
        };
        Ok(validate())
    })
    .await
    .ok()
    .flatten()
}

#[derive(Clone)]
pub(crate) struct LocalProfile {
    home: PathBuf,
    root: PathBuf,
    scope: String,
    thread: Option<String>,
    turn: Option<String>,
    requests_full_access: bool,
}

impl LocalProfile {
    fn new(home: PathBuf, root: PathBuf) -> Self {
        Self {
            scope: Self::scope_for(&home),
            home,
            root,
            thread: None,
            turn: None,
            requests_full_access: false,
        }
    }

    pub(crate) fn scope_for(home: &Path) -> String {
        let normalized: PathBuf = home.components().collect();
        let hash = Sha256::digest(normalized.as_os_str().as_encoded_bytes());
        format!("local-acp:{hash:x}")
    }

    pub(crate) async fn composer_root(antigravity: bool) -> Option<PathBuf> {
        let root = tokio::time::timeout(
            Duration::from_millis(500),
            tokio::task::spawn_blocking(api_dir),
        )
        .await
        .ok()?
        .ok()?
        .ok()?;
        Some(root.join(Self::sessions_dir(antigravity)))
    }

    pub(crate) fn scope(&self) -> &str {
        &self.scope
    }

    pub(super) fn client_thread(&self, thread: &str) -> Option<uuid::Uuid> {
        self.thread.as_deref().filter(|id| *id == thread)
            .and_then(|id| uuid::Uuid::parse_str(id).ok())
    }

    pub(super) fn switch_activity(&self) -> Option<super::acp_activity::Activity> {
        super::acp_activity::Activity::new(self, self.thread.as_deref()?, "Codex", "")
    }

    pub(crate) fn sessions_root(&self, antigravity: bool) -> PathBuf {
        self.root.join(Self::sessions_dir(antigravity))
    }

    pub(super) fn sessions_dir(antigravity: bool) -> &'static str {
        if antigravity {
            "identity.antigravity-sessions"
        } else if super::workbuddy_cli::separate_sessions() {
            "identity.workbuddy-cli-sessions"
        } else {
            "identity.workbuddy-sessions"
        }
    }

    pub(super) async fn read(
        &self,
        thread: &str,
        body: &Value,
    ) -> Result<Option<Vec<Value>>, ServiceError> {
        if self
            .thread
            .as_deref()
            .is_some_and(|requested| requested != thread)
            || (self.thread.is_none() && body["previous_response_id"].as_str().is_none())
        {
            return Ok(None);
        }
        let Ok(thread) = uuid::Uuid::parse_str(thread) else {
            return Ok(None);
        };
        static IO: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(2)));
        let home = self.home.clone();
        let turn = self.turn.clone();
        let prior = body["previous_response_id"].as_str().map(str::to_owned);
        tokio::time::timeout(Duration::from_secs(4), async move {
            let permit = IO
                .clone()
                .acquire_owned()
                .await
                .map_err(|_| unavailable())?;
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                rollout::read(&home, thread, turn.as_deref(), prior.as_deref())
            })
            .await
            .map_err(|_| unavailable())?
        })
        .await
        .map_err(|_| unavailable())?
    }
}

fn unavailable() -> ServiceError {
    ServiceError::new(
        409,
        "acp_local_history_unavailable",
        "The prior conversation could not be verified. Retry with the full conversation.",
    )
}

#[cfg(test)]
impl LocalProfile {
    pub(crate) fn fixture(home: PathBuf, root: PathBuf, thread: &str) -> Self {
        let mut profile = Self::new(home, root);
        profile.thread = Some(thread.into());
        profile
    }

    pub(crate) fn seed_rollout(&self, thread: &str, items: &[Value]) {
        use serde_json::json;
        let mut lines = vec![
            json!({"type":"session_meta","payload":{"id":thread}}),
            json!({"type":"event_msg","payload":{"type":"task_started","turn_id":"prior"}}),
        ];
        lines.extend(
            items
                .iter()
                .map(|item| json!({"type":"response_item","payload":item})),
        );
        lines
            .push(json!({"type":"event_msg","payload":{"type":"task_complete","turn_id":"prior"}}));
        self.write_fixture(thread, &lines);
    }

    fn write_fixture(&self, thread: &str, lines: &[Value]) -> PathBuf {
        let folder = self.home.join("sessions");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("rollout-2026-12-12T11-00-00-{thread}.jsonl"));
        let db = rusqlite::Connection::open(self.home.join("state_5.sqlite")).unwrap();
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS threads(id TEXT PRIMARY KEY, rollout_path TEXT NOT NULL)",
        )
        .unwrap();
        db.execute(
            "INSERT OR REPLACE INTO threads VALUES(?1,?2)",
            [thread, path.to_str().unwrap()],
        )
        .unwrap();
        std::fs::write(
            &path,
            lines.iter().map(|v| format!("{v}\n")).collect::<String>(),
        )
        .unwrap();
        path
    }
}

#[cfg(test)]
mod tests;
