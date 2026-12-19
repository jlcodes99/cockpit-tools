use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use url::Url;

#[cfg(target_os = "linux")]
pub(super) fn find_binary_in_path(name: &str) -> Option<std::path::PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

#[cfg(target_os = "windows")]
pub(super) fn expand_windows_env_vars(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after_start = &rest[start + 1..];
        if let Some(end) = after_start.find('%') {
            let var_name = &after_start[..end];
            if !var_name.is_empty() {
                if let Some(val) = std::env::var_os(var_name) {
                    out.push_str(&val.to_string_lossy());
                    rest = &after_start[end + 1..];
                    continue;
                }
            }
            out.push('%');
            out.push_str(var_name);
            out.push('%');
            rest = &after_start[end + 1..];
        } else {
            out.push('%');
            out.push_str(after_start);
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}

const UNAVAILABLE: &str = "AUTHORIZATION_BROWSER_UNAVAILABLE";
const OPEN_FAILED: &str = "AUTHORIZATION_BROWSER_OPEN_FAILED";

const CUSTOM_PREFIX: &str = "custom:";
const INVALID_PROGRAM: &str = "AUTHORIZATION_BROWSER_INVALID_PROGRAM";

#[derive(Serialize)]
pub(crate) struct BrowserApplication {
    id: String,
    name: String,
}

const BROWSERS: &[(&str, &str)] = &[
    ("chrome", "Google Chrome"),
    ("edge", "Microsoft Edge"),
    ("safari", "Safari"),
    ("firefox", "Firefox"),
    ("brave", "Brave"),
    ("chromium", "Chromium"),
    ("vivaldi", "Vivaldi"),
    ("opera", "Opera"),
];

#[cfg(target_os = "macos")]
fn bundle_id(id: &str) -> Option<&'static str> {
    Some(match id {
        "chrome" => "com.google.Chrome",
        "edge" => "com.microsoft.edgemac",
        "safari" => "com.apple.Safari",
        "firefox" => "org.mozilla.firefox",
        "brave" => "com.brave.Browser",
        "chromium" => "org.chromium.Chromium",
        "vivaldi" => "com.vivaldi.Vivaldi",
        "opera" => "com.operasoftware.Opera",
        _ => return None,
    })
}

#[cfg(target_os = "macos")]
fn installed_application(id: &str) -> Option<PathBuf> {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::NSString;

    let identifier = bundle_id(id)?;
    objc2::rc::autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .URLForApplicationWithBundleIdentifier(&NSString::from_str(identifier))
            .map(|_| PathBuf::from(identifier))
    })
}

#[cfg(windows)]
pub(super) fn installed_application(id: &str) -> Option<PathBuf> {
    use winreg::{
        enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
        RegKey,
    };

    let (executable, relative_paths): (&str, &[&str]) = match id {
        "chrome" => ("chrome.exe", &["Google/Chrome/Application/chrome.exe"]),
        "edge" => ("msedge.exe", &["Microsoft/Edge/Application/msedge.exe"]),
        "firefox" => ("firefox.exe", &["Mozilla Firefox/firefox.exe"]),
        "brave" => (
            "brave.exe",
            &["BraveSoftware/Brave-Browser/Application/brave.exe"],
        ),
        "chromium" => ("chromium.exe", &["Chromium/Application/chrome.exe"]),
        "vivaldi" => ("vivaldi.exe", &["Vivaldi/Application/vivaldi.exe"]),
        "opera" => (
            "opera.exe",
            &[
                "Programs/Opera/opera.exe",
                "Programs/Opera/launcher.exe",
                "Opera/launcher.exe",
            ],
        ),
        _ => return None,
    };
    let key = format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{executable}");
    let registered = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .filter_map(|hive| {
            let key = RegKey::predef(hive).open_subkey(&key).ok()?;
            let path = key.get_value::<String, _>("").ok()?;
            Some(PathBuf::from(expand_windows_env_vars(
                path.trim_matches('"'),
            )))
        });
    let candidates = [
        "LOCALAPPDATA",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
    ]
    .into_iter()
    .filter_map(std::env::var_os)
    .flat_map(|root| {
        let root = PathBuf::from(root);
        relative_paths.iter().map(move |path| root.join(path))
    });
    registered
        .chain(candidates)
        .find(|path| path.is_absolute() && path.is_file())
}

#[cfg(target_os = "linux")]
fn installed_application(id: &str) -> Option<PathBuf> {
    let commands: &[&str] = match id {
        "chrome" => &["google-chrome", "google-chrome-stable"],
        "edge" => &["microsoft-edge", "microsoft-edge-stable"],
        "firefox" => &["firefox"],
        "brave" => &["brave-browser"],
        "chromium" => &["chromium", "chromium-browser"],
        "vivaldi" => &["vivaldi", "vivaldi-stable"],
        "opera" => &["opera"],
        _ => return None,
    };
    commands
        .iter()
        .find_map(|name| find_binary_in_path(name).filter(|path| path.is_absolute()))
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
fn installed_application(_: &str) -> Option<PathBuf> {
    None
}

pub(crate) fn list_browsers() -> Vec<BrowserApplication> {
    BROWSERS
        .iter()
        .filter(|(id, _)| installed_application(id).is_some())
        .map(|(id, name)| BrowserApplication {
            id: (*id).into(),
            name: (*name).into(),
        })
        .collect()
}

#[cfg(unix)]
fn executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;

    path.metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

#[cfg(windows)]
fn executable_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
        && path.is_file()
}

#[cfg(not(any(unix, windows)))]
fn executable_file(_: &Path) -> bool {
    false
}

#[cfg(target_os = "macos")]
fn is_app_bundle(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
        && path.is_dir()
}

fn custom_program(raw: &str) -> Result<&Path, &'static str> {
    let path = Path::new(raw);
    if !path.is_absolute() {
        return Err(INVALID_PROGRAM);
    }
    #[cfg(target_os = "macos")]
    if is_app_bundle(path) {
        use objc2_foundation::{NSBundle, NSString};

        let executable = objc2::rc::autoreleasepool(|_| {
            NSBundle::bundleWithPath(&NSString::from_str(raw))
                .and_then(|bundle| bundle.executablePath())
                .map(|executable| PathBuf::from(executable.to_string()))
        });
        return executable
            .filter(|executable| executable_file(executable))
            .map(|_| path)
            .ok_or(INVALID_PROGRAM);
    }
    executable_file(path).then_some(path).ok_or(INVALID_PROGRAM)
}

pub(crate) fn validate_custom_browser(raw: &str) -> Result<BrowserApplication, String> {
    let raw = raw.trim();
    let raw = raw
        .strip_prefix('"')
        .and_then(|path| path.strip_suffix('"'))
        .unwrap_or(raw);
    let path = custom_program(raw)?;
    let name = path
        .file_stem()
        .and_then(|name| name.to_str())
        .ok_or(INVALID_PROGRAM)?;
    if name.trim().is_empty() {
        return Err(INVALID_PROGRAM.into());
    }
    Ok(BrowserApplication {
        id: format!("{CUSTOM_PREFIX}{raw}"),
        name: name.into(),
    })
}

pub(crate) fn web_url(raw: &str) -> Result<Url, String> {
    let url = Url::parse(raw.trim()).map_err(|_| "AUTHORIZATION_BROWSER_INVALID_LINK")?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("AUTHORIZATION_BROWSER_INVALID_LINK".into());
    }
    Ok(url)
}

fn custom_command(path: &Path) -> Command {
    #[cfg(target_os = "macos")]
    if is_app_bundle(path) {
        let mut command = Command::new("/usr/bin/open");
        command.arg("-a").arg(path);
        return command;
    }
    Command::new(path)
}

fn browser_command(id: &str, url: &Url) -> Result<Command, String> {
    let mut command = if let Some(path) = id.strip_prefix(CUSTOM_PREFIX) {
        custom_command(custom_program(path).map_err(|_| UNAVAILABLE)?)
    } else {
        let application = installed_application(id).ok_or(UNAVAILABLE)?;
        #[cfg(target_os = "macos")]
        {
            let mut open = Command::new("/usr/bin/open");
            open.arg("-b").arg(application);
            open
        }
        #[cfg(not(target_os = "macos"))]
        Command::new(application)
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command
        .arg(url.as_str())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(command)
}

pub(super) fn open_browser(id: &str, url: &Url) -> Result<(), String> {
    let mut command = browser_command(id, url)?;
    #[cfg(target_os = "macos")]
    if command.get_program() == "/usr/bin/open" {
        let output = crate::modules::process_timeout::output_with_timeout(
            &mut command,
            std::time::Duration::from_secs(5),
        )
        .map_err(|_| OPEN_FAILED)?;
        return output
            .status
            .success()
            .then_some(())
            .ok_or_else(|| OPEN_FAILED.into());
    }

    let mut child = command.spawn().map_err(|_| OPEN_FAILED)?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

pub(crate) async fn open_link(
    app: &tauri::AppHandle,
    browser_id: Option<String>,
    link: &str,
) -> Result<(), String> {
    let url = web_url(link)?;
    if let Some(id) = browser_id {
        return tauri::async_runtime::spawn_blocking(move || open_browser(&id, &url))
            .await
            .map_err(|_| OPEN_FAILED)?;
    }
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_url(url.as_str(), None::<&str>)
        .map_err(|_| OPEN_FAILED.into())
}

#[tauri::command]
pub(crate) async fn authorization_list_browsers() -> Result<Vec<BrowserApplication>, String> {
    tauri::async_runtime::spawn_blocking(list_browsers)
        .await
        .map_err(|_| "AUTHORIZATION_BROWSER_LIST_FAILED".into())
}

#[tauri::command]
pub(crate) async fn authorization_validate_browser(path: String) -> Result<BrowserApplication, String> {
    tauri::async_runtime::spawn_blocking(move || validate_custom_browser(&path))
        .await
        .map_err(|_| INVALID_PROGRAM)?
}

#[tauri::command]
pub(crate) async fn authorization_open_link(
    app_handle: tauri::AppHandle,
    browser_id: Option<String>,
    link: String,
) -> Result<(), String> {
    open_link(&app_handle, browser_id, &link).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(unix, windows))]
    #[test]
    fn custom_browser_uses_the_selected_program_and_rechecks_it_before_opening() {
        let root = tempfile::tempdir().unwrap();
        let executable = root.path().join("Portable Browser.exe");
        std::fs::write(&executable, b"fixture").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700)).unwrap();
        }

        let path = executable.to_str().unwrap();
        let entry = validate_custom_browser(&format!("  \"{path}\"  ")).unwrap();
        assert_eq!(entry.name, "Portable Browser");
        assert!(validate_custom_browser("Portable Browser.exe").is_err());
        assert!(validate_custom_browser(&format!("{path} --incognito")).is_err());

        let url = web_url("https://example.com/auth?state=a&other=b").unwrap();
        let command = browser_command(&entry.id, &url).unwrap();
        assert_eq!(command.get_program(), executable.as_os_str());
        assert_eq!(command.get_args().collect::<Vec<_>>(), [url.as_str()]);
        std::fs::remove_file(executable).unwrap();
        assert_eq!(browser_command(&entry.id, &url).unwrap_err(), UNAVAILABLE);
    }

    #[test]
    fn browser_links_allow_web_urls_and_pass_a_single_url_argument() {
        let url = web_url("https://example.com/oauth?prompt=login&state=test").unwrap();
        for invalid in [
            "file:///tmp/example",
            "javascript:alert(1)",
            "https://user:pass@example.com",
        ] {
            assert!(web_url(invalid).is_err());
        }
        assert_eq!(browser_command("unknown", &url).unwrap_err(), UNAVAILABLE);
        for browser in list_browsers() {
            let command = browser_command(&browser.id, &url).unwrap();
            let args: Vec<_> = command.get_args().collect();
            assert_eq!(args.last().unwrap(), &url.as_str());
            assert!(!args
                .iter()
                .any(|arg| arg.to_string_lossy().starts_with("--profile")));
        }
    }
}
