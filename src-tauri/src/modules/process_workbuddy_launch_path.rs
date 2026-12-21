#[cfg(target_os = "macos")]
fn workbuddy_bundle_is_international(path: &Path) -> bool {
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    std::iter::once(resolved.as_path())
        .chain((resolved != path).then_some(path))
        .any(|path| {
            let Some(bundle) = path.ancestors().find(|candidate| {
                candidate
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
            }) else {
                return false;
            };
            let manifest = plist::Value::from_file(bundle.join("Contents/Info.plist")).ok();
            manifest
                .as_ref()
                .and_then(plist::Value::as_dictionary)
                .and_then(|manifest| manifest.get("CFBundleIdentifier"))
                .and_then(plist::Value::as_string)
                == Some("com.workbuddy.workbuddy-ai")
        })
}

#[cfg(target_os = "windows")]
fn workbuddy_product_is_international(executable: &Path) -> bool {
    use std::io::{BufReader, Read};

    #[derive(Default, serde::Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    struct Product {
        is_oversea: bool,
        product_name: String,
        application_name: String,
    }
    let Some(parent) = executable.parent() else {
        return false;
    };
    let metadata = parent.join("resources/app.asar.unpacked/cli/product.json");
    let Ok(file) = std::fs::File::open(metadata) else {
        return false;
    };
    let product: Result<Product, _> =
        serde_json::from_reader(BufReader::new(file.take(1024 * 1024)));
    product.is_ok_and(|product| {
        product.is_oversea
            || product.product_name.eq_ignore_ascii_case("WorkBuddy AI")
            || product
                .application_name
                .eq_ignore_ascii_case("workbuddy-ai")
    })
}

fn workbuddy_install_is_international(executable: &Path) -> bool {
    #[cfg(target_os = "macos")]
    return workbuddy_bundle_is_international(executable);
    #[cfg(target_os = "windows")]
    {
        let resolved =
            std::fs::canonicalize(executable).unwrap_or_else(|_| executable.to_path_buf());
        return workbuddy_product_is_international(&resolved);
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = executable;
        false
    }
}

pub(crate) const WORKBUDDY_NODE_PATH_PREFIX: &str = "WORKBUDDY_NODE_APP_PATH:";

#[cfg(target_os = "windows")]
fn is_workbuddy_node_runtime(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("node.exe"))
}

#[cfg(target_os = "windows")]
pub(crate) fn validate_workbuddy_app_path(path: &Path) -> Result<(), String> {
    if is_workbuddy_node_runtime(path) {
        return Err(format!("{WORKBUDDY_NODE_PATH_PREFIX}{}", path.display()));
    }
    Ok(())
}

pub(crate) fn format_workbuddy_app_path_error(error: String, locale: &str) -> String {
    match error.strip_prefix(WORKBUDDY_NODE_PATH_PREFIX) {
        Some(path) => crate::modules::i18n::translate(
            locale,
            "workbuddy.errors.nodeAppPath",
            &[("path", path)],
        ),
        None => error,
    }
}

fn select_workbuddy_launch_path(
    custom: Option<&str>,
    detect: impl FnOnce() -> Option<std::path::PathBuf>,
) -> Result<std::path::PathBuf, String> {
    if let Some(custom) = custom {
        #[cfg(target_os = "windows")]
        validate_workbuddy_app_path(Path::new(custom))?;
        let executable = resolve_workbuddy_macos_exec_path(custom)
            .ok_or_else(|| app_path_missing_error("workbuddy"))?;
        if !workbuddy_install_is_international(&executable) {
            return Ok(executable);
        }
    }
    detect().ok_or_else(|| app_path_missing_error("workbuddy"))
}

#[cfg(target_os = "macos")]
fn workbuddy_macos_main_command_matches(cmdline: &str, expected: &str) -> bool {
    let Some(executable) = extract_macos_exe_from_cmdline(cmdline) else {
        return false;
    };
    if executable != expected
        && (!executable
            .to_ascii_lowercase()
            .contains(".app/contents/macos/")
            || normalize_path_for_compare(&executable) != expected)
    {
        return false;
    }
    let arguments = &cmdline[executable.len()..];
    if workbuddy_acp_launcher(arguments) { return false; }
    !arguments
        .split_whitespace()
        .any(|arg| arg.starts_with("--type="))
}

// ELECTRON_RUN_AS_NODE uses the same executable as the desktop, without --type.
fn workbuddy_acp_launcher(command: &str) -> bool {
    let path = command.replace('\\', "/").to_ascii_lowercase();
    (path.contains("/providers/cockpit/workbuddy/") && path.contains("/launch.cjs"))
        || path.contains("/launcher.cjs")
}

#[test]
fn workbuddy_acp_children_are_not_desktop_sessions() {
    assert!(workbuddy_acp_launcher(r#"WorkBuddy.exe "C:\User Data\providers\cockpit\workbuddy\id\launch.cjs""#));
    assert!(workbuddy_acp_launcher("/Applications/WorkBuddy /tmp/profile/launcher.cjs"));
    assert!(!workbuddy_acp_launcher("/Applications/WorkBuddy --user-data-dir=/tmp/desktop"));
}
