// Read only the saved 2FA section of managed local backups.
const MFA_RECOVERY_READ_BUDGET: u64 = 64 * 1024 * 1024;
const MFA_RECOVERY_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Deserialize)]
struct MfaRecoveryBackup {
    schema: String,
    version: u32,
    config: Option<MfaRecoveryConfig>,
}

#[derive(Deserialize)]
struct MfaRecoveryConfig {
    verification_records: Option<Vec<JsonValue>>,
    mfa_vault_records: Option<Vec<JsonValue>>,
}

fn mfa_backup_timestamp(path: &Path) -> Option<chrono::NaiveDateTime> {
    if !matches!(path.extension()?.to_str()?, "json" | "zip") {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    let timestamp = [
        "cockpit_auto_backup_full_",
        "cockpit_auto_backup_config_",
        "cockpit_manual_backup_full_",
        "cockpit_manual_backup_config_",
    ]
    .iter()
    .find_map(|prefix| stem.strip_prefix(prefix))?;
    chrono::NaiveDateTime::parse_from_str(timestamp, "%Y-%m-%d_%H-%M-%S").ok()
}

fn read_mfa_backup_records(
    path: &Path,
    remaining_bytes: &mut u64,
) -> Result<Option<Vec<JsonValue>>, &'static str> {
    use std::io::Read;

    let file = fs::File::open(path).map_err(|_| "mfa_backup_read_failed")?;
    let size = file.metadata().map_err(|_| "mfa_backup_read_failed")?.len();
    if size > *remaining_bytes {
        return Err("mfa_backup_read_budget_exceeded");
    }

    let mut bytes = Vec::new();
    file.take(size.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| "mfa_backup_read_failed")?;
    if bytes.len() as u64 != size {
        return Err("mfa_backup_changed_during_read");
    }
    *remaining_bytes -= size;

    let backup: MfaRecoveryBackup = if path.extension().is_some_and(|ext| ext == "zip") {
        let json = backup_json_from_zip_bytes(&bytes).map_err(|_| "mfa_backup_invalid")?;
        serde_json::from_str(&json)
    } else {
        serde_json::from_slice(&bytes)
    }
    .map_err(|_| "mfa_backup_invalid")?;
    if backup.schema != "cockpit-tools.data-transfer" || backup.version != 1 {
        return Err("mfa_backup_invalid");
    }

    Ok(backup
        .config
        .and_then(|config| config.verification_records.or(config.mfa_vault_records))
        .filter(|records| !records.is_empty()))
}

fn find_mfa_recovery_records_in(
    dir: &Path,
    deadline: Instant,
) -> Result<Option<Vec<JsonValue>>, &'static str> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("mfa_backup_directory_read_failed"),
    };

    let mut candidates = std::collections::BTreeMap::new();
    let mut truncated = false;
    for entry in entries {
        if Instant::now() >= deadline {
            return Err("mfa_backup_search_timed_out");
        }
        let entry = entry.map_err(|_| "mfa_backup_directory_read_failed")?;
        let path = entry.path();
        if let Some(timestamp) = mfa_backup_timestamp(&path) {
            if !entry
                .file_type()
                .map_err(|_| "mfa_backup_directory_read_failed")?
                .is_file()
            {
                continue;
            }
            let stem = path.with_extension("");
            let pair: &mut (Option<PathBuf>, Option<PathBuf>) =
                candidates.entry((timestamp, stem)).or_default();
            if path.extension().is_some_and(|ext| ext == "zip") {
                pair.1 = Some(path);
            } else {
                pair.0 = Some(path);
            }
            // Scheduled backups run daily. Keep the newest candidates in a bounded window.
            if candidates.len() > 32 {
                candidates.pop_first();
                truncated = true;
            }
        }
    }

    let mut remaining_bytes = MFA_RECOVERY_READ_BUDGET;
    let mut invalid_backup = false;
    for (_, (json, zip)) in candidates.into_iter().rev() {
        if Instant::now() >= deadline {
            return Err("mfa_backup_search_timed_out");
        }
        let records = match (json, zip) {
            (Some(json), Some(zip)) => match read_mfa_backup_records(&json, &mut remaining_bytes) {
                Err(
                    "mfa_backup_invalid"
                    | "mfa_backup_read_failed"
                    | "mfa_backup_changed_during_read",
                ) => read_mfa_backup_records(&zip, &mut remaining_bytes),
                result => result,
            },
            (Some(json), None) => read_mfa_backup_records(&json, &mut remaining_bytes),
            (None, Some(zip)) => read_mfa_backup_records(&zip, &mut remaining_bytes),
            (None, None) => continue,
        };
        match records {
            Ok(Some(records)) => return Ok(Some(records)),
            Ok(None) => {}
            Err("mfa_backup_invalid") => invalid_backup = true,
            Err(error) => return Err(error),
        }
    }
    if invalid_backup {
        return Err("mfa_backup_invalid");
    }
    if truncated {
        return Err("mfa_backup_search_budget_exceeded");
    }
    Ok(None)
}

#[tauri::command]
pub async fn find_mfa_recovery_records() -> Result<Option<Vec<JsonValue>>, String> {
    static SEARCH_LOCK: Mutex<()> = Mutex::new(());
    let deadline = Instant::now() + MFA_RECOVERY_TIMEOUT;
    let search = tauri::async_runtime::spawn_blocking(move || {
        let _guard = SEARCH_LOCK
            .try_lock()
            .map_err(|_| "mfa_backup_search_in_progress")?;
        let dir = get_auto_backup_dir_path().map_err(|_| "mfa_backup_directory_read_failed")?;
        find_mfa_recovery_records_in(&dir, deadline)
    });
    tokio::time::timeout(MFA_RECOVERY_TIMEOUT, search)
        .await
        .map_err(|_| "mfa_backup_search_timed_out".to_string())?
        .map_err(|_| "mfa_backup_search_failed".to_string())?
        .map_err(str::to_string)
}
