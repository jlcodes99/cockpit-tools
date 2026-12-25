//! The host vault stores the before images and intended hashes. Never
//! deserialize paths for writes: only this profile's three files and backup
//! can participate. Exact post-images make recovery safe to repeat.
use super::*;

const KIND: &str = "codex-wsl-service-pending-v1";

#[derive(Serialize, Deserialize)]
struct Step {
    slot: usize,
    before: Option<String>,
    intended: String,
    #[serde(default)]
    config_fields: Option<[u8; 32]>,
}

// A project, prompt or model preference can change between a crash and
// recovery. Compare the service section and its top-level keys separately.
fn config_fields(value: &Option<String>) -> Option<[u8; 32]> {
    let doc = crate::modules::codex_config_format::read_codex_config_doc_from_str(
        value.as_deref().unwrap_or_default(),
    )
    .ok()?;
    let top = [
        "model_provider",
        "cli_auth_credentials_store",
        "forced_login_method",
        "openai_base_url",
    ]
    .map(|key| doc.get(key).map(ToString::to_string));
    let provider = doc
        .get("model_providers")
        .and_then(|p| p.get(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID))
        .map(ToString::to_string);
    Some(Sha256::digest(serde_json::to_vec(&(top, provider)).ok()?).into())
}

impl Step {
    fn new(slot: usize, before: Option<String>, next: &Option<String>) -> Self {
        Self {
            slot,
            before,
            intended: digest(next),
            config_fields: if slot == 1 { config_fields(next) } else { None },
        }
    }

    fn matches(&self, value: &Option<String>) -> bool {
        digest(value) == self.intended
            || (self.slot == 1
                && self.config_fields.is_some()
                && self.config_fields == config_fields(value))
    }
}

pub(super) fn pending_path(backup: &Path) -> PathBuf {
    backup.with_extension("pending")
}

pub(super) fn acquire(backup: &Path) -> Result<fs::File, String> {
    fs::create_dir_all(backup.parent().ok_or("Missing WSL backup directory")?)
        .map_err(|e| e.to_string())?;
    crate::modules::account_file_crypto::lock_account_file_for_write(backup)
}

fn targets(dir: &Path, backup: &Path) -> [PathBuf; 4] {
    [
        dir.join(NAMES[0]),
        dir.join(NAMES[1]),
        dir.join(NAMES[2]),
        backup.to_owned(),
    ]
}

fn clear(path: &Path, expected: &str) -> Result<(), String> {
    if !replace_private_string_if_matches(path, Some(expected), None)? {
        return Err("WSL recovery record changed".into());
    }
    Ok(())
}

pub(super) fn recover(
    root: &Path,
    dir: &Path,
    backup: &Path,
    current: &impl Fn() -> bool,
) -> Result<(), String> {
    let journal = pending_path(backup);
    let Some(raw) = read(&journal)? else {
        return Ok(());
    };
    let steps: Vec<Step> = LocalVaultCipher::open(root, false)?.unseal(KIND, &raw)?;
    let paths = targets(dir, backup);
    let mut observed = Vec::new();
    for step in &steps {
        let path = paths.get(step.slot).ok_or("Invalid WSL recovery slot")?;
        observed.push((path, step, read(path)?));
    }
    if observed.iter().all(|(_, step, text)| step.matches(text)) {
        return clear(&journal, &raw);
    }
    // The last step of restoration only retires the encrypted backup.
    // Complete it if all profile writes are still in place.
    if let Some(((path, last, actual), profile)) = observed.split_last() {
        if last.slot == 3
            && last.intended.is_empty()
            && *actual == last.before
            && !profile.is_empty()
            && profile.iter().all(|(_, step, text)| step.matches(text))
        {
            if !current() || !replace_private_string_if_matches(path, actual.as_deref(), None)? {
                return Err("WSL recovery superseded; journal retained".into());
            }
            return clear(&journal, &raw);
        }
    }
    let mut independently_changed = false;
    for (path, step, value) in observed.into_iter().rev() {
        if value == step.before {
            continue;
        }
        let prior = if digest(&value) == step.intended {
            step.before.clone()
        } else if step.matches(&value) && connection(&value).is_some() {
            merge_connection(value.as_deref(), step.before.as_deref(), true)?
        } else {
            independently_changed = true;
            continue;
        };
        if !current()
            || !replace_private_string_if_matches(path, value.as_deref(), prior.as_deref())?
        {
            return Err("WSL recovery superseded; journal retained".into());
        }
    }
    clear(&journal, &raw)?;
    if independently_changed {
        return Err("WSL recovery preserved a newer edit".into());
    }
    Ok(())
}

pub(super) fn write(
    root: &Path,
    dir: &Path,
    backup: &Path,
    changes: &[(PathBuf, Option<String>, Option<String>)],
    current: impl Fn() -> bool,
) -> Result<(), String> {
    let paths = targets(dir, backup);
    let steps = changes
        .iter()
        .map(|(path, before, next)| {
            let slot = paths
                .iter()
                .position(|candidate| candidate == path)
                .ok_or("Invalid WSL target")?;
            Ok(Step::new(slot, before.clone(), next))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let raw = LocalVaultCipher::open(root, false)?.seal(KIND, &steps)?;
    let journal = pending_path(backup);
    if !current() || !replace_private_string_if_matches(&journal, None, Some(&raw))? {
        return Err("WSL sync was superseded before writing".into());
    }
    if let Err(error) = commit(changes, &current) {
        // A normal failure already rolled back; retry only residual writes.
        recover(root, dir, backup, &current).map_err(|e| format!("{error} ({e})"))?;
        return Err(error);
    }
    clear(&journal, &raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wsl_service_interrupted_after_each_file_recovers_or_finishes_once() {
        for restoring in [false, true] {
            for count in 1..=4 {
                let root = tempfile::tempdir().unwrap();
                let dir = root.path().join("profile");
                let backup = backup_path(root.path(), &dir);
                let _lock = acquire(&backup).unwrap();
                let vault = LocalVaultCipher::open(root.path(), true).unwrap();
                let mut order = [3, 0, 1, 2];
                if restoring {
                    order = [0, 2, 1, 3];
                }
                let paths = targets(&dir, &backup);
                fs::create_dir_all(&dir).unwrap();
                let steps: Vec<_> = order
                    .into_iter()
                    .map(|slot| {
                        let before = Some(format!("before-{slot}"));
                        fs::write(&paths[slot], before.as_ref().unwrap()).unwrap();
                        Step::new(slot, before, &Some(format!("after-{slot}")))
                    })
                    .collect();
                let raw = vault.seal(KIND, &steps).unwrap();
                assert!(!raw.contains("before-"));
                fs::write(pending_path(&backup), raw).unwrap();
                for step in steps.iter().take(count) {
                    fs::write(&paths[step.slot], format!("after-{}", step.slot)).unwrap();
                }
                for _ in 0..2 {
                    recover(root.path(), &dir, &backup, &|| true).unwrap();
                }
                for (slot, path) in paths.iter().enumerate() {
                    let expected = if count == 4 { "after" } else { "before" };
                    assert_eq!(
                        fs::read_to_string(path).unwrap(),
                        format!("{expected}-{slot}")
                    );
                }
                assert!(!pending_path(&backup).exists());
            }
        }
    }

    #[test]
    fn wsl_service_recovery_keeps_later_project_edits_across_both_directions() {
        for restoring in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let dir = root.path().join("profile");
            fs::create_dir_all(&dir).unwrap();
            let backup = backup_path(root.path(), &dir);
            let paths = targets(&dir, &backup);
            let initial = "model='initial'\nforced_login_method='chatgpt'\n";
            fs::write(&paths[1], initial).unwrap();
            fs::write(&paths[0], "old login").unwrap();
            let original = paths.each_ref().map(|p| read(p).unwrap());
            let service = build_runtime_account(
                "http://127.0.0.1:4011/v1".into(),
                "agt_codex_test".into(),
                None,
                true,
            );
            apply(&dir, root.path(), &service, || true).unwrap();
            let service = paths.each_ref().map(|p| read(p).unwrap());
            let (before, next, order) = if restoring {
                (&service, &original, [0, 2, 1, 3])
            } else {
                (&original, &service, [3, 0, 1, 2])
            };
            let vault = LocalVaultCipher::open(root.path(), false).unwrap();
            let steps: Vec<_> = order
                .into_iter()
                .map(|slot| Step::new(slot, before[slot].clone(), &next[slot]))
                .collect();
            fs::write(pending_path(&backup), vault.seal(KIND, &steps).unwrap()).unwrap();
            // The process exited after the config and before the last step.
            for (i, slot) in order.into_iter().enumerate() {
                let actual = if i == 3 { before } else { next };
                if let Some(content) = &actual[slot] {
                    fs::write(&paths[slot], content).unwrap();
                } else if paths[slot].exists() {
                    fs::remove_file(&paths[slot]).unwrap();
                }
            }
            let edited = format!(
                "{}\n[projects.test]\ntrust_level='trusted'\n",
                read(&paths[1]).unwrap().unwrap()
            );
            fs::write(&paths[1], edited).unwrap();
            recover(root.path(), &dir, &backup, &|| true).unwrap();
            let config = read(&paths[1])
                .unwrap()
                .unwrap()
                .parse::<Document>()
                .unwrap();
            assert_eq!(
                config["projects"]["test"]["trust_level"].as_str(),
                Some("trusted")
            );
            assert_eq!(config["forced_login_method"].as_str(), Some("chatgpt"));
            assert!(config.get("model_provider").is_none());
            assert_eq!(read(&paths[0]).unwrap(), original[0]);
            assert_eq!(read(&paths[2]).unwrap(), original[2]);
            assert!(!backup.exists() && !pending_path(&backup).exists());
        }
    }

    #[test]
    fn wsl_service_recovery_keeps_an_independent_login() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("profile");
        let backup = backup_path(root.path(), &dir);
        let _lock = acquire(&backup).unwrap();
        let vault = LocalVaultCipher::open(root.path(), true).unwrap();
        let paths = targets(&dir, &backup);
        fs::create_dir_all(&dir).unwrap();
        let steps: Vec<_> = (0..4)
            .map(|slot| Step::new(slot, None, &Some("ours".into())))
            .collect();
        fs::write(pending_path(&backup), vault.seal(KIND, &steps).unwrap()).unwrap();
        fs::write(&paths[3], "ours").unwrap();
        fs::write(&paths[0], "new login").unwrap();
        fs::write(&paths[1], "ours").unwrap();
        assert!(recover(root.path(), &dir, &backup, &|| true).is_err());
        assert_eq!(fs::read_to_string(&paths[0]).unwrap(), "new login");
        assert!(!paths[1].exists());
        assert!(!paths[3].exists());
    }
}
