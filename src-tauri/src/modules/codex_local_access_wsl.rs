//! The Windows default profile can project its local service to the configured
//! WSL home. Linux owns its project settings and has no Windows desktop grants.
use super::*;
use crate::modules::atomic_write::replace_private_string_if_matches;
use crate::modules::secure_account_storage::LocalVaultCipher;

const BACKUP_KIND: &str = "codex-wsl-api-service";
#[path = "codex_local_access_wsl_transaction.rs"]
mod transaction;

static REVISION: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy)]
enum Action {
    Resume,
    Activate,
    Restore,
}

pub(crate) fn cancel_pending() {
    REVISION.fetch_add(1, Ordering::AcqRel);
}

fn target(profile: &Path, default: &Path, configured: Option<PathBuf>) -> Option<PathBuf> {
    configured.filter(|dir| profile == default && dir != default)
}

// Only resume recorded work. The worker checks for a local journal before
// touching a UNC path, so ordinary startup cannot launch a WSL distribution.
pub(super) fn resume_pending() {
    if let Some(dir) = codex_account::configured_codex_wsl_config_dir() {
        if dir != codex_account::get_codex_home() {
            schedule(dir, Action::Resume);
        }
    }
}

pub(super) fn activate(profile: &Path) {
    let Some(dir) = codex_account::configured_codex_wsl_config_dir() else {
        return;
    };
    if let Some(dir) = target(profile, &codex_account::get_codex_home(), Some(dir)) {
        schedule(dir, Action::Activate);
    }
}

pub(super) fn restore() {
    let Some(dir) = codex_account::configured_codex_wsl_config_dir() else {
        return;
    };
    if dir != codex_account::get_codex_home() {
        schedule(dir, Action::Restore);
    }
}

// A UNC path can start a distribution or stall. Only retain the latest intent,
// and never overlap two blocking workers, even if Windows stalls past timeout.
fn schedule(dir: PathBuf, action: Action) {
    type Job = (u64, PathBuf, Action);
    static QUEUE: OnceLock<watch::Sender<Option<Job>>> = OnceLock::new();
    let queue = QUEUE.get_or_init(|| {
        let (sender, mut receiver) = watch::channel::<Option<Job>>(None);
        tauri::async_runtime::spawn(async move {
            while receiver.changed().await.is_ok() {
                let Some((revision, dir, action)) = receiver.borrow_and_update().clone() else {
                    continue;
                };
                let service = {
                    let runtime = gateway_runtime().lock().await;
                    let Some(collection) = runtime.collection.as_ref() else {
                        continue;
                    };
                    match action {
                        Action::Activate | Action::Resume if collection.enabled => Some((
                            build_collection_base_url(collection),
                            collection.api_key.clone(),
                            normalize_optional_account_ref(
                                collection.bound_oauth_account_id.as_deref(),
                            ),
                            profile_api_key_supports_websockets(collection, &collection.api_key),
                        )),
                        Action::Restore | Action::Resume if !collection.enabled => None,
                        _ => continue,
                    }
                };
                let limit = Duration::from_secs(20);
                let deadline = Instant::now() + limit;
                let mut worker = tokio::task::spawn_blocking(move || {
                    let current = || {
                        REVISION.load(Ordering::Acquire) == revision
                            && Instant::now() < deadline
                            && codex_account::configured_codex_wsl_config_dir().as_ref()
                                == Some(&dir)
                    };
                    if !current() {
                        return Ok(());
                    }
                    let root = account::get_data_dir()?;
                    let default = codex_account::get_codex_home();
                    let backup = backup_path(&root, &dir);
                    if !transaction::pending_path(&backup)
                        .try_exists()
                        .map_err(|e| e.to_string())?
                        && (matches!(action, Action::Resume)
                            || (service.is_none() && read(&backup)?.is_none()))
                    {
                        return Ok(());
                    }
                    ensure_separate_home(&dir, &default)?;
                    if let Some((base, key, binding, websockets)) = service {
                        let owner = binding
                            .as_deref()
                            .map(validate_local_access_bound_oauth_account)
                            .transpose()?;
                        let account = build_runtime_account(base, key, binding, websockets);
                        apply(&dir, &root, &account, || {
                            current() && default_attached(&default, &account, owner.as_ref())
                        })
                    } else {
                        restore_owned(&dir, &root, current)
                    }
                });
                let result = match timeout(limit, &mut worker).await {
                    Ok(result) => result,
                    Err(_) => {
                        logger::log_codex_api_warn("[Codex WSL] profile sync timed out");
                        worker.await
                    }
                };
                if let Err(error) = result.map_err(|e| e.to_string()).and_then(|r| r) {
                    logger::log_codex_api_warn(&format!(
                        "[Codex WSL] profile sync failed: {error}"
                    ));
                }
            }
        });
        sender
    });
    queue.send_if_modified(|job| {
        if matches!(action, Action::Resume) && REVISION.load(Ordering::Acquire) != 0 {
            return false;
        }
        *job = Some((REVISION.fetch_add(1, Ordering::AcqRel) + 1, dir, action));
        true
    });
}

// Resolve junctions, symlinks and parent components on the blocking worker.
// A fresh WSL profile can be created on the first successful projection.
fn ensure_separate_home(dir: &Path, default: &Path) -> Result<(), String> {
    let canonical = match fs::canonicalize(dir) {
        Ok(path) => path,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.to_string()),
    };
    let local = fs::canonicalize(default).map_err(|error| error.to_string())?;
    if canonical == local {
        return Err("WSL and the Windows default profile resolve to the same directory".into());
    }
    Ok(())
}

fn matches_oauth(auth: Value, owner: &CodexAccount) -> bool {
    serde_json::from_value(auth)
        .ok()
        .and_then(codex_account::codex_auth_file_oauth_identity)
        .is_some_and(|identity| {
            identity.email.eq_ignore_ascii_case(&owner.email)
                && codex_account::compare_official_oauth_identity(&identity, owner)
                    == codex_account::CodexOfficialOAuthIdentityMatch::Matched
        })
}

fn default_attached(profile: &Path, account: &CodexAccount, owner: Option<&CodexAccount>) -> bool {
    let (Some(key), Some(base)) = (
        account.openai_api_key.as_deref(),
        account.api_base_url.as_deref(),
    ) else {
        return false;
    };
    if account.bound_oauth_account_id.as_deref() != owner.map(|o| o.id.as_str()) {
        return false;
    }
    // The desktop writer projects a key-only profile when an older bound
    // login has no ID token. Use the actual identity selected for the write.
    let login = owner.filter(|o| !o.tokens.id_token.trim().is_empty());
    let expected = login.map_or(CODEX_LOCAL_ACCESS_RUNTIME_ACCOUNT_ID, |o| o.id.as_str());
    if codex_account::managed_runtime_credential_owner(
        profile,
        CODEX_LOCAL_ACCESS_RUNTIME_ACCOUNT_ID,
    )
    .as_deref()
        != Some(expected)
    {
        return false;
    }
    let Ok(doc) =
        crate::modules::codex_config_format::load_codex_config_doc(&profile_config_path(profile))
    else {
        return false;
    };
    let Some(provider) = doc
        .get("model_providers")
        .and_then(|p| p.get(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID))
    else {
        return false;
    };
    if doc.get("model_provider").and_then(|v| v.as_str())
        != Some(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID)
        || provider
            .get("experimental_bearer_token")
            .and_then(|v| v.as_str())
            != Some(key)
        || !profile_base_url_matches(provider.get("base_url").and_then(|v| v.as_str()), base)
        || provider.get("wire_api").and_then(|v| v.as_str()) != Some("responses")
        || provider
            .get("requires_openai_auth")
            .and_then(|v| v.as_bool())
            != Some(login.is_some())
    {
        return false;
    }
    let Ok(Some(auth)) = codex_account::read_configured_codex_auth_value(profile) else {
        return false;
    };
    match login {
        Some(owner) => matches_oauth(auth, owner),
        None => is_exact_codex_local_access_auth_text(&auth.to_string(), key),
    }
}

const NAMES: [&str; 3] = [
    CODEX_PROFILE_AUTH_FILE,
    CODEX_PROFILE_CONFIG_FILE,
    CODEX_LOCAL_ACCESS_AUTH_PROJECTION_FILE,
];
type Files = [Option<String>; 3];

#[derive(Serialize, Deserialize)]
struct Backup {
    #[serde(default)]
    credential_owner: Option<String>,
    before: Files,
    hashes: [String; 3],
    connection: String,
}

fn read(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(raw) => Ok(Some(raw)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

fn read_profile(dir: &Path) -> Result<Files, String> {
    Ok([
        read(&dir.join(NAMES[0]))?,
        read(&dir.join(NAMES[1]))?,
        read(&dir.join(NAMES[2]))?,
    ])
}

fn digest(text: &Option<String>) -> String {
    text.as_deref()
        .map(|text| format!("{:x}", Sha256::digest(text.as_bytes())))
        .unwrap_or_default()
}

fn connection(config: &Option<String>) -> Option<String> {
    let mut doc =
        crate::modules::codex_config_format::read_codex_config_doc_from_str(config.as_deref()?)
            .ok()?;
    // WSL receives no desktop model catalog. Its local choice is not a
    // credential and cannot invalidate the ownership of a managed connection.
    doc.remove("model_catalog_json");
    takeover_connection_hash(&doc)
}

fn backup_path(root: &Path, dir: &Path) -> PathBuf {
    root.join("codex-wsl-service-backups").join(format!(
        "{:x}.json",
        Sha256::digest(normalize_profile_dir_key(dir).as_bytes())
    ))
}

// Only project the provider fields and headers written by the API account
// bundle. Project paths, custom headers, timeouts and catalogs belong to WSL.
fn merge_connection(
    active: Option<&str>,
    source: Option<&str>,
    restoring: bool,
) -> Result<Option<String>, String> {
    use crate::modules::codex_config_format::{
        codex_config_doc_to_string, read_codex_config_doc_from_str,
    };
    let mut doc = read_codex_config_doc_from_str(active.unwrap_or_default())?;
    let desired = read_codex_config_doc_from_str(source.unwrap_or_default())?;
    let provider_id = CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID;
    let projected = if restoring { &doc } else { &desired };
    let oauth = projected
        .get("model_providers")
        .and_then(|providers| providers.get(provider_id))
        .and_then(|provider| provider.get("requires_openai_auth"))
        .and_then(|v| v.as_bool());
    if let Some(oauth) = oauth {
        let method = if oauth { "chatgpt" } else { "api" };
        if !restoring {
            crate::modules::codex_client_policy::align_login_method(&mut doc, method);
        } else if doc.get("forced_login_method").and_then(|v| v.as_str()) == Some(method) {
            // The projection only changes an existing constraint. A user-added
            // or independently changed restriction is not ours to remove.
            if let Some(previous) = desired.get("forced_login_method") {
                doc["forced_login_method"] = previous.clone();
            }
        }
    }
    for key in [
        "model_provider",
        "cli_auth_credentials_store",
        "openai_base_url",
    ] {
        if restoring
            && ((key == "cli_auth_credentials_store"
                && doc.get(key).and_then(|v| v.as_str()) != Some("file"))
                || (key == "openai_base_url" && doc.get(key).is_some()))
        {
            continue;
        }
        if let Some(item) = desired.get(key) {
            doc[key] = item.clone();
        } else {
            doc.remove(key);
        }
    }
    let id = CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID;
    let source = desired
        .get("model_providers")
        .and_then(|table| table.get(id))
        .and_then(|p| p.as_table());
    if !restoring && source.is_none() {
        return Err("WSL profile is missing the API provider".into());
    }
    let providers = doc
        .entry("model_providers")
        .or_insert_with(toml_edit::table)
        .as_table_mut()
        .ok_or("Invalid WSL model_providers")?;
    let provider = providers
        .entry(id)
        .or_insert_with(toml_edit::table)
        .as_table_mut()
        .ok_or("Invalid WSL API provider")?;
    for field in [
        "name",
        "base_url",
        "experimental_bearer_token",
        "wire_api",
        "requires_openai_auth",
        "supports_websockets",
        "supports_standalone_web_search",
    ] {
        if let Some(value) = source.and_then(|p| p.get(field)) {
            provider[field] = value.clone();
        } else {
            provider.remove(field);
        }
    }
    let managed_headers = [
        CODEX_IMAGEGEN_ACTOR_HEADER,
        CODEX_LOCAL_ACCESS_DISABLE_HOSTED_IMAGE_GENERATION_HEADER,
        codex_account::CODEX_CLIENT_INSTANCE_ID_HEADER,
    ];
    if let Some(headers) = provider.get_mut("http_headers") {
        let headers = headers
            .as_table_like_mut()
            .ok_or("Invalid WSL API headers")?;
        let managed: Vec<_> = headers
            .iter()
            .filter(|(name, _)| managed_headers.iter().any(|h| name.eq_ignore_ascii_case(h)))
            .map(|(name, _)| name.to_owned())
            .collect();
        for name in managed {
            headers.remove(&name);
        }
        if headers.is_empty() {
            provider.remove("http_headers");
        }
    }
    for name in managed_headers {
        if !restoring && name == codex_account::CODEX_CLIENT_INSTANCE_ID_HEADER {
            set_provider_header_value(
                provider,
                name,
                toml_edit::Value::from(crate::modules::codex_instance::CODEX_DEFAULT_INSTANCE_ID),
            );
        } else if let Some(value) = source.and_then(|p| provider_header_value(p, name)) {
            set_provider_header_value(provider, name, value);
        }
    }
    if source.is_none() && provider.is_empty() {
        providers.remove(id);
        if providers.is_empty() {
            doc.remove("model_providers");
        }
    }
    let text = codex_config_doc_to_string(&mut doc);
    Ok((!text.trim().is_empty()).then_some(text))
}

fn original_config(active: &Option<String>, backup: &Backup) -> Result<Option<String>, String> {
    let saved = &backup.before[1];
    if digest(active) == backup.hashes[1] {
        return Ok(saved.clone());
    }
    merge_connection(active.as_deref(), saved.as_deref(), true)
}

fn commit(
    changes: &[(PathBuf, Option<String>, Option<String>)],
    current: impl Fn() -> bool,
) -> Result<(), String> {
    for (index, (path, before, after)) in changes.iter().enumerate() {
        let result = if current() {
            replace_private_string_if_matches(path, before.as_deref(), after.as_deref())
        } else {
            Ok(false)
        };
        if matches!(result, Ok(true)) {
            continue;
        }
        // Stop on a concurrent edit. Roll back only files still containing
        // our exact writes; leave the recovery record if rollback failed.
        for (path, prior, written) in changes[..index].iter().rev() {
            if !replace_private_string_if_matches(path, written.as_deref(), prior.as_deref())? {
                return Err("WSL profile changed during rollback".into());
            }
        }
        return Err(result
            .err()
            .unwrap_or_else(|| "WSL profile changed during sync".into()));
    }
    Ok(())
}

// The CLI may have rotated an OAuth login. Commit a verified rotation to
// its original owner immediately before replacing that file. A runtime key
// must never adopt a newly signed-in OAuth account.
fn preserve_rotated_login(dir: &Path, auth: Option<&str>) -> Result<bool, String> {
    let Some(text) = auth else { return Ok(false) };
    let runtime = CODEX_LOCAL_ACCESS_RUNTIME_ACCOUNT_ID;
    let Some(id) =
        codex_account::managed_runtime_credential_owner(dir, runtime).filter(|id| id != runtime)
    else {
        return Ok(false);
    };
    let Some(owner) = codex_account::load_account(&id).filter(|o| !o.is_api_key_auth()) else {
        return Ok(false);
    };
    if !serde_json::from_str(text)
        .ok()
        .is_some_and(|value| matches_oauth(value, &owner))
    {
        return Ok(false);
    }
    codex_account::preserve_owned_oauth_auth_for_runtime(dir, runtime, text)
}

fn marker_matches(dir: &Path, files: &Files, record: &Backup) -> bool {
    if digest(&files[2]) == record.hashes[2] {
        return true;
    }
    // The official refresh updates generation and timestamps. Permit that
    // only for the same runtime and credential owner. The actual login is
    // independently checked below before we overwrite any credential.
    let Some(owner) = &record.credential_owner else {
        return false;
    };
    codex_account::managed_runtime_credential_owner(dir, CODEX_LOCAL_ACCESS_RUNTIME_ACCOUNT_ID)
        .as_ref()
        == Some(owner)
}

fn apply(
    dir: &Path,
    root: &Path,
    account: &CodexAccount,
    current: impl Fn() -> bool,
) -> Result<(), String> {
    if !current() {
        return Ok(());
    }
    let backup = backup_path(root, dir);
    let _lock = transaction::acquire(&backup)?;
    transaction::recover(root, dir, &backup, &current)?;
    let raw = read(&backup)?;
    let vault = LocalVaultCipher::open(root, raw.is_none())?;
    let before = read_profile(dir)?;
    let mut original = before.clone();
    if let Some(existing) = raw.as_deref() {
        let record: Backup = vault.unseal(BACKUP_KIND, existing)?;
        // A normal default-account switch has already replaced the service.
        // Capture that profile as the new baseline on a later activation.
        let attached = connection(&before[1]).as_ref() == Some(&record.connection);
        let switched = !attached
            && codex_account::read_managed_projection_account_id_from_dir(dir)
                .is_some_and(|id| id != CODEX_LOCAL_ACCESS_RUNTIME_ACCOUNT_ID);
        if !switched {
            if !attached
                || !marker_matches(dir, &before, &record)
                || !current()
                || (digest(&before[0]) != record.hashes[0]
                    && !preserve_rotated_login(dir, before[0].as_deref())?)
            {
                return Err("WSL service credentials were edited independently".into());
            }
            let config = original_config(&before[1], &record)?;
            original = record.before;
            original[1] = config;
        }
    }

    // Build only a template: the shared remote writer replaces the entire
    // provider table, whereas this local WSL profile can have user overrides.
    let bundle = codex_account::build_projection_bundle_for_remote(account, None, None, false)?;
    let mut next: Files = Default::default();
    for file in bundle.files {
        if let Some(index) = NAMES.iter().position(|&name| name == file.relative_path) {
            next[index] = Some(file.content);
        }
    }
    if next.iter().any(Option::is_none) {
        return Err("Incomplete WSL profile".into());
    }
    next[1] = merge_connection(before[1].as_deref(), next[1].as_deref(), false)?;
    let record = Backup {
        credential_owner: next[2]
            .as_deref()
            .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
            .and_then(|marker| {
                marker
                    .get("credential_account_id")?
                    .as_str()
                    .map(str::to_owned)
            }),
        before: original,
        hashes: std::array::from_fn(|i| digest(&next[i])),
        connection: connection(&next[1]).ok_or("Invalid WSL API service connection")?,
    };
    let saved = vault.seal(BACKUP_KIND, &record)?;
    let mut changes = vec![(backup.clone(), raw, Some(saved))];
    for ((name, prior), value) in NAMES.into_iter().zip(before).zip(next) {
        changes.push((dir.join(name), prior, value));
    }
    transaction::write(root, dir, &backup, &changes, current)
}

fn restore_owned(dir: &Path, root: &Path, current: impl Fn() -> bool) -> Result<(), String> {
    let backup = backup_path(root, dir);
    if !transaction::pending_path(&backup)
        .try_exists()
        .map_err(|e| e.to_string())?
        && !backup.try_exists().map_err(|e| e.to_string())?
    {
        return Ok(());
    }
    let _lock = transaction::acquire(&backup)?;
    transaction::recover(root, dir, &backup, &current)?;
    let Some(raw) = read(&backup)? else {
        return Ok(());
    };
    let record: Backup = LocalVaultCipher::open(root, false)?.unseal(BACKUP_KIND, &raw)?;
    let before = read_profile(dir)?;
    let mut changes = Vec::new();
    if connection(&before[1]).as_ref() != Some(&record.connection)
        || !marker_matches(dir, &before, &record)
    {
        return Err("WSL service ownership changed; recovery backup retained".into());
    }
    let restored_config = original_config(&before[1], &record)?;
    let [auth, _, marker] = record.before;
    if !current() {
        return Err("WSL service restoration superseded".into());
    }
    if digest(&before[0]) == record.hashes[0] || preserve_rotated_login(dir, before[0].as_deref())?
    {
        let restored = auth
            .as_deref()
            .map(|text| {
                codex_account::resolve_oauth_auth_backup_for_restore(text, before[0].as_deref())
            })
            .transpose()?;
        changes.push((dir.join(NAMES[0]), before[0].clone(), restored));
        changes.push((dir.join(NAMES[2]), before[2].clone(), marker));
    } else {
        changes.push((dir.join(NAMES[2]), before[2].clone(), None));
    }
    changes.push((dir.join(NAMES[1]), before[1].clone(), restored_config));
    changes.push((backup.clone(), Some(raw), None));
    transaction::write(root, dir, &backup, &changes, current)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service(port: u16, key: &str) -> CodexAccount {
        build_runtime_account(
            format!("http://127.0.0.1:{port}/v1"),
            key.into(),
            None,
            true,
        )
    }

    #[test]
    fn wsl_service_uses_existing_opt_in_and_only_the_default_profile() {
        let default = Path::new("default");
        let dir = codex_account::codex_wsl_target(true, "  ubuntu  ");
        assert_eq!(
            target(default, default, dir.clone()),
            Some(PathBuf::from("ubuntu"))
        );
        assert_eq!(target(Path::new("instance-b"), default, dir), None);
        assert_eq!(target(default, default, Some(default.to_owned())), None);
        assert_eq!(codex_account::codex_wsl_target(true, " "), None);
        assert_eq!(codex_account::codex_wsl_target(false, "ubuntu"), None);
    }

    #[test]
    fn wsl_service_projects_fresh_credential_and_rotated_endpoint_then_restores_original() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("wsl");
        let backup = backup_path(root.path(), &dir);
        fs::create_dir(&dir).unwrap();
        fs::write(
            dir.join(NAMES[0]),
            r#"{"auth_mode":"apikey","OPENAI_API_KEY":"old"}"#,
        )
        .unwrap();
        fs::write(dir.join(NAMES[1]), "cli_auth_credentials_store = \"keyring\"\n[projects.\"/home/test\"]\ntrust_level = \"trusted\"\n").unwrap();
        fs::write(dir.join(NAMES[2]), r#"{"account_id":"previous"}"#).unwrap();
        let original = read_profile(&dir).unwrap();
        for (port, key) in [(4123, "agt_codex_first"), (4124, "agt_codex_second")] {
            let account = service(port, key);
            apply(&dir, root.path(), &account, || true).unwrap();
            let backup_text = fs::read_to_string(&backup).unwrap();
            assert!(!backup_text.contains("OPENAI_API_KEY"));
            assert!(!backup_text.contains("trust_level"));
            let current = read_profile(&dir).unwrap();
            assert!(is_exact_codex_local_access_auth_text(
                current[0].as_deref().unwrap(),
                key
            ));
            assert!(default_attached(&dir, &account, None));
            let config = current[1].as_deref().unwrap().parse::<Document>().unwrap();
            assert_eq!(config["cli_auth_credentials_store"].as_str(), Some("file"));
            assert_eq!(
                config["projects"]["/home/test"]["trust_level"].as_str(),
                Some("trusted")
            );
            let provider = &config["model_providers"][CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID];
            assert_eq!(provider["wire_api"].as_str(), Some("responses"));
            assert_eq!(provider["supports_websockets"].as_bool(), Some(true));
            assert_eq!(
                codex_account::read_managed_projection_account_id_from_dir(&dir).as_deref(),
                Some(CODEX_LOCAL_ACCESS_RUNTIME_ACCOUNT_ID)
            );
        }
        restore_owned(&dir, root.path(), || true).unwrap();
        assert_eq!(read_profile(&dir).unwrap(), original);
        assert!(!backup.exists());
    }

    #[test]
    fn wsl_service_preserves_independent_login_and_user_settings() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("wsl");
        let account = service(4123, "agt_codex_test");
        apply(&dir, root.path(), &account, || true).unwrap();
        let changed = r#"{"auth_mode":"apikey","OPENAI_API_KEY":"new-user-key"}"#;
        fs::write(dir.join(NAMES[0]), changed).unwrap();
        let config = fs::read_to_string(dir.join(NAMES[1])).unwrap();
        fs::write(dir.join(NAMES[1]), format!("user_setting = 5\n{config}")).unwrap();
        assert!(apply(&dir, root.path(), &account, || true).is_err());
        restore_owned(&dir, root.path(), || true).unwrap();
        assert_eq!(fs::read_to_string(dir.join(NAMES[0])).unwrap(), changed);
        let restored = fs::read_to_string(dir.join(NAMES[1])).unwrap();
        assert!(restored.contains("user_setting = 5"));
        assert!(!restored.contains("agt_codex_test"));
    }

    #[test]
    fn wsl_service_restore_does_not_touch_a_previous_target_or_unreadable_backup() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("ubuntu");
        let other = root.path().join("debian");
        let account = service(4123, "agt_codex_test");
        apply(&dir, root.path(), &account, || true).unwrap();
        let active = read_profile(&dir).unwrap();
        let backup = backup_path(root.path(), &dir);
        restore_owned(&other, root.path(), || true).unwrap();
        assert!(!other.exists());
        assert!(backup.exists());
        assert_eq!(read_profile(&dir).unwrap(), active);
        fs::write(&backup, "corrupt").unwrap();
        assert!(restore_owned(&dir, root.path(), || true).is_err());
        assert!(apply(&dir, root.path(), &account, || true).is_err());
        assert_eq!(read_profile(&dir).unwrap(), active);
        assert_eq!(fs::read_to_string(backup).unwrap(), "corrupt");
    }

    #[test]
    fn wsl_service_relaunch_keeps_new_project_settings_and_restores_the_credential_store() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("ubuntu");
        fs::create_dir(&dir).unwrap();
        let config = dir.join(NAMES[1]);
        fs::write(&config, "cli_auth_credentials_store = \"keyring\"\n").unwrap();
        let account = service(4123, "agt_codex_test");
        apply(&dir, root.path(), &account, || true).unwrap();
        let active = fs::read_to_string(&config).unwrap();
        fs::write(&config, format!("user_setting = 7\n{active}")).unwrap();
        apply(&dir, root.path(), &account, || true).unwrap();
        restore_owned(&dir, root.path(), || true).unwrap();
        let doc = fs::read_to_string(config)
            .unwrap()
            .parse::<Document>()
            .unwrap();
        assert_eq!(doc["user_setting"].as_integer(), Some(7));
        assert_eq!(doc["cli_auth_credentials_store"].as_str(), Some("keyring"));
        assert!(!dir.join(NAMES[0]).exists());
        assert!(!dir.join(NAMES[2]).exists());
    }

    #[test]
    fn wsl_service_rejects_default_aliases_on_the_worker() {
        let root = tempfile::tempdir().unwrap();
        let default = root.path().join("default");
        fs::create_dir_all(default.join("sub")).unwrap();
        assert!(ensure_separate_home(&default.join("sub").join(".."), &default).is_err());
        assert!(ensure_separate_home(&root.path().join("fresh"), &default).is_ok());
        #[cfg(unix)]
        {
            let alias = root.path().join("link");
            std::os::unix::fs::symlink(&default, &alias).unwrap();
            assert!(ensure_separate_home(&alias, &default).is_err());
        }
    }

    #[test]
    fn wsl_service_matches_projected_owner_and_actual_login_across_rotation() {
        use base64::Engine as _;
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("profile");
        let mut account = service(4123, "agt_codex_test");
        apply(&dir, root.path(), &account, || true).unwrap();
        assert!(default_attached(&dir, &account, None));
        fs::write(
            dir.join(NAMES[0]),
            r#"{"auth_mode":"apikey","OPENAI_API_KEY":"other"}"#,
        )
        .unwrap();
        assert!(!default_attached(&dir, &account, None));

        let mut owner = CodexAccount::new(
            "a".into(),
            "a@example.invalid".into(),
            crate::models::codex::CodexTokens {
                id_token: "fixture".into(),
                access_token: "old".into(),
                refresh_token: None,
            },
        );
        owner.account_id = Some("team-a".into());
        account.bound_oauth_account_id = Some(owner.id.clone());
        let mut config = fs::read_to_string(dir.join(NAMES[1]))
            .unwrap()
            .parse::<Document>()
            .unwrap();
        config["model_providers"][CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID]["requires_openai_auth"] =
            value(true);
        fs::write(dir.join(NAMES[1]), config.to_string()).unwrap();
        let mut marker: Value =
            serde_json::from_str(&fs::read_to_string(dir.join(NAMES[2])).unwrap()).unwrap();
        marker["credential_account_id"] = json!("a");
        fs::write(dir.join(NAMES[2]), marker.to_string()).unwrap();
        let body =
            general_purpose::URL_SAFE_NO_PAD.encode(json!({"email":owner.email}).to_string());
        let mut rotated = json!({"auth_mode":"chatgpt","tokens":{
            "id_token":format!("fixture.{body}.fixture"),"access_token":"new",
            "refresh_token":"new-refresh","account_id":"team-a"
        }});
        fs::write(dir.join(NAMES[0]), rotated.to_string()).unwrap();
        assert!(default_attached(&dir, &account, Some(&owner)));
        assert!(matches_oauth(rotated.clone(), &owner));
        marker["credential_account_id"] = json!("b");
        fs::write(dir.join(NAMES[2]), marker.to_string()).unwrap();
        assert!(!default_attached(&dir, &account, Some(&owner)));
        marker["credential_account_id"] = json!("a");
        fs::write(dir.join(NAMES[2]), marker.to_string()).unwrap();
        rotated["tokens"]["account_id"] = json!("team-b");
        fs::write(dir.join(NAMES[0]), rotated.to_string()).unwrap();
        assert!(!default_attached(&dir, &account, Some(&owner)));
        assert!(!matches_oauth(rotated, &owner));
    }

    #[test]
    fn wsl_service_aligns_only_existing_login_method_and_preserves_new_edits() {
        for (initial, edit, restored) in [
            (None, None, None),
            (Some("chatgpt"), None, Some("chatgpt")),
            (Some("api"), None, Some("api")),
            (Some("api"), Some("chatgpt"), Some("chatgpt")),
        ] {
            let root = tempfile::tempdir().unwrap();
            let dir = root.path().join("wsl");
            fs::create_dir(&dir).unwrap();
            let path = dir.join(NAMES[1]);
            let raw = initial
                .map(|v| format!("forced_login_method = '{v}'\n"))
                .unwrap_or_default();
            fs::write(&path, format!("{raw}model = 'before'\n")).unwrap();
            apply(&dir, root.path(), &service(4123, "agt_codex_test"), || true).unwrap();
            let mut doc = fs::read_to_string(&path)
                .unwrap()
                .parse::<Document>()
                .unwrap();
            assert_eq!(
                doc.get("forced_login_method").and_then(|v| v.as_str()),
                initial.map(|_| "api")
            );
            doc["model"] = value("newer");
            if let Some(method) = edit {
                doc["forced_login_method"] = value(method);
            }
            fs::write(&path, doc.to_string()).unwrap();
            restore_owned(&dir, root.path(), || true).unwrap();
            let doc = fs::read_to_string(&path)
                .unwrap()
                .parse::<Document>()
                .unwrap();
            assert_eq!(doc["model"].as_str(), Some("newer"));
            assert_eq!(
                doc.get("forced_login_method").and_then(|v| v.as_str()),
                restored
            );
        }
    }

    #[test]
    fn wsl_service_same_owner_refresh_allows_reapply_and_restore() {
        use base64::Engine as _;
        let Some(root) = crate::modules::account_storage_tests::isolated_data(concat!(
            module_path!(),
            "::wsl_service_same_owner_refresh_allows_reapply_and_restore"
        )) else {
            return;
        };
        let dir = root.join("wsl");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join(NAMES[1]), "forced_login_method = 'api'\n").unwrap();
        let original = read_profile(&dir).unwrap();
        let email = "owner@example.invalid";
        let body = general_purpose::URL_SAFE_NO_PAD.encode(json!({"email":email}).to_string());
        let mut owner = CodexAccount::new(
            "owner".into(),
            email.into(),
            crate::models::codex::CodexTokens {
                id_token: format!("fixture.{body}.fixture"),
                access_token: "old".into(),
                refresh_token: Some("original".into()),
            },
        );
        owner.account_id = Some("team-a".into());
        codex_account::save_account(&owner).unwrap();
        codex_account::list_accounts_checked().unwrap();
        let mut account = service(4123, "agt_codex_test");
        account.bound_oauth_account_id = Some(owner.id.clone());
        let rotate = |generation: u64| {
            let mut marker: Value =
                serde_json::from_str(&fs::read_to_string(dir.join(NAMES[2])).unwrap()).unwrap();
            assert_eq!(marker["credential_account_id"], "owner");
            marker["credential_token_generation"] = json!(generation);
            marker["written_at"] = json!(generation + 10);
            let mut auth: Value =
                serde_json::from_str(&fs::read_to_string(dir.join(NAMES[0])).unwrap()).unwrap();
            auth["tokens"]["access_token"] = json!(format!("new-{generation}"));
            auth["tokens"]["refresh_token"] = json!(format!("refreshed-{generation}"));
            fs::write(dir.join(NAMES[0]), auth.to_string()).unwrap();
            fs::write(dir.join(NAMES[2]), marker.to_string()).unwrap();
        };
        apply(&dir, &root, &account, || true).unwrap();
        rotate(2);
        apply(&dir, &root, &account, || true).unwrap();
        let config = fs::read_to_string(dir.join(NAMES[1]))
            .unwrap()
            .parse::<Document>()
            .unwrap();
        assert_eq!(config["forced_login_method"].as_str(), Some("chatgpt"));
        rotate(3);
        restore_owned(&dir, &root, || true).unwrap();
        assert_eq!(read_profile(&dir).unwrap(), original);
    }

    #[test]
    fn wsl_service_retains_backup_when_owner_or_endpoint_changed() {
        for edit_marker in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let dir = root.path().join("wsl");
            let account = service(4123, "agt_codex_test");
            apply(&dir, root.path(), &account, || true).unwrap();
            let path = backup_path(root.path(), &dir);
            let backup = fs::read(&path).unwrap();
            if edit_marker {
                let marker_path = dir.join(NAMES[2]);
                let mut other: Value =
                    serde_json::from_str(&fs::read_to_string(&marker_path).unwrap()).unwrap();
                other["account_id"] = json!("someone-else");
                fs::write(marker_path, other.to_string()).unwrap();
            } else {
                let active = fs::read_to_string(dir.join(NAMES[1])).unwrap();
                fs::write(dir.join(NAMES[1]), active.replace(":4123/", ":7777/")).unwrap();
            }
            let edited = read_profile(&dir).unwrap();
            assert!(apply(&dir, root.path(), &account, || true).is_err());
            assert!(restore_owned(&dir, root.path(), || true).is_err());
            assert_eq!(fs::read(&path).unwrap(), backup);
            assert_eq!(read_profile(&dir).unwrap(), edited);
        }
    }

    #[test]
    fn wsl_service_preserves_local_catalog_headers_and_timeouts_on_reapply_and_restore() {
        for relaunch in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let dir = root.path().join("wsl");
            let account = service(4123, "agt_codex_test");
            apply(&dir, root.path(), &account, || true).unwrap();
            let path = dir.join(NAMES[1]);
            let mut doc = fs::read_to_string(&path)
                .unwrap()
                .parse::<Document>()
                .unwrap();
            doc["model_catalog_json"] = value("/home/test/catalog.json");
            let provider = &mut doc["model_providers"][CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID];
            provider["stream_idle_timeout_ms"] = value(12345);
            set_provider_header_value(provider.as_table_mut().unwrap(), "X-Local", "keep".into());
            fs::write(&path, doc.to_string()).unwrap();
            let assert_custom = || {
                let doc = fs::read_to_string(&path)
                    .unwrap()
                    .parse::<Document>()
                    .unwrap();
                assert_eq!(
                    doc["model_catalog_json"].as_str(),
                    Some("/home/test/catalog.json")
                );
                let provider = &doc["model_providers"][CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID];
                assert_eq!(provider["stream_idle_timeout_ms"].as_integer(), Some(12345));
                assert_eq!(provider["http_headers"]["X-Local"].as_str(), Some("keep"));
            };
            if relaunch {
                apply(&dir, root.path(), &account, || true).unwrap();
                assert_custom();
            }
            restore_owned(&dir, root.path(), || true).unwrap();
            assert_custom();
            assert!(!fs::read_to_string(path).unwrap().contains("agt_codex_test"));
            assert!(!dir.join(NAMES[0]).exists());
            assert!(!backup_path(root.path(), &dir).exists());
        }
    }

    #[test]
    fn wsl_service_stale_work_and_partial_failure_preserve_newer_files() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        let backup = backup_path(dir, dir);
        let account = service(4123, "agt_codex_test");
        apply(dir, root.path(), &account, || false).unwrap();
        assert_eq!(read_profile(dir).unwrap(), [None, None, None]);
        assert!(!backup.exists());
        let auth = dir.join(NAMES[0]);
        let config = dir.join(NAMES[1]);
        fs::write(&config, "newer").unwrap();
        let writes = [
            (auth.clone(), None, Some("temporary".into())),
            (config.clone(), Some("old".into()), Some("temporary".into())),
        ];
        assert!(commit(&writes, || true).is_err());
        assert!(!auth.exists());
        assert_eq!(fs::read_to_string(config).unwrap(), "newer");
    }
}
