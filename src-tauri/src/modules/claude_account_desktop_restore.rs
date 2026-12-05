// Login-owned config keys only; preserve device/UI preferences and other settings.
fn is_desktop_auth_config_key(key: &str) -> bool {
    matches!(
        key,
        "oauth:tokenCache"
            | "oauth:tokenCacheV2"
            | "lastKnownAccountUuid"
            | "coworkTrustedDeviceToken"
    ) || key.starts_with("coworkTrustedDeviceToken:")
}

fn merge_desktop_config_token(snapshot_path: &Path, target_path: &Path) -> Result<(), String> {
    let snapshot = read_config_file(snapshot_path)?.unwrap_or_else(|| json!({}));
    let mut target = read_config_file(target_path)?.unwrap_or_else(|| json!({}));
    let object = target
        .as_object_mut()
        .ok_or_else(|| "Claude config.json 结构非法".to_string())?;
    object.retain(|key, _| !is_desktop_auth_config_key(key));
    if let Some(source) = snapshot.as_object() {
        for (key, value) in source {
            if is_desktop_auth_config_key(key) {
                object.insert(key.clone(), value.clone());
            }
        }
    }
    let content = serde_json::to_string_pretty(&target).map_err(|e| e.to_string())?;
    atomic_write::write_secret_string_atomic(target_path, &content)
}

// Missing login state in a snapshot means absent, not "keep the previous account".
fn is_desktop_login_state_path(item: &str) -> bool {
    #[cfg(target_os = "windows")]
    if let Some(cookie) = item
        .strip_prefix("Default/Network/")
        .or_else(|| item.strip_prefix("Default/"))
    {
        return matches!(
            cookie,
            "Cookies" | "Cookies-journal" | "Cookies-wal" | "Cookies-shm"
        );
    }
    matches!(
        item,
        "config.json.bak"
            | "Cookies"
            | "Cookies-journal"
            | "Cookies-wal"
            | "Cookies-shm"
            | "Network"
            | "Local Storage"
            | "IndexedDB"
            | "Session Storage"
            | "Service Worker"
            | "WebStorage"
            | "DIPS"
            | "DIPS-wal"
            | "SharedStorage"
            | "SharedStorage-wal"
    )
}

fn apply_desktop_profile_snapshot(snapshot_dir: &Path, target_dir: &Path) -> Result<(), String> {
    for item in CLAUDE_DESKTOP_PROFILE_ITEMS {
        let source = snapshot_dir.join(item);
        let target = target_dir.join(item);
        if *item == "config.json" {
            merge_desktop_config_token(&source, &target)?;
        } else if *item == "config.json.bak" {
            remove_path_if_exists(&target)?;
        } else if source.exists() {
            copy_path_overwrite(&source, &target)?;
        } else if is_desktop_login_state_path(item) {
            remove_path_if_exists(&target)?;
        }
    }
    Ok(())
}

static CLAUDE_PROFILE_RESTORE_LOCK: Mutex<()> = Mutex::new(());

fn recover_desktop_profile_transaction(target: &Path, transaction: &Path) -> Result<(), String> {
    let Some(journal) = read_config_file(&transaction.join("journal.json"))? else {
        // Staging was interrupted before any live file was touched.
        return fs::remove_dir_all(transaction).map_err(|e| e.to_string());
    };
    if journal.get("committed").and_then(Value::as_bool) != Some(true) {
        let originals = journal
            .get("originals")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                format!(
                    "CLAUDE_PROFILE_RECOVERY_FAILED: Invalid journal: {}",
                    transaction.display()
                )
            })?;
        for item in CLAUDE_DESKTOP_PROFILE_ITEMS {
            let saved = transaction.join("rollback").join(item);
            if saved.exists() {
                let destination = target.join(item);
                remove_path_if_exists(&destination)?;
                if let Some(parent) = destination.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::rename(saved, destination).map_err(|e| e.to_string())?;
            } else if journal.get("applying").and_then(Value::as_bool) == Some(true)
                && !originals.iter().any(|v| v.as_str() == Some(item))
            {
                remove_path_if_exists(&target.join(item))?;
            }
        }
    }
    fs::remove_dir_all(transaction).map_err(|e| e.to_string())
}

fn restore_desktop_profile_snapshot(
    snapshot: &Path,
    target: &Path,
    account_uuid: Option<&str>,
) -> Result<(), String> {
    let _guard = CLAUDE_PROFILE_RESTORE_LOCK
        .try_lock()
        .map_err(|_| "CLAUDE_PROFILE_RESTORE_BUSY".to_string())?;
    restore_desktop_profile_transaction(
        snapshot,
        target,
        account_uuid,
        apply_desktop_profile_snapshot,
    )
}

fn restore_desktop_profile_transaction(
    snapshot: &Path,
    target: &Path,
    account_uuid: Option<&str>,
    apply: impl FnOnce(&Path, &Path) -> Result<(), String>,
) -> Result<(), String> {
    if !snapshot.is_dir() || snapshot == target {
        return Err("CLAUDE_PROFILE_INVALID".to_string());
    }
    fs::create_dir_all(target).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(target).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with(".cockpit-auth-")
            && entry.path().is_dir()
        {
            recover_desktop_profile_transaction(target, &entry.path())?;
        }
    }
    let transaction = target.join(format!(".cockpit-auth-{}", uuid::Uuid::new_v4()));
    let staged = transaction.join("staged");
    let rollback = transaction.join("rollback");
    let result = (|| {
        copy_desktop_profile_snapshot(snapshot, &staged)?;
        let mut config =
            read_config_file(&staged.join("config.json"))?.unwrap_or_else(|| json!({}));
        if let Some(id) = account_uuid {
            let obj = config
                .as_object_mut()
                .ok_or_else(|| "Claude config.json 结构非法".to_string())?;
            obj.insert("lastKnownAccountUuid".into(), Value::String(id.into()));
            obj.retain(|key, _| {
                !key.starts_with("coworkTrustedDeviceToken:")
                    || key == &format!("coworkTrustedDeviceToken:{}", id)
            });
            obj.remove("coworkTrustedDeviceToken");
        }
        write_config_file(&staged.join("config.json"), &config)?;
        read_config_file(&target.join("config.json"))?;
        fs::create_dir_all(&rollback).map_err(|e| e.to_string())?;
        let originals: Vec<_> = CLAUDE_DESKTOP_PROFILE_ITEMS
            .iter()
            .copied()
            .filter(|item| target.join(item).exists())
            .collect();
        let mut journal = json!({"originals": originals, "applying": false, "committed": false});
        write_config_file(&transaction.join("journal.json"), &journal)?;
        for item in CLAUDE_DESKTOP_PROFILE_ITEMS {
            let path = target.join(item);
            if path.exists()
                && (*item == "config.json"
                    || staged.join(item).exists()
                    || is_desktop_login_state_path(item))
            {
                let saved = rollback.join(item);
                if let Some(parent) = saved.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::rename(&path, saved).map_err(|e| e.to_string())?;
            }
        }
        journal["applying"] = json!(true);
        write_config_file(&transaction.join("journal.json"), &journal)?;
        if rollback.join("config.json").exists() {
            copy_path_overwrite(&rollback.join("config.json"), &target.join("config.json"))?;
        }
        apply(&staged, target)?;
        journal["committed"] = json!(true);
        write_config_file(&transaction.join("journal.json"), &journal)?;
        Ok(())
    })();
    if let Err(error) = result {
        if transaction.exists() {
            if let Err(rollback_error) = recover_desktop_profile_transaction(target, &transaction) {
                return Err(format!(
                    "CLAUDE_PROFILE_RECOVERY_FAILED: {}; rollback: {}; backup={}",
                    error,
                    rollback_error,
                    transaction.display()
                ));
            }
        }
        return Err(error);
    }
    if let Err(error) = fs::remove_dir_all(&transaction) {
        logger::log_warn(&format!(
            "[Claude] committed profile transaction cleanup failed: {}",
            error
        ));
    }
    Ok(())
}

#[cfg(test)]
mod desktop_login_write_back_tests {
    use super::*;

    #[test]
    fn write_back_keeps_snapshot_for_other_account_or_changed_revision() {
        let dir = tempfile::tempdir().unwrap();
        let backup = dir.path().join("outgoing");
        let snapshot = dir.path().join("saved");
        let db_path = default_desktop_cookies_path(&backup);
        fs::create_dir_all(db_path.parent().unwrap()).unwrap();
        fs::create_dir_all(&snapshot).unwrap();
        fs::write(snapshot.join("config.json"), b"{}").unwrap();
        let db = Connection::open(db_path).unwrap();
        db.execute_batch(
            "CREATE TABLE cookies(name TEXT, host_key TEXT, value TEXT, encrypted_value BLOB);
             INSERT INTO cookies VALUES ('sessionKey', '.claude.ai', 'test-session', NULL),
                                        ('lastActiveOrg', '.claude.ai', 'test-org', NULL);",
        )
        .unwrap();
        drop(db);
        let account = serde_json::from_value(json!({
            "id": "saved-account",
            "email": "saved@example.test",
            "auth_mode": "desktop_oauth",
            "created_at": 1,
            "last_used": 1
        }))
        .unwrap();

        assert!(!restore_verified_outgoing_desktop_snapshot(
            &account,
            &backup,
            &snapshot,
            &json!({"email": "other@example.test"}),
            || panic!("another account's backup must never be considered for write-back"),
        )
        .unwrap());
        assert!(!restore_verified_outgoing_desktop_snapshot(
            &account,
            &backup,
            &snapshot,
            &json!({"email": "saved@example.test"}),
            || Ok(false),
        )
        .unwrap());
        assert_eq!(fs::read(snapshot.join("config.json")).unwrap(), b"{}");
        assert!(!default_desktop_cookies_path(&snapshot).exists());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_nested_cookie_snapshot_rolls_back_and_replaces_database() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source");
        let target = dir.path().join("target");
        let relative = "Default/Network/Cookies";
        for (profile, content) in [(&source, b"new"), (&target, b"old")] {
            let path = profile.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        let error = restore_desktop_profile_transaction(&source, &target, None, |staged, live| {
            apply_desktop_profile_snapshot(staged, live)?;
            Err("test failure".to_string())
        });
        assert_eq!(error.unwrap_err(), "test failure");
        assert_eq!(fs::read(target.join(relative)).unwrap(), b"old");
        restore_desktop_profile_transaction(&source, &target, None, apply_desktop_profile_snapshot)
            .unwrap();
        assert_eq!(fs::read(target.join(relative)).unwrap(), b"new");
    }
}
