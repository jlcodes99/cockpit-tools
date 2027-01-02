//! Account metadata for official CodeBuddy Code personal logins. The CLI owns
//! its credentials, refresh and session files in a separate home per account.
use super::{
    installation, parse_config, prepare_installation, registry, Config, Installation, Profile,
    PREFIX,
};
use crate::models::codex_local_access::WorkbuddyCliCredits;
use crate::modules::{account, atomic_write, t3code_provider_bindings, workbuddy_account};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tokio::sync::watch;

#[path = "codebuddy_cli_authorize.rs"]
mod authorize;
#[cfg(test)]
#[path = "codebuddy_cli_accounts_tests.rs"]
mod tests;
pub(super) const INDEX: &str = "codebuddy-cli-accounts.json";
const STORAGE: &str = "CODEBUDDY_CLI_STORAGE";
const MISMATCH: &str = "CODEBUDDY_CLI_MISMATCH";
const MISSING: &str = "CODEBUDDY_CLI_MISSING";
const BUSY: &str = "CODEBUDDY_CLI_BUSY";
const CANCELLED: &str = "CODEBUDDY_CLI_CANCELLED";

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct PersonalLogin {
    pub(super) subject: String,
    pub(super) name: String,
    pub(super) plan_type: Option<String>,
    signed_in_at: i64,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Details {
    tags: Vec<String>,
    notes: String,
    pub(super) recycled: Option<Recycled>,
}

impl Details {
    pub(super) fn is_empty(&self) -> bool {
        self.tags.is_empty() && self.notes.is_empty() && self.recycled.is_none()
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Recycled {
    id: uuid::Uuid,
    deleted_at: i64,
}

#[derive(Serialize)]
pub(crate) struct RecycledAccount {
    id: uuid::Uuid,
    account_id: String,
    email: String,
    plan_type: Option<String>,
    deleted_at: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Account {
    pub id: String,
    pub name: String,
    pub plan_type: Option<String>,
    pub signed_in_at: Option<i64>,
    pub needs_login: bool,
    pub tags: Vec<String>,
    pub notes: String,
    pub credits: WorkbuddyCliCredits,
}

impl Account {
    pub(crate) fn balance(&self) -> Option<f64> {
        if self.needs_login {
            return None;
        }
        super::credits::current_cli_balance(&self.credits)
    }
}

fn view(profile: &Profile) -> Option<Account> {
    let id = profile.member_id.strip_prefix(PREFIX)?.to_owned();
    let source = profile.summary()?;
    let credits = profile
        .credits
        .view(profile, chrono::Utc::now().timestamp_millis());
    let needs_login = credits.login_unavailable
        || matches!(
            credits.error,
            Some("auth_required" | "identity_mismatch" | "identity_unverified")
        )
        || !profile.profile_home.join(".codebuddy").is_dir()
        || !auth_path(&profile.profile_home).is_file();
    Some(Account {
        id,
        name: source.email,
        plan_type: credits.plan_type.clone().or(source.plan_type),
        signed_in_at: profile.personal.as_ref().map(|a| a.signed_in_at),
        needs_login,
        tags: profile.details.tags.clone(),
        notes: profile.details.notes.clone(),
        credits,
    })
}

pub(crate) fn list() -> Result<Vec<Account>, String> {
    let Some(setup) = installation() else {
        return Ok(Vec::new());
    };
    let cli = setup.map_err(|e| e.error().code.to_string())?;
    Ok(cli.config.profiles.iter().filter(|p| p.active()).filter_map(view).collect())
}

pub(crate) fn get(id: &str) -> Option<Account> {
    let cli = installation()?.ok()?;
    view(cli.profile(&format!("{PREFIX}{id}"))?)
}

pub(crate) fn personal(id: &str) -> Option<workbuddy_account::CliPersonalSummary> {
    let cli = installation()?.ok()?;
    let profile = cli.profile(&format!("{PREFIX}{id}"))?;
    let mut source = profile.summary()?;
    let credits = profile.credits.view(profile, chrono::Utc::now().timestamp_millis());
    source.plan_type = credits.plan_type.or(source.plan_type);
    Some(source)
}

fn auth_path(home: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    let root = home.join("Library/Application Support");
    #[cfg(target_os = "windows")]
    let root = home.join("AppData/Local");
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let root = home.join(".local/share");
    root.join("CodeBuddyExtension/Data/Public/auth")
        .join(crate::modules::codebuddy_cli_auth::CLI_AUTH_FILE_NAME)
}

/// Interactive CodeBuddy runs the same official package and login home as T3 and
/// Codex. The terminal request never carries a token, a node path or a CLI home.
fn personal_home(cli: &Installation, id: &str) -> Result<PathBuf, String> {
    let profile = cli.profile(&format!("{PREFIX}{id}")).ok_or("accountMissing")?;
    if profile.personal.is_none() {
        return Err("cliLoginRequired".into());
    }
    cli.check_home(profile).map_err(|_| "cliLoginRequired")?;
    Ok(profile.profile_home.clone())
}

pub(crate) fn home(id: &str) -> Result<PathBuf, String> {
    let cli = installation().and_then(Result::ok).ok_or("accountMissing")?;
    personal_home(&cli, id)
}

pub(crate) fn saved_home(root: &Path, id: &str) -> Result<PathBuf, String> {
    let cli = super::read_installation(&root.join(INDEX)).map_err(|_| "accountUnreadable")?;
    personal_home(&cli, id)
}

pub(crate) fn terminal_command(root: &Path, id: &str) -> Result<std::process::Command, String> {
    let cli = super::read_installation(&root.join(INDEX)).map_err(|error| match error {
        super::Setup::MissingCli => "cliRuntimeMissing",
        super::Setup::MissingProfile => "cliLoginRequired",
        _ => "accountUnreadable",
    })?;
    let profile = cli.profile(&format!("{PREFIX}{id}")).ok_or("accountMissing")?;
    let personal = profile.personal.as_ref().ok_or("cliLoginRequired")?;
    cli.check_home(profile).map_err(|_| "cliLoginRequired")?;
    let home = &profile.profile_home;
    let path = auth_path(home);
    let resolved = home.canonicalize().map_err(|_| "cliLoginRequired")?;
    if dirs::home_dir().is_some_and(|dir| super::profile_key(&dir) == super::profile_key(home))
        || !path.canonicalize().is_ok_and(|p| p.starts_with(&resolved))
    {
        return Err("cliLoginRequired".into());
    }
    let saved = fs::read_to_string(&path).map_err(|_| "cliLoginRequired")?;
    authorize::verify_stored_user(&saved, &personal.subject).map_err(|_| "cliLoginRequired")?;

    let mut command = std::process::Command::new(&cli.config.node_path);
    // A login shell may have the editor's terminal-follow variables or an API
    // key. Only this child gets the private home. Leave the parent untouched.
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().to_ascii_uppercase().starts_with("CODEBUDDY_") {
            command.env_remove(key);
        }
    }
    command
        .arg(cli.config.package_dir.join("bin/codebuddy"))
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("CODEBUDDY_CONFIG_DIR", home.join(".codebuddy"))
        .env("APPDATA", home.join("AppData/Roaming"))
        .env("LOCALAPPDATA", home.join("AppData/Local"))
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("CODEBUDDY_INTERNET_ENVIRONMENT", "internal")
        .env("DISABLE_AUTOUPDATER", "1");
    #[cfg(windows)]
    command.env("CODEBUDDY_DISABLE_COMPILE_CACHE", "1");
    Ok(command)
}

fn private_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|_| STORAGE)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(|_| STORAGE)?;
    }
    Ok(())
}

// ACP authenticate logs out its current session first. Always run it in an
// empty directory and verify the returned subject before publishing anything.
struct Pending {
    root: PathBuf,
    staging: tempfile::TempDir,
    previous: Option<Arc<Installation>>,
    expected: Option<(String, String)>,
    index: Option<Vec<u8>>,
}

fn read_index(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(path) {
        Ok(data) => Ok(Some(data)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(STORAGE.into()),
    }
}

fn prepare(id: Option<String>) -> Result<Pending, String> {
    let root = account::get_data_dir()?;
    let previous = installation()
        .transpose()
        .map_err(|e| e.error().code.to_string())?;
    let expected = if let Some(id) = id {
        let key = format!("{PREFIX}{id}");
        let row = previous
            .as_ref()
            .and_then(|i| i.profile(&key))
            .and_then(Profile::summary)
            .ok_or(MISSING)?;
        Some((key, row.subject))
    } else {
        None
    };
    let profiles = root.join("codebuddy-cli/profiles");
    private_dir(&profiles)?;
    let staging = tempfile::Builder::new()
        .prefix("login-")
        .tempdir_in(&profiles)
        .map_err(|_| STORAGE)?;
    private_dir(staging.path())?;
    for dir in [".codebuddy", "empty", "tmp"] {
        private_dir(&staging.path().join(dir))?;
    }
    let index = read_index(&root.join(INDEX))?;
    Ok(Pending {
        root,
        staging,
        previous,
        expected,
        index,
    })
}

fn verified_profile(
    config: &Config,
    expected: Option<&(String, String)>,
    login: &PersonalLogin,
) -> Result<Option<usize>, String> {
    if expected.is_some_and(|(_, subject)| !subject.eq_ignore_ascii_case(&login.subject)) {
        return Err(MISMATCH.into());
    }
    let full = config.profiles.iter().filter(|p| p.active()).count() >= 32;
    for (index, profile) in config.profiles.iter().enumerate() {
        if profile
            .summary()
            .is_some_and(|a| a.subject.eq_ignore_ascii_case(&login.subject))
        {
            if expected.is_some_and(|(key, _)| key != &profile.member_id) {
                return Err(MISMATCH.into());
            }
            if !profile.active() && full {
                return Err("CODEBUDDY_CLI_LIMIT".into());
            }
            return Ok(Some(index));
        }
    }
    if expected.is_some() {
        return Err(MISMATCH.into());
    }
    if full {
        return Err("CODEBUDDY_CLI_LIMIT".into());
    }
    Ok(None)
}

fn write_login(
    p: Pending,
    runtime: authorize::Runtime,
    mut login: PersonalLogin,
) -> Result<(String, Installation), String> {
    let mut config = p
        .previous
        .as_ref()
        .map(|i| i.config.clone())
        .unwrap_or_else(|| Config {
            node_path: runtime.node,
            package_dir: runtime.package,
            profiles: vec![],
        });
    let existing = verified_profile(&config, p.expected.as_ref(), &login)?;
    let source = auth_path(p.staging.path());
    if !source.is_file()
        || source.is_symlink()
        || source.metadata().map_err(|_| STORAGE)?.len() > 1024 * 1024
    {
        return Err(STORAGE.into());
    }
    // Confirm the account written by the CLI is the one it reported over
    // ACP. No credential values are returned to the UI or added to the index.
    let raw = fs::read_to_string(&source).map_err(|_| STORAGE)?;
    authorize::verify_stored_user(&raw, &login.subject)?;
    let mut use_staging = existing.is_none();
    let pos = if let Some(i) = existing {
        let profile = &mut config.profiles[i];
        login.plan_type = profile.summary().and_then(|s| s.plan_type);
        profile.personal = Some(login);
        profile.details.recycled = None;
        if !profile.profile_home.try_exists().map_err(|_| STORAGE)? {
            profile.profile_home = p.staging.path().to_owned();
            use_staging = true;
        }
        i
    } else {
        // Preserve the existing provider ID only for an exact personal UID.
        // A shared nickname, email or organization membership is insufficient.
        let legacy = format!("workbuddy_{:x}", md5::compute(login.subject.as_bytes()));
        let store =
            crate::modules::antigravity_account_index_store::IndexStore::new(p.root.clone());
        let id = match workbuddy_account::cli_personal_summary_in(&store, &legacy)
            .filter(|old| old.subject.eq_ignore_ascii_case(&login.subject))
        {
            Some(old) => {
                login.plan_type = old.plan_type;
                legacy
            }
            None => format!(
                "codebuddy_cli_{:x}",
                Sha256::digest(login.subject.as_bytes())
            ),
        };
        config.profiles.push(Profile {
            profile_home: p.staging.path().to_owned(),
            member_id: format!("{PREFIX}{id}"),
            personal: Some(login),
            details: Default::default(),
            activity: Default::default(),
            credits: Default::default(),
        });
        config.profiles.len() - 1
    };
    let content = serde_json::to_string_pretty(&config).map_err(|_| STORAGE)?;
    parse_config(content.as_bytes()).map_err(|_| STORAGE)?;
    let cli = prepare_installation(config).map_err(|e| e.error().code.to_string())?;
    let profile = &cli.config.profiles[pos];
    let id = profile
        .member_id
        .strip_prefix(PREFIX)
        .ok_or(STORAGE)?
        .to_owned();
    let index = p.root.join(INDEX);
    if read_index(&index)? != p.index {
        return Err("CODEBUDDY_CLI_CHANGED".into());
    }
    if !use_staging {
        // Only replace the selected CLI's own login. Keep its history and
        // the existing directory so T3 sessions and Codex follow-ups resume.
        if !profile.profile_home.is_dir()
            || dirs::home_dir().is_some_and(|home| {
                super::profile_key(&home) == super::profile_key(&profile.profile_home)
            })
        {
            return Err(STORAGE.into());
        }
        private_dir(&profile.profile_home.join(".codebuddy"))?;
        let target = auth_path(&profile.profile_home);
        let folder = target.parent().ok_or(STORAGE)?;
        fs::create_dir_all(folder).map_err(|_| STORAGE)?;
        if !folder
            .canonicalize()
            .map_err(|_| STORAGE)?
            .starts_with(profile.profile_home.canonicalize().map_err(|_| STORAGE)?)
        {
            return Err(STORAGE.into());
        }
        private_dir(folder)?;
        atomic_write::write_secret_string_atomic(&target, &raw).map_err(|_| STORAGE)?;
        let marker = target.with_extension("info.logged-out");
        if marker.try_exists().map_err(|_| STORAGE)? {
            fs::remove_file(marker).map_err(|_| STORAGE)?;
        }
    }
    atomic_write::write_secret_string_atomic(&index, &content).map_err(|_| STORAGE)?;
    if use_staging {
        let _ = p.staging.keep();
    }
    profile.activity.catalog_verified();
    profile.credits.reauthorized();
    Ok((id, cli))
}

pub(crate) fn recycled() -> Result<Vec<RecycledAccount>, String> {
    let Some(cli) = installation() else { return Ok(Vec::new()) };
    let cli = cli.map_err(|e| e.error().code.to_owned())?;
    let mut rows = Vec::new();
    for profile in &cli.config.profiles {
        let Some(entry) = &profile.details.recycled else { continue };
        let source = profile.summary().ok_or(MISSING)?;
        let credits = profile.credits.view(profile, chrono::Utc::now().timestamp_millis());
        rows.push(RecycledAccount {
            id: entry.id,
            account_id: profile.member_id.strip_prefix(PREFIX).ok_or(MISSING)?.to_owned(),
            email: source.email,
            plan_type: credits.plan_type.or(source.plan_type),
            deleted_at: entry.deleted_at,
        });
    }
    rows.sort_by_key(|entry| std::cmp::Reverse(entry.deleted_at));
    Ok(rows)
}

pub(crate) enum Change {
    Label { id: String, tags: Vec<String>, notes: String },
    Recycle(Vec<String>),
    Restore(uuid::Uuid),
}

fn change_index(root: &Path, current: &Installation, change: Change) -> Result<Installation, String> {
    const CHANGED: &str = "CODEBUDDY_CLI_CHANGED";
    let file = root.join(INDEX);
    let raw = fs::read_to_string(&file).map_err(|_| STORAGE)?;
    let saved = parse_config(raw.as_bytes()).map_err(|_| STORAGE)?;
    if serde_json::to_vec(&saved).map_err(|_| STORAGE)?
        != serde_json::to_vec(&current.config).map_err(|_| STORAGE)? {
        return Err(CHANGED.into());
    }
    // Clone the Arc-backed credit and health state. Label changes must not
    // create a second billing queue or reset running conversation counters.
    let mut config = current.config.clone();
    let position = |id: &str| current.profile_by_member.get(&format!("{PREFIX}{id}")).copied().ok_or(MISSING);
    match change {
        Change::Label { id, tags, notes } => {
            let details = &mut config.profiles[position(&id)?].details;
            let mut seen = std::collections::HashSet::new();
            details.tags = tags.into_iter().map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty() && seen.insert(v.to_lowercase())).collect();
            details.notes = notes.trim().to_owned();
        }
        Change::Recycle(ids) => {
            let at = chrono::Utc::now().timestamp();
            for id in ids {
                config.profiles[position(&id)?].details.recycled = Some(Recycled {
                    id: uuid::Uuid::new_v4(), deleted_at: at,
                });
            }
        }
        Change::Restore(id) => {
            let row = config.profiles.iter_mut()
                .find(|p| p.details.recycled.as_ref().is_some_and(|entry| entry.id == id))
                .ok_or(MISSING)?;
            if current.profile_by_member.len() >= 32 {
                return Err("CODEBUDDY_CLI_LIMIT".into());
            }
            row.details.recycled = None;
        }
    }
    let content = serde_json::to_string_pretty(&config).map_err(|_| STORAGE)?;
    let next = prepare_installation(config).map_err(|e| e.error().code.to_owned())?;
    if !atomic_write::replace_secret_string_if_matches(&file, Some(&raw), Some(&content))
        .map_err(|_| STORAGE)? {
        return Err(CHANGED.into());
    }
    Ok(next)
}

pub(crate) async fn change(change: Change) -> Result<(), String> {
    let sync = !matches!(change, Change::Label { .. });
    tokio::task::spawn_blocking(move || {
        let (_guard, _) = claim(uuid::Uuid::new_v4().to_string())?;
        let current = installation().ok_or(MISSING)?.map_err(|e| e.error().code.to_owned())?;
        let next = Arc::new(change_index(&account::get_data_dir()?, &current, change)?);
        *registry().write().unwrap_or_else(|e| e.into_inner()) = Some(Ok(next.clone()));
        for profile in current.config.profiles.iter().filter(|p| p.active()) {
            if next.profile(&profile.member_id).is_none() {
                profile.credits.recycled();
            }
        }
        Ok::<_, String>(())
    }).await.map_err(|_| STORAGE)??;
    if sync {
        t3code_provider_bindings::schedule_workbuddy_sync();
    }
    Ok(())
}

struct ActiveLogin {
    id: String,
    cancel: watch::Sender<bool>,
}
static ACTIVE: Mutex<Option<ActiveLogin>> = Mutex::new(None);
struct LoginGuard;
impl Drop for LoginGuard {
    fn drop(&mut self) {
        ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
}

fn claim(id: String) -> Result<(LoginGuard, watch::Receiver<bool>), String> {
    let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    if active.is_some() {
        return Err(BUSY.into());
    }
    let (cancel, rx) = watch::channel(false);
    *active = Some(ActiveLogin { id, cancel });
    Ok((LoginGuard, rx))
}

pub(crate) fn cancel(id: &str) {
    if let Some(pending) = ACTIVE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|p| p.id == id)
    {
        pending.cancel.send_replace(true);
    }
}

pub(crate) async fn sign_in(request: String, id: Option<String>) -> Result<String, String> {
    let (_guard, mut cancel) = claim(request)?;
    let p = tokio::task::spawn_blocking(move || prepare(id))
        .await
        .map_err(|_| STORAGE)??;
    let (runtime, login) = tokio::select! {
        biased;
        _=cancel.changed()=>return Err(CANCELLED.into()),
        result=authorize::run(&p)=>result?,
    };
    if *cancel.borrow() {
        return Err(CANCELLED.into());
    }
    let (id, cli) = tokio::task::spawn_blocking(move || write_login(p, runtime, login))
        .await
        .map_err(|_| STORAGE)??;
    *registry().write().unwrap_or_else(|e| e.into_inner()) = Some(Ok(Arc::new(cli)));
    t3code_provider_bindings::schedule_workbuddy_sync();
    let member = format!("{PREFIX}{id}");
    tokio::spawn(async move {
        if super::credits::manual(member).await.is_err() {
            crate::modules::logger::log_warn(
                "[CodeBuddy CLI] Account changed before the post-login credit refresh",
            );
        }
    });
    Ok(id)
}
