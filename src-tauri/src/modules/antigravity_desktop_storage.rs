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
    pub(super) use_file_flag: bool,
}

impl Route {
    pub(super) fn file(self, dir: &Path) -> PathBuf {
        dir.join(if self.unified {
            UNIFIED_FILE
        } else {
            DESKTOP_FALLBACK_FILE
        })
    }

    pub(super) fn unified_flag_path(self, dir: &Path) -> PathBuf {
        dir.join(if self.use_file_flag {
            FILE_FLAG
        } else {
            "antigravity-unified-session"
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
    Ok(Route {
        file_only,
        unified,
        use_file_flag: bypass,
    })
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
    switch_selected(
        dir,
        route,
        account,
        cli,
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

fn sync_cli_for_account(dir: &Path, account: &Account, cli: CliSync) -> Result<(), String> {
    let cli_dir = match cli {
        CliSync::Skip => None,
        CliSync::IfInitialized => {
            let candidate = dir.join("antigravity-cli");
            candidate.is_dir().then_some(candidate)
        }
        CliSync::Always => {
            let candidate = dir.join("antigravity-cli");
            std::fs::create_dir_all(&candidate).map_err(|e| e.to_string())?;
            Some(candidate)
        }
    };
    if let Some(cli_dir) = cli_dir {
        write_cli_profile_token(&cli_dir, account).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn switch_selected(
    dir: &Path,
    route: Route,
    account: &Account,
    cli: CliSync,
    read_keychain: impl Fn(&str) -> Result<Option<String>, String>,
    write_unified: impl Fn(&str) -> Result<(), String>,
    write_legacy: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    let is_unified_account = account.token.is_unified_oauth();
    let sync = || {
        if is_unified_account {
            return sync_cli_for_account(dir, account, cli);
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
    };
    if !route.unified {
        if is_unified_account {
            let payload = build_unified_credential_payload(account)?;
            if route.file_only {
                let target = dir.join(UNIFIED_FILE);
                crate::modules::atomic_write::write_string_atomic(&target, &payload)?;
            } else {
                #[cfg(target_os = "windows")]
                validate_windows_credential_size(payload.len())?;
                write_unified(&payload)?;
            }
            crate::modules::atomic_write::write_bytes_atomic(&route.unified_flag_path(dir), &[])?;
            return sync_cli_for_account(dir, account, cli);
        }
        return sync();
    }
    let path = route.file(dir);
    let mirror = path.try_exists().map_err(|e| e.to_string())?;
    let sync_files = || {
        if !route.file_only && !mirror {
            return sync();
        }
        switch_unified_file(&path, account, sync)
    };
    if route.file_only {
        return sync_files();
    }
    let current = read_keychain(UNIFIED_USER)?;
    if current.is_none() && mirror {
        return sync_files();
    }
    if current.is_none() && is_unified_account {
        let payload = build_unified_credential_payload(account)?;
        #[cfg(target_os = "windows")]
        validate_windows_credential_size(payload.len())?;
        write_unified(&payload)?;
        return sync_cli_for_account(dir, account, cli);
    }
    switch_unified(
        account,
        current,
        || read_keychain(UNIFIED_USER),
        |_, text| write_unified(text),
        sync_files,
    )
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
    let path = route.file(dir);
    if route.unified {
        return switch_unified_file(&path, account, || Ok(()));
    }
    if account.token.is_unified_oauth() {
        let payload = build_unified_credential_payload(account)?;
        crate::modules::atomic_write::write_string_atomic(&dir.join(UNIFIED_FILE), &payload)?;
        crate::modules::atomic_write::write_bytes_atomic(&route.unified_flag_path(dir), &[])?;
        return Ok(());
    }
    write_antigravity_credential_payload(
        &build_antigravity_credential_payload(account)?,
        &path,
        None,
        |_| Ok(()),
    )
}

#[cfg(test)]
mod tests {
    use super::super::instance_credential_tests::account_with_id_token;
    use super::*;
    use std::{cell::RefCell, fs};
    const ORIGINAL: &str = " { \"token\":{\"refresh_token\":\"before\"},\"other\":42 }\n";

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
                unified: true,
                use_file_flag: false,
            }
        );
        assert_eq!(
            select(root, false, start + TIMEOUT_WINDOW).unwrap(),
            Route {
                file_only: false,
                unified: true,
                use_file_flag: false,
            }
        );
        assert_eq!(
            select(root, true, start).unwrap(),
            Route {
                file_only: true,
                unified: false,
                use_file_flag: true,
            }
        );
        fs::write(root.join(FILE_FLAG), "").unwrap();
        fs::remove_file(root.join("antigravity-unified-session")).unwrap();
        assert!(select(root, true, start).unwrap().unified);
        assert!(!select(root, false, start).unwrap().unified);
        assert!(root.join(TIMEOUT_MARKER).exists());
    }

    #[test]
    fn default_cli_updates_active_unified_login_and_creates_cli_file() {
        for file_only in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let route = Route {
                file_only,
                unified: true,
                use_file_flag: false,
            };
            let key = std::cell::RefCell::new(ORIGINAL.to_owned());
            if file_only {
                fs::write(root.join(UNIFIED_FILE), ORIGINAL).unwrap();
            }
            let read = |user: &str| {
                assert!(!file_only);
                assert_eq!(user, UNIFIED_USER);
                Ok(Some(key.borrow().clone()))
            };
            switch_selected(root, route, &account_with_id_token(None), CliSync::Always,
                read, |text| { key.replace(text.to_owned()); Ok(()) },
                |_| { assert!(!file_only); Ok(()) }).unwrap();
            let active = read_selected(root, route, read).unwrap().unwrap();
            let cli = read_antigravity_credential_file(&cli_session_path(&root.join("antigravity-cli"))).unwrap().unwrap();
            assert_eq!(active.refresh_token, "fixture-refresh");
            assert_eq!(active.refresh_token, cli.refresh_token);
        }
    }

    #[test]
    fn file_mode_never_uses_keychain_and_imports_the_selected_slot() {
        for unified in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let route = Route {
                file_only: true,
                unified,
                use_file_flag: true,
            };
            fs::write(root.join(UNIFIED_FILE), ORIGINAL).unwrap();
            fs::create_dir(root.join("antigravity-cli")).unwrap();
            switch_selected(
                root,
                route,
                &account_with_id_token(None),
                CliSync::IfInitialized,
                |_| panic!(),
                |_| panic!(),
                |_| panic!(),
            )
            .unwrap();
            let active = read_selected(root, route, |_| panic!()).unwrap().unwrap();
            assert_eq!(active.refresh_token, "fixture-refresh");
            assert!(cli_session_path(&root.join("antigravity-cli")).is_file());
            let raw = fs::read_to_string(root.join(UNIFIED_FILE)).unwrap();
            if unified {
                let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
                assert_eq!(value["other"], 42);
            } else {
                assert_eq!(raw, ORIGINAL);
            }
        }
    }

    #[test]
    fn unified_file_and_keychain_rollback_do_not_overwrite_external_login() {
        for changed in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join(UNIFIED_FILE);
            fs::write(&path, ORIGINAL).unwrap();
            let slot = RefCell::new(ORIGINAL.to_owned());
            let result = switch_selected(
                dir.path(),
                Route {
                    file_only: false,
                    unified: true,
                    use_file_flag: false,
                },
                &account_with_id_token(None),
                CliSync::IfInitialized,
                |_| Ok(Some(slot.borrow().clone())),
                |value| {
                    slot.replace(value.to_owned());
                    Ok(())
                },
                |_| {
                    assert!(fs::read_to_string(&path)
                        .unwrap()
                        .contains("fixture-refresh"));
                    if changed {
                        fs::write(&path, "external").unwrap();
                    }
                    Err("failure".into())
                },
            );
            assert_eq!(result.unwrap_err(), "failure");
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                if changed { "external" } else { ORIGINAL }
            );
            assert_eq!(slot.into_inner(), ORIGINAL);
            assert!(!dir.path().join(DESKTOP_FALLBACK_FILE).exists());
        }
    }

    #[test]
    fn missing_unified_file_never_imports_legacy_or_creates_a_session() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(DESKTOP_FALLBACK_FILE), ORIGINAL).unwrap();
        let route = Route {
            file_only: true,
            unified: true,
            use_file_flag: true,
        };
        assert!(read_selected(dir.path(), route, |_| panic!())
            .unwrap()
            .is_none());
        assert!(switch_selected(
            dir.path(),
            route,
            &account_with_id_token(None),
            CliSync::IfInitialized,
            |_| panic!(),
            |_| panic!(),
            |_| panic!()
        )
        .is_err());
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
            fs::read_to_string(dir.join(DESKTOP_FALLBACK_FILE)).unwrap(),
            ORIGINAL
        );
        assert!(!dir.join("antigravity-cli").exists());
        assert_eq!(validate_windows_credential_size(2560), Ok(()));
        assert_eq!(
            validate_windows_credential_size(2561).unwrap_err(),
            "ANTIGRAVITY_WINDOWS_CREDENTIAL_TOO_LARGE"
        );
        fs::remove_file(dir.join(FILE_FLAG)).unwrap();
        fs::write(dir.join("antigravity-unified-session"), "").unwrap();
        assert_eq!(
            read_antigravity_instance_credential(dir)
                .unwrap()
                .unwrap()
                .refresh_token,
            "before"
        );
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
            use_file_flag: false,
        };
        let slot = RefCell::new(ORIGINAL.to_string());
        switch_selected(
            root,
            route,
            &account_with_id_token(None),
            CliSync::Skip,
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
            use_file_flag: false,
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
    fn unified_account_switch_initializes_unified_slot_and_cli_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut account = account_with_id_token(None);
        account.token.oauth_client_key =
            Some(crate::modules::oauth::UNIFIED_OAUTH_CLIENT_KEY.into());
        account.token.granted_scopes = Some(crate::modules::oauth::FLEXIBLE_API_SCOPE.into());
        let slot = RefCell::new(None::<String>);
        switch_selected(
            root,
            Route {
                file_only: false,
                unified: false,
                use_file_flag: false,
            },
            &account,
            CliSync::Always,
            |_| Ok(slot.borrow().clone()),
            |text| {
                slot.replace(Some(text.to_owned()));
                Ok(())
            },
            |_| panic!("unified account must not overwrite legacy keyring slot"),
        )
        .unwrap();
        assert!(root.join("antigravity-unified-session").is_file());
        assert!(root.join("antigravity-cli").join(CLI_UNIFIED_TOKEN_FILE).is_file());
        assert!(root.join("antigravity-cli").join(CLI_UNIFIED_SESSION_FILE).is_file());
        assert!(!root.join("antigravity-cli").join(CLI_TOKEN_FILE).exists());
        let saved: serde_json::Value =
            serde_json::from_str(slot.borrow().as_deref().unwrap()).unwrap();
        assert_eq!(saved["unified"], true);
        assert_eq!(saved["token"]["refresh_token"], "fixture-refresh");
    }

    #[test]
    fn timeout_fallback_unified_switch_writes_non_bypass_session_marker() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("cache")).unwrap();
        let marker = fs::File::create(root.join(TIMEOUT_MARKER)).unwrap();
        let start = marker.metadata().unwrap().modified().unwrap();
        let route = select(root, false, start).unwrap();
        assert_eq!(
            route,
            Route {
                file_only: true,
                unified: false,
                use_file_flag: false,
            }
        );

        let mut account = account_with_id_token(None);
        account.token.oauth_client_key =
            Some(crate::modules::oauth::UNIFIED_OAUTH_CLIENT_KEY.into());
        account.token.granted_scopes = Some(crate::modules::oauth::FLEXIBLE_API_SCOPE.into());
        switch_selected(
            root,
            route,
            &account,
            CliSync::Skip,
            |_| panic!("timeout fallback must not read keychain"),
            |_| panic!("timeout fallback must not write keychain"),
            |_| panic!("unified account must not overwrite legacy slot"),
        )
        .unwrap();

        assert!(root.join("antigravity-unified-session").is_file());
        assert!(!root.join(FILE_FLAG).exists());
        assert!(root.join(UNIFIED_FILE).is_file());
        let next_route = select(root, false, start).unwrap();
        assert_eq!(
            next_route,
            Route {
                file_only: true,
                unified: true,
                use_file_flag: false,
            }
        );
        let read_back = read_selected(root, next_route, |_| panic!())
            .unwrap()
            .unwrap();
        assert_eq!(read_back.refresh_token, "fixture-refresh");
        assert!(read_back.is_unified_oauth());
    }
}
