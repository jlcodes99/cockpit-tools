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
const WORKBUDDY_PRODUCT_MANIFEST: &str = "resources/app.asar.unpacked/cli/product.json";

/// The product manifest sits at the product root, but the installation tree
/// also ships vendored helpers (CLI wrappers, sandbox binaries, upgraders)
/// several directories below that root. Looking only at the executable's
/// direct parent therefore misses the manifest of every nested helper and
/// lets the international (AI) build pass as the domestic one.
#[cfg(target_os = "windows")]
const WORKBUDDY_PRODUCT_MANIFEST_MAX_DEPTH: usize = 10;

#[cfg(target_os = "windows")]
fn workbuddy_product_manifest(executable: &Path) -> Option<std::path::PathBuf> {
    let parent = executable.parent()?;
    parent
        .ancestors()
        .take(WORKBUDDY_PRODUCT_MANIFEST_MAX_DEPTH)
        .map(|ancestor| ancestor.join(WORKBUDDY_PRODUCT_MANIFEST))
        .find(|candidate| candidate.is_file())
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
    let Some(metadata) = workbuddy_product_manifest(executable) else {
        return false;
    };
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
        // Vendored helpers (CLI wrappers, sandbox binaries, upgraders) live in
        // the same installation tree as the client, but none of them can host a
        // desktop session. Starting one leaves the real client running with the
        // previous account, so the account switch never reaches the client.
        // Only the Windows tree ships such nested helpers; the macOS bundle is
        // resolved through its own `.app` handling.
        #[cfg(target_os = "windows")]
        let is_desktop = is_workbuddy_desktop_executable(&executable);
        #[cfg(not(target_os = "windows"))]
        let is_desktop = true;
        if is_desktop && !workbuddy_install_is_international(&executable) {
            return Ok(executable);
        }
        if !is_desktop {
            crate::modules::logger::log_warn(&format!(
                "[WorkBuddy Resolve] 配置的启动路径不是 WorkBuddy 客户端，改用自动检测：{}",
                executable.display()
            ));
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

#[cfg(all(test, target_os = "windows"))]
mod workbuddy_product_manifest_tests {
    use super::*;

    fn write_product_manifest(root: &Path, body: &str) {
        let dir = root.join("resources/app.asar.unpacked/cli");
        std::fs::create_dir_all(&dir).expect("create product dir");
        std::fs::write(dir.join("product.json"), body).expect("write product.json");
    }

    fn write_vendor_binary(root: &Path, name: &str) -> PathBuf {
        let dir = root.join("resources/app.asar.unpacked/cli/vendor/sandbox/5.12.11");
        std::fs::create_dir_all(&dir).expect("create vendor dir");
        let binary = dir.join(name);
        std::fs::write(&binary, b"").expect("write vendor binary");
        binary
    }

    #[test]
    fn nested_vendor_binary_is_recognized_as_the_international_product() {
        let temp = tempfile::tempdir().expect("temp dir");
        let root = temp.path().join("versions/5.12.5");
        std::fs::create_dir_all(&root).expect("create version dir");
        write_product_manifest(
            &root,
            r#"{"productName":"WorkBuddy AI","applicationName":"workbuddy-ai","isOversea":true}"#,
        );
        let binary = write_vendor_binary(&root, "betterleaks.exe");

        assert!(workbuddy_product_is_international(&binary));
        assert!(workbuddy_install_is_international(&binary));
    }

    #[test]
    fn nested_vendor_binary_of_the_domestic_product_stays_domestic() {
        let temp = tempfile::tempdir().expect("temp dir");
        let root = temp.path().join("versions/5.13.2");
        std::fs::create_dir_all(&root).expect("create version dir");
        write_product_manifest(
            &root,
            r#"{"productName":"WorkBuddy","applicationName":"WorkBuddy"}"#,
        );
        let binary = write_vendor_binary(&root, "betterleaks.exe");

        assert!(!workbuddy_product_is_international(&binary));
        assert!(!workbuddy_install_is_international(&binary));
    }

    #[test]
    fn desktop_binary_beside_the_manifest_resolves_to_that_manifest() {
        let temp = tempfile::tempdir().expect("temp dir");
        let root = temp.path().join("versions/5.13.2");
        std::fs::create_dir_all(&root).expect("create version dir");
        write_product_manifest(&root, r#"{"productName":"WorkBuddy"}"#);
        let binary = root.join("WorkBuddy-app.exe");
        std::fs::write(&binary, b"").expect("write desktop binary");
        let expected = root.join("resources/app.asar.unpacked/cli/product.json");

        assert_eq!(
            workbuddy_product_manifest(&binary).as_deref(),
            Some(expected.as_path())
        );
        assert!(!workbuddy_product_is_international(&binary));
    }

    #[test]
    fn manifest_beyond_the_search_depth_is_not_picked_up() {
        let temp = tempfile::tempdir().expect("temp dir");
        let root = temp.path().join("versions/5.13.2");
        std::fs::create_dir_all(&root).expect("create version dir");
        write_product_manifest(&root, r#"{"productName":"WorkBuddy AI","isOversea":true}"#);
        let deep = root.join(
            "resources/app.asar.unpacked/cli/vendor/sandbox/5.12.11/nested/deeper/deepest/extra1/extra2/tool.exe",
        );
        std::fs::create_dir_all(deep.parent().expect("vendor dir")).expect("create vendor dir");
        std::fs::write(&deep, b"").expect("write vendor binary");

        assert!(!workbuddy_product_is_international(&deep));
    }
}
