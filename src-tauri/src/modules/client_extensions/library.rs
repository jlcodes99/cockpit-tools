//! Cockpit-owned copies and the fingerprints last deployed to each target.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::mcp_manager::McpServerSpec;
use crate::modules::{account, atomic_write};

pub(super) const SOURCE_ID: &str = "cockpit:library";

type Deployments = BTreeMap<String, BTreeMap<String, String>>;

#[derive(Clone, Copy)]
pub(super) enum ExtensionKind {
    Mcp,
    Skill,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct ExtensionLibrary {
    pub mcp: BTreeMap<String, McpServerSpec>,
    mcp_deployments: Deployments,
    skill_deployments: Deployments,
}

pub(super) fn root() -> Result<PathBuf, String> {
    Ok(account::get_data_dir()?.join("client-extensions"))
}

pub(super) fn skills_dir() -> Result<PathBuf, String> {
    Ok(root()?.join("skills"))
}

impl ExtensionLibrary {
    pub fn load() -> Result<Self, String> {
        Self::read(&root()?.join("library.json"))
    }

    fn read(path: &Path) -> Result<Self, String> {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|error| format!("{}: {error}", path.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("{}: {error}", path.display())),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        self.write(&root()?.join("library.json"))
    }

    fn write(&self, path: &Path) -> Result<(), String> {
        let content = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        atomic_write::write_secret_string_atomic(path, &content)
    }

    fn deployments(&mut self, kind: ExtensionKind) -> &mut Deployments {
        match kind {
            ExtensionKind::Mcp => &mut self.mcp_deployments,
            ExtensionKind::Skill => &mut self.skill_deployments,
        }
    }

    pub fn record(
        &mut self,
        kind: ExtensionKind,
        entry_id: &str,
        target_id: &str,
        fingerprint: &str,
    ) {
        self.deployments(kind)
            .entry(entry_id.to_owned())
            .or_default()
            .insert(target_id.to_owned(), fingerprint.to_owned());
    }

    pub fn remove_entry(&mut self, kind: ExtensionKind, entry_id: &str) {
        self.deployments(kind).remove(entry_id);
    }

    pub fn is_pending(
        &self,
        kind: ExtensionKind,
        entry_id: &str,
        target_id: &str,
        observed: &str,
        desired: &str,
    ) -> bool {
        let deployments = match kind {
            ExtensionKind::Mcp => &self.mcp_deployments,
            ExtensionKind::Skill => &self.skill_deployments,
        };
        observed != desired
            && deployments
                .get(entry_id)
                .and_then(|targets| targets.get(target_id))
                .is_some_and(|last| last == observed)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TargetSyncError {
    pub target_id: String,
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_library_distinguishes_library_edits_from_client_edits() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        let mut library = ExtensionLibrary::read(&path).unwrap();
        library
            .mcp
            .insert("server".into(), McpServerSpec::default());
        library.record(ExtensionKind::Mcp, "server", "codex:work", "first");
        library.write(&path).unwrap();

        let saved = ExtensionLibrary::read(&path).unwrap();
        assert!(saved.mcp.contains_key("server"));
        assert!(saved.is_pending(
            ExtensionKind::Mcp,
            "server",
            "codex:work",
            "first",
            "second"
        ));
        assert!(!saved.is_pending(
            ExtensionKind::Mcp,
            "server",
            "codex:work",
            "manual",
            "second"
        ));
        assert!(!saved.is_pending(
            ExtensionKind::Mcp,
            "server",
            "codex:test",
            "first",
            "second"
        ));
    }
}
