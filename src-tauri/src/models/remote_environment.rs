use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteAgentKind {
    Codex,
    Claude,
    Antigravity,
}

impl RemoteAgentKind {
    pub const ALL: [RemoteAgentKind; 3] = [
        RemoteAgentKind::Codex,
        RemoteAgentKind::Claude,
        RemoteAgentKind::Antigravity,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            RemoteAgentKind::Codex => "codex",
            RemoteAgentKind::Claude => "claude",
            RemoteAgentKind::Antigravity => "antigravity",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RemoteSshAuth {
    Agent,
    PrivateKeyFile { path: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum RemoteSshConnection {
    SshConfigHost {
        host_alias: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        config_file: Option<String>,
    },
    Direct {
        host: String,
        port: u16,
        username: String,
        auth: RemoteSshAuth,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteAgentPaths {
    pub codex_home: String,
    pub claude_home: String,
    pub antigravity_home: String,
}

impl Default for RemoteAgentPaths {
    fn default() -> Self {
        Self {
            codex_home: "~/.codex".to_string(),
            claude_home: "~/.claude".to_string(),
            antigravity_home: "~/.gemini".to_string(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteAgentState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_account_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_account_key: Option<String>,
    #[serde(default)]
    pub unmanaged_detected: bool,
    #[serde(default)]
    pub installed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_probed_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_switched_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteEnvironment {
    pub id: String,
    pub name: String,
    pub connection: RemoteSshConnection,
    #[serde(default)]
    pub agent_paths: RemoteAgentPaths,
    #[serde(default)]
    pub agent_states: BTreeMap<RemoteAgentKind, RemoteAgentState>,
    #[serde(default)]
    pub bound_accounts: BTreeMap<RemoteAgentKind, Vec<String>>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteEnvironmentStore {
    pub version: String,
    pub environments: Vec<RemoteEnvironment>,
}

impl Default for RemoteEnvironmentStore {
    fn default() -> Self {
        Self {
            version: "1".to_string(),
            environments: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteEnvironmentDraft {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    pub connection: RemoteSshConnection,
    #[serde(default)]
    pub agent_paths: RemoteAgentPaths,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshConfigHostEntry {
    pub alias: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hostname: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_jump: Option<String>,
    pub config_file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteConnectionTestResult {
    pub ok: bool,
    pub hostname: Option<String>,
    pub os: Option<String>,
    pub arch: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteAgentProbeResult {
    pub environment_id: String,
    pub agent: RemoteAgentKind,
    pub state: RemoteAgentState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteAgentSwitchResult {
    pub environment_id: String,
    pub environment_name: String,
    pub agent: RemoteAgentKind,
    pub account_id: String,
    pub account_label: String,
    pub state: RemoteAgentState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_save_error: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteAgentImportResult {
    pub environment_id: String,
    pub agent: RemoteAgentKind,
    pub account_id: String,
    pub account_label: String,
    pub state: RemoteAgentState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_save_error: Option<String>,
}
