//! Preflight and commit the standalone login, configuration and projection.
//! An encrypted journal survives process exit without persisting plaintext keys.
use super::*;
use crate::modules::{
    account_file_crypto, atomic_write, codex_client_policy, secure_account_storage,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[path = "codex_profile_store.rs"]
mod store;
use store::{Credentials, Mode};

const NAMES: [&str; 3] = [
    "auth.json",
    CODEX_CONFIG_FILE_NAME,
    CODEX_AUTH_PROJECTION_FILE_NAME,
];

fn read(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format_io_error("read", path, &e)),
    }
}

pub(super) fn requires_host(account: &CodexAccount) -> bool {
    if !account.is_api_key_auth() {
        return false;
    }
    let nonempty = |value: &Option<String>| value.as_deref().is_some_and(|s| !s.trim().is_empty());
    let reference = nonempty(&account.api_credential_ref)
        && matches!(
            account.api_credential_kind.as_deref(),
            Some("workbuddy_acp" | "antigravity_acp" | "zcode_api_key" | "zcode_oauth")
        );
    let wire = codex_client_policy::provider_gateway_wire_api_for_account(account);
    reference
        || wire != "responses"
        || account
            .api_wire_api
            .as_deref()
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("chat"))
        || nonempty(&account.upstream_grok_account_id)
        || nonempty(&account.bound_oauth_account_id)
        || account.api_instance_access_mode.as_deref() == Some("gateway")
        || (!account.api_image_generation_account_ids.is_empty()
            && account.api_instance_access_mode.as_deref() != Some("direct"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Login,
    Profile,
    Wsl,
}

fn prepare_config(
    previous: Option<&str>,
    account: &CodexAccount,
    target: Target,
) -> Result<(Option<String>, Mode), String> {
    codex_client_policy::validate_switch(account)?;
    let mut doc = previous
        .unwrap_or_default()
        .trim_start_matches('\u{feff}')
        .parse::<Document>()
        .map_err(|e| format!("CODEX_INVALID_CONFIG: {e}"))?;
    // A Windows credential entry is not available to the WSL client.
    // Keep the native store intact and make the opted-in mirror self-contained.
    let mut mode = Mode::from_doc(&doc);
    if target == Target::Wsl && matches!(mode, Mode::Auto | Mode::Keyring) {
        doc["cli_auth_credentials_store"] = value("file");
        mode = Mode::File;
    }
    if mode == Mode::Ephemeral {
        return Err("CODEX_AUTH_STORE_EPHEMERAL".into());
    }
    if requires_host(account) {
        return Err(crate::modules::i18n::translate(
            &crate::modules::config::get_user_config().language,
            "codex.standaloneSwitchRequiresDesktop",
            &[],
        ));
    }
    let base = if account.is_api_key_auth() {
        resolve_api_provider_config(
            account.api_base_url.as_deref(),
            Some(CodexApiProviderMode::OpenaiBuiltin),
            None,
            None,
        )?
        .base_url
    } else {
        None
    };
    if previous.is_none() && base.is_none() {
        return Ok((None, mode));
    }
    // As in the desktop writer, discard managed overrides while keeping a
    // provider chosen by the user. Windows explicitly selects built-in OpenAI.
    let native_windows = cfg!(windows) && target != Target::Wsl;
    let managed = doc
        .get(CODEX_CONFIG_MODEL_PROVIDER_KEY)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .is_none_or(|id| {
            matches!(
                id,
                "" | CODEX_OPENAI_PROVIDER_ID
                    | CODEX_RUNTIME_MODEL_PROVIDER_ID
                    | CODEX_COCKPIT_API_PROVIDER_ID
                    | CODEX_LEGACY_API_KEY_OPENAI_PROVIDER_ID
            )
        });
    if managed {
        if native_windows {
            doc[CODEX_CONFIG_MODEL_PROVIDER_KEY] = value(CODEX_OPENAI_PROVIDER_ID);
        } else {
            doc.remove(CODEX_CONFIG_MODEL_PROVIDER_KEY);
        }
    }
    if native_windows {
        if let Some(providers) = doc
            .get_mut(CODEX_CONFIG_MODEL_PROVIDERS_KEY)
            .and_then(|v| v.as_table_mut())
        {
            providers.remove(CODEX_OPENAI_PROVIDER_ID);
        }
    }
    remove_managed_api_key_model_providers_from_doc(&mut doc);
    if let Some(base) = base {
        doc[CODEX_CONFIG_OPENAI_BASE_URL_KEY] = value(base);
    } else {
        doc.remove(CODEX_CONFIG_OPENAI_BASE_URL_KEY);
    }
    codex_client_policy::align_login_method(
        &mut doc,
        if account.is_api_key_auth() {
            "api"
        } else {
            "chatgpt"
        },
    );
    Ok((Some(doc.to_string()), mode))
}

pub(super) fn read_configured(dir: &Path) -> Result<Option<CodexAuthFile>, String> {
    let config = read(&dir.join(NAMES[1]))?.unwrap_or_default();
    let doc = config
        .trim_start_matches('\u{feff}')
        .parse::<Document>()
        .map_err(|e| e.to_string())?;
    let mode = Mode::from_doc(&doc);
    if mode == Mode::Ephemeral {
        return Ok(None);
    }
    if matches!(mode, Mode::Auto | Mode::Keyring) {
        let auth = match store::System.read(dir) {
            Err(error) if mode == Mode::Auto && error == store::NO_SECRET_SERVICE => None,
            result => result?,
        };
        if auth.is_some() || mode == Mode::Keyring {
            return auth
                .map(serde_json::from_value)
                .transpose()
                .map_err(|e| e.to_string());
        }
    }
    read(&dir.join(NAMES[0]))?
        .map(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')))
        .transpose()
        .map_err(|e| e.to_string())
}

pub(super) fn preflight(dir: &Path, account: &CodexAccount) -> Result<(), String> {
    prepare_config(
        read(&dir.join(NAMES[1]))?.as_deref(),
        account,
        Target::Profile,
    )
    .map(|_| ())
}

#[derive(Serialize, Deserialize)]
struct Recovery {
    #[serde(default)]
    keyring_before: Option<serde_json::Value>,
    #[serde(default)]
    keyring_expected: Option<[u8; 32]>,
    #[serde(default)]
    selected: Option<String>,
    before: Vec<Option<String>>,
    expected: Vec<Option<[u8; 32]>>,
}

fn hash(text: &str) -> [u8; 32] {
    Sha256::digest(text.as_bytes()).into()
}

fn replace(path: &Path, expected: Option<&str>, next: Option<&str>) -> Result<(), String> {
    let changed = match (expected, next) {
        (Some(old), Some(new)) if old != new => {
            atomic_write::write_secret_string_atomic_if_hash_matches(path, hash(old), || {
                Ok(new.to_owned())
            })?
        }
        (None, Some(new)) => atomic_write::write_secret_string_atomic_if_absent(path, new)?,
        (Some(old), None) => atomic_write::remove_file_if_hash_matches(path, hash(old))?,
        _ => read(path)?.as_deref() == expected,
    };
    if changed {
        Ok(())
    } else {
        Err(format!("CODEX_PROFILE_CHANGED: {}", path.display()))
    }
}

impl Recovery {
    fn completed(&self, dir: &Path, credentials: &impl Credentials) -> Result<bool, String> {
        let Some(id) = &self.selected else {
            return Ok(false);
        };
        if self.expected.len() != NAMES.len() {
            return Ok(false);
        }
        for (name, expected) in NAMES.iter().zip(&self.expected) {
            if read(&dir.join(name))?.as_deref().map(hash) != *expected {
                return Ok(false);
            }
        }
        if let Some(expected) = self.keyring_expected {
            if credentials.read(dir)?.map(|v| hash(&v.to_string())) != Some(expected) {
                return Ok(false);
            }
        }
        Ok(load_account_index_checked()?.current_account_id.as_ref() == Some(id))
    }

    fn restore(&self, dir: &Path, credentials: &impl Credentials) -> Result<(), String> {
        if self.before.len() != self.expected.len() || !(2..=3).contains(&self.before.len()) {
            return Err("CODEX_INVALID_RECOVERY".into());
        }
        if let Some(expected) = self.keyring_expected {
            let current = credentials.read(dir)?;
            if current != self.keyring_before
                && current.map(|v| hash(&v.to_string())) == Some(expected)
            {
                credentials.set(dir, self.keyring_before.as_ref())?;
            }
        }
        for ((name, before), expected) in NAMES.iter().zip(&self.before).zip(&self.expected).rev() {
            let path = dir.join(name);
            let current = read(&path)?;
            if current != *before && current.as_deref().map(hash) == *expected {
                replace(&path, current.as_deref(), before.as_deref())?;
            }
        }
        Ok(())
    }
}

pub(super) fn write<T>(
    dir: &Path,
    account: &CodexAccount,
    include_marker: bool,
    finish: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let root = account::get_data_dir()?;
    let target = if !include_marker {
        Target::Login
    } else if configured_codex_wsl_config_dir().as_deref() == Some(dir)
        && codex_client_policy::profile_key(dir)
            != codex_client_policy::profile_key(&get_codex_home()?)
    {
        Target::Wsl
    } else {
        Target::Profile
    };
    write_with(&root, dir, account, target, &store::System, finish)
}

fn write_with<T>(
    root: &Path,
    dir: &Path,
    account: &CodexAccount,
    target: Target,
    credentials: &impl Credentials,
    finish: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let journal_dir = root.join("codex-cli-recovery");
    fs::create_dir_all(&journal_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let journal = journal_dir.join(format!("{}.json", codex_client_policy::profile_key(dir)));
    let _guard = account_file_crypto::lock_account_file(&journal.with_extension("transaction"))?;
    if journal.try_exists().map_err(|e| e.to_string())? {
        let pending: Recovery = secure_account_storage::read_at(root, &journal)?;
        if !pending.completed(dir, credentials)? {
            pending.restore(dir, credentials)?;
        }
        fs::remove_file(&journal).map_err(|e| e.to_string())?;
    }
    let include_marker = target != Target::Login;
    let count = if include_marker { 3 } else { 2 };
    let before = NAMES[..count]
        .iter()
        .map(|file| read(&dir.join(file)))
        .collect::<Result<Vec<_>, _>>()?;
    let (config, mode) = prepare_config(before[1].as_deref(), account, target)?;
    let mut secure = matches!(mode, Mode::Keyring | Mode::Auto);
    let keyring_before = if secure {
        match credentials.read(dir) {
            Err(error) if mode == Mode::Auto && error == store::NO_SECRET_SERVICE => {
                secure = false;
                None
            }
            result => result?,
        }
    } else {
        None
    };
    // A malformed old login can be repaired by switching. Keep its exact bytes
    // in the journal, but only merge metadata from valid objects.
    let existing = keyring_before
        .as_ref()
        .and_then(|v| v.as_object())
        .cloned()
        .or_else(|| {
            before[0]
                .as_deref()
                .and_then(|v| serde_json::from_str(v.trim_start_matches('\u{feff}')).ok())
        });
    let auth = merge_existing_auth_file_value(existing, build_auth_file_value(account)?);
    let as_file = serde_json::to_string_pretty(&auth).map_err(|e| e.to_string())?;
    let mut next = vec![(!secure).then(|| as_file.clone()), config];
    if include_marker {
        next.push(Some(
            serde_json::to_string_pretty(&build_managed_projection(account))
                .map_err(|e| e.to_string())?,
        ));
    }
    let mut pending = Recovery {
        before,
        expected: next.iter().map(|s| s.as_deref().map(hash)).collect(),
        selected: include_marker.then(|| account.id.clone()),
        keyring_before,
        keyring_expected: secure.then(|| hash(&auth.to_string())),
    };
    let persist =
        |recovery: &Recovery| secure_account_storage::write_recovery(root, &journal, recovery);
    persist(&pending)?;
    let result = (|| {
        if secure {
            if credentials.read(dir)? != pending.keyring_before {
                return Err("CODEX_PROFILE_CHANGED".into());
            }
            if let Err(error) = credentials.set(dir, Some(&auth)) {
                // Match desktop auto mode. Only an empty store allows the file
                // fallback, since a previous secure login would shadow auth.json.
                if mode != Mode::Auto || credentials.read(dir)?.is_some() {
                    return Err(error);
                }
                secure = false;
                pending.keyring_expected = None;
                pending.expected[0] = Some(hash(&as_file));
                next[0] = Some(as_file);
                persist(&pending)?;
            }
            if secure && credentials.read(dir)?.as_ref() != Some(&auth) {
                return Err("CODEX_AUTH_KEYRING_WRITE_FAILED".into());
            }
        }
        for ((name, old), value) in NAMES.iter().zip(&pending.before).zip(&next) {
            replace(&dir.join(name), old.as_deref(), value.as_deref())?;
        }
        finish()
    })();
    if let Err(error) = &result {
        pending
            .restore(dir, credentials)
            .map_err(|rollback| format!("{error} · CODEX_RECOVERY_PENDING: {rollback}"))?;
    }
    fs::remove_file(&journal).map_err(|e| format!("CODEX_RECOVERY_PENDING: {e}"))?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct TestStore {
        auth: std::cell::RefCell<Option<serde_json::Value>>,
        fail_write: bool,
    }

    impl Credentials for TestStore {
        fn read(&self, _dir: &Path) -> Result<Option<serde_json::Value>, String> {
            Ok(self.auth.borrow().clone())
        }

        fn set(&self, _dir: &Path, next: Option<&serde_json::Value>) -> Result<(), String> {
            if self.fail_write {
                return Err("denied".into());
            }
            self.auth.replace(next.cloned());
            Ok(())
        }
    }

    fn fixture() -> CodexAccount {
        serde_json::from_value(serde_json::json!({
            "id":"account","email":"account@test.invalid","auth_mode":"apikey","api_provider_mode":"custom",
            "api_base_url":"https://example.invalid/v1","openai_api_key":"new",
            "tokens":{"access_token":"","id_token":""},"created_at":1,"last_used":1
        })).unwrap()
    }

    #[test]
    fn configured_store_switch_succeeds_and_rolls_back_login_metadata() {
        for mode in ["keyring", "auto"] {
            let root = tempfile::tempdir().unwrap();
            let dir = root.path().join("profile");
            fs::create_dir(&dir).unwrap();
            let config =
                format!("cli_auth_credentials_store = '{mode}'\nforced_login_method='chatgpt'\n");
            fs::write(dir.join(NAMES[1]), &config).unwrap();
            fs::write(dir.join(NAMES[0]), "old file").unwrap();
            let store = TestStore::default();
            let old = serde_json::json!({"OPENAI_API_KEY":"old"});
            store.auth.replace(Some(old.clone()));
            let result = write_with(
                root.path(),
                &dir,
                &fixture(),
                Target::Profile,
                &store,
                || Err::<(), _>("index".into()),
            );
            assert_eq!(result.unwrap_err(), "index");
            assert_eq!(store.read(&dir).unwrap(), Some(old));
            assert_eq!(read(&dir.join(NAMES[1])).unwrap().unwrap(), config);
            assert_eq!(read(&dir.join(NAMES[0])).unwrap().unwrap(), "old file");
            write_with(
                root.path(),
                &dir,
                &fixture(),
                Target::Profile,
                &store,
                || Ok(()),
            )
            .unwrap();
            assert_eq!(store.read(&dir).unwrap().unwrap()["OPENAI_API_KEY"], "new");
            assert!(!dir.join(NAMES[0]).exists());
            let saved = read(&dir.join(NAMES[1]))
                .unwrap()
                .unwrap()
                .parse::<Document>()
                .unwrap();
            assert_eq!(saved["forced_login_method"].as_str(), Some("api"));
            assert_eq!(saved["cli_auth_credentials_store"].as_str(), Some(mode));
        }
    }

    #[test]
    fn headless_auto_can_switch_by_file_but_locked_or_required_keyrings_are_preserved() {
        struct Missing(&'static str);
        impl Credentials for Missing {
            fn read(&self, _: &Path) -> Result<Option<serde_json::Value>, String> {
                Err(self.0.to_owned())
            }
            fn set(&self, _: &Path, _: Option<&serde_json::Value>) -> Result<(), String> {
                panic!("Do not write an unavailable credential store");
            }
        }
        for (mode, issue, ok) in [
            ("auto", "CODEX_AUTH_NO_SECRET_SERVICE", true),
            ("auto", "CODEX_AUTH_KEYRING_UNAVAILABLE", false),
            ("keyring", "CODEX_AUTH_NO_SECRET_SERVICE", false),
        ] {
            let root = tempfile::tempdir().unwrap();
            let dir = root.path().join("profile");
            fs::create_dir(&dir).unwrap();
            let original = format!("cli_auth_credentials_store = '{mode}'\n");
            fs::write(dir.join(NAMES[1]), &original).unwrap();
            let result = write_with(
                root.path(),
                &dir,
                &fixture(),
                Target::Profile,
                &Missing(issue),
                || Ok(()),
            );
            assert_eq!(result.is_ok(), ok, "{mode} / {issue}");
            assert_eq!(dir.join(NAMES[0]).exists(), ok);
            assert!(read(&dir.join(NAMES[1]))
                .unwrap()
                .unwrap()
                .contains(&original));
        }
    }

    #[test]
    fn auto_falls_back_only_when_no_secure_entry_shadows_the_file() {
        for (mode, old, succeeds) in [
            ("auto", None, true),
            (
                "auto",
                Some(serde_json::json!({"OPENAI_API_KEY":"old"})),
                false,
            ),
            ("keyring", None, false),
        ] {
            let root = tempfile::tempdir().unwrap();
            let dir = root.path().join("profile");
            fs::create_dir(&dir).unwrap();
            fs::write(
                dir.join(NAMES[1]),
                format!("cli_auth_credentials_store='{mode}'"),
            )
            .unwrap();
            let store = TestStore {
                auth: old.clone().into(),
                fail_write: true,
            };
            let result = write_with(
                root.path(),
                &dir,
                &fixture(),
                Target::Profile,
                &store,
                || Ok(()),
            );
            assert_eq!(result.is_ok(), succeeds);
            assert_eq!(dir.join(NAMES[0]).exists(), succeeds);
            assert_eq!(store.read(&dir).unwrap(), old);
            let journal = root.path().join("codex-cli-recovery").join(format!(
                "{}.json.bak",
                codex_client_policy::profile_key(&dir)
            ));
            assert!(!journal.exists());
        }
    }

    #[test]
    fn wsl_mirror_uses_its_own_file_without_touching_host_credentials() {
        for mode in ["keyring", "auto", "file"] {
            let root = tempfile::tempdir().unwrap();
            let dir = root.path().join("wsl");
            fs::create_dir(&dir).unwrap();
            let original = format!("cli_auth_credentials_store='{mode}'\nmodel='keep'\n");
            fs::write(dir.join(NAMES[1]), &original).unwrap();
            let previous = serde_json::json!({"OPENAI_API_KEY":"host"});
            let store = TestStore {
                auth: Some(previous.clone()).into(),
                fail_write: true,
            };
            write_with(
                root.path(),
                &dir,
                &fixture(),
                Target::Wsl,
                &store,
                || Ok(()),
            )
            .unwrap();
            let saved = read(&dir.join(NAMES[1]))
                .unwrap()
                .unwrap()
                .parse::<Document>()
                .unwrap();
            assert_eq!(saved["cli_auth_credentials_store"].as_str(), Some("file"));
            assert_eq!(saved["model"].as_str(), Some("keep"));
            assert_eq!(store.read(&dir).unwrap(), Some(previous));
            let auth: serde_json::Value =
                serde_json::from_str(&read(&dir.join(NAMES[0])).unwrap().unwrap()).unwrap();
            assert_eq!(auth["OPENAI_API_KEY"], "new");
            assert!(!auth.to_string().contains("host"));
        }
    }

    #[test]
    fn interrupted_projection_restores_only_unchanged_writes() {
        let dir = tempfile::tempdir().unwrap();
        let pending = Recovery {
            selected: None,
            keyring_before: None,
            keyring_expected: None,
            before: vec![Some("original".into()), None, None],
            expected: vec![
                Some(hash("ours")),
                Some(hash("config")),
                Some(hash("marker")),
            ],
        };
        fs::write(dir.path().join(NAMES[0]), "ours").unwrap();
        fs::write(dir.path().join(NAMES[1]), "later edit").unwrap();
        pending.restore(dir.path(), &store::System).unwrap();
        pending.restore(dir.path(), &store::System).unwrap();
        assert_eq!(
            read(&dir.path().join(NAMES[0])).unwrap().as_deref(),
            Some("original")
        );
        assert_eq!(
            read(&dir.path().join(NAMES[1])).unwrap().as_deref(),
            Some("later edit")
        );
        assert_eq!(read(&dir.path().join(NAMES[2])).unwrap(), None);
    }
}
