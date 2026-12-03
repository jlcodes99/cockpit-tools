use super::{switching, SshTarget, SyncConfig, TargetSelection};
use crate::modules::atomic_write;
use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use tauri::{AppHandle, Manager};
use tokio::sync::Mutex;

const MAX_TARGETS: usize = 20;
const STORAGE_ERROR: &str = "ANTIGRAVITY_SSH_CONFIG_STORAGE";
const STALE: &str = "ANTIGRAVITY_SSH_CONFIG_STALE";
const INVALID: &str = "ANTIGRAVITY_SSH_CONFIG_INVALID";
const TARGET_CHANGED: &str = "ANTIGRAVITY_SSH_TARGET_CHANGED";

// Guards config commits and the credential write itself, not discovery or reconnect.
pub(super) static CONFIG_GATE: LazyLock<Arc<Mutex<()>>> =
    LazyLock::new(|| Arc::new(Mutex::new(())));

pub(super) fn path(app: &AppHandle) -> Result<PathBuf, String> {
    // This directory stays local even when the account data root is portable.
    // The account/config backup and WebDAV restore paths do not use it.
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|_| STORAGE_ERROR)?
        .join("antigravity-ssh-sync.json"))
}

fn valid_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn read(path: &Path) -> Result<SyncConfig, String> {
    let contents = match std::fs::read(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(SyncConfig::default()),
        Err(_) => return Err(STORAGE_ERROR.into()),
    };
    let mut config: SyncConfig = serde_json::from_slice(&contents).map_err(|_| STORAGE_ERROR)?;
    let mut ids = HashSet::new();
    if config.targets.len() > MAX_TARGETS
        || !config.targets.iter().all(|target| {
            valid_digest(&target.id) && valid_digest(&target.identity) && ids.insert(&target.id)
        })
    {
        return Err(STORAGE_ERROR.into());
    }
    config.enabled &= !config.targets.is_empty();
    Ok(config)
}

pub(super) async fn load(path: &Path) -> Result<SyncConfig, String> {
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || read(&path))
        .await
        .map_err(|_| STORAGE_ERROR)?
}

fn validate_selection(targets: Vec<TargetSelection>) -> Result<Vec<TargetSelection>, String> {
    if targets.len() > MAX_TARGETS {
        return Err(INVALID.into());
    }
    let mut identities = HashMap::new();
    let mut unique = Vec::with_capacity(targets.len());
    for target in targets {
        if !valid_digest(&target.id) || !valid_digest(&target.identity) {
            return Err(INVALID.into());
        }
        match identities.insert(target.id.clone(), target.identity.clone()) {
            None => unique.push(target),
            Some(identity) if identity == target.identity => {}
            Some(_) => return Err(INVALID.into()),
        }
    }
    Ok(unique)
}

async fn verify_selection(
    saved: &[SshTarget],
    requested: Vec<TargetSelection>,
) -> Result<Vec<SshTarget>, String> {
    let requested = validate_selection(requested)?;
    let retained = |request: &TargetSelection| {
        saved
            .iter()
            .find(|target| target.id == request.id && target.identity == request.identity)
    };
    let new_ids: HashSet<_> = requested
        .iter()
        .filter(|request| retained(request).is_none())
        .map(|request| request.id.clone())
        .collect();
    let verified = if new_ids.is_empty() {
        Vec::new()
    } else {
        switching::discover(Some(&new_ids)).await?
    };
    requested
        .into_iter()
        .map(|request| {
            if let Some(target) = retained(&request) {
                return Ok(target.clone());
            }
            let target = verified
                .iter()
                .find(|target| {
                    target.id == request.id
                        && target.identity.as_deref() == Some(request.identity.as_str())
                })
                .ok_or(TARGET_CHANGED)?;
            Ok(SshTarget {
                id: request.id,
                label: target.label.clone(),
                identity: request.identity,
            })
        })
        .collect()
}

pub(super) async fn save(
    path: &Path,
    revision: String,
    enabled: bool,
    targets: Option<Vec<TargetSelection>>,
) -> Result<SyncConfig, String> {
    let current = load(path).await?;
    if current.revision != revision {
        return Err(STALE.into());
    }
    let targets = match targets {
        Some(targets) => verify_selection(&current.targets, targets).await?,
        None => current.targets.clone(),
    };
    let path = path.to_owned();
    let guard = CONFIG_GATE.clone().lock_owned().await;
    tokio::task::spawn_blocking(move || {
        let _guard = guard;
        commit(&path, current, enabled, targets)
    })
    .await
    .map_err(|_| STORAGE_ERROR)?
}

fn commit(
    path: &Path,
    current: SyncConfig,
    enabled: bool,
    targets: Vec<SshTarget>,
) -> Result<SyncConfig, String> {
    if read(path)? != current {
        return Err(STALE.into());
    }
    let enabled = enabled && !targets.is_empty();
    if enabled == current.enabled && targets == current.targets {
        return Ok(current);
    }
    let next = SyncConfig {
        enabled,
        targets,
        revision: uuid::Uuid::new_v4().to_string(),
    };
    let contents = serde_json::to_string_pretty(&next).map_err(|_| STORAGE_ERROR)?;
    atomic_write::write_secret_string_atomic(path, &contents).map_err(|_| STORAGE_ERROR)?;
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> SshTarget {
        SshTarget {
            id: "a".repeat(64),
            label: "offline.example".into(),
            identity: "b".repeat(64),
        }
    }

    #[tokio::test]
    async fn missing_config_defaults_off_and_disabled_config_keeps_offline_targets() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sync.json");
        let default = load(&path).await.unwrap();
        assert_eq!(default, SyncConfig::default());
        assert_eq!(serde_json::from_str::<SyncConfig>("{}").unwrap(), default);
        let configured = commit(&path, default, true, vec![target()]).unwrap();
        let paused = save(&path, configured.revision, false, None).await.unwrap();
        assert!(!paused.enabled);
        assert_eq!(load(&path).await.unwrap(), paused);
        let resumed = save(&path, paused.revision, true, None).await.unwrap();
        assert!(resumed.enabled);
        assert_eq!(resumed.targets, vec![target()]);
        let removed = save(&path, resumed.revision, true, Some(Vec::new()))
            .await
            .unwrap();
        assert!(!removed.enabled);
        assert!(removed.targets.is_empty());
    }

    #[tokio::test]
    async fn rejects_stale_saves_and_preserves_a_saved_offline_identity() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sync.json");
        let target = target();
        let original = commit(&path, SyncConfig::default(), true, vec![target.clone()]).unwrap();
        let selections = vec![
            TargetSelection {
                id: target.id.clone(),
                identity: target.identity.clone(),
            },
            TargetSelection {
                id: target.id.clone(),
                identity: target.identity.clone(),
            },
        ];
        let paused = save(&path, original.revision.clone(), false, Some(selections))
            .await
            .unwrap();
        assert_eq!(paused.targets, vec![target]);
        assert_eq!(
            save(&path, original.revision, true, None).await,
            Err(STALE.into())
        );
        assert_eq!(load(&path).await.unwrap(), paused);
    }

    #[tokio::test]
    async fn concurrent_config_edits_never_overwrite_a_newer_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sync.json");
        let rev = commit(&path, SyncConfig::default(), true, vec![target()])
            .unwrap()
            .revision;
        let (pause, remove) = tokio::join!(
            save(&path, rev.clone(), false, None),
            save(&path, rev, true, Some(Vec::new())),
        );
        assert_ne!(pause.is_ok(), remove.is_ok());
        let current = load(&path).await.unwrap();
        assert!(!current.enabled);
        assert_eq!(current.targets.len(), usize::from(pause.is_ok()));
    }

    #[test]
    fn rejects_conflicting_or_malformed_selections_and_corrupt_config() {
        let selection = |id: &str, identity: &str| TargetSelection {
            id: id.repeat(64),
            identity: identity.repeat(64),
        };
        assert!(validate_selection(vec![selection("a", "b"), selection("a", "c")]).is_err());
        assert!(validate_selection(vec![selection("a", "z")]).is_err());
        assert!(
            validate_selection((0..=MAX_TARGETS).map(|_| selection("a", "b")).collect()).is_err()
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sync.json");
        std::fs::write(&path, "damaged").unwrap();
        assert_eq!(read(&path), Err(STORAGE_ERROR.into()));
    }
}
