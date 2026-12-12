//! Read-only discovery of T3's account-isolated Antigravity session roots.
//!
//! Inspect only `providers/antigravity/<profile>/antigravity-acp`. In particular, do not
//! inspect provider settings, bindings, OAuth files, `usage-home`, or arbitrary descendants.

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::modules::{account, instance_registry, t3code_account};

/// Discover the default T3 state directory and registered T3 instances without
/// launching T3 or triggering the instance-store loader's migration maintenance.
pub(super) fn discover_t3_data_dirs() -> (Vec<PathBuf>, Vec<String>) {
    let mut states = Vec::new();
    let mut warnings = Vec::new();
    match t3code_account::default_state_dir() {
        Ok(path) => states.push(path),
        Err(error) => warnings.push(format!("T3 Antigravity discovery: {error}")),
    }

    match account::get_data_dir() {
        Ok(root) => {
            let registry = root.join("t3code_instances.json");
            // Unlike t3code_instance::load_instance_store, this read-only primitive
            // does not schedule a migration or create the registry database.
            match instance_registry::read(&registry, None) {
                Ok((store, _)) => {
                    states.extend(store.instances.into_iter().filter_map(|instance| {
                        let root = instance.user_data_dir.trim();
                        (!root.is_empty())
                            .then(|| t3code_account::state_dir_for_instance_root(Path::new(root)))
                    }));
                }
                Err(error) => warnings.push(format!(
                    "T3 Antigravity discovery ({}): {error}",
                    registry.display()
                )),
            }
        }
        Err(error) => warnings.push(format!("T3 instance discovery: {error}")),
    }

    let (roots, discovery_warnings) = discover_from_state_dirs(&states);
    warnings.extend(discovery_warnings);
    warnings.sort();
    warnings.dedup();
    (roots, warnings)
}

/// Pure path-injected discovery used by tests and the scan coordinator. An existing
/// ACP directory is eligible even before its first session database is written.
/// Returned paths are canonical, unique and sorted for deterministic merge priority.
pub(super) fn discover_from_state_dirs(state_dirs: &[PathBuf]) -> (Vec<PathBuf>, Vec<String>) {
    let mut roots = BTreeSet::new();
    let mut warnings = Vec::new();
    let providers: BTreeSet<_> = state_dirs
        .iter()
        .map(|state| state.join("providers").join("antigravity"))
        .collect();
    for provider_root in providers {
        let entries = match fs::read_dir(&provider_root) {
            Ok(entries) => entries,
            Err(error) => {
                warn_unless_missing(&mut warnings, &provider_root, error);
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    warn_unless_missing(&mut warnings, &provider_root, error);
                    continue;
                }
            };
            // Do not join ACP onto files or recurse through other children.
            match fs::metadata(entry.path()) {
                Ok(metadata) if metadata.is_dir() => {}
                Ok(_) => continue,
                Err(error) => {
                    warn_unless_missing(&mut warnings, &entry.path(), error);
                    continue;
                }
            }
            let candidate = entry.path().join("antigravity-acp");
            match fs::metadata(&candidate) {
                Ok(metadata) if metadata.is_dir() => {}
                Ok(_) => continue,
                Err(error) => {
                    warn_unless_missing(&mut warnings, &candidate, error);
                    continue;
                }
            }
            match candidate.canonicalize() {
                Ok(canonical) => {
                    roots.insert(canonical);
                }
                Err(error) => warn_unless_missing(&mut warnings, &candidate, error),
            }
        }
    }
    warnings.sort();
    warnings.dedup();
    (roots.into_iter().collect(), warnings)
}

fn warn_unless_missing(warnings: &mut Vec<String>, path: &Path, error: std::io::Error) {
    if error.kind() != ErrorKind::NotFound {
        warnings.push(format!(
            "T3 Antigravity discovery ({}): {error}",
            path.display()
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_root(state: &Path, profile: &str) -> PathBuf {
        let root = state
            .join("providers")
            .join("antigravity")
            .join(profile)
            .join("antigravity-acp");
        fs::create_dir_all(&root).unwrap();
        root.canonicalize().unwrap()
    }

    #[test]
    fn finds_all_profiles_and_instance_states_in_sorted_unique_order() {
        let sandbox = tempfile::tempdir().unwrap();
        let default = sandbox.path().join("default-state");
        let managed =
            t3code_account::state_dir_for_instance_root(&sandbox.path().join("managed-instance"));
        let mut expected = vec![
            create_root(&default, "profile-b"),
            create_root(&default, "profile-a"),
            create_root(&managed, "profile-c"),
        ];
        expected.sort();
        let (roots, warnings) = discover_from_state_dirs(&[managed, default.clone(), default]);
        assert_eq!(roots, expected);
        assert!(warnings.is_empty());
    }

    #[test]
    fn discovery_is_bounded_and_does_not_require_or_modify_profile_files() {
        let sandbox = tempfile::tempdir().unwrap();
        let state = sandbox.path().join("state");
        let expected = create_root(&state, "account");
        let marker = expected.join("unrelated-file");
        fs::write(&marker, b"unchanged").unwrap();
        let before: Vec<_> = fs::read_dir(&expected)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        // These session-like roots must not be picked up recursively or as a
        // duplicate usage-only profile. The immediate ACP directory alone is eligible.
        fs::create_dir_all(state.join("providers/antigravity/nested/deeper/antigravity-acp"))
            .unwrap();
        fs::create_dir_all(
            state.join("providers/antigravity/usage-only/usage-home/.gemini/antigravity-cli"),
        )
        .unwrap();
        fs::write(state.join("providers/antigravity/plain-file"), b"ignore").unwrap();
        fs::create_dir_all(state.join("providers/other/account/antigravity-acp")).unwrap();

        let (roots, warnings) = discover_from_state_dirs(&[state]);
        assert_eq!(roots, [expected.clone()]);
        assert!(warnings.is_empty());
        assert_eq!(fs::read(&marker).unwrap(), b"unchanged");
        let after: Vec<_> = fs::read_dir(expected)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(before, after);
    }

    #[test]
    fn rediscovers_added_and_removed_profiles_on_every_call() {
        let sandbox = tempfile::tempdir().unwrap();
        let state = sandbox.path().join("state");
        assert_eq!(discover_from_state_dirs(&[state.clone()]), (vec![], vec![]));
        let first = create_root(&state, "first");
        assert_eq!(
            discover_from_state_dirs(&[state.clone()]).0,
            [first.clone()]
        );
        let second = create_root(&state, "second");
        assert_eq!(discover_from_state_dirs(&[state.clone()]).0.len(), 2);
        // `first` was created in this test beneath the temp directory.
        assert!(first.starts_with(sandbox.path().canonicalize().unwrap()));
        fs::remove_dir(&first).unwrap();
        assert_eq!(discover_from_state_dirs(&[state]).0, [second]);
    }

    #[test]
    fn reports_non_missing_errors_without_hiding_healthy_states() {
        let sandbox = tempfile::tempdir().unwrap();
        let healthy = sandbox.path().join("healthy");
        let expected = create_root(&healthy, "account");
        let broken = sandbox.path().join("broken");
        fs::create_dir_all(broken.join("providers")).unwrap();
        let blocked = broken.join("providers/antigravity");
        fs::write(&blocked, b"not a directory").unwrap();
        let (roots, warnings) =
            discover_from_state_dirs(&[broken, healthy, sandbox.path().join("missing")]);
        assert_eq!(roots, [expected]);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains(&blocked.to_string_lossy().to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn canonicalizes_profile_aliases_and_ignores_dangling_links() {
        use std::os::unix::fs::symlink;

        let sandbox = tempfile::tempdir().unwrap();
        let state = sandbox.path().join("state");
        let expected = create_root(&state, "original");
        let providers = state.join("providers/antigravity");
        symlink(providers.join("original"), providers.join("alias")).unwrap();
        symlink(providers.join("missing-target"), providers.join("dangling")).unwrap();
        let (roots, warnings) = discover_from_state_dirs(&[state]);
        assert_eq!(roots, [expected]);
        assert!(warnings.is_empty());
    }
}
