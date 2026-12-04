use crate::models::gemini_desktop::GeminiSwitchResult;
use tokio::sync::{Semaphore, SemaphorePermit};

static SWITCH: Semaphore = Semaphore::const_new(1);

pub(crate) fn begin() -> Result<SemaphorePermit<'static>, String> {
    SWITCH
        .try_acquire()
        .map_err(|_| "GEMINI_SWITCH_BUSY".into())
}

#[cfg(target_os = "windows")]
pub(crate) async fn acquire() -> Result<SemaphorePermit<'static>, String> {
    tokio::time::timeout(std::time::Duration::from_secs(5), SWITCH.acquire())
        .await
        .map_err(|_| "GEMINI_SWITCH_BUSY".to_string())?
        .map_err(|_| "GEMINI_SWITCH_BUSY".to_string())
}

pub(crate) async fn launch() -> Result<(), String> {
    let _permit = begin()?;
    super::gemini_desktop_client::launch().await
}

#[cfg(target_os = "windows")]
pub(crate) async fn open_account_picker() -> Result<(), String> {
    let _permit = begin()?;
    super::gemini_desktop_client::open_account_picker().await
}

pub(crate) async fn switch(
    account_id: String,
    launch_on_switch: bool,
) -> Result<GeminiSwitchResult, String> {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let permit = begin()?;
        // Once accepted, complete the transaction even if the caller leaves the page.
        tokio::spawn(async move {
            let _permit = permit;
            native::switch(account_id, launch_on_switch).await
        })
        .await
        .map_err(|_| "GEMINI_SWITCH_TASK_FAILED".to_string())?
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (account_id, launch_on_switch);
        Err("GEMINI_DESKTOP_SWITCH_UNSUPPORTED".into())
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
mod native {
    use super::*;
    use crate::{
        models::gemini_desktop::{GeminiDesktopAccount, GeminiDesktopAccountRecord as Record},
        modules::{
            atomic_write,
            gemini_desktop_account::{self as accounts, Store},
            gemini_desktop_client::native as client,
            gemini_desktop_crypto::{self as crypto, Keystore, StoredCredentialData},
            gemini_desktop_oauth as oauth, logger,
        },
    };
    use base64::{engine::general_purpose::STANDARD, Engine};
    use std::{
        collections::HashSet,
        fs,
        path::{Path, PathBuf},
    };

    struct Plan {
        root: PathBuf,
        alias: String,
        before_config: Option<Vec<u8>>,
        after_config: Vec<u8>,
        before_auth: Option<Vec<u8>>,
        after_auth: Option<Vec<u8>>,
        reserve_dir: bool,
        origin: Option<String>,
        credential_fingerprint: Option<String>,
    }

    enum Preparation {
        Ready(Plan),
        NeedKey,
    }

    fn first_free_alias(used: &HashSet<String>, start: usize) -> Result<String, String> {
        (start..=start + used.len())
            .map(|number| format!("user{number}"))
            .find(|alias| !used.contains(alias))
            .ok_or_else(|| "GEMINI_LOCAL_ALIAS_EXHAUSTED".into())
    }

    fn owns(existing: &StoredCredentialData, record: &Record) -> bool {
        match (
            existing.gaia_id.as_deref(),
            record.account.gaia_id.as_deref(),
        ) {
            (Some(left), Some(right)) if !left.is_empty() => left == right,
            _ => {
                accounts::email_matches(existing.email.as_deref(), record.account.email.as_deref())
            }
        }
    }

    fn stored_credential(record: &Record) -> StoredCredentialData {
        let scopes = if record.scopes.is_empty() {
            oauth::default_scopes()
        } else {
            crypto::normalize_scopes(&record.scopes)
        };
        StoredCredentialData {
            gaia_id: record.account.gaia_id.clone(),
            email: record.account.email.clone(),
            scopes,
            refresh_token: record.refresh_token.clone(),
            id_token: record.id_token.clone(),
            profile_name: record.account.display_name.clone(),
            profile_photo_url: record.account.profile_photo_url.clone(),
            hosted_domain: record.account.hosted_domain.clone(),
            // Gemini macOS PROD runs with enable_fst=true and marks stored credentials
            // without is_fst=true as kNeedsBrowserOAuth on startup.
            is_fst: Some(record.is_fst.unwrap_or(true)),
            device_bind_mode: record.device_bind_mode.filter(|mode| *mode != 1),
        }
    }

    fn same_token(existing: &StoredCredentialData, record: &Record) -> bool {
        let same_scopes = if record.scopes.is_empty() {
            true
        } else {
            let mut left = crypto::normalize_scopes(&existing.scopes);
            let mut right = crypto::normalize_scopes(&record.scopes);
            left.sort();
            right.sort();
            left == right
        };
        existing.is_fst == Some(true)
            && record
                .refresh_token
                .as_ref()
                .is_none_or(|token| existing.refresh_token.as_ref() == Some(token))
            && same_scopes
    }

    fn prepare(
        store: &Store,
        record: &Record,
        keys: Option<&Keystore>,
        root: PathBuf,
    ) -> Result<Preparation, String> {
        client::checked_dir(&root)?;
        let data = root.join("Data");
        let has_data = client::checked_dir(&data)?;
        let (before_config, mut config) = client::config(&root)?;
        let known: HashSet<String> = client::aliases(&config).into_iter().collect();
        let index = store.index()?;
        let other_claims: HashSet<String> = index
            .accounts
            .into_values()
            .filter(|row| row.view.id != record.account.id)
            .filter_map(|row| row.view.user_alias)
            .collect();
        let alias = if let Some(alias) = record.account.user_alias.as_deref() {
            if !client::alias(alias) || other_claims.contains(alias) {
                return Err("GEMINI_LOCAL_ALIAS_IN_USE".into());
            }
            alias.to_owned()
        } else {
            let mut used = known.clone();
            used.extend(other_claims);
            if has_data {
                for entry in
                    fs::read_dir(&data).map_err(|error| format!("GEMINI_LOCAL_READ: {error}"))?
                {
                    let name = entry
                        .map_err(|error| format!("GEMINI_LOCAL_READ: {error}"))?
                        .file_name();
                    if let Some(alias) = name.to_str().filter(|value| client::alias(value)) {
                        used.insert(alias.to_owned());
                    }
                }
            }
            first_free_alias(&used, usize::from(cfg!(target_os = "windows")))?
        };
        let directory = data.join(&alias);
        let directory_exists = client::checked_dir(&directory)?;
        let raw = client::file(&directory.join("auth"))?;
        let origin = client::snapshot_origin(&root).ok();
        let local_snapshot = record
            .local_auth_snapshot_b64
            .as_deref()
            .filter(|_| {
                record.local_snapshot_origin.is_some()
                    && record.local_snapshot_origin == origin
                    && record.account.user_alias.as_deref() == Some(alias.as_str())
            })
            .and_then(|value| STANDARD.decode(value).ok())
            .filter(|bytes| crypto::validate_container(bytes).is_ok());
        let desired = stored_credential(record);
        let desired_fingerprint = desired.token_fingerprint();
        let same_credentials_as_snapshot = record.refresh_token.is_none()
            || record.local_credential_fingerprint.as_ref() == Some(&desired_fingerprint);
        let mut credential_fingerprint = record.local_credential_fingerprint.clone();
        let after_auth = if let Some(existing) = &raw {
            let opaque_match = local_snapshot.as_ref() == Some(existing);
            if opaque_match && same_credentials_as_snapshot {
                None
            } else {
                let Some(keys) = keys else {
                    return Ok(Preparation::NeedKey);
                };
                let (previous, canonical) = crypto::decrypt_with_format(existing, keys)?;
                if !owns(&previous, record) {
                    return Err("GEMINI_LOCAL_ALIAS_OWNERSHIP_UNKNOWN".into());
                }
                if canonical && same_token(&previous, record) {
                    credential_fingerprint = Some(previous.token_fingerprint());
                    None
                } else {
                    if record.device_bind_mode == Some(2) {
                        return Err("GEMINI_LOCAL_DEVICE_BOUND_REAUTH_REQUIRED".into());
                    }
                    credential_fingerprint = Some(desired_fingerprint);
                    Some(crypto::encrypt(&desired, keys)?)
                }
            }
        } else if let Some(snapshot) = local_snapshot
            .filter(|_| same_credentials_as_snapshot || record.device_bind_mode == Some(2))
        {
            Some(snapshot)
        } else {
            // A configured directory without readable auth can belong to a
            // different client account. Require an authenticated existing file
            // or the original snapshot before reusing that alias.
            if known.contains(&alias) || directory_exists {
                return Err("GEMINI_LOCAL_ALIAS_OWNERSHIP_UNKNOWN".into());
            }
            if record.refresh_token.is_none() || record.device_bind_mode == Some(2) {
                return Err("GEMINI_LOCAL_LOGIN_OR_KEYCHAIN_REQUIRED".into());
            }
            let Some(keys) = keys else {
                return Ok(Preparation::NeedKey);
            };
            credential_fingerprint = Some(desired_fingerprint);
            Some(crypto::encrypt(&desired, keys)?)
        };
        config.select(&alias);
        Ok(Preparation::Ready(Plan {
            root,
            alias,
            before_config,
            after_config: config.encode(),
            before_auth: raw,
            after_auth,
            reserve_dir: !directory_exists,
            origin,
            credential_fingerprint,
        }))
    }

    fn rollback(path: &Path, written: &[u8], before: Option<&[u8]>) -> Result<(), String> {
        if client::file(path)?.as_deref() != Some(written) {
            return Err("GEMINI_LOCAL_ROLLBACK_CONFLICT".into());
        }
        match before {
            Some(before) => atomic_write::write_bytes_atomic(path, before),
            None => atomic_write::remove_file_locked(path).map(|_| ()),
        }
    }

    fn apply(
        store: Store,
        initial: Record,
        refreshed: Record,
        plan: Plan,
    ) -> Result<(GeminiDesktopAccount, String), String> {
        let _lock = store.lock()?;
        let mut index = store.index()?;
        let mut current = store.read_from(&index, &initial.account.id)?;
        if !accounts::same_credentials(&initial, &current) {
            return Err("GEMINI_ACCOUNT_CHANGED_RETRY".into());
        }
        accounts::apply_verified_portable_identity(&index, &mut current, &refreshed)?;
        if index.accounts.values().any(|row| {
            row.view.id != current.account.id && row.view.user_alias.as_ref() == Some(&plan.alias)
        }) {
            return Err("GEMINI_LOCAL_ALIAS_IN_USE".into());
        }
        let data = plan.root.join("Data");
        let directory = data.join(&plan.alias);
        let auth = directory.join("auth");
        let config = plan.root.join("account_config");
        client::checked_dir(&plan.root)?;
        client::checked_dir(&data)?;
        if client::checked_dir(&directory)? == plan.reserve_dir
            || client::file(&auth)? != plan.before_auth
            || client::file(&config)? != plan.before_config
        {
            return Err("GEMINI_LOCAL_STATE_CHANGED_RETRY".into());
        }
        if plan.reserve_dir {
            fs::create_dir_all(&data)
                .map_err(|error| format!("GEMINI_LOCAL_DIRECTORY_CREATE: {error}"))?;
            fs::create_dir(&directory)
                .map_err(|error| format!("GEMINI_LOCAL_ALIAS_RESERVE: {error}"))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&directory, fs::Permissions::from_mode(0o750));
            }
        }
        let mut auth_written = false;
        let mut config_written = false;
        let result = (|| {
            if let Some(after_auth) = &plan.after_auth {
                atomic_write::write_bytes_atomic(&auth, after_auth)?;
                auth_written = true;
            }
            if client::file(&config)? != plan.before_config {
                return Err("GEMINI_LOCAL_STATE_CHANGED_RETRY".into());
            }
            atomic_write::write_bytes_atomic(&config, &plan.after_config)?;
            config_written = true;
            let (_, reread) = client::config(&plan.root)?;
            if reread.active.as_deref() != Some(&plan.alias)
                || !reread
                    .stored
                    .iter()
                    .any(|entry| entry.alias.as_deref() == Some(&plan.alias))
            {
                return Err("GEMINI_LOCAL_SWITCH_VERIFY_FAILED".into());
            }
            if let Some(after_auth) = &plan.after_auth {
                if client::file(&auth)?.as_ref() != Some(after_auth) {
                    return Err("GEMINI_LOCAL_AUTH_VERIFY_FAILED".into());
                }
            }
            current.account.user_alias = Some(plan.alias.clone());
            if let Some(bytes) = plan.after_auth.as_ref().or(plan.before_auth.as_ref()) {
                current.local_auth_snapshot_b64 = Some(STANDARD.encode(bytes));
                current.local_snapshot_origin = plan
                    .origin
                    .clone()
                    .or_else(|| client::snapshot_origin(&plan.root).ok());
                current.local_credential_fingerprint = plan.credential_fingerprint;
            }
            current.access_token = refreshed.access_token;
            current.refresh_token = refreshed.refresh_token;
            current.id_token = refreshed.id_token;
            current.expiry_timestamp = refreshed.expiry_timestamp;
            current.scopes = refreshed.scopes;
            current.account.needs_reauth = refreshed.account.needs_reauth;
            current.account.reauth_reason = refreshed.account.reauth_reason;
            let now = accounts::now();
            current.account.last_switched_at = Some(now);
            current.account.last_used_at = Some(now);
            index.current_account_id = Some(current.account.id.clone());
            store.save(&mut index, current)
        })();
        if result.is_err() {
            let mut rollback_failed = false;
            if config_written {
                if let Err(error) =
                    rollback(&config, &plan.after_config, plan.before_config.as_deref())
                {
                    logger::log_warn(&format!(
                        "[Gemini Desktop] account_config rollback: {error}"
                    ));
                    rollback_failed = true;
                }
            }
            // Keep the newly written credential if the client config could
            // still be pointing to it after a conflicting external edit.
            if auth_written && !rollback_failed {
                if let Err(error) = rollback(
                    &auth,
                    plan.after_auth.as_deref().unwrap_or_default(),
                    plan.before_auth.as_deref(),
                ) {
                    logger::log_warn(&format!("[Gemini Desktop] auth rollback: {error}"));
                    rollback_failed = true;
                }
            }
            if plan.reserve_dir && !rollback_failed {
                let _ = fs::remove_dir(&directory);
            }
            if rollback_failed {
                return Err("GEMINI_LOCAL_SWITCH_ROLLBACK_FAILED".into());
            }
        }
        result.map(|account| (account, plan.alias))
    }

    async fn prepare_for(record: Record, key: Option<Keystore>) -> Result<Preparation, String> {
        accounts::blocking(move |store| prepare(&store, &record, key.as_ref(), client::root()?))
            .await
    }

    #[cfg(target_os = "windows")]
    async fn switch_windows_web(
        id: String,
        launch_on_switch: bool,
    ) -> Result<GeminiSwitchResult, String> {
        use crate::modules::gemini_desktop_windows_web as windows_web;

        let _token_update = accounts::begin_token_update(&id)?;
        let (original, has_saved) = accounts::blocking({
            let id = id.clone();
            move |store| {
                let record = store.read(&id)?;
                let has_saved = windows_web::has_saved_profile(&store.root, &id);
                Ok((record, has_saved))
            }
        })
        .await?;
        if original.account.pending_oauth {
            return Err("GEMINI_ACCOUNT_PENDING_OAUTH".into());
        }
        let mut refreshed = original.clone();
        if refreshed.refresh_token.is_some()
            && (refreshed.access_token.is_none()
                || refreshed
                    .expiry_timestamp
                    .is_none_or(|expiry| expiry <= accounts::now() + 60))
        {
            if let Ok(http) = oauth::client(Some(&id)).await {
                if let Err(err) = accounts::preflight(&http, &mut refreshed).await {
                    if !has_saved {
                        return Err(err);
                    }
                }
            }
        }
        let stopped = tokio::task::spawn_blocking(client::stop_if_running);
        tokio::time::timeout(std::time::Duration::from_secs(6), stopped)
            .await
            .map_err(|_| "GEMINI_DESKTOP_TERMINATE_TIMEOUT")?
            .map_err(|_| "GEMINI_SWITCH_TASK_FAILED")??;
        let (account, user_alias, session_status) = accounts::blocking(move |store| {
            if !client::running_pids().is_empty() {
                return Err("GEMINI_LOCAL_STATE_CHANGED_RETRY".into());
            }
            let appdata = windows_web::appdata_gemini_dir()?;
            windows_web::switch_web_session(&store, &appdata, &original, refreshed)
        })
        .await?;
        let launch_error = if launch_on_switch {
            super::super::gemini_desktop_client::launch().await.err()
        } else {
            None
        };
        let effective_status = if launch_error.is_none() {
            Some(session_status)
        } else {
            None
        };
        Ok(GeminiSwitchResult {
            account,
            user_alias,
            switched: true,
            launched: launch_on_switch && launch_error.is_none(),
            launch_error,
            session_status: effective_status,
        })
    }

    pub(super) async fn switch(
        id: String,
        launch_on_switch: bool,
    ) -> Result<GeminiSwitchResult, String> {
        #[cfg(target_os = "windows")]
        {
            let native_enabled = super::super::gemini_desktop_client::probe(|| {
                client::app_path().ok_or_else(|| "GEMINI_DESKTOP_NOT_FOUND".to_string())?;
                Ok(client::is_native_mode_enabled())
            })
            .await?;
            if !native_enabled {
                return switch_windows_web(id, launch_on_switch).await;
            }
        }
        #[cfg(target_os = "macos")]
        super::super::gemini_desktop_client::probe(|| {
            client::app_path()
                .map(|_| ())
                .ok_or_else(|| "GEMINI_DESKTOP_NOT_FOUND".into())
        })
        .await?;
        let _token_update = accounts::begin_token_update(&id)?;
        let original = accounts::blocking({
            let id = id.clone();
            move |store| store.read(&id)
        })
        .await?;
        if original.account.pending_oauth {
            return Err("GEMINI_ACCOUNT_PENDING_OAUTH".into());
        }
        let mut refreshed = original.clone();
        if refreshed.refresh_token.is_some()
            && (refreshed.access_token.is_none()
                || refreshed
                    .expiry_timestamp
                    .is_none_or(|expiry| expiry <= accounts::now() + 60))
        {
            let http = oauth::client(Some(&id)).await?;
            accounts::preflight(&http, &mut refreshed).await?;
        }
        let plan = match prepare_for(refreshed.clone(), None).await? {
            Preparation::Ready(plan) => plan,
            Preparation::NeedKey => {
                let key = client::keys().await.map_err(|reason| {
                    format!("GEMINI_LOCAL_LOGIN_OR_KEYCHAIN_REQUIRED: {reason}")
                })?;
                match prepare_for(refreshed.clone(), Some(key)).await? {
                    Preparation::Ready(plan) => plan,
                    Preparation::NeedKey => {
                        return Err("GEMINI_LOCAL_LOGIN_OR_KEYCHAIN_REQUIRED".into())
                    }
                }
            }
        };
        let stopped = tokio::task::spawn_blocking(client::stop_if_running);
        tokio::time::timeout(std::time::Duration::from_secs(6), stopped)
            .await
            .map_err(|_| "GEMINI_DESKTOP_TERMINATE_TIMEOUT")?
            .map_err(|_| "GEMINI_SWITCH_TASK_FAILED")??;
        let (account, user_alias) = accounts::blocking(move |store| {
            if !client::running_pids().is_empty() {
                return Err("GEMINI_LOCAL_STATE_CHANGED_RETRY".into());
            }
            #[cfg(target_os = "windows")]
            client::prepare_native_switch()?;
            apply(store, original, refreshed, plan)
        })
        .await?;
        #[cfg(target_os = "windows")]
        let (launch_error, session_status) = if launch_on_switch {
            let observation =
                super::super::gemini_desktop_client::windows_session::before_launch().await;
            let error = super::super::gemini_desktop_client::launch().await.err();
            let session_status = if error.is_none() {
                Some(super::super::gemini_desktop_client::windows_session::wait(observation).await)
            } else {
                None
            };
            (error, session_status)
        } else {
            (None, None)
        };
        #[cfg(target_os = "macos")]
        let (launch_error, session_status) = if launch_on_switch {
            (
                super::super::gemini_desktop_client::launch().await.err(),
                None,
            )
        } else {
            (None, None)
        };
        Ok(GeminiSwitchResult {
            account,
            user_alias,
            switched: true,
            launched: launch_on_switch && launch_error.is_none(),
            launch_error,
            session_status,
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::utils::protobuf::{encode_len_delim_field, encode_varint_field};

        fn fixture_keys() -> Keystore {
            let key = [
                encode_varint_field(1, 1),
                encode_varint_field(2, 1),
                encode_len_delim_field(4, &[7; 32]),
            ]
            .concat();
            Keystore::parse(
                &[
                    encode_varint_field(1, 0xDEADBEEE),
                    encode_len_delim_field(2, &key),
                ]
                .concat(),
            )
            .unwrap()
        }

        fn fixture_account(store: &Store, user: &str) -> Record {
            let mut record = Record {
                refresh_token: Some(format!("fixture_{user}")),
                ..Default::default()
            };
            record.account.email = Some(format!("{user}@example.test"));
            record.account.gaia_id = Some(user.to_owned());
            let account = store.upsert(record, None).unwrap();
            store.read(&account.id).unwrap()
        }

        #[test]
        fn commits_native_aliases_and_host_current_without_touching_other_profiles() {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path().join("official");
            let occupied = root.join("Data/user0");
            fs::create_dir_all(&occupied).unwrap();
            fs::write(occupied.join("auth"), b"unrelated credential").unwrap();
            let unknown = encode_varint_field(21, 7);
            fs::write(root.join("account_config"), &unknown).unwrap();
            let store = Store {
                root: temp.path().to_owned(),
            };
            let keys = fixture_keys();
            for (user, expected) in [("one", "user1"), ("two", "user2")] {
                let record = fixture_account(&store, user);
                let Preparation::Ready(plan) =
                    prepare(&store, &record, Some(&keys), root.clone()).unwrap()
                else {
                    panic!("fixture keystore was not used");
                };
                let (account, alias) = apply(store.clone(), record.clone(), record, plan).unwrap();
                assert_eq!(alias, expected);
                assert_eq!(
                    store.index().unwrap().current_account_id.as_deref(),
                    Some(account.id.as_str())
                );
                assert!(account.last_switched_at.is_some());
                let (raw, config) = client::config(&root).unwrap();
                assert_eq!(config.active.as_deref(), Some(expected));
                assert!(raw.unwrap().starts_with(&unknown));
                let auth = fs::read(root.join("Data").join(expected).join("auth")).unwrap();
                let credential = crypto::decrypt(&auth, &keys).unwrap();
                assert_eq!(credential.gaia_id.as_deref(), Some(user));
                assert_eq!(credential.is_fst, Some(true));
                assert_eq!(credential.device_bind_mode, None);
            }
            assert_eq!(
                fs::read(occupied.join("auth")).unwrap(),
                b"unrelated credential"
            );
            assert!(root.join("Data/user1/auth").is_file());
        }

        #[test]
        fn refuses_a_profile_claim_changed_between_prepare_and_commit() {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path().join("official");
            fs::create_dir(&root).unwrap();
            let store = Store {
                root: temp.path().to_owned(),
            };
            let record = fixture_account(&store, "selected");
            let Preparation::Ready(plan) =
                prepare(&store, &record, Some(&fixture_keys()), root.clone()).unwrap()
            else {
                panic!("fixture keystore was not used");
            };
            let changed = root.join("Data").join(&plan.alias);
            fs::create_dir_all(&changed).unwrap();
            fs::write(changed.join("auth"), b"new external profile").unwrap();
            assert!(apply(store.clone(), record.clone(), record, plan).is_err());
            assert_eq!(
                fs::read(changed.join("auth")).unwrap(),
                b"new external profile"
            );
            assert!(store.index().unwrap().current_account_id.is_none());
            assert!(!root.join("account_config").exists());
        }

        #[test]
        fn allocations_exclude_all_occupied_names() {
            let mut used = HashSet::from(["user0".into(), "user1".into(), "user3".into()]);
            assert_eq!(first_free_alias(&used, 0).unwrap(), "user2");
            used.insert("user2".into());
            assert_eq!(first_free_alias(&used, 0).unwrap(), "user4");
            assert_eq!(first_free_alias(&HashSet::new(), 1).unwrap(), "user1");
        }

        #[test]
        fn contradictory_gaia_ids_cannot_claim_an_alias_with_the_same_email() {
            let local = StoredCredentialData {
                gaia_id: Some("other".into()),
                email: Some("example@example.com".into()),
                ..Default::default()
            };
            let mut account = Record::default();
            account.account.gaia_id = Some("selected".into());
            account.account.email = local.email.clone();
            assert!(!owns(&local, &account));
        }

        #[test]
        fn switch_self_heals_legacy_auth_with_repeated_scope_fields() {
            use crate::utils::protobuf::encode_string_field;
            use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit, Nonce};

            let temp = tempfile::tempdir().unwrap();
            let root = temp.path().join("official");
            let user0_dir = root.join("Data/user0");
            fs::create_dir_all(&user0_dir).unwrap();
            let store = Store {
                root: temp.path().join("cockpit"),
            };
            fs::create_dir_all(&store.root).unwrap();
            let mut record = Record {
                refresh_token: Some("fixture_rt".into()),
                scopes: vec![
                    "openid".into(),
                    "https://www.googleapis.com/auth/gemini".into(),
                ],
                ..Default::default()
            };
            record.account.gaia_id = Some("gaia-heal".into());
            record.account.email = Some("heal@example.test".into());
            record.account.user_alias = Some("user0".into());
            let saved_view = store.upsert(record, None).unwrap();
            let record = store.read(&saved_view.id).unwrap();

            // Write a legacy broken auth file with 2 separate field 3 tags.
            let legacy_plain = [
                encode_string_field(1, "gaia-heal"),
                encode_string_field(2, "heal@example.test"),
                encode_string_field(4, "fixture_rt"),
                encode_string_field(3, "openid"),
                encode_string_field(3, "https://www.googleapis.com/auth/gemini"),
            ]
            .concat();
            let nonce = [3u8; 12];
            let ct = Aes256Gcm::new((&[7u8; 32]).into())
                .encrypt(Nonce::from_slice(&nonce), legacy_plain.as_slice())
                .unwrap();
            let preamble = [
                encode_varint_field(1, 1),
                encode_varint_field(2, 1),
                encode_varint_field(3, 1),
                encode_len_delim_field(4, &nonce),
                encode_varint_field(5, ct.len() as u64),
            ]
            .concat();
            let legacy_file = [
                0xCAFEBA2Eu32.to_le_bytes().as_slice(),
                0xCAFEBA2Eu32.to_le_bytes().as_slice(),
                &(preamble.len() as u32).to_le_bytes(),
                &preamble,
                &ct,
            ]
            .concat();
            fs::write(user0_dir.join("auth"), &legacy_file).unwrap();

            let keys = fixture_keys();
            let Preparation::Ready(plan) =
                prepare(&store, &record, Some(&keys), root.clone()).unwrap()
            else {
                panic!("expected ready plan");
            };
            assert!(
                plan.after_auth.is_some(),
                "legacy repeated-scopes auth must be rewritten"
            );
            let (_, alias) = apply(store, record.clone(), record, plan).unwrap();
            assert_eq!(alias, "user0");
            let rewritten = fs::read(user0_dir.join("auth")).unwrap();
            let (parsed, canonical) = crypto::decrypt_with_format(&rewritten, &keys).unwrap();
            assert!(canonical);
            assert_eq!(parsed.is_fst, Some(true));
            assert_eq!(parsed.device_bind_mode, None);
            assert_eq!(
                parsed.scopes,
                vec!["openid", "https://www.googleapis.com/auth/gemini"]
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_switch_is_rejected_until_the_owner_finishes() {
        let permit = begin().unwrap();
        assert!(begin().is_err());
        drop(permit);
        assert!(begin().is_ok());
    }
}
