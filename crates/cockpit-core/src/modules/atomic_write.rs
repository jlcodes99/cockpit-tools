use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;

fn format_io_error(action: &str, path: &Path, err: &std::io::Error) -> String {
    format!("{}失败: path={}, error={}", action, path.display(), err)
}

fn build_backup_path(path: &Path) -> Result<PathBuf, String> {
    let parent = path.parent().ok_or("无法定位目标目录")?;
    let file_name = path
        .file_name()
        .and_then(|item| item.to_str())
        .ok_or_else(|| format!("无法解析目标文件名: {}", path.display()))?;
    Ok(parent.join(format!("{}.bak", file_name)))
}

fn build_temp_file_path(parent: &Path, target: &Path, suffix: &str) -> PathBuf {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    parent.join(format!(
        ".{}.tmp.{}.{}.{}",
        target
            .file_name()
            .and_then(|item| item.to_str())
            .unwrap_or("file"),
        std::process::id(),
        unique,
        suffix
    ))
}

const QUARANTINE_RETENTION: usize = 5;

pub fn quarantine_file(path: &Path, reason: &str) -> Result<Option<PathBuf>, String> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|item| item.to_str())
        .ok_or_else(|| format!("无法解析目标文件名: {}", path.display()))?;
    let safe_reason = reason.replace(
        |ch: char| !(ch.is_ascii_alphanumeric() || ch == '-' || ch == '_'),
        "-",
    );
    let prefix = format!("{file_name}.{safe_reason}.");
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let suffix = format!("{timestamp}-{}", uuid::Uuid::new_v4());
    let quarantine_path = parent.join(format!("{prefix}{suffix}"));

    match fs::rename(path, &quarantine_path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format_io_error("隔离损坏文件", path, &error)),
    }

    // Symlinks and unrelated files with the same prefix do not belong to this history.
    let mut history = Vec::new();
    if let Ok(entries) = fs::read_dir(parent) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(candidate_suffix) = name.to_str().and_then(|name| name.strip_prefix(&prefix))
            else {
                continue;
            };
            let (candidate_timestamp, id) = candidate_suffix
                .split_once('-')
                .map_or((candidate_suffix, None), |(timestamp, id)| (timestamp, Some(id)));
            let Ok(candidate_timestamp) = candidate_timestamp.parse::<u128>() else {
                continue;
            };
            if candidate_suffix == suffix || id.is_some_and(|id| uuid::Uuid::parse_str(id).is_err())
            {
                continue;
            }
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if !metadata.is_file() {
                continue;
            }
            history.push((metadata.modified().ok(), candidate_timestamp, entry.path()));
        }
    }

    // Use the same survivor order in concurrent quarantines, even if an
    // earlier isolation has a later timestamp due to a clock adjustment.
    for (_, candidate_timestamp, candidate) in &history {
        if !quarantine_contents_equal(&quarantine_path, candidate).unwrap_or(false) {
            continue;
        }
        let (keep, duplicate) =
            if (*candidate_timestamp, candidate.as_path()) < (timestamp, quarantine_path.as_path())
            {
                (candidate, &quarantine_path)
            } else {
                (&quarantine_path, candidate)
            };
        if fs::remove_file(duplicate).is_ok() {
            return Ok(Some(keep.clone()));
        }
    }

    let Ok(modified) = fs::metadata(&quarantine_path).and_then(|metadata| metadata.modified()) else {
        return Ok(Some(quarantine_path));
    };
    history.push((Some(modified), timestamp, quarantine_path.clone()));
    history.sort_unstable_by(|a, b| b.cmp(a));
    let mut retained = Some(quarantine_path);
    for (modified, _, candidate) in history.into_iter().skip(QUARANTINE_RETENTION) {
        if modified.is_some()
            && fs::remove_file(&candidate).is_ok()
            && retained.as_ref() == Some(&candidate)
        {
            retained = None;
        }
    }
    Ok(retained)
}

fn quarantine_contents_equal(left: &Path, right: &Path) -> std::io::Result<bool> {
    let mut left = fs::File::open(left)?;
    let mut right = fs::File::open(right)?;
    let mut remaining = left.metadata()?.len();
    if right.metadata()?.len() != remaining {
        return Ok(false);
    }
    let mut left_buffer = [0; 8192];
    let mut right_buffer = [0; 8192];
    while remaining != 0 {
        let count = remaining.min(left_buffer.len() as u64) as usize;
        left.read_exact(&mut left_buffer[..count])?;
        right.read_exact(&mut right_buffer[..count])?;
        if left_buffer[..count] != right_buffer[..count] {
            return Ok(false);
        }
        remaining -= count as u64;
    }
    // Both files must still end at the length used for comparison.
    Ok(left.read(&mut left_buffer[..1])? == 0 && right.read(&mut right_buffer[..1])? == 0)
}

fn write_string_atomic_internal(
    path: &Path,
    content: &str,
    create_backup: bool,
) -> Result<(), String> {
    let parent = path.parent().ok_or("无法定位目标目录")?;
    fs::create_dir_all(parent).map_err(|e| format_io_error("创建目录", parent, &e))?;

    if create_backup && path.exists() {
        let backup_path = build_backup_path(path)?;
        if let Err(error) = fs::copy(path, &backup_path) {
            crate::modules::logger::log_warn(&format!(
                "写入备份文件失败，继续写入主文件: path={}, backup={}, error={}",
                path.display(),
                backup_path.display(),
                error
            ));
        }
    }

    let temp_path = build_temp_file_path(parent, path, "atomic");
    fs::write(&temp_path, content).map_err(|e| format_io_error("写入临时文件", &temp_path, &e))?;
    if let Err(err) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(format_io_error("替换文件", path, &err));
    }

    Ok(())
}

pub fn write_string_atomic(path: &Path, content: &str) -> Result<(), String> {
    write_string_atomic_internal(path, content, true)
}

pub(crate) fn write_secret_string_atomic(path: &Path, content: &str) -> Result<(), String> {
    use std::io::Write;
    let parent = path.parent().ok_or("无法定位目标目录")?;
    let temp = build_temp_file_path(parent, path, "secret");
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = (|| {
        let mut file = options.open(&temp)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.map_err(|error| format_io_error("保存受保护账号备份", path, &error))
}

pub(crate) fn remove_file_if_hash_matches(path: &Path, expected: [u8; 32]) -> Result<bool, String> {
    use sha2::{Digest, Sha256};
    let content = match fs::read(path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(format_io_error("读取账号详情", path, &error)),
    };
    let actual: [u8; 32] = Sha256::digest(content).into();
    if actual != expected {
        return Ok(false);
    }
    fs::remove_file(path).map_err(|error| format_io_error("删除账号详情", path, &error))?;
    Ok(true)
}

pub fn restore_from_backup(path: &Path) -> Result<bool, String> {
    let backup_path = build_backup_path(path)?;
    if !backup_path.exists() {
        return Ok(false);
    }

    let backup_content = fs::read_to_string(&backup_path)
        .map_err(|e| format_io_error("读取备份文件", &backup_path, &e))?;
    write_string_atomic_internal(path, &backup_content, false)?;
    Ok(true)
}

pub fn parse_json_with_auto_restore<T: DeserializeOwned>(
    path: &Path,
    content: &str,
) -> Result<T, String> {
    match serde_json::from_str::<T>(content) {
        Ok(value) => Ok(value),
        Err(parse_err) => {
            let original_err = parse_err.to_string();
            if restore_from_backup(path)? {
                let restored_content = fs::read_to_string(path)
                    .map_err(|e| format_io_error("回滚后读取文件", path, &e))?;
                return serde_json::from_str::<T>(&restored_content).map_err(|e| {
                    format!(
                        "原始解析失败: {}; 已从 .bak 回滚，但回滚后仍解析失败: {}",
                        original_err, e
                    )
                });
            }
            Err(original_err)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quarantine_history_keeps_distinct_copies_and_prunes_by_modification_time() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let mut history = Vec::new();
        for (i, seconds) in [50, 40, 10, 30, 20, 60].into_iter().enumerate() {
            let contents = format!("snapshot {i}");
            fs::write(&path, &contents).unwrap();
            fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds))
                .unwrap();
            let isolated = quarantine_file(&path, "invalid-json").unwrap().unwrap();
            assert_eq!(fs::read_to_string(&isolated).unwrap(), contents);
            history.push(isolated);
        }
        assert!(!history[2].exists());
        assert!(history.iter().enumerate().all(|(i, file)| i == 2 || file.exists()));

        fs::write(&path, "snapshot 0").unwrap();
        let deduplicated = quarantine_file(&path, "invalid-json").unwrap().unwrap();
        assert_eq!(deduplicated, history[0]);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 5);

        assert!(quarantine_file(&path, "invalid-json").unwrap().is_none());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 5);

        let legacy = dir.path().join(format!("config.json.invalid-json.{}", u128::MAX));
        fs::rename(&history[0], &legacy).unwrap();
        fs::write(&path, "snapshot 0").unwrap();
        let deduplicated = quarantine_file(&path, "invalid-json").unwrap().unwrap();
        assert!(!legacy.exists());
        assert_eq!(fs::read_to_string(deduplicated).unwrap(), "snapshot 0");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 5);
    }
}
