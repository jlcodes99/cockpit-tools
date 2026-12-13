use serde::{Deserialize, Serialize};
use std::fs::{self, File, Metadata};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::modules::logger;

#[derive(Debug, Clone, Serialize)]
pub struct ManagedLogFile {
    pub log_file_path: String,
    pub log_file_name: String,
    pub file_size: u64,
    pub modified_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogSnapshot {
    pub log_dir_path: String,
    pub log_file_path: String,
    pub log_file_name: String,
    pub file_identity: String,
    pub content: Option<String>,
    pub preview_truncated: Option<bool>,
    pub content_revision: Option<String>,
    pub line_limit: usize,
    pub file_size: u64,
    pub modified_at_ms: Option<i64>,
    pub available_files: Vec<ManagedLogFile>,
}

#[derive(Debug, Deserialize)]
pub struct LogClearMarker {
    pub file_identity: String,
    pub offset: u64,
}

fn to_unix_millis(time: std::time::SystemTime) -> Option<i64> {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis())
        .and_then(|value| i64::try_from(value).ok())
}

fn open_directory(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map(crate::modules::process::background_child_pid)
            .map_err(|e| format!("打开目录失败: {}", e))?;
    }

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(path)
            .spawn()
            .map(crate::modules::process::background_child_pid)
            .map_err(|e| format!("打开目录失败: {}", e))?;
    }

    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map(crate::modules::process::background_child_pid)
            .map_err(|e| format!("打开目录失败: {}", e))?;
    }

    Ok(())
}

fn build_managed_log_file(path: &Path, metadata: &Metadata) -> ManagedLogFile {
    ManagedLogFile {
        log_file_path: path.to_string_lossy().to_string(),
        log_file_name: path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_string(),
        file_size: metadata.len(),
        modified_at_ms: metadata.modified().ok().and_then(to_unix_millis),
    }
}

fn build_available_log_files(paths: Vec<PathBuf>) -> Result<Vec<ManagedLogFile>, String> {
    paths
        .into_iter()
        .map(|path| {
            let metadata =
                fs::metadata(&path).map_err(|e| format!("读取日志文件元数据失败: {}", e))?;
            Ok(build_managed_log_file(&path, &metadata))
        })
        .collect()
}

fn log_file_identity(path: &Path, _file: &File, metadata: &Metadata) -> String {
    let mut hash = DefaultHasher::new();
    (path, metadata.created().ok()).hash(&mut hash);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        (metadata.dev(), metadata.ino()).hash(&mut hash);
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::{
            Foundation::HANDLE,
            Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION},
        };
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        if unsafe { GetFileInformationByHandle(HANDLE(_file.as_raw_handle() as _), &mut info) }
            .is_ok()
        {
            (
                info.dwVolumeSerialNumber,
                info.nFileIndexHigh,
                info.nFileIndexLow,
            )
                .hash(&mut hash);
        }
    }
    format!("{:016x}", hash.finish())
}

fn log_content_revision(
    file_identity: &str,
    metadata: &Metadata,
    line_limit: usize,
    minimum_offset: u64,
) -> Option<String> {
    let mut hash = DefaultHasher::new();
    (
        file_identity,
        line_limit,
        minimum_offset,
        metadata.len(),
        metadata.modified().ok()?,
    )
        .hash(&mut hash);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        (metadata.ctime(), metadata.ctime_nsec()).hash(&mut hash);
    }
    Some(format!("{:016x}", hash.finish()))
}

async fn run_bounded_log_read<T: Send + 'static>(
    gate: std::sync::Arc<tokio::sync::Semaphore>,
    timeout: std::time::Duration,
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let permit = gate.try_acquire_owned().map_err(|_| "日志读取仍在进行，请稍后重试".to_string())?;
    let worker = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        task()
    });
    tokio::time::timeout(timeout, worker).await
        .map_err(|_| "日志读取超时，请稍后重试".to_string())?
        .map_err(|error| format!("日志读取任务失败: {error}"))?
}

#[tauri::command]
pub async fn logs_get_snapshot(
    file_name: Option<String>,
    line_limit: Option<usize>,
    known_content_revision: Option<String>,
    clear_marker: Option<LogClearMarker>,
) -> Result<LogSnapshot, String> {
    static GATE: std::sync::OnceLock<std::sync::Arc<tokio::sync::Semaphore>> = std::sync::OnceLock::new();
    let gate = GATE.get_or_init(|| std::sync::Arc::new(tokio::sync::Semaphore::new(1))).clone();
    run_bounded_log_read(gate, std::time::Duration::from_secs(5), move || {
        read_log_snapshot(
            file_name,
            line_limit,
            known_content_revision.as_deref(),
            clear_marker.as_ref(),
        )
    }).await
}

fn read_log_snapshot(
    file_name: Option<String>,
    line_limit: Option<usize>,
    known_content_revision: Option<&str>,
    clear_marker: Option<&LogClearMarker>,
) -> Result<LogSnapshot, String> {
    let line_limit = logger::clamp_log_tail_lines(line_limit);
    let log_dir = logger::get_log_dir()?;
    let log_files = logger::list_managed_log_files()?;
    read_log_snapshot_from_files(
        &log_dir,
        log_files,
        file_name.as_deref(),
        line_limit,
        known_content_revision,
        clear_marker,
    )
}

fn read_log_snapshot_from_files(
    log_dir: &Path,
    log_files: Vec<PathBuf>,
    file_name: Option<&str>,
    line_limit: usize,
    known_content_revision: Option<&str>,
    clear_marker: Option<&LogClearMarker>,
) -> Result<LogSnapshot, String> {
    let log_file = logger::resolve_managed_log_file(&log_files, file_name)?;
    let mut file = File::open(log_file).map_err(|e| format!("打开日志文件失败: {}", e))?;
    let metadata = file.metadata().map_err(|e| format!("读取日志文件元数据失败: {}", e))?;
    let selected_file = build_managed_log_file(log_file, &metadata);
    let file_identity = log_file_identity(log_file, &file, &metadata);
    let minimum_offset = clear_marker
        .filter(|mark| mark.file_identity == file_identity && mark.offset <= selected_file.file_size)
        .map_or(0, |mark| mark.offset);
    let mut content_revision =
        log_content_revision(&file_identity, &metadata, line_limit, minimum_offset);
    let (content, preview_truncated) = if content_revision
        .as_deref()
        .is_some_and(|revision| Some(revision) == known_content_revision)
    {
        (None, None)
    } else {
        let (content, truncated) =
            logger::read_log_tail_lines(&mut file, metadata.len(), line_limit, minimum_offset)?;
        let revision_after_read = file
            .metadata()
            .ok()
            .and_then(|metadata| {
                log_content_revision(&file_identity, &metadata, line_limit, minimum_offset)
            });
        if revision_after_read != content_revision {
            content_revision = None;
        }
        (Some(content), Some(truncated))
    };
    let available_files = build_available_log_files(log_files)?;

    Ok(LogSnapshot {
        log_dir_path: log_dir.to_string_lossy().to_string(),
        log_file_path: selected_file.log_file_path,
        log_file_name: selected_file.log_file_name,
        file_identity,
        content,
        preview_truncated,
        content_revision,
        line_limit,
        file_size: selected_file.file_size,
        modified_at_ms: selected_file.modified_at_ms,
        available_files,
    })
}

#[tauri::command]
pub fn logs_open_log_directory() -> Result<(), String> {
    let log_dir = logger::get_log_dir()?;
    open_directory(&log_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use tempfile::tempdir;

    fn snapshot(
        log_dir: &Path,
        log_file: &Path,
        known_content_revision: Option<&str>,
        clear_marker: Option<&LogClearMarker>,
    ) -> LogSnapshot {
        read_log_snapshot_from_files(
            log_dir,
            vec![log_file.to_path_buf()],
            Some(log_file.file_name().unwrap().to_str().unwrap()),
            20,
            known_content_revision,
            clear_marker,
        )
        .unwrap()
    }

    #[test]
    fn clear_marker_reads_multiple_appends_with_duplicate_and_utf8_lines() {
        let directory = tempdir().unwrap();
        let log_file = directory.path().join("app.log");
        fs::write(&log_file, "旧行\n旧行\n保留🔒\n").unwrap();
        let initial = snapshot(directory.path(), &log_file, None, None);
        let marker = LogClearMarker {
            file_identity: initial.file_identity.clone(),
            offset: initial.file_size,
        };

        let mut file = fs::OpenOptions::new().append(true).open(&log_file).unwrap();
        writeln!(file, "后续\n后续").unwrap();
        let after_first = snapshot(directory.path(), &log_file, None, Some(&marker));
        assert_eq!(after_first.content.as_deref(), Some("后续\n后续\n"));
        writeln!(file, "终点😀").unwrap();

        let after_append = snapshot(directory.path(), &log_file, None, Some(&marker));
        assert_eq!(after_append.content.as_deref(), Some("后续\n后续\n终点😀\n"));
        assert_eq!(
            fs::read_to_string(&log_file).unwrap(),
            "旧行\n旧行\n保留🔒\n后续\n后续\n终点😀\n"
        );
        file.write_all("same\n".repeat(21).as_bytes()).unwrap();
        let rolled = snapshot(directory.path(), &log_file, None, Some(&marker));
        assert_eq!(rolled.content.unwrap(), "same\n".repeat(20));
    }

    #[test]
    fn clear_marker_does_not_hide_a_replaced_file_with_the_same_name() {
        let directory = tempdir().unwrap();
        let log_file = directory.path().join("app.log");
        fs::write(&log_file, "before\n").unwrap();
        let initial = snapshot(directory.path(), &log_file, None, None);
        let marker = LogClearMarker {
            file_identity: initial.file_identity.clone(),
            offset: initial.file_size,
        };

        fs::rename(&log_file, directory.path().join("rotated.log")).unwrap();
        fs::write(&log_file, "replacement\n").unwrap();
        let replacement = snapshot(directory.path(), &log_file, None, Some(&marker));
        assert_ne!(replacement.file_identity, initial.file_identity);
        assert_eq!(replacement.content.as_deref(), Some("replacement\n"));
    }

    #[test]
    fn content_revision_skips_unchanged_content_and_updates_after_append() {
        let directory = tempdir().unwrap();
        let log_file = directory.path().join("app.log");
        fs::write(&log_file, "first\n").unwrap();
        let initial = snapshot(directory.path(), &log_file, None, None);
        let revision = initial.content_revision.clone().unwrap();

        let unchanged = snapshot(directory.path(), &log_file, Some(&revision), None);
        assert!(unchanged.content.is_none());
        assert_eq!(unchanged.content_revision.as_deref(), Some(revision.as_str()));

        let mut file = fs::OpenOptions::new().append(true).open(&log_file).unwrap();
        writeln!(file, "second").unwrap();
        drop(file);
        let changed = snapshot(directory.path(), &log_file, Some(&revision), None);
        assert_eq!(changed.content.as_deref(), Some("first\nsecond\n"));
        assert_ne!(changed.content_revision, Some(revision));
    }

    #[test]
    fn clear_marker_is_ignored_after_file_truncation() {
        let directory = tempdir().unwrap();
        let log_file = directory.path().join("app.log");
        fs::write(&log_file, "a long line before clear\n").unwrap();
        let initial = snapshot(directory.path(), &log_file, None, None);
        let marker = LogClearMarker {
            file_identity: initial.file_identity,
            offset: initial.file_size,
        };

        fs::write(&log_file, "new\n").unwrap();
        let after_truncate = snapshot(directory.path(), &log_file, None, Some(&marker));
        assert_eq!(after_truncate.content.as_deref(), Some("new\n"));
        assert_eq!(fs::read_to_string(&log_file).unwrap(), "new\n");
    }
}
