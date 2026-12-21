use std::io::Read;
use std::path::Path;

pub(super) fn is_portable(exe: &Path, bundle: Option<&str>) -> bool {
    // Installer metadata wins even if someone copied ZIP files into an installation.
    if bundle.is_some() {
        return false;
    }
    let Some(dir) = exe.parent() else {
        return false;
    };
    if dir.join("cockpit-tools.portable").is_file() {
        return true;
    }

    // Older ZIPs (including v1.5.10) have no marker. Match the shipped README
    // and companion CLI, never a directory name or write access alone.
    let Some(name) = exe.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    if !dir.join("cockpit-cli-bundled.exe").is_file() || dir.join("uninstall.exe").is_file() {
        return false;
    }
    let Ok(file) = std::fs::File::open(dir.join("README.txt")) else {
        return false;
    };
    let mut header = String::new();
    if file.take(1024).read_to_string(&mut header).is_err() {
        return false;
    }
    let mut lines = header.lines();
    lines.next() == Some("Cockpit Tools portable edition")
        && lines.next() == Some("")
        && lines.next() == Some(format!("Extract this folder and run {name}.").as_str())
        && lines.next() == Some("Windows 10/11 with Microsoft Edge WebView2 Runtime is required.")
}

#[cfg(test)]
mod tests {
    use super::is_portable;
    use std::fs;

    #[test]
    fn marker_is_local_to_the_executable_and_respects_installer_metadata() {
        let root = tempfile::tempdir().unwrap();
        let exe = root.path().join("cockpit-tools.exe");
        assert!(!is_portable(&exe, None));
        fs::write(root.path().join("cockpit-tools.portable"), []).unwrap();
        assert!(is_portable(&exe, None));
        assert!(!is_portable(&exe, Some("msi")));
        assert!(!is_portable(&exe, Some("nsis")));
        assert!(!is_portable(
            &root.path().join("app/cockpit-tools.exe"),
            None
        ));
    }

    #[test]
    fn legacy_zip_needs_the_bundled_cli_and_matching_readme() {
        let root = tempfile::tempdir().unwrap();
        let exe = root.path().join("cockpit-tools.exe");
        let readme = root.path().join("README.txt");
        let text = "Cockpit Tools portable edition\r\n\r\n\
                    Extract this folder and run cockpit-tools.exe.\r\n\
                    Windows 10/11 with Microsoft Edge WebView2 Runtime is required.\r\n";
        fs::write(&readme, text).unwrap();
        assert!(!is_portable(&exe, None));
        fs::write(root.path().join("cockpit-cli-bundled.exe"), []).unwrap();
        assert!(is_portable(&exe, None));
        assert!(!is_portable(&exe, Some("nsis")));
        assert!(!is_portable(&root.path().join("other.exe"), None));
        fs::write(&readme, "Cockpit Tools portable edition\r\n").unwrap();
        assert!(!is_portable(&exe, None));
        fs::write(&readme, text).unwrap();
        fs::write(root.path().join("uninstall.exe"), []).unwrap();
        assert!(!is_portable(&exe, None));
    }
}
