// Included in claude_account so installed runtime validation stays shared.
const CLAUDE_COOKIE_PROBE_PREFIX: &str = "cookie_probe_";
const CLAUDE_TEMP_STORAGE_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

fn remove_installed_electron_archive(path: &Path) {
    if let Err(error) = fs::remove_file(path) {
        if error.kind() != std::io::ErrorKind::NotFound {
            logger::log_warn(&format!(
                "[Claude Auth] 清理已安装的 Electron 压缩包失败: {}, {error}",
                path.display()
            ));
        }
    }
}

fn managed_cookie_probe(name: &str) -> bool {
    name.strip_prefix(CLAUDE_COOKIE_PROBE_PREFIX)
        .is_some_and(|suffix| {
            !suffix.is_empty()
                && suffix
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        })
}

fn desktop_temp_expired(metadata: &fs::Metadata, now: std::time::SystemTime) -> bool {
    metadata
        .modified()
        .ok()
        .and_then(|modified| now.duration_since(modified).ok())
        .is_some_and(|age| age >= CLAUDE_TEMP_STORAGE_MAX_AGE)
}

fn cleanup_expired_cookie_probes(
    root: &Path,
    now: std::time::SystemTime,
    is_in_use: impl Fn(&Path) -> bool,
) -> Result<usize, String> {
    use crate::modules::instance_storage_cleanup::{is_link, remove_directory_bounded};

    let deadline = Instant::now() + Duration::from_secs(20);
    let mut removed = 0;
    for (index, entry) in fs::read_dir(root)
        .map_err(|error| error.to_string())?
        .enumerate()
    {
        if Instant::now() >= deadline {
            break;
        }
        if index != 0 && index % 32 == 0 {
            std::thread::sleep(Duration::from_millis(15));
        }
        let Ok(entry) = entry else { continue };
        if !managed_cookie_probe(&entry.file_name().to_string_lossy()) {
            continue;
        }
        let path = entry.path();
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !metadata.is_dir()
            || is_link(&metadata)
            || !desktop_temp_expired(&metadata, now)
            || is_in_use(&path)
        {
            continue;
        }
        match remove_directory_bounded(
            &path,
            deadline.min(Instant::now() + Duration::from_millis(500)),
            4096,
        ) {
            Ok(()) => removed += 1,
            Err(error) => logger::log_warn(&format!(
                "[Claude Auth] 清理残留 Cookie 探测目录失败: {}, {error}",
                path.display()
            )),
        }
    }
    Ok(removed)
}

fn maintain_electron_install_storage(data: &Path) {
    use crate::modules::instance_storage_cleanup::{is_link, remove_directory_bounded};

    let Ok(asset) = electron_runtime_asset_for_current_platform() else {
        return;
    };
    let root = data
        .join(CLAUDE_DESKTOP_ELECTRON_RUNTIME_DIR)
        .join(CLAUDE_DESKTOP_ELECTRON_VERSION);
    if fs::canonicalize(&root).ok().as_ref() != Some(&root) {
        return;
    }

    // Only the archive check needs to coordinate with runtime preparation.
    // Scratch paths are unique per install and are never resumed.
    let zip = root.join(asset.file_name);
    if let Ok(_guard) = CLAUDE_DESKTOP_ELECTRON_RUNTIME_LOCK.try_lock() {
        let runtime = root.join(asset.platform_key);
        if fs::canonicalize(&runtime).ok().as_ref() == Some(&runtime)
            && missing_electron_runtime_file(&asset, &runtime).is_none()
        {
            remove_installed_electron_archive(&zip);
        }
    }

    let Ok(entries) = fs::read_dir(&root) else {
        return;
    };
    let now = std::time::SystemTime::now();
    let deadline = Instant::now() + Duration::from_secs(3);
    let legacy_download = zip.with_extension("zip.part");
    let staging_prefix = format!(".{}.extracting.", asset.platform_key);
    for entry in entries.take(512).flatten() {
        if Instant::now() >= deadline {
            break;
        }
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let is_download = path == legacy_download
            || (name.starts_with(".electron-download.") && name.ends_with(".part"));
        let is_staging = name.starts_with(&staging_prefix);
        if !is_download && !is_staging {
            continue;
        }
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if is_link(&metadata) || !desktop_temp_expired(&metadata, now) {
            continue;
        }
        let result = if is_download && metadata.is_file() {
            fs::remove_file(&path).map_err(|error| error.to_string())
        } else if is_staging && metadata.is_dir() {
            remove_directory_bounded(
                &path,
                deadline.min(Instant::now() + Duration::from_millis(500)),
                4096,
            )
        } else {
            continue;
        };
        if let Err(error) = result {
            logger::log_warn(&format!(
                "[Claude Auth] 清理残留 Electron 安装文件失败: {}, {error}",
                path.display()
            ));
        }
    }
}

fn maintain_desktop_storage() -> Result<(), String> {
    use crate::modules::instance_storage_cleanup::is_link;
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

    let data = fs::canonicalize(get_data_dir()?).map_err(|error| error.to_string())?;
    maintain_electron_install_storage(&data);
    let root = data.join(CLAUDE_DESKTOP_LOGIN_DIR);
    let metadata = match fs::symlink_metadata(&root) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.to_string()),
    };
    if !metadata.is_dir() || is_link(&metadata) {
        return Ok(());
    }
    let root = fs::canonicalize(root).map_err(|error| error.to_string())?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join(".probe-cleanup.lock"))
        .map_err(|error| error.to_string())?;
    match fs2::FileExt::try_lock_exclusive(&lock) {
        Ok(()) => (),
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => return Ok(()),
        Err(error) => return Err(error.to_string()),
    }

    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_cmd(UpdateKind::Always)
            .with_cwd(UpdateKind::Always),
    );
    if system.processes().is_empty() {
        return Err("无法读取运行中的 Claude 登录进程".into());
    }
    let active_probes: HashSet<_> = system
        .processes()
        .values()
        .flat_map(|process| {
            process
                .cmd()
                .iter()
                .map(|value| value.to_string_lossy())
                .chain(process.cwd().map(|path| path.to_string_lossy()))
        })
        .filter_map(|value| {
            let (_, suffix) = value.split_once(CLAUDE_COOKIE_PROBE_PREFIX)?;
            let id = suffix
                .split(|character: char| {
                    !character.is_ascii_alphanumeric() && !matches!(character, '_' | '-')
                })
                .next()?;
            Some(id.to_ascii_lowercase())
        })
        .collect();
    let count = cleanup_expired_cookie_probes(&root, std::time::SystemTime::now(), |path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix(CLAUDE_COOKIE_PROBE_PREFIX))
            .is_some_and(|id| active_probes.contains(&id.to_ascii_lowercase()))
    })?;
    if count != 0 {
        logger::log_info(&format!(
            "[Claude Auth] 已清理 {count} 个过期 Cookie 探测目录"
        ));
    }
    Ok(())
}

pub fn start_desktop_storage_maintenance() {
    static START: std::sync::Once = std::sync::Once::new();
    START.call_once(|| {
        tauri::async_runtime::spawn(async {
            tokio::time::sleep(Duration::from_secs(30)).await;
            loop {
                match tauri::async_runtime::spawn_blocking(maintain_desktop_storage).await {
                    Ok(Ok(())) => (),
                    Ok(Err(error)) => {
                        logger::log_warn(&format!("[Claude Auth] 临时存储维护失败: {error}"))
                    }
                    Err(error) => {
                        logger::log_warn(&format!("[Claude Auth] 临时存储维护任务失败: {error}"))
                    }
                }
                tokio::time::sleep(Duration::from_secs(6 * 60 * 60)).await;
            }
        });
    });
}

#[cfg(test)]
mod claude_desktop_storage_tests {
    use super::*;

    #[test]
    fn ready_electron_runtime_removes_the_archive_and_remains_reusable() {
        let root = tempfile::tempdir().unwrap();
        let asset = ElectronRuntimeAsset {
            platform_key: "fixture",
            file_name: "electron.zip",
            sha256: "",
            executable_relative: "electron",
        };
        let runtime = root.path().join(asset.platform_key);
        fs::create_dir(&runtime).unwrap();
        let executable = runtime.join(asset.executable_relative);
        fs::write(&executable, "fixture executable").unwrap();
        let archive = root.path().join(asset.file_name);
        fs::write(&archive, "obsolete local download").unwrap();

        assert_eq!(
            ensure_electron_runtime_in_root(&asset, root.path(), None).unwrap(),
            executable
        );
        assert!(!archive.exists());
        assert!(executable.is_file());
        assert!(extract_electron_runtime_zip(&asset, &archive, &runtime, None).is_ok());
    }

    #[test]
    fn cleanup_preserves_recent_active_and_unrelated_directories() {
        let root = tempfile::tempdir().unwrap();
        for name in [
            "cookie_probe_expired",
            "cookie_probe_active",
            "manual-login",
        ] {
            fs::create_dir(root.path().join(name)).unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(
            root.path().join("manual-login"),
            root.path().join("cookie_probe_link"),
        )
        .unwrap();
        let now = std::time::SystemTime::now();
        assert_eq!(
            cleanup_expired_cookie_probes(root.path(), now, |_| false).unwrap(),
            0
        );
        let future = now + CLAUDE_TEMP_STORAGE_MAX_AGE + Duration::from_secs(1);
        assert_eq!(
            cleanup_expired_cookie_probes(root.path(), future, |path| path
                .ends_with("cookie_probe_active"))
            .unwrap(),
            1
        );
        assert!(!root.path().join("cookie_probe_expired").exists());
        assert!(root.path().join("cookie_probe_active").is_dir());
        assert!(root.path().join("manual-login").is_dir());
        #[cfg(unix)]
        assert!(root.path().join("cookie_probe_link").is_symlink());
        assert_eq!(
            cleanup_expired_cookie_probes(root.path(), future, |_| true).unwrap(),
            0
        );
    }
}
