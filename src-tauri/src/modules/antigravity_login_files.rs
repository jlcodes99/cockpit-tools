//! Publish a login and its marker together. An external login during rollback wins.
use super::atomic_write::replace_secret_string_if_matches as replace;
use std::{fs, io::ErrorKind, path::PathBuf};

pub(super) fn publish(
    changes: Vec<(PathBuf, Option<String>)>,
    finish: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let mut applied = Vec::new();
    let result = (|| {
        for (path, next) in changes {
            let old = match fs::read_to_string(&path) {
                Ok(raw) => Some(raw),
                Err(error) if error.kind() == ErrorKind::NotFound => None,
                Err(error) => return Err(error.to_string()),
            };
            if old == next {
                continue;
            }
            if !replace(&path, old.as_deref(), next.as_deref())? {
                return Err("ANTIGRAVITY_SWITCH_BUSY".into());
            }
            applied.push((path, old, next));
        }
        finish()
    })();
    if let Err(mut error) = result {
        for (path, old, next) in applied.into_iter().rev() {
            if let Err(rollback) = replace(&path, next.as_deref(), old.as_deref()) {
                error.push_str(&format!(" (rollback: {rollback})"));
            }
        }
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_publish_restores_marker_and_preserves_external_login() {
        let dir = tempfile::tempdir().unwrap();
        let token = dir.path().join("token");
        let marker = dir.path().join("session");
        fs::write(&token, "original").unwrap();
        for external in [false, true] {
            let result = publish(
                vec![
                    (token.clone(), Some("next".into())),
                    (marker.clone(), Some(String::new())),
                ],
                || {
                    assert!(marker.exists());
                    if external {
                        fs::write(&token, "external").unwrap();
                    }
                    Err("keychain".into())
                },
            );
            assert_eq!(result.unwrap_err(), "keychain");
            assert!(!marker.exists());
            assert_eq!(
                fs::read_to_string(&token).unwrap(),
                if external { "external" } else { "original" }
            );
        }
    }
}
