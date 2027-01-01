//! The same per-CODEX_HOME credential namespace as the desktop projection.
use super::{fs, Digest, Path, Sha256};
use serde_json::Value;

pub(super) const NO_SECRET_SERVICE: &str = "CODEX_AUTH_NO_SECRET_SERVICE";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    File,
    Auto,
    Keyring,
    Ephemeral,
}

impl Mode {
    pub(super) fn from_doc(doc: &toml_edit::Document) -> Self {
        match doc
            .get("cli_auth_credentials_store")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "keyring" => Self::Keyring,
            "auto" => Self::Auto,
            "ephemeral" => Self::Ephemeral,
            _ => Self::File,
        }
    }
}

pub(super) trait Credentials {
    fn read(&self, dir: &Path) -> Result<Option<Value>, String>;
    fn set(&self, dir: &Path, auth: Option<&Value>) -> Result<(), String>;
}

pub(super) struct System;

#[cfg(not(windows))]
fn entry(dir: &Path) -> Result<keyring::Entry, String> {
    let canonical = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let digest = format!(
        "{:x}",
        Sha256::digest(canonical.to_string_lossy().as_bytes())
    );
    keyring::Entry::new("Codex Auth", &format!("cli|{}", &digest[..16]))
        .map_err(|_| "CODEX_AUTH_KEYRING_UNAVAILABLE".to_string())
}

#[cfg(not(windows))]
impl Credentials for System {
    fn read(&self, dir: &Path) -> Result<Option<Value>, String> {
        match entry(dir)?.get_password() {
            Ok(raw) if raw.trim().is_empty() => Ok(None),
            Ok(raw) => serde_json::from_str(&raw)
                .map(Some)
                .map_err(|_| "CODEX_AUTH_SECRETS_INVALID".to_string()),
            Err(keyring::Error::NoEntry) => Ok(None),
            #[cfg(target_os = "linux")]
            Err(keyring::Error::PlatformFailure(cause))
                if matches!(
                    cause.downcast_ref::<secret_service::Error>(),
                    Some(secret_service::Error::Unavailable)
                ) =>
            {
                Err(NO_SECRET_SERVICE.into())
            }
            Err(_) => Err("CODEX_AUTH_KEYRING_UNAVAILABLE".into()),
        }
    }

    fn set(&self, dir: &Path, auth: Option<&Value>) -> Result<(), String> {
        let entry = entry(dir)?;
        if let Some(auth) = auth {
            entry
                .set_password(&auth.to_string())
                .map_err(|_| "CODEX_AUTH_KEYRING_WRITE_FAILED".into())
        } else {
            match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(_) => Err("CODEX_AUTH_KEYRING_DELETE_FAILED".into()),
            }
        }
    }
}

#[cfg(windows)]
use super::{get_config_toml_path, PathBuf};
#[cfg(windows)]
fn parse_windows_credentials_config(
    raw: &str,
) -> Result<toml_edit::Document, toml_edit::TomlError> {
    raw.trim_start_matches('\u{feff}').parse()
}

#[cfg(windows)]
include!("../../../../src-tauri/src/modules/codex_account_windows_auth_store.rs");

#[cfg(windows)]
impl Credentials for System {
    fn read(&self, dir: &Path) -> Result<Option<Value>, String> {
        windows_auth_store::read(dir)
    }

    fn set(&self, dir: &Path, auth: Option<&Value>) -> Result<(), String> {
        match auth {
            Some(value) => windows_auth_store::write(dir, value),
            None => windows_auth_store::clear_login(dir),
        }
    }
}
