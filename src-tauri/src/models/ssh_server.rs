use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(from = "SshServerStoreWire")]
pub struct SshServerStore {
    pub version: String,
    pub selected_server_ids: Vec<String>,
    pub servers: Vec<SshServer>,
}

#[derive(Deserialize)]
struct SshServerStoreWire {
    version: String,
    #[serde(default)]
    selected_server_ids: Option<Vec<String>>,
    #[serde(default)]
    selected_server_id: Option<String>,
    servers: Vec<SshServer>,
}

impl From<SshServerStoreWire> for SshServerStore {
    fn from(wire: SshServerStoreWire) -> Self {
        Self {
            version: wire.version,
            // Explicit [] means disabled; only older files lack this field.
            selected_server_ids: wire
                .selected_server_ids
                .unwrap_or_else(|| wire.selected_server_id.into_iter().collect()),
            servers: wire.servers,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshServerList {
    pub selected_server_ids: Vec<String>,
    pub servers: Vec<SshServer>,
}

impl From<SshServerStore> for SshServerList {
    fn from(store: SshServerStore) -> Self {
        Self {
            selected_server_ids: store.selected_server_ids,
            servers: store.servers,
        }
    }
}

impl Default for SshServerStore {
    fn default() -> Self {
        Self {
            version: "2".to_string(),
            selected_server_ids: Vec::new(),
            servers: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshServer {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub codex_home: String,
    pub auth: SshAuthConfig,
    pub sync_on_codex_switch: bool,
    /// #3491: project API-key accounts onto Codex's built-in `openai` provider
    /// (keep `model_provider = "openai"` and set `openai_base_url` to the relay)
    /// so existing remote chats that recorded the built-in provider keep working.
    #[serde(default)]
    pub builtin_openai_relay: bool,
    pub created_at: i64,
    pub updated_at: i64,
    pub last_sync: Option<SshCodexSyncStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SshAuthConfig {
    Agent,
    PrivateKeyFile { path: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshCodexSyncStatus {
    /// Last confirmed daemon and effective profile. A failed tunnel connection
    /// may carry it forward without marking the current sync as verified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daemon_receipt: Option<String>,
    /// Last remote loopback port whose API Service projection was verified on this host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_api_port: Option<u16>,
    pub account_id: String,
    pub account_email: String,
    pub token_generation: u64,
    pub bundle_hash: String,
    pub synced_at: i64,
    pub verified: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshCodexSyncResult {
    pub server_id: String,
    pub server_name: String,
    pub account_id: String,
    pub account_email: String,
    pub token_generation: u64,
    pub bundle_hash: String,
    pub verified: bool,
    pub error: Option<String>,
    pub synced_at: i64,
}

impl SshCodexSyncResult {
    pub(crate) fn succeeded(&self) -> bool {
        self.verified && self.error.is_none()
    }
}
