//! New Grok Build installations retain the Cursor executable and data directory.
//! Upgrades may keep the old bundle. Keep existing installs first in auto-detection.
use std::path::{Path, PathBuf};

const EXECUTABLES: [&str; 3] = [
    "Cursor.app/Contents/MacOS/Cursor",
    "Cursor.app/Contents/MacOS/Electron",
    "Grok Build.app/Contents/MacOS/Cursor",
];

pub(crate) fn detect_in(applications: &Path) -> Option<PathBuf> {
    EXECUTABLES
        .iter()
        .map(|relative| applications.join(relative))
        .find(|exe| exe.is_file())
}

// This prefilter is followed by the existing exact configured executable check.
pub(crate) fn is_main_process(command: &str) -> bool {
    let lower = command.to_ascii_lowercase();
    let Some((bundle, rest)) = lower.split_once(".app/contents/macos/") else {
        return false;
    };
    let end_of_exe = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let start = bundle.rfind('/').map_or(0, |pos| pos + 1);
    let end = lower.len() - rest.len() + end_of_exe;
    !lower.contains("--type=")
        && EXECUTABLES
            .iter()
            .any(|path| path.eq_ignore_ascii_case(&lower[start..end]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_macos_detects_new_bundle_and_preserves_legacy_priority() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        assert_eq!(detect_in(dir), None);
        for relative in EXECUTABLES.iter().rev() {
            let path = dir.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, []).unwrap();
            assert_eq!(detect_in(dir), Some(path));
        }
    }

    #[test]
    fn cursor_macos_recognizes_main_process_but_not_helpers_or_similar_names() {
        for relative in EXECUTABLES {
            let command = format!("/Applications/{relative} --user-data-dir=/tmp/profile");
            assert!(is_main_process(&command));
            assert!(is_main_process(&command.to_lowercase()));
            assert!(!is_main_process(&format!("{command} --type=renderer")));
        }
        for command in [
            "/Applications/Grok.app/Contents/MacOS/Cursor",
            "/Applications/Other Grok Build.app/Contents/MacOS/Cursor",
            "/Applications/Grok Build.app/Contents/MacOS/CursorHelper",
            "/Applications/Grok Build.app/Contents/Frameworks/Cursor Helper.app/Contents/MacOS/Cursor Helper",
            "/Applications/Grok Build.app/Contents/Resources/app/bin/code",
        ] {
            assert!(!is_main_process(command), "{command}");
        }
    }
}
