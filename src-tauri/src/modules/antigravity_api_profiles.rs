//! Gemini API cards have no Google identity. Keep them out of the OAuth index,
//! quota refresh, account export and shared credential writers.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::account::isolated_cli;
use super::account_file_crypto::lock_account_file_for_write;
use super::atomic_write::write_secret_string_atomic;
use super::secure_account_storage::LocalVaultCipher;
use crate::commands::account::cli_launch::ISOLATED_UNSET;

const FILE: &str = "antigravity_api_profiles.json";
const STORE: &str = "antigravity-api-profiles-v1";
const LAUNCH: &str = "antigravity-api-launch-v1";
pub(crate) const FAILED: &str = "ANTIGRAVITY_API_PROFILE_FAILED";
pub(crate) const RUN_ARG: &str = "--internal-antigravity-api-cli";

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Card {
    // Rotate the handle on edit so stale dialogs and launches fail closed.
    id: String,
    name: String,
    base_url: String,
    model: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Draft {
    id: Option<String>,
    name: String,
    base_url: String,
    model: String,
    api_key: String,
}

#[derive(Serialize, Deserialize)]
struct Profile {
    home_id: String,
    card: Card,
    api_key: String,
}

fn read(data: &Path) -> Result<Vec<Profile>, String> {
    let raw = match fs::read_to_string(data.join(FILE)) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(_) => return Err(FAILED.into()),
    };
    LocalVaultCipher::open(data, false)
        .and_then(|vault| vault.unseal(STORE, &raw))
        .map_err(|_| FAILED.into())
}

fn cards(profiles: Vec<Profile>) -> Vec<Card> {
    profiles.into_iter().map(|p| p.card).collect()
}

pub(crate) fn list(data: &Path) -> Result<Vec<Card>, String> {
    read(data).map(cards)
}

fn update(
    data: &Path,
    change: impl FnOnce(&mut Vec<Profile>) -> Result<(), String>,
) -> Result<Vec<Card>, String> {
    let path = data.join(FILE);
    let _lock = lock_account_file_for_write(&path).map_err(|_| FAILED)?;
    let mut profiles = read(data)?;
    change(&mut profiles)?;
    LocalVaultCipher::open(data, true)
        .and_then(|vault| vault.seal(STORE, &profiles))
        .and_then(|value| write_secret_string_atomic(&path, &value))
        .map_err(|_| FAILED)?;
    Ok(cards(profiles))
}

fn endpoint(input: &str) -> Result<String, String> {
    const INVALID: &str = "ANTIGRAVITY_API_INVALID_URL";
    let input = input.trim();
    if input.is_empty() {
        return Ok(String::new());
    }
    let url = url::Url::parse(input).map_err(|_| INVALID)?;
    let local = match url.host() {
        Some(url::Host::Domain(name)) => name == "localhost",
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => return Err(INVALID.into()),
    };
    if !(url.scheme() == "https" || (url.scheme() == "http" && local))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || input.contains(['\\', '@'])
        || input.contains(char::is_whitespace)
        || input.contains(char::is_control)
    {
        return Err(INVALID.into());
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

pub(crate) fn save(data: &Path, draft: Draft) -> Result<Vec<Card>, String> {
    let base_url = endpoint(&draft.base_url)?;
    let name = draft.name.trim();
    let model = draft.model.trim();
    let key = draft.api_key.trim();
    // agy accepts model URLs as well as names. Only the reviewed Base URL
    // may route this key, even when the user edits just the model.
    if name.is_empty()
        || name.contains(char::is_control)
        || model.contains(char::is_control)
        || model.contains([':', '/', '\\'])
        || model.starts_with('-')
        || key.contains(char::is_whitespace)
        || key.contains(char::is_control)
    {
        return Err("ANTIGRAVITY_API_INVALID_FIELDS".into());
    }
    let card = Card {
        id: Uuid::new_v4().to_string(),
        name: name.into(),
        base_url,
        model: model.into(),
    };
    update(data, |profiles| {
        if let Some(id) = draft.id {
            let saved = profiles
                .iter_mut()
                .find(|p| p.card.id == id)
                .ok_or(FAILED)?;
            if key.is_empty() && saved.card.base_url != card.base_url {
                return Err("ANTIGRAVITY_API_KEY_REQUIRED".into());
            }
            if !key.is_empty() {
                saved.api_key = key.into();
            }
            saved.card = card;
        } else {
            if key.is_empty() {
                return Err("ANTIGRAVITY_API_KEY_REQUIRED".into());
            }
            profiles.push(Profile {
                home_id: Uuid::new_v4().to_string(),
                card,
                api_key: key.into(),
            });
        }
        Ok(())
    })
}

pub(crate) fn delete(data: &Path, id: &str) -> Result<Vec<Card>, String> {
    update(data, |profiles| {
        let index = profiles
            .iter()
            .position(|p| p.card.id == id)
            .ok_or(FAILED)?;
        profiles.remove(index);
        Ok(())
    })
}

fn lookup(data: &Path, id: &str) -> Result<Profile, String> {
    read(data)?
        .into_iter()
        .find(|p| p.card.id == id)
        .ok_or_else(|| FAILED.into())
}

// The terminal may record its entire command. Authenticate the exact executable
// selected by the GUI without putting a key (even an encrypted key) in that command.
#[derive(Serialize, Deserialize)]
struct Launch {
    id: String,
    binary: PathBuf,
    expires: SystemTime,
}

pub(crate) fn prepare(data: &Path, id: String, binary: PathBuf) -> Result<String, String> {
    let profile = lookup(data, &id)?;
    isolated_cli::api_home(data, &profile.home_id)?;
    let launch = Launch {
        id,
        binary,
        expires: SystemTime::now() + Duration::from_secs(90),
    };
    LocalVaultCipher::open(data, false)
        .and_then(|vault| vault.seal(LAUNCH, &launch))
        .map(|value| URL_SAFE_NO_PAD.encode(value))
        .map_err(|_| FAILED.into())
}

fn command(data: &Path, sealed: &str) -> Result<Command, String> {
    let bytes = URL_SAFE_NO_PAD.decode(sealed).map_err(|_| FAILED)?;
    let sealed = std::str::from_utf8(&bytes).map_err(|_| FAILED)?;
    let launch: Launch = LocalVaultCipher::open(data, false)
        .and_then(|vault| vault.unseal(LAUNCH, sealed))
        .map_err(|_| FAILED)?;
    if SystemTime::now() > launch.expires || !launch.binary.is_absolute() {
        return Err(FAILED.into());
    }
    let profile = lookup(data, &launch.id)?;
    let home = isolated_cli::api_home(data, &profile.home_id)?;
    let mut cmd = Command::new(launch.binary);
    for key in ISOLATED_UNSET {
        cmd.env_remove(key);
    }
    cmd.env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("GEMINI_HOME", home.join(".gemini"))
        .env(isolated_cli::FORCE_PROFILE_TOKEN, "1")
        .env("GEMINI_API_KEY", profile.api_key)
        .args(["--settings", r#"{"modelProvider":"gemini"}"#]);
    if !profile.card.base_url.is_empty() {
        cmd.env("GOOGLE_GEMINI_BASE_URL", profile.card.base_url);
    }
    if !profile.card.model.is_empty() {
        cmd.arg("--model").arg(profile.card.model);
    }
    Ok(cmd)
}

pub(crate) fn run(data: &Path, sealed: &str) -> Result<i32, String> {
    let mut cmd = command(data, sealed)?;
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let _ = cmd.exec();
        Err(FAILED.into())
    }
    #[cfg(windows)]
    {
        // The GUI executable has no standard console handles of its own.
        let console = |name| {
            fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(name)
                .map_err(|_| FAILED)
        };
        cmd.stdin(console("CONIN$")?)
            .stdout(console("CONOUT$")?)
            .stderr(console("CONOUT$")?);
        cmd.status()
            .map(|s| s.code().unwrap_or(1))
            .map_err(|_| FAILED.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> Draft {
        Draft {
            id: None,
            name: "Gateway".into(),
            base_url: "https://example.invalid/gemini/".into(),
            api_key: "fixture-only-key".into(),
            model: "Gemini 3.8 Flash (High)".into(),
        }
    }

    #[test]
    fn encrypted_crud_redacts_keys_and_rejects_stale_edits() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        assert!(list(data).unwrap().is_empty());
        assert!(!data.join(FILE).exists());
        let first = save(data, draft()).unwrap().remove(0);
        let raw = fs::read_to_string(data.join(FILE)).unwrap();
        assert!(!raw.contains("fixture-only-key") && !raw.contains("Gateway"));
        let public = serde_json::to_string(&list(data).unwrap()).unwrap();
        assert!(!public.contains("fixture-only-key") && !public.contains("apiKey"));
        let mut edit = draft();
        edit.id = Some(first.id.clone());
        edit.api_key.clear();
        edit.name = "New name".into();
        let updated = save(data, edit).unwrap().remove(0);
        assert_eq!(updated.name, "New name");
        assert_eq!(
            lookup(data, &updated.id).unwrap().api_key,
            "fixture-only-key"
        );
        assert!(delete(data, &first.id).is_err());
        assert!(delete(data, &updated.id).unwrap().is_empty());
        assert!(!data.join(format!("{FILE}.bak")).exists());
        fs::write(data.join(FILE), "invalid").unwrap();
        assert!(save(data, draft()).is_err());
        assert_eq!(fs::read_to_string(data.join(FILE)).unwrap(), "invalid");
    }

    #[test]
    fn permits_only_trusted_url_shapes_and_requires_a_new_key_when_rerouting() {
        for url in [
            "",
            "https://example.invalid",
            "http://127.0.0.1:8080/path",
            "http://[::1]",
            "http://localhost",
        ] {
            assert!(endpoint(url).is_ok(), "{url}");
        }
        for url in [
            "http://example.invalid",
            "file:///tmp",
            "https://user:pass@example.invalid",
            "https://host/?key=x",
            "https://a/#b",
            "https://a\nb",
            "http://localhost.example.invalid",
        ] {
            assert!(endpoint(url).is_err(), "{url}");
        }
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        assert!(save(
            data,
            Draft {
                api_key: String::new(),
                ..draft()
            }
        )
        .is_err());
        assert!(save(
            data,
            Draft {
                model: "gemini-api://evil.invalid/models/foo".into(),
                ..draft()
            }
        )
        .is_err());
        let id = save(data, draft()).unwrap().remove(0).id;
        let change = |key: &str| Draft {
            id: Some(id.clone()),
            api_key: key.into(),
            base_url: String::new(),
            ..draft()
        };
        assert_eq!(
            save(data, change("")).err().unwrap(),
            "ANTIGRAVITY_API_KEY_REQUIRED"
        );
        let updated = save(data, change("replacement")).unwrap().remove(0);
        assert_eq!(lookup(data, &updated.id).unwrap().api_key, "replacement");
    }

    #[test]
    fn launch_is_bound_to_the_checked_binary_and_current_card_and_only_sets_child_auth() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        let binary = data.join("agy");
        let id = save(data, draft()).unwrap().remove(0).id;
        let launch = prepare(data, id.clone(), binary.clone()).unwrap();
        assert!(!launch.contains(char::is_whitespace));
        let decoded = URL_SAFE_NO_PAD.decode(&launch).unwrap();
        let request: serde_json::Value = LocalVaultCipher::open(data, false)
            .unwrap()
            .unseal(LAUNCH, std::str::from_utf8(&decoded).unwrap())
            .unwrap();
        assert!(!request.to_string().contains("fixture-only-key"));
        assert!(command(data, &format!("{launch}x")).is_err());
        let expired = Launch {
            id: id.clone(),
            binary: binary.clone(),
            expires: SystemTime::UNIX_EPOCH,
        };
        let stale = LocalVaultCipher::open(data, false)
            .unwrap()
            .seal(LAUNCH, &expired)
            .unwrap();
        assert!(command(data, &URL_SAFE_NO_PAD.encode(stale)).is_err());
        let cmd = command(data, &launch).unwrap();
        assert_eq!(cmd.get_program(), binary);
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            [
                "--settings",
                r#"{"modelProvider":"gemini"}"#,
                "--model",
                "Gemini 3.8 Flash (High)"
            ]
        );
        let env = |cmd: &Command, key: &str| {
            cmd.get_envs()
                .find(|(k, _)| k == &key)
                .map(|(_, v)| v.map(|s| s.to_string_lossy().into_owned()))
                .unwrap()
        };
        assert_eq!(
            env(&cmd, "GEMINI_API_KEY").as_deref(),
            Some("fixture-only-key")
        );
        assert_eq!(env(&cmd, "GOOGLE_API_KEY"), None);
        assert_eq!(env(&cmd, "AGY_ADC_AUTH"), None);
        assert_eq!(
            env(&cmd, "GOOGLE_GEMINI_BASE_URL").as_deref(),
            Some("https://example.invalid/gemini")
        );
        let other = save(
            data,
            Draft {
                base_url: String::new(),
                model: String::new(),
                ..draft()
            },
        )
        .unwrap()
        .pop()
        .unwrap();
        let second = command(data, &prepare(data, other.id, binary).unwrap()).unwrap();
        assert_eq!(env(&second, "GOOGLE_GEMINI_BASE_URL"), None);
        assert_eq!(second.get_args().count(), 2);
        assert_ne!(env(&cmd, "HOME"), env(&second, "HOME"));
        assert!(!data.join(".gemini").exists());
        assert!(!data.join("accounts.json").exists());
        delete(data, &id).unwrap();
        assert!(command(data, &launch).is_err());
    }
}
