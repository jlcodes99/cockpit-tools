//! Orca puts each agy ACP chat in its own store. Only inspect immediate
//! slots, including the cross-volume fallback under the Gemini directory.

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub(super) fn discover_orca_data_dirs() -> (Vec<PathBuf>, Vec<String>) {
    let orca = crate::modules::orca::paths_and_process::default_user_data_dir().ok();
    let gemini = dirs::home_dir().map(|home| home.join(".gemini"));
    discover_from_dirs(orca.as_deref(), gemini.as_deref())
}

pub(super) fn discover_from_dirs(
    orca: Option<&Path>,
    gemini: Option<&Path>,
) -> (Vec<PathBuf>, Vec<String>) {
    let mut roots = BTreeSet::new();
    let mut warnings = Vec::new();
    let mut warn = |path: &Path, error: std::io::Error| {
        if error.kind() != ErrorKind::NotFound {
            warnings.push(format!(
                "Orca Antigravity discovery ({}): {error}",
                path.display()
            ));
        }
    };

    for parent in [
        orca.map(|dir| dir.join("agy-sessions")),
        gemini.map(|dir| dir.join("sessions")),
    ]
    .into_iter()
    .flatten()
    {
        let entries = match fs::read_dir(&parent) {
            Ok(entries) => entries,
            Err(error) => {
                warn(&parent, error);
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    warn(&parent, error);
                    continue;
                }
            };
            // Orca's nativeChatScratchFolderName is 32 lowercase hex digits.
            // In particular, ~/.gemini/sessions may contain unrelated directories.
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if name.len() != 32 || !name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
                continue;
            }
            let slot = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => {}
                Ok(_) => continue,
                Err(error) => {
                    warn(&slot, error);
                    continue;
                }
            }
            let conversations = slot.join("conversations");
            match fs::symlink_metadata(&conversations) {
                Ok(metadata) if metadata.is_dir() => match slot.canonicalize() {
                    Ok(root) => {
                        roots.insert(root);
                    }
                    Err(error) => warn(&slot, error),
                },
                Ok(_) => {}
                Err(error) => warn(&conversations, error),
            }
        }
    }
    warnings.sort();
    warnings.dedup();
    (roots.into_iter().collect(), warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_only_orca_slots_with_direct_conversation_stores() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("agy-sessions");
        let slot = root.join("0123456789abcdef0123456789abcdef");
        fs::create_dir_all(slot.join("conversations")).unwrap();
        fs::create_dir_all(root.join("unrelated/conversations")).unwrap();
        fs::create_dir_all(root.join("a".repeat(32)).join("nested/conversations")).unwrap();
        fs::create_dir_all(root.join("g".repeat(32)).join("conversations")).unwrap();
        fs::write(root.join("b".repeat(32)), b"not a directory").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let outside = tmp.path().join("outside");
            fs::create_dir_all(outside.join("conversations")).unwrap();
            symlink(&outside, root.join("c".repeat(32))).unwrap();
            let other = root.join("d".repeat(32));
            fs::create_dir(&other).unwrap();
            symlink(&outside, other.join("conversations")).unwrap();
        }
        let (roots, warnings) = discover_from_dirs(Some(tmp.path()), Some(tmp.path()));
        assert_eq!(roots, [slot.canonicalize().unwrap()]);
        assert!(warnings.is_empty());
    }

    #[test]
    fn reports_read_errors_without_hiding_the_cross_volume_fallback() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("agy-sessions"), b"not a directory").unwrap();
        let fallback = tmp.path().join("sessions").join("e".repeat(32));
        fs::create_dir_all(fallback.join("conversations")).unwrap();
        let (roots, warnings) = discover_from_dirs(Some(tmp.path()), Some(tmp.path()));
        assert_eq!(roots, [fallback.canonicalize().unwrap()]);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("agy-sessions"));
    }
}
