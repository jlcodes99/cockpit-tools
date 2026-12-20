use super::*;
use crate::modules::atomic_write::replace_secret_string_if_matches;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const TIMEOUT_MARKER: &str = "cache/antigravity-keyring-unavailable";
const FILE_FLAG: &str = "jetski-standalone-oauth-token-unified-session";
const UNIFIED_FILE: &str = "jetski-standalone-oauth-token-unified";
const TIMEOUT_WINDOW: Duration = Duration::from_secs(3600);

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(super) struct Route {
    pub(super) file_only: bool,
    pub(super) unified: bool,
}

impl Route {
    pub(super) fn file(self, dir: &Path) -> PathBuf {
        dir.join(if self.unified {
            UNIFIED_FILE
        } else {
            DESKTOP_FALLBACK_FILE
        })
    }
}

fn recent_timeout(dir: &Path, now: SystemTime) -> Result<bool, String> {
    match dir.join(TIMEOUT_MARKER).metadata() {
        Ok(meta) => {
            let modified = meta.modified().map_err(|e| e.to_string())?;
            Ok(now.duration_since(modified).unwrap_or_default() < TIMEOUT_WINDOW)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

fn forced() -> bool {
    std::env::var("AGY_CLI_FORCE_FILE_TOKEN_STORAGE")
        .is_ok_and(|s| s.trim() == "1" || s.trim().eq_ignore_ascii_case("true"))
}

// The macOS 2.41.3 and Windows 2.42.0 LS sets useFile on a recent timeout. Only a full keyring bypass
// changes slottedTokenStorage.flagPath to the file-specific session marker.
fn select(dir: &Path, bypass: bool, now: SystemTime) -> Result<Route, String> {
    let unified = if bypass {
        dir.join(FILE_FLAG)
            .try_exists()
            .map_err(|e| e.to_string())?
    } else {
        unified_session(dir)?
    };
    let file_only = bypass || recent_timeout(dir, now)?;
    diag::event(format_args!(
        "stage=route keyring_bypass={bypass} file_only={file_only} unified_marker={unified}"
    ));
    Ok(Route { file_only, unified })
}

pub(super) fn resolve(dir: &Path) -> Result<Route, String> {
    select(dir, forced(), SystemTime::now())
}

pub(super) fn append_stamp(dir: &Path, parts: &mut Vec<String>) {
    parts.push(format!("uf={}", path_stamp(&dir.join(UNIFIED_FILE))));
    parts.push(format!("us={}", path_stamp(&dir.join(FILE_FLAG))));
    // Expiration changes the route even if no file has been modified.
    parts.push(format!(
        "timeout={:?}",
        recent_timeout(dir, SystemTime::now()).ok()
    ));
}

pub(super) fn read(
    dir: &Path,
    keychain: impl FnOnce(&str) -> Result<Option<String>, String>,
) -> Result<Option<AntigravitySystemCredential>, String> {
    read_selected(dir, resolve(dir)?, keychain)
}

pub(super) fn read_selected(
    dir: &Path,
    route: Route,
    keychain: impl FnOnce(&str) -> Result<Option<String>, String>,
) -> Result<Option<AntigravitySystemCredential>, String> {
    if !route.file_only {
        let user = if route.unified {
            UNIFIED_USER
        } else {
            LEGACY_USER
        };
        if let Some(raw) = keychain(user)? {
            return parse_antigravity_system_credential(&raw).map(Some);
        }
    }
    read_antigravity_credential_file(&route.file(dir))
}

pub(super) fn switch(dir: &Path, account: &Account, cli: CliSync) -> Result<(), String> {
    let route = resolve(dir)?;
    let scope = if route.unified || account.token.is_unified_oauth() {
        Some(
            crate::modules::antigravity_paths::legacy_default_user_data_dir()?
                .join("credential-user-scope"),
        )
    } else {
        None
    };
    switch_selected(
        dir,
        route,
        account,
        cli,
        scope.as_deref(),
        read_system_secret_for,
        |text| {
            // macOS wraps keychain entries in go-keyring-base64. Do not wrap
            // a raw snapshot a second time when restoring it after a failure.
            #[cfg(target_os = "macos")]
            if text.trim().starts_with("go-keyring-base64:") {
                return write_system_payload_for(
                    UNIFIED_USER,
                    &normalize_antigravity_credential_secret(text)?,
                );
            }
            write_system_payload_for(UNIFIED_USER, text)
        },
        write_antigravity_system_payload,
    )
}

fn switch_selected(
    dir: &Path,
    route: Route,
    account: &Account,
    cli: CliSync,
    scope: Option<&Path>,
    read_keychain: impl Fn(&str) -> Result<Option<String>, String>,
    write_unified: impl Fn(&str) -> Result<(), String>,
    write_legacy: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    let unified = account.token.is_unified_oauth();
    let marker = dir.join(if forced() {
        FILE_FLAG
    } else {
        "antigravity-unified-session"
    });
    let sync = || {
        if unified {
            return Ok(());
        }
        let session = match cli {
            CliSync::Skip => None,
            CliSync::IfInitialized => initialized_cli_session_path(dir)?,
            CliSync::Always => Some(cli_session_path(&dir.join("antigravity-cli"))),
        };
        let payload = build_antigravity_credential_payload(account)?;
        #[cfg(target_os = "windows")]
        if !route.file_only {
            validate_windows_credential_size(payload.len())?;
        }
        // A standard grant belongs to the personal store even if the previous
        // user was unified. Leave the other grant intact and switch the selectors.
        let mut changes = Vec::new();
        if let Some(file) = &session {
            changes.push((file.with_file_name(CLI_UNIFIED_SESSION_FILE), None));
        }
        if route.unified {
            changes.push((marker.clone(), None));
        }
        crate::modules::antigravity_login_files::publish(changes, || {
            write_antigravity_credential_payload(
                &payload,
                &dir.join(DESKTOP_FALLBACK_FILE),
                session.as_deref(),
                |text| {
                    if route.file_only {
                        Ok(())
                    } else {
                        write_legacy(text)
                    }
                },
            )
        })
    };
    let old_scope = match scope {
        Some(path) => match std::fs::read_to_string(path) {
            Ok(value) => Some((path, value)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        },
        None => None,
    };
    let sync = || match &old_scope {
        Some((path, old)) => sync_without_old_scope(path, old, sync),
        None => sync(),
    };
    if !unified {
        return sync();
    }
    let mut files = Vec::new();
    let cli_dir = dir.join("antigravity-cli");
    if matches!(cli, CliSync::Always) || (matches!(cli, CliSync::IfInitialized) && cli_dir.is_dir())
    {
        std::fs::create_dir_all(&cli_dir).map_err(|e| e.to_string())?;
        files.push((
            cli_dir.join(CLI_UNIFIED_TOKEN_FILE),
            Some(build_unified_credential_payload(account)?),
        ));
        files.push((cli_dir.join(CLI_UNIFIED_SESSION_FILE), Some(String::new())));
    }
    if !route.unified {
        files.push((marker.clone(), Some(String::new())));
    }
    let path = dir.join(UNIFIED_FILE);
    let mirror = path.try_exists().map_err(|e| e.to_string())?;
    if route.file_only && !mirror {
        files.insert(
            0,
            (
                path.clone(),
                Some(build_unified_credential_payload(account)?),
            ),
        );
    }
    let sync_files = || {
        if mirror {
            switch_unified_file(&path, account, sync)
        } else {
            sync()
        }
    };
    // Prepare reversible file writes first. The system store is the final write
    // for a new slot, so a failed CLI/marker write cannot leave a new login.
    crate::modules::antigravity_login_files::publish(files, || {
        if route.file_only {
            return sync_files();
        }
        let current = read_keychain(UNIFIED_USER)?;
        if current.is_none() {
            if mirror {
                return sync_files();
            }
            let payload = build_unified_credential_payload(account)?;
            let write = || {
                write_verified_personal_payload(
                    &payload,
                    || read_keychain(UNIFIED_USER),
                    |text| write_unified(text),
                )
            };
            return match &old_scope {
                Some((path, old)) => sync_without_old_scope(path, old, write),
                None => write(),
            };
        }
        switch_unified(
            account,
            current,
            || read_keychain(UNIFIED_USER),
            |_, text| write_unified(text),
            sync_files,
        )
    })
}

fn sync_without_old_scope(
    path: &Path,
    old: &str,
    sync: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if !replace_secret_string_if_matches(path, Some(old), None)? {
        return Err("ANTIGRAVITY_SWITCH_BUSY".into());
    }
    if let Err(error) = sync() {
        // Do not overwrite a new pointer created by an external login.
        replace_secret_string_if_matches(path, None, Some(old))
            .map_err(|e| format!("{error} (rollback: {e})"))?;
        return Err(error);
    }
    diag::event(format_args!(
        "stage=cleanup credential_user_scope_removed=1"
    ));
    Ok(())
}

fn switch_unified_file(
    path: &Path,
    account: &Account,
    sync: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    diag::event(format_args!("stage=write store=unified_file"));
    let read_file = || match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    };
    switch_unified(
        account,
        read_file()?,
        read_file,
        |expected, text| {
            if replace_secret_string_if_matches(path, Some(expected), Some(text))? {
                Ok(())
            } else {
                Err("ANTIGRAVITY_SWITCH_BUSY".into())
            }
        },
        sync,
    )
}

// Windows launches named instances with their own USERPROFILE and forced file
// storage. Never consult the main profile or synchronize its CLI and keyring.
#[cfg(any(test, target_os = "windows"))]
pub(super) fn instance_file(dir: &Path) -> Result<PathBuf, String> {
    Ok(select(dir, true, SystemTime::now())?.file(dir))
}

#[cfg(any(test, target_os = "windows"))]
pub(super) fn write_instance(dir: &Path, account: &Account) -> Result<(), String> {
    let route = select(dir, true, SystemTime::now())?;
    if account.token.is_unified_oauth() {
        if route.unified {
            return switch_unified_file(&dir.join(UNIFIED_FILE), account, || Ok(()));
        }
        return crate::modules::antigravity_login_files::publish(
            vec![
                (
                    dir.join(UNIFIED_FILE),
                    Some(build_unified_credential_payload(account)?),
                ),
                (dir.join(FILE_FLAG), Some(String::new())),
            ],
            || Ok(()),
        );
    }
    crate::modules::antigravity_login_files::publish(
        vec![
            (
                dir.join(DESKTOP_FALLBACK_FILE),
                Some(build_antigravity_credential_payload(account)?),
            ),
            (dir.join(FILE_FLAG), None),
        ],
        || Ok(()),
    )
}

#[cfg(test)]
mod tests {
    use super::super::instance_credential_tests::account_with_id_token;
    use super::*;
    use std::{cell::RefCell, fs};
    const ORIGINAL: &str = " { \"token\":{\"refresh_token\":\"before\"},\"other\":42 }\n";

    #[test]
    fn failed_sync_restores_only_the_original_desktop_scope() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("credential-user-scope");
        fs::write(&path, "external").unwrap();
        assert_eq!(
            sync_without_old_scope(&path, "old", || panic!()).unwrap_err(),
            "ANTIGRAVITY_SWITCH_BUSY"
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "external");
        for concurrent in [false, true] {
            fs::write(&path, "old").unwrap();
            let result = sync_without_old_scope(&path, "old", || {
                assert!(!path.exists());
                if concurrent {
                    fs::write(&path, "new").unwrap();
                }
                Err("sync failed".into())
            });
            assert_eq!(result.unwrap_err(), "sync failed");
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                if concurrent { "new" } else { "old" }
            );
        }
    }

    #[test]
    fn timeout_expires_at_one_hour_without_switching_flag_paths() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("cache")).unwrap();
        let file = fs::File::create(root.join(TIMEOUT_MARKER)).unwrap();
        let start = file.metadata().unwrap().modified().unwrap();
        fs::write(root.join("antigravity-unified-session"), "").unwrap();
        assert_eq!(
            select(root, false, start + Duration::from_secs(3599)).unwrap(),
            Route {
                file_only: true,
                unified: true
            }
        );
        assert_eq!(
            select(root, false, start + TIMEOUT_WINDOW).unwrap(),
            Route {
                file_only: false,
                unified: true
            }
        );
        assert_eq!(
            select(root, true, start).unwrap(),
            Route {
                file_only: true,
                unified: false
            }
        );
        fs::write(root.join(FILE_FLAG), "").unwrap();
        fs::remove_file(root.join("antigravity-unified-session")).unwrap();
        assert!(select(root, true, start).unwrap().unified);
        assert!(!select(root, false, start).unwrap().unified);
        assert!(root.join(TIMEOUT_MARKER).exists());
    }

    #[test]
    fn standard_switch_preserves_unified_store_and_rolls_back_selectors_on_failure() {
        for file_only in [true, false] {
            for fail in [false, true] {
                if file_only && fail {
                    continue;
                }
                let dir = tempfile::tempdir().unwrap();
                let root = dir.path();
                let cli = root.join("antigravity-cli");
                fs::create_dir_all(&cli).unwrap();
                let desktop_marker = root.join(if forced() {
                    FILE_FLAG
                } else {
                    "antigravity-unified-session"
                });
                let cli_marker = cli.join(CLI_UNIFIED_SESSION_FILE);
                let scope = root.join("credential-user-scope");
                for marker in [&desktop_marker, &cli_marker, &scope] {
                    fs::write(marker, "old").unwrap();
                }
                fs::write(root.join(UNIFIED_FILE), ORIGINAL).unwrap();
                fs::write(cli.join(CLI_UNIFIED_TOKEN_FILE), ORIGINAL).unwrap();
                let result = switch_selected(
                    root,
                    Route {
                        file_only,
                        unified: true,
                    },
                    &account_with_id_token(None),
                    CliSync::Always,
                    Some(&scope),
                    |_| panic!("unified read"),
                    |_| panic!("unified write"),
                    |_| {
                        assert!(!file_only);
                        if fail {
                            Err("system store failed".into())
                        } else {
                            Ok(())
                        }
                    },
                );
                assert_eq!(result.is_err(), fail);
                for marker in [&desktop_marker, &cli_marker, &scope] {
                    assert_eq!(marker.exists(), fail);
                }
                assert_eq!(
                    fs::read_to_string(root.join(UNIFIED_FILE)).unwrap(),
                    ORIGINAL
                );
                assert_eq!(
                    fs::read_to_string(cli.join(CLI_UNIFIED_TOKEN_FILE)).unwrap(),
                    ORIGINAL
                );
                for path in [root.join(DESKTOP_FALLBACK_FILE), cli.join(CLI_TOKEN_FILE)] {
                    if fail {
                        assert!(!path.exists());
                    } else {
                        let login = read_antigravity_credential_file(&path).unwrap().unwrap();
                        assert_eq!(login.refresh_token, "fixture-refresh");
                        assert!(!login.is_unified_oauth());
                    }
                }
            }
        }
    }

    #[test]
    fn unified_file_rollback_preserves_external_login() {
        for changed in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join(UNIFIED_FILE);
            fs::write(&path, ORIGINAL).unwrap();
            let result = switch_unified_file(&path, &account_with_id_token(None), || {
                if changed {
                    fs::write(&path, "external").unwrap();
                }
                Err("failure".into())
            });
            assert_eq!(result.unwrap_err(), "failure");
            assert_eq!(
                fs::read_to_string(path).unwrap(),
                if changed { "external" } else { ORIGINAL }
            );
        }
    }

    #[test]
    fn missing_unified_file_never_imports_legacy() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(DESKTOP_FALLBACK_FILE), ORIGINAL).unwrap();
        let route = Route {
            file_only: true,
            unified: true,
        };
        assert!(read_selected(dir.path(), route, |_| panic!())
            .unwrap()
            .is_none());
        assert!(!route.file(dir.path()).exists());
    }

    #[test]
    fn forced_instance_uses_only_its_own_active_slot_even_for_large_credentials() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        fs::write(dir.join(FILE_FLAG), "").unwrap();
        fs::write(dir.join(UNIFIED_FILE), ORIGINAL).unwrap();
        fs::write(dir.join(DESKTOP_FALLBACK_FILE), ORIGINAL).unwrap();
        let account = account_with_id_token(Some(&"x".repeat(3000)));
        write_antigravity_instance_credential(dir, &account).unwrap();
        let active = read_antigravity_instance_credential(dir).unwrap().unwrap();
        assert_eq!(active.refresh_token, "fixture-refresh");
        assert_eq!(
            fs::read_to_string(dir.join(UNIFIED_FILE)).unwrap(),
            ORIGINAL
        );
        assert!(!dir.join("antigravity-cli").exists());
        assert_eq!(validate_windows_credential_size(2560), Ok(()));
        assert_eq!(
            validate_windows_credential_size(2561).unwrap_err(),
            "ANTIGRAVITY_WINDOWS_CREDENTIAL_TOO_LARGE"
        );
        assert!(!dir.join(FILE_FLAG).exists());
        assert!(!active.is_unified_oauth());
    }

    #[test]
    fn shared_profile_injection_keeps_cli_unchanged_and_reads_only_active_slot() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let cli = root.join("antigravity-cli");
        fs::create_dir(&cli).unwrap();
        fs::write(cli_session_path(&cli), ORIGINAL).unwrap();
        let route = Route {
            unified: true,
            file_only: false,
        };
        let slot = RefCell::new(ORIGINAL.to_string());
        switch_selected(
            root,
            route,
            &account_with_id_token(None),
            CliSync::Skip,
            None,
            |user| {
                assert_eq!(user, UNIFIED_USER);
                Ok(Some(slot.borrow().clone()))
            },
            |text| {
                slot.replace(text.to_string());
                Ok(())
            },
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(cli_session_path(&cli)).unwrap(),
            ORIGINAL
        );
        assert!(!root.join(UNIFIED_FILE).exists());
        assert!(read_selected(root, route, |user| {
            assert_eq!(user, UNIFIED_USER);
            Ok(None)
        })
        .unwrap()
        .is_none());
    }

    #[test]
    fn unified_import_prefers_keychain_and_only_falls_back_when_absent() {
        let dir = tempfile::tempdir().unwrap();
        let route = Route {
            file_only: false,
            unified: true,
        };
        fs::write(route.file(dir.path()), ORIGINAL).unwrap();
        let read = |keychain| {
            read_selected(dir.path(), route, |user| {
                assert_eq!(user, UNIFIED_USER);
                keychain
            })
        };
        assert_eq!(
            read(Ok(Some(ORIGINAL.replace("before", "system"))))
                .unwrap()
                .unwrap()
                .refresh_token,
            "system"
        );
        assert_eq!(read(Ok(None)).unwrap().unwrap().refresh_token, "before");
        assert!(read(Err("denied".into())).is_err());
    }

    #[test]
    fn standard_credentials_cannot_overwrite_a_cloud_grant() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(UNIFIED_FILE);
        let original =
            r#"{"token":{"refresh_token":"old-refresh"},"auth_method":"consumer","unified":true}"#;
        fs::write(&path, original).unwrap();
        assert!(switch_unified_file(&path, &account_with_id_token(None), || Ok(())).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
    }
}

#[cfg(test)]
mod unified_login_tests {
    use super::super::instance_credential_tests::account_with_id_token;
    use super::*;
    use std::{cell::RefCell, fs};

    fn unified_account() -> Account {
        let mut account = account_with_id_token(None);
        account.token.oauth_client_key =
            Some(crate::modules::oauth::UNIFIED_OAUTH_CLIENT_KEY.into());
        account
    }

    #[test]
    fn antigravity_dual_login_roundtrip_keeps_other_channel_out_of_public_payloads() {
        let mut account = account_with_id_token(None);
        account.token.refresh_token = "personal-only".into();
        account.replace_login(unified_account().token);
        assert!(!serde_json::to_string(&account)
            .unwrap()
            .contains("personal-only"));
        let stored = crate::modules::account::storage_value(&account).unwrap();
        let mut loaded: Account = serde_json::from_value(stored).unwrap();
        assert!(loaded.select_login(false));
        assert_eq!(loaded.token.refresh_token, "personal-only");
        let mut updated = loaded.token.clone();
        updated.refresh_token = "rotated".into();
        loaded.replace_login(updated);
        assert!(loaded.select_login(true));
        assert_eq!(loaded.token.refresh_token, "fixture-refresh");
        assert!(loaded.select_login(false));
        assert_eq!(loaded.token.refresh_token, "rotated");
    }

    #[test]
    fn antigravity_first_unified_login_rolls_back_files_on_system_failure() {
        for fail in [true, false] {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path();
            let scope = root.join("credential-user-scope");
            fs::write(&scope, "old").unwrap();
            let store = RefCell::new(None);
            let result = switch_selected(
                root,
                Route {
                    file_only: false,
                    unified: false,
                },
                &unified_account(),
                CliSync::Always,
                Some(&scope),
                |_| Ok(store.borrow().clone()),
                |value| {
                    if fail {
                        return Err("denied".into());
                    }
                    store.replace(Some(value.to_owned()));
                    Ok(())
                },
                |_| panic!("legacy write"),
            );
            assert_eq!(result.is_err(), fail);
            assert_eq!(scope.exists(), fail);
            for file in [CLI_UNIFIED_TOKEN_FILE, CLI_UNIFIED_SESSION_FILE] {
                assert_eq!(root.join("antigravity-cli").join(file).exists(), !fail);
            }
            assert_eq!(
                root.join(if forced() {
                    FILE_FLAG
                } else {
                    "antigravity-unified-session"
                })
                .exists(),
                !fail
            );
            if let Some(value) = store.into_inner() {
                assert!(parse_antigravity_system_credential(&value)
                    .unwrap()
                    .is_unified_oauth());
            }
        }
    }

    #[test]
    fn antigravity_signed_out_slot_can_be_restored_only_with_unified_login() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(UNIFIED_FILE);
        let raw = r#"{"token":null,"unified":true,"auth_method":"consumer"}"#;
        fs::write(&path, raw).unwrap();
        assert!(switch_unified_file(&path, &account_with_id_token(None), || Ok(())).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), raw);
        switch_unified_file(&path, &unified_account(), || Ok(())).unwrap();
        let stored = read_antigravity_credential_file(&path).unwrap().unwrap();
        assert!(stored.is_unified_oauth());
        assert_eq!(stored.refresh_token, "fixture-refresh");
    }

    #[test]
    fn antigravity_unified_instance_uses_own_file_marker() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_instance(root, &unified_account()).unwrap();
        assert!(instance_uses_unified(root).unwrap());
        assert!(!root.join("antigravity-unified-session").exists());
        assert!(!root.join("antigravity-cli").exists());
        assert!(read_antigravity_instance_credential(root)
            .unwrap()
            .unwrap()
            .is_unified_oauth());
    }
}
