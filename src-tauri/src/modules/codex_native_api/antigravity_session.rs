//! Durable identity and committed history for an isolated ACP session.
use std::{
    io::Read,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::contract::ServiceError;

// The checkpoint stores a digest per item. Allow long tool-heavy transcripts
// up to the same node budget as an incoming Responses history.
const CHECKPOINT_LIMIT: u64 = 16 * 1024 * 1024;

#[derive(Clone)]
pub(super) struct SessionFiles {
    pub dir: PathBuf,
}

// A cursor belongs to this caller and thread. A completed native session
// can move between authorized accounts on the same platform.
#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Cursor {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_owner: Option<String>,
    pub account_id: String,
    pub source_generation: String,
    pub session_id: String,
    pub count: usize,
    pub prefix: String,
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Checkpoint {
    // Preserve the CLI's workspace key independently of its login profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_owner: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cursors: Vec<Cursor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capsule_owner: Option<String>,
    // Bounded encrypted history, only for shared pool responses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pool_history: Option<String>,
    #[serde(default)]
    pub context: super::acp_usage::ContextGauge,
    pub account_id: String,
    pub model: String,
    pub source_generation: String,
    pub session_id: String,
    pub history: Vec<Value>,
    pub latest_response: Option<String>,
    pub incomplete: bool,
    #[serde(default)]
    pub active_turn: Option<ActiveTurn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_step: Option<ToolStep>,
}

// Only public call IDs and positions in the hashed transcript go to disk.
#[derive(Clone, Deserialize, Serialize)]
pub(super) struct ToolStep {
    pub history_len: usize,
    pub calls: Vec<String>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct ActiveTurn {
    pub id: Option<String>,
    pub user_digest: String,
    pub occurrences: usize,
}

impl SessionFiles {
    pub fn new(root: &Path, caller: &str, thread: &str) -> Self {
        let key = Sha256::digest(json!([caller, thread]).to_string().as_bytes());
        Self {
            dir: root.join(format!("{key:x}")),
        }
    }

    pub fn response_path(root: &Path, caller: &str, response: &str) -> PathBuf {
        let key = Sha256::digest(json!([caller, response]).to_string().as_bytes());
        root.join("responses").join(format!("{key:x}"))
    }

    pub async fn remember_response(&self, caller: &str, thread: &str, response: &str) -> Result<(), ServiceError> {
        let root = self.dir.parent().ok_or_else(storage_error)?;
        let path = Self::response_path(root, caller, response);
        let current = self.dir.join("response-index");
        let thread = thread.to_owned();
        tokio::task::spawn_blocking(move || {
            let name = path.file_name().and_then(|v| v.to_str()).ok_or_else(storage_error)?;
            let prior = match std::fs::read_to_string(&current) {
                Ok(old) => Some(old),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(_) => return Err(storage_error()),
            };
            if prior.as_deref() == Some(name) && path.exists() { return Ok(()); }
            crate::modules::atomic_write::write_secret_string_atomic(&path, &thread).map_err(|_| storage_error())?;
            crate::modules::atomic_write::write_secret_string_atomic(&current, name).map_err(|_| storage_error())?;
            // Only the latest response can continue this checkpoint.
            if let Some(old) = prior.filter(|v| v != name && v.len() == 64 && v.bytes().all(|c| c.is_ascii_hexdigit())) {
                if let Err(e) = std::fs::remove_file(path.with_file_name(old)) {
                    if e.kind() != std::io::ErrorKind::NotFound {
                        crate::modules::logger::log_warn("Unable to retire an old ACP response reference");
                    }
                }
            }
            Ok(())
        }).await.map_err(|_| storage_error())?
    }

    pub fn profile_root(&self, account_id: &str) -> PathBuf {
        let key = Sha256::digest(account_id.as_bytes());
        self.dir.join(format!("{key:x}"))
    }

    pub async fn clear_rejected_start(&self) -> Result<(), ServiceError> {
        let path = self.dir.join("checkpoint.json");
        tokio::fs::remove_file(path)
            .await
            .or_else(|error| {
                if error.kind() == std::io::ErrorKind::NotFound {
                    Ok(())
                } else {
                    Err(error)
                }
            })
            .map_err(|_| storage_error())
    }

    pub async fn read(&self) -> Result<Option<Checkpoint>, ServiceError> {
        let path = self.dir.join("checkpoint.json");
        tokio::task::spawn_blocking(move || {
            let file = match std::fs::File::open(path) {
                Ok(file) => file,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(_) => return Err(storage_error()),
            };
            let mut bytes = Vec::new();
            file.take(CHECKPOINT_LIMIT + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| storage_error())?;
            if bytes.len() as u64 > CHECKPOINT_LIMIT {
                return Err(storage_error());
            }
            serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|_| storage_error())
        })
        .await
        .map_err(|_| storage_error())?
    }

    pub async fn write(&self, state: Checkpoint) -> Result<(), ServiceError> {
        let path = self.dir.join("checkpoint.json");
        tokio::task::spawn_blocking(move || {
            let bytes = serde_json::to_string(&state).map_err(|_| storage_error())?;
            if bytes.len() as u64 > CHECKPOINT_LIMIT {
                return Err(storage_error());
            }
            crate::modules::atomic_write::write_secret_string_atomic(&path, &bytes)
                .map_err(|_| storage_error())
        })
        .await
        .map_err(|_| storage_error())?
    }
}

pub(super) fn storage_error() -> ServiceError {
    ServiceError::new(
        503,
        "acp_checkpoint_unavailable",
        "Unable to read or save the ACP session checkpoint",
    )
}

pub(super) fn interrupted(antigravity: bool) -> ServiceError {
    if !antigravity {
        return ServiceError::new(
            409, "workbuddy_acp_turn_interrupted",
            "The previous WorkBuddy turn was interrupted. Send a new user message to continue this Codex thread.",
        );
    }
    ServiceError::new(
        409, "antigravity_acp_turn_interrupted",
        "The previous Antigravity turn was interrupted. Send a new user message to continue this Codex thread.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn antigravity_checkpoint_retains_session_across_registry_restart_and_scopes_owner() {
        let root = tempfile::tempdir().unwrap();
        let before = SessionFiles::new(root.path(), "caller", "thread");
        std::fs::create_dir(&before.dir).unwrap();
        before
            .write(Checkpoint {
                workspace_owner: None,
                cursors: vec![], capsule_owner: None,
                pool_history: None,
                context: Default::default(),
                account_id: "ag-account".into(),
                model: "gemini".into(),
                source_generation: "source".into(),
                session_id: "agy-session".into(),
                history: vec![json!("hash")],
                latest_response: Some("resp".into()),
                incomplete: false,
                active_turn: None,
                tool_step: None,
            })
            .await
            .unwrap();
        let after = SessionFiles::new(root.path(), "caller", "thread");
        let recovered = after.read().await.unwrap().unwrap();
        assert_eq!(recovered.session_id, "agy-session");
        assert_eq!(recovered.latest_response.as_deref(), Some("resp"));
        assert!(!recovered.incomplete);
        assert!(SessionFiles::new(root.path(), "different-caller", "thread")
            .read()
            .await
            .unwrap()
            .is_none());
        assert!(SessionFiles::new(root.path(), "caller", "different-thread")
            .read()
            .await
            .unwrap()
            .is_none());
        after
            .write(Checkpoint {
                incomplete: true,
                ..recovered
            })
            .await
            .unwrap();
        assert!(after.read().await.unwrap().unwrap().incomplete);
    }
}
