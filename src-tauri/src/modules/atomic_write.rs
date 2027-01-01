use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

static PATH_WRITE_LOCKS: LazyLock<Mutex<std::collections::HashMap<PathBuf, Weak<PathWriteLock>>>> =
    LazyLock::new(|| Mutex::new(std::collections::HashMap::new()));

struct PathWriteLock {
    path: PathBuf,
    mutex: Mutex<()>,
}

impl std::ops::Deref for PathWriteLock {
    type Target = Mutex<()>;

    fn deref(&self) -> &Self::Target {
        &self.mutex
    }
}

impl Drop for PathWriteLock {
    fn drop(&mut self) {
        if let Ok(mut locks) = PATH_WRITE_LOCKS.lock() {
            // Another writer may already have installed a new lock for this path.
            if locks
                .get(&self.path)
                .is_some_and(|entry| std::ptr::eq(entry.as_ptr(), self))
            {
                locks.remove(&self.path);
            }
        }
    }
}

fn path_write_lock(path: &Path) -> Result<Arc<PathWriteLock>, String> {
    let mut locks = PATH_WRITE_LOCKS
        .lock()
        .map_err(|_| "文件写入锁表已损坏".to_string())?;
    if let Some(lock) = locks.get(path).and_then(Weak::upgrade) {
        return Ok(lock);
    }
    let lock = Arc::new(PathWriteLock {
        path: path.to_owned(),
        mutex: Mutex::new(()),
    });
    locks.insert(path.to_owned(), Arc::downgrade(&lock));
    Ok(lock)
}

/// Hold a file stable while validating it and committing a change to another file.
pub(crate) fn with_path_write_lock<T>(
    path: &Path,
    action: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let lock = path_write_lock(path)?;
    let _guard = lock.lock().map_err(|_| "文件写入锁已损坏".to_string())?;
    action()
}

fn format_io_error(action: &str, path: &Path, err: &std::io::Error) -> String {
    if let Some(error) = crate::modules::windows_operation::format_permission_io_error(
        "write_file",
        action,
        path.to_string_lossy().as_ref(),
        err,
    ) {
        return error;
    }
    format!("{}失败: path={}, error={}", action, path.display(), err)
}

pub(super) fn build_backup_path(path: &Path) -> Result<PathBuf, String> {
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
    let lock = path_write_lock(path)?;
    let _guard = lock.lock().map_err(|_| "文件写入锁已损坏".to_string())?;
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

fn is_json_path(path: &Path) -> bool {
    path.extension()
        .and_then(|item| item.to_str())
        .map(|item| item.eq_ignore_ascii_case("json"))
        .unwrap_or(false)
}

fn content_is_safe_backup_source(path: &Path, content: &str) -> bool {
    if content.trim().is_empty() || content.as_bytes().contains(&0) {
        return false;
    }
    if !is_json_path(path) {
        return true;
    }
    serde_json::from_str::<serde_json::Value>(content).is_ok()
}

fn write_synced_temp_file_bytes(temp_path: &Path, content: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temp_path)
        .map_err(|e| format_io_error("创建临时文件", temp_path, &e))?;
    file.write_all(content)
        .map_err(|e| format_io_error("写入临时文件", temp_path, &e))?;
    file.sync_all()
        .map_err(|e| format_io_error("同步临时文件", temp_path, &e))?;
    Ok(())
}

fn write_synced_temp_file(temp_path: &Path, content: &str) -> Result<(), String> {
    write_synced_temp_file_bytes(temp_path, content.as_bytes())
}

fn write_secret_temp_file(temp_path: &Path, content: &str) -> Result<(), String> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(temp_path)
        .map_err(|e| format_io_error("创建私有临时文件", temp_path, &e))?;
    file.write_all(content.as_bytes())
        .map_err(|e| format_io_error("写入私有临时文件", temp_path, &e))?;
    file.sync_all()
        .map_err(|e| format_io_error("同步私有临时文件", temp_path, &e))?;
    Ok(())
}

fn write_string_atomic_internal(
    path: &Path,
    content: &str,
    create_backup: bool,
) -> Result<(), String> {
    write_string_atomic_with_replace_filter(path, content, create_backup, |_| false).map(|_| ())
}

fn write_string_atomic_with_replace_filter(
    path: &Path,
    content: &str,
    create_backup: bool,
    defer_replace: impl FnOnce(&std::io::Error) -> bool,
) -> Result<bool, String> {
    let parent = path.parent().ok_or("无法定位目标目录")?;
    fs::create_dir_all(parent).map_err(|e| format_io_error("创建目录", parent, &e))?;

    if create_backup && path.exists() {
        let backup_path = build_backup_path(path)?;
        if let Ok(existing_content) = fs::read_to_string(path) {
            if content_is_safe_backup_source(path, &existing_content) {
                if let Err(err) =
                    write_string_atomic_internal(&backup_path, &existing_content, false)
                {
                    crate::modules::logger::log_warn(&format!(
                        "写入备份文件失败，继续写入主文件: path={}, backup={}, error={}",
                        path.display(),
                        backup_path.display(),
                        err
                    ));
                }
            }
        }
    }

    let temp_path = build_temp_file_path(parent, path, "atomic");
    if let Err(err) = write_synced_temp_file(&temp_path, content) {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }
    if let Err(err) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        if defer_replace(&err) {
            crate::modules::logger::log_warn(&format!(
                "已保留暂无法替换的配置文件: path={}, error={}", path.display(), err
            ));
            return Ok(false);
        }
        return Err(format_io_error("替换文件", path, &err));
    }

    Ok(true)
}

fn remove_secret_backup(path: &Path) -> Result<(), String> {
    let parent = path.parent().ok_or("无法定位目标目录")?;
    let file_name = path
        .file_name()
        .ok_or_else(|| format!("无法解析目标文件名: {}", path.display()))?;
    let mut backup_name = file_name.to_os_string();
    backup_name.push(".bak");
    let backup_path = parent.join(backup_name);
    match fs::remove_file(&backup_path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format_io_error("删除凭据备份", &backup_path, &error)),
    }
    Ok(())
}

fn write_secret_string_atomic_internal(path: &Path, content: &str) -> Result<(), String> {
    remove_secret_backup(path)?;
    write_private_string_atomic_internal(path, content)
}

fn write_private_string_atomic_internal(path: &Path, content: &str) -> Result<(), String> {
    let parent = path.parent().ok_or("无法定位目标目录")?;
    fs::create_dir_all(parent).map_err(|e| format_io_error("创建目录", parent, &e))?;
    let temp_path = build_temp_file_path(parent, path, "secret-atomic");
    if let Err(err) = write_secret_temp_file(&temp_path, content) {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }
    if let Err(err) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(format_io_error("替换私有文件", path, &err));
    }
    Ok(())
}

pub fn write_string_atomic(path: &Path, content: &str) -> Result<(), String> {
    let lock = path_write_lock(path)?;
    let _guard = lock.lock().map_err(|_| "文件写入锁已损坏".to_string())?;
    write_string_atomic_internal(path, content, true)
}

/// Write compatibility state without touching its existing backup if replacement is deferred.
pub(crate) fn write_string_atomic_defer_windows_replace_denial(
    path: &Path,
    content: &str,
) -> Result<bool, String> {
    let lock = path_write_lock(path)?;
    let _guard = lock.lock().map_err(|_| "文件写入锁已损坏".to_string())?;
    write_string_atomic_with_replace_filter(path, content, false, |error| {
        cfg!(target_os = "windows") && is_windows_replace_denial(error)
    })
}

fn is_windows_replace_denial(error: &std::io::Error) -> bool {
    matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

/// Read, merge and replace under the same path lock used by ordinary writers.
pub(crate) fn update_string_atomic<F>(path: &Path, build_content: F) -> Result<(), String>
where
    F: FnOnce(Option<&str>) -> Result<String, String>,
{
    update_string_atomic_or_skip(path, None, |current| build_content(current).map(Some))
}

/// Merge a background update with the latest contents without recreating a file
/// that a foreground operation has deleted.
pub(crate) fn update_existing_string_atomic<F>(
    path: &Path,
    max_bytes: usize,
    build_content: F,
) -> Result<(), String>
where
    F: FnOnce(&str) -> Result<Option<String>, String>,
{
    update_string_atomic_or_skip(path, Some(max_bytes), |current| match current {
        Some(current) => build_content(current),
        None => Ok(None),
    })
}

fn update_string_atomic_or_skip<F>(
    path: &Path,
    max_bytes: Option<usize>,
    build_content: F,
) -> Result<(), String>
where
    F: FnOnce(Option<&str>) -> Result<Option<String>, String>,
{
    let lock = path_write_lock(path)?;
    let _guard = lock.lock().map_err(|_| "文件写入锁已损坏".to_string())?;
    let current = match max_bytes {
        Some(limit) => fs::File::open(path).and_then(|file| {
            let mut content = String::new();
            file.take(limit.saturating_add(1) as u64)
                .read_to_string(&mut content)?;
            if content.len() > limit {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "文件超过后台更新大小上限",
                ));
            }
            Ok(content)
        }),
        None => fs::read_to_string(path),
    };
    let current = match current {
        Ok(content) => Some(content),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(format_io_error("读取待更新文件", path, &error)),
    };
    let Some(content) = build_content(current.as_deref())? else {
        return Ok(());
    };
    if current.as_deref() == Some(content.as_str()) {
        return Ok(());
    }
    write_string_atomic_internal(path, &content, true)
}

/// Atomically replace credential material without creating a plaintext .bak file.
pub fn write_secret_string_atomic(path: &Path, content: &str) -> Result<(), String> {
    let lock = path_write_lock(path)?;
    let _guard = lock.lock().map_err(|_| "文件写入锁已损坏".to_string())?;
    write_secret_string_atomic_internal(path, content)
}

pub fn write_secret_string_atomic_if_changed(path: &Path, content: &str) -> Result<bool, String> {
    let lock = path_write_lock(path)?;
    let _guard = lock.lock().map_err(|_| "文件写入锁已损坏".to_string())?;
    remove_secret_backup(path)?;
    match fs::read_to_string(path) {
        Ok(existing) if existing == content => return Ok(false),
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format_io_error("读取私有文件", path, &error)),
    }
    write_secret_string_atomic_internal(path, content)?;
    Ok(true)
}

pub fn write_string_atomic_if_hash_matches<F>(
    path: &Path,
    expected_hash: [u8; 32],
    build_content: F,
) -> Result<bool, String>
where
    F: FnOnce() -> Result<String, String>,
{
    write_string_atomic_if_hash_matches_internal(path, expected_hash, true, build_content)
}

/// 仅当磁盘上的当前内容与 `expected_hash` 一致时才原子替换凭据文件，且不创建明文 `.bak`。
///
/// 与 `write_string_atomic_if_hash_matches` 的差别只在备份策略：登录态文件是纯凭据，
/// 不该在磁盘上多留一份明文副本。签名保持一致，因为 `codebuddy_inject.rs` 会被
/// core 与本 crate 各编译一次。
pub fn write_secret_string_atomic_if_hash_matches<F>(
    path: &Path,
    expected_hash: [u8; 32],
    build_content: F,
) -> Result<bool, String>
where
    F: FnOnce() -> Result<String, String>,
{
    let lock = path_write_lock(path)?;
    let _guard = lock.lock().map_err(|_| "文件写入锁已损坏".to_string())?;
    let content = build_content()?;
    let parent = path.parent().ok_or("无法定位目标目录")?;
    fs::create_dir_all(parent).map_err(|e| format_io_error("创建目录", parent, &e))?;
    let temp = build_temp_file_path(parent, path, "secret-compare");
    let result = (|| {
        write_secret_temp_file(&temp, &content)?;
        let current = match fs::read(path) {
            Ok(current) => current,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(format_io_error("读取待替换文件", path, &error)),
        };
        if <[u8; 32]>::from(Sha256::digest(current)) != expected_hash {
            return Ok(false);
        }
        fs::rename(&temp, path).map_err(|error| format_io_error("替换私有文件", path, &error))?;
        Ok(true)
    })();
    if !matches!(result, Ok(true)) {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// 仅当目标文件仍不存在时原子落盘凭据，返回是否真的创建了。
///
/// 用 `hard_link` 把临时文件挂到目标路径：目标已存在时链接会失败（AlreadyExists），
/// 所以「不存在才写」是原子的。普通 rename 会静默覆盖别人刚写下的文件——注入登录态时
/// 那可能是用户刚刚在客户端里完成的登录。
pub fn write_secret_string_atomic_if_absent(path: &Path, content: &str) -> Result<bool, String> {
    let lock = path_write_lock(path)?;
    let _guard = lock.lock().map_err(|_| "文件写入锁已损坏".to_string())?;
    let parent = path.parent().ok_or("无法定位目标目录")?;
    fs::create_dir_all(parent).map_err(|e| format_io_error("创建目录", parent, &e))?;
    let temp_path = build_temp_file_path(parent, path, "secret-absent");
    if let Err(err) = write_secret_temp_file(&temp_path, content) {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }
    match fs::hard_link(&temp_path, path) {
        Ok(()) => {
            let _ = fs::remove_file(&temp_path);
            Ok(true)
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            let _ = fs::remove_file(&temp_path);
            Ok(false)
        }
        Err(error) => {
            let _ = fs::remove_file(&temp_path);
            Err(format_io_error("创建文件", path, &error))
        }
    }
}

/// Restore an already validated snapshot without replacing the recovery backup
/// with the damaged source, even if writing the replacement fails.
pub(crate) fn restore_string_atomic_if_hash_matches(
    path: &Path,
    expected_hash: [u8; 32],
    content: &str,
) -> Result<bool, String> {
    write_string_atomic_if_hash_matches_internal(path, expected_hash, false, || {
        Ok(content.to_owned())
    })
}

fn write_string_atomic_if_hash_matches_internal<F>(
    path: &Path,
    expected_hash: [u8; 32],
    create_backup: bool,
    build_content: F,
) -> Result<bool, String>
where
    F: FnOnce() -> Result<String, String>,
{
    let lock = path_write_lock(path)?;
    let _guard = lock.lock().map_err(|_| "文件写入锁已损坏".to_string())?;
    let current = match fs::read(path) {
        Ok(current) => current,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(format_io_error("读取待迁移文件", path, &error)),
    };
    let current_hash: [u8; 32] = Sha256::digest(&current).into();
    if current_hash != expected_hash {
        return Ok(false);
    }
    let content = build_content()?;
    write_string_atomic_internal(path, &content, create_backup)?;
    Ok(true)
}

/// Compare exact bytes under the shared path lock; absence is a real expected state.
/// Used by recoverable multi-file transactions so rollback cannot replace newer edits.
pub(crate) fn replace_secret_string_if_matches(
    path: &Path,
    expected: Option<&str>,
    replacement: Option<&str>,
) -> Result<bool, String> {
    replace_string_if_matches_internal(path, expected, replacement, write_secret_string_atomic_internal)
}

/// Replace private settings without touching other tools' recovery backups.
pub(crate) fn replace_private_string_if_matches(
    path: &Path,
    expected: Option<&str>,
    replacement: Option<&str>,
) -> Result<bool, String> {
    replace_string_if_matches_internal(path, expected, replacement, write_private_string_atomic_internal)
}

/// Conditional ordinary-file replacement, including absent files, without
/// creating, replacing or removing the application's own recovery backup.
pub(crate) fn replace_string_if_matches(
    path: &Path,
    expected: Option<&str>,
    replacement: Option<&str>,
) -> Result<bool, String> {
    replace_string_if_matches_internal(path, expected, replacement,
        |path, content| write_string_atomic_internal(path, content, false))
}

fn replace_string_if_matches_internal(
    path: &Path,
    expected: Option<&str>,
    replacement: Option<&str>,
    write: impl FnOnce(&Path, &str) -> Result<(), String>,
) -> Result<bool, String> {
    let lock = path_write_lock(path)?;
    let _guard = lock.lock().map_err(|_| "文件写入锁已损坏".to_string())?;
    let current = match fs::read_to_string(path) {
        Ok(content) => Some(content),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(format_io_error("读取事务文件", path, &error)),
    };
    if current.as_deref() != expected { return Ok(false); }
    match replacement {
        Some(content) => write(path, content)?,
        None => match fs::remove_file(path) {
            Ok(()) => {},
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {},
            Err(error) => return Err(format_io_error("回滚事务文件", path, &error)),
        },
    }
    Ok(true)
}

pub fn write_bytes_atomic(path: &Path, content: &[u8]) -> Result<(), String> {
    let lock = path_write_lock(path)?;
    let _guard = lock.lock().map_err(|_| "文件写入锁已损坏".to_string())?;
    let parent = path.parent().ok_or("无法定位目标目录")?;
    fs::create_dir_all(parent).map_err(|e| format_io_error("创建目录", parent, &e))?;

    let temp_path = build_temp_file_path(parent, path, "atomic");
    if let Err(err) = write_synced_temp_file_bytes(&temp_path, content) {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }
    if let Err(err) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(format_io_error("替换文件", path, &err));
    }

    Ok(())
}

pub fn remove_file_locked(path: &Path) -> Result<bool, String> {
    let lock = path_write_lock(path)?;
    let _guard = lock.lock().map_err(|_| "文件写入锁已损坏".to_string())?;
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format_io_error("删除文件", path, &error)),
    }
}

/// 删除文件前再次核对内容哈希，避免清理旧标记时误删外部进程刚写入的内容。
///
/// 这不是跨进程的真正 compare-and-delete 原语，但在删除前的最后一次读取
/// 能保留最常见的“标记已被官方客户端替换”场景，并与本进程路径锁一致。
pub fn remove_file_if_hash_matches(path: &Path, expected_hash: [u8; 32]) -> Result<bool, String> {
    let lock = path_write_lock(path)?;
    let _guard = lock.lock().map_err(|_| "文件写入锁已损坏".to_string())?;
    let current = match fs::read(path) {
        Ok(current) => current,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(format_io_error("读取待删除文件", path, &error)),
    };
    let current_hash: [u8; 32] = Sha256::digest(&current).into();
    if current_hash != expected_hash {
        return Ok(false);
    }
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format_io_error("删除文件", path, &error)),
    }
}

pub fn restore_from_backup(path: &Path) -> Result<bool, String> {
    let backup_path = build_backup_path(path)?;
    if !backup_path.exists() {
        return Ok(false);
    }

    // Hold the same per-path write lock as normal writes so restore cannot race a
    // concurrent CAS migration or delete on this path.
    let lock = path_write_lock(path)?;
    let _guard = lock.lock().map_err(|_| "文件写入锁已损坏".to_string())?;

    let backup_content = fs::read_to_string(&backup_path)
        .map_err(|e| format_io_error("读取备份文件", &backup_path, &e))?;
    if !content_is_safe_backup_source(path, &backup_content) {
        return Ok(false);
    }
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
#[test]
fn path_lock_registry_releases_idle_entries_without_splitting_live_locks() {
    let temp = tempfile::tempdir().unwrap();
    let p = temp.path().join("live");
    let a = path_write_lock(&p).unwrap();
    let held = a.lock().unwrap();
    for i in 0..2000 {
        drop(path_write_lock(&temp.path().join(i.to_string())).unwrap());
    }
    let b = path_write_lock(&p).unwrap();
    assert!(b.try_lock().is_err());
    drop(held);
    assert!(b.try_lock().is_ok());
    let count = PATH_WRITE_LOCKS
        .lock()
        .unwrap()
        .keys()
        .filter(|k| k.starts_with(temp.path()))
        .count();
    assert_eq!(count, 1);
}

#[cfg(test)]
#[test]
fn write_string_atomic_handles_concurrent_writers_and_failed_replacement() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("state.json");
    write_string_atomic(&target, "{\"writer\":0,\"payload\":\"init\"}\n").unwrap();

    // Concurrent writers must never leave truncated JSON or leftover temp files.
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
    let mut handles = Vec::new();
    for id in 1..=8 {
        let path = target.clone();
        let barrier = std::sync::Arc::clone(&barrier);
        handles.push(std::thread::spawn(move || {
            barrier.wait();
            for step in 0..20 {
                let payload = format!("{{\"writer\":{id},\"step\":{step},\"pad\":\"{}\"}}\n", "x".repeat(512));
                write_string_atomic(&path, &payload).unwrap();
            }
        }));
    }
    for handle in handles {
        handle.join().unwrap();
    }
    let final_text = fs::read_to_string(&target).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&final_text).unwrap();
    assert!(parsed.get("writer").is_some() && parsed.get("step").is_some());
    let leftovers: Vec<_> = fs::read_dir(temp.path())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().contains(".tmp."))
        .collect();
    assert!(leftovers.is_empty(), "leftover temp files: {:?}", leftovers);

    // Failed replacement (target is a non-empty directory) must return Err and leave
    // existing directory contents intact with no leftover temp files.
    let dir_target = temp.path().join("occupied.json");
    fs::create_dir_all(&dir_target).unwrap();
    let sentinel = dir_target.join("keep.txt");
    fs::write(&sentinel, "preserved").unwrap();
    let err = write_string_atomic(&dir_target, "{\"new\":true}\n").unwrap_err();
    assert!(!err.is_empty());
    assert_eq!(fs::read_to_string(&sentinel).unwrap(), "preserved");
    let dir_leftovers: Vec<_> = fs::read_dir(temp.path())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().contains(".tmp."))
        .collect();
    assert!(dir_leftovers.is_empty(), "leftover temp files after failed rename: {:?}", dir_leftovers);
}
