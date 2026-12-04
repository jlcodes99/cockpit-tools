use crate::models::gemini_desktop::{
    GeminiDesktopAuthFlow, GeminiDesktopClientInfo, GeminiDesktopStatus,
};

#[cfg(any(target_os = "windows", test))]
#[path = "gemini_desktop_windows.rs"]
mod windows_client;

#[cfg(any(target_os = "windows", test))]
#[path = "gemini_desktop_windows_session.rs"]
pub(super) mod windows_session;

#[cfg(target_os = "windows")]
pub(super) use windows_client::native;

#[cfg(any(target_os = "macos", target_os = "windows"))]
const PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub(super) async fn probe<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    static PROBE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let permit = PROBE.try_acquire().map_err(|_| "GEMINI_DESKTOP_PROBE_BUSY")?;
    let task = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        work()
    });
    tokio::time::timeout(PROBE_TIMEOUT, task)
        .await
        .map_err(|_| "GEMINI_DESKTOP_PROBE_TIMEOUT")?
        .map_err(|_| "GEMINI_DESKTOP_PROBE_FAILED")?
}

pub(crate) async fn status() -> Result<GeminiDesktopStatus, String> {
    #[cfg(target_os = "macos")]
    {
        probe(|| {
            Ok(if native::app_path().is_some() {
                GeminiDesktopStatus::Available
            } else {
                GeminiDesktopStatus::NotFound
            })
        })
        .await
    }
    #[cfg(target_os = "windows")]
    return probe(|| Ok(windows_client::status())).await;
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    Ok(GeminiDesktopStatus::Unsupported)
}

pub(crate) async fn info() -> Result<GeminiDesktopClientInfo, String> {
    #[cfg(target_os = "macos")]
    {
        probe(native::info).await
    }
    #[cfg(target_os = "windows")]
    return probe(|| Ok(windows_client::info())).await;
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    Ok(GeminiDesktopClientInfo {
        status: GeminiDesktopStatus::Unsupported,
        auth_flow: GeminiDesktopAuthFlow::Oauth,
        native_account_management: false,
        account_picker: false,
        app_path: None,
        version: None,
        running: false,
        active_user_alias: None,
        stored_aliases: Vec::new(),
    })
}

pub(crate) async fn launch() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        tokio::task::spawn_blocking(native::launch)
            .await
            .map_err(|_| "GEMINI_DESKTOP_LAUNCH_FAILED".to_string())?
    }
    #[cfg(target_os = "windows")]
    return probe(windows_client::launch).await;
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    Err("GEMINI_DESKTOP_LAUNCH_UNSUPPORTED".into())
}

#[cfg(target_os = "windows")]
pub(super) async fn open_account_picker() -> Result<(), String> {
    probe(windows_client::open_account_picker).await
}

#[cfg(target_os = "macos")]
pub(super) mod native {
    use super::*;
    use crate::{
        modules::{
            gemini_desktop_crypto::{AccountConfig, Keystore},
            process_timeout::output_with_timeout,
        },
    };
    use base64::{engine::general_purpose::STANDARD, Engine};
    use objc2_app_kit::{NSRunningApplication, NSWorkspace};
    use objc2_foundation::NSString;
    use sha2::{Digest, Sha256};
    use std::{
        collections::HashSet,
        fs::{self, File},
        io::{ErrorKind, Read},
        os::unix::ffi::OsStrExt,
        path::{Path, PathBuf},
        process::Command,
        time::{Duration, Instant},
    };
    use tokio::sync::Semaphore;

    pub const BUNDLE: &str = "com.google.GeminiMacOS";
    const MAX_LOCAL_FILE: u64 = 4 * 1024 * 1024;
    static KEYCHAIN: Semaphore = Semaphore::const_new(1);

    pub fn home() -> Result<PathBuf, String> {
        dirs::home_dir().ok_or_else(|| "GEMINI_DESKTOP_HOME_UNAVAILABLE".into())
    }

    pub fn root() -> Result<PathBuf, String> {
        Ok(home()?.join("Library/Application Support").join(BUNDLE))
    }

    pub fn app_path() -> Option<PathBuf> {
        objc2::rc::autoreleasepool(|_| {
            NSWorkspace::sharedWorkspace()
                .URLForApplicationWithBundleIdentifier(&NSString::from_str(BUNDLE))
                .and_then(|url| url.path())
                .map(|path| PathBuf::from(path.to_string()))
        })
    }

    pub fn running_pids() -> Vec<libc::pid_t> {
        objc2::rc::autoreleasepool(|_| {
            NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(
                BUNDLE,
            ))
            .to_vec()
            .iter()
            .map(|app| app.processIdentifier())
            .filter(|pid| *pid > 1)
            .collect()
        })
    }

    pub fn launch() -> Result<(), String> {
        let mut command = Command::new("/usr/bin/open");
        command.args(["-b", BUNDLE]);
        let output = output_with_timeout(&mut command, Duration::from_secs(4))
            .map_err(|error| format!("GEMINI_DESKTOP_LAUNCH_FAILED: {error}"))?;
        if output.status.success() {
            Ok(())
        } else {
            Err(format!("GEMINI_DESKTOP_LAUNCH_FAILED: {}", output.status))
        }
    }

    pub fn stop_if_running() -> Result<(), String> {
        let pids = running_pids();
        for pid in &pids {
            // Bundle ID lookup scopes termination to the official desktop application.
            if unsafe { libc::kill(*pid, libc::SIGTERM) } != 0
                && std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
            {
                return Err("GEMINI_DESKTOP_TERMINATE_FAILED".into());
            }
        }
        let deadline = Instant::now() + PROBE_TIMEOUT;
        while !running_pids().is_empty() {
            if Instant::now() >= deadline {
                return Err("GEMINI_DESKTOP_TERMINATE_TIMEOUT".into());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(())
    }

    pub fn file(path: &Path) -> Result<Option<Vec<u8>>, String> {
        let info = match fs::symlink_metadata(path) {
            Ok(info) => info,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("GEMINI_LOCAL_READ: {error}")),
        };
        if !info.is_file() || info.len() > MAX_LOCAL_FILE {
            return Err("GEMINI_LOCAL_UNSAFE_FILE".into());
        }
        use std::os::unix::fs::OpenOptionsExt;
        let mut bytes = Vec::new();
        File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
            .and_then(|file| file.take(MAX_LOCAL_FILE + 1).read_to_end(&mut bytes))
            .map_err(|error| format!("GEMINI_LOCAL_READ: {error}"))?;
        if bytes.len() as u64 > MAX_LOCAL_FILE {
            return Err("GEMINI_LOCAL_UNSAFE_FILE".into());
        }
        Ok(Some(bytes))
    }

    pub fn config(root: &Path) -> Result<(Option<Vec<u8>>, AccountConfig), String> {
        let raw = file(&root.join("account_config"))?;
        let config = AccountConfig::parse(raw.as_deref().unwrap_or_default())?;
        Ok((raw, config))
    }

    pub fn alias(value: &str) -> bool {
        value.strip_prefix("user").is_some_and(|suffix| {
            !suffix.is_empty()
                && suffix.len() <= 10
                && suffix.bytes().all(|byte| byte.is_ascii_digit())
        })
    }

    pub fn aliases(config: &AccountConfig) -> Vec<String> {
        let mut seen = HashSet::new();
        config
            .stored
            .iter()
            .filter_map(|entry| entry.alias.as_deref())
            .chain(config.active.as_deref())
            .filter(|value| alias(value) && seen.insert(*value))
            .map(str::to_owned)
            .collect()
    }

    pub fn checked_dir(path: &Path) -> Result<bool, String> {
        match fs::symlink_metadata(path) {
            Ok(metadata) if metadata.is_dir() => Ok(true),
            Ok(_) => Err("GEMINI_LOCAL_UNSAFE_DIRECTORY".into()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
            Err(error) => Err(format!("GEMINI_LOCAL_READ: {error}")),
        }
    }

    fn version(app: &Path) -> Option<String> {
        let plist = plist::Value::from_file(app.join("Contents/Info.plist")).ok()?;
        let values = plist.as_dictionary()?;
        values
            .get("CFBundleShortVersionString")
            .or_else(|| values.get("CFBundleVersion"))
            .and_then(plist::Value::as_string)
            .map(str::to_owned)
    }

    pub fn info() -> Result<GeminiDesktopClientInfo, String> {
        let app = app_path();
        let root = root()?;
        let (_, config) = config(&root)?;
        let stored_aliases = aliases(&config);
        Ok(GeminiDesktopClientInfo {
            status: if app.is_some() {
                GeminiDesktopStatus::Available
            } else {
                GeminiDesktopStatus::NotFound
            },
            auth_flow: GeminiDesktopAuthFlow::Oauth,
            native_account_management: true,
            account_picker: false,
            app_path: app.as_ref().map(|path| path.to_string_lossy().into_owned()),
            version: app.as_deref().and_then(version),
            running: !running_pids().is_empty(),
            active_user_alias: config.active,
            stored_aliases,
        })
    }

    fn keychain_password(output: Vec<u8>) -> Result<Keystore, String> {
        if let Ok(keys) = Keystore::parse(&output) {
            return Ok(keys);
        }
        // security prints binary password bytes in hexadecimal form.
        let text = std::str::from_utf8(&output)
            .map_err(|_| "GEMINI_KEYCHAIN_FORMAT")?
            .trim();
        let hex = text.strip_prefix("0x").unwrap_or(text);
        if hex.len() % 2 == 0 && !hex.is_empty() && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            let bytes = (0..hex.len())
                .step_by(2)
                .map(|start| u8::from_str_radix(&hex[start..start + 2], 16))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| "GEMINI_KEYCHAIN_FORMAT")?;
            return Keystore::parse(&bytes);
        }
        if let Ok(bytes) = STANDARD.decode(text) {
            return Keystore::parse(&bytes);
        }
        Err("GEMINI_KEYCHAIN_FORMAT".into())
    }

    pub async fn keys() -> Result<Keystore, String> {
        let permit = KEYCHAIN.try_acquire().map_err(|_| "GEMINI_KEYCHAIN_BUSY")?;
        let read = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let path = home()?.join("Library/Keychains/login.keychain-db");
            let mut command = Command::new("/usr/bin/security");
            command
                .args([
                    "find-generic-password",
                    "-s",
                    "Gemini Safe Storage",
                    "-a",
                    "Gemini Keys",
                    "-w",
                ])
                .arg(path);
            let output =
                output_with_timeout(&mut command, Duration::from_secs(4)).map_err(|error| {
                    if error.kind() == ErrorKind::TimedOut {
                        "GEMINI_KEYCHAIN_TIMEOUT"
                    } else {
                        "GEMINI_KEYCHAIN_UNAVAILABLE"
                    }
                })?;
            if !output.status.success() {
                return Err("GEMINI_KEYCHAIN_ACCESS_REQUIRED".into());
            }
            keychain_password(output.stdout)
        });
        tokio::time::timeout(PROBE_TIMEOUT, read)
            .await
            .map_err(|_| "GEMINI_KEYCHAIN_TIMEOUT")?
            .map_err(|_| "GEMINI_KEYCHAIN_TASK_FAILED")?
    }

    pub fn snapshot_origin(root: &Path) -> Result<String, String> {
        let path = root
            .canonicalize()
            .map_err(|_| "GEMINI_LOCAL_ORIGIN_UNAVAILABLE")?;
        let mut host = [0u8; 16];
        let deadline = libc::timespec {
            tv_sec: 1,
            tv_nsec: 0,
        };
        // The OS provides a per-machine UUID. Hash it with the canonical profile
        // directory to avoid exposing the host identifier in exported metadata.
        if unsafe { libc::gethostuuid(host.as_mut_ptr(), &deadline) } != 0 || host == [0; 16] {
            return Err("GEMINI_LOCAL_ORIGIN_UNAVAILABLE".into());
        }
        let mut digest = Sha256::new();
        digest.update(host);
        digest.update(path.as_os_str().as_bytes());
        Ok(format!("{:x}", digest.finalize()))
    }
}
