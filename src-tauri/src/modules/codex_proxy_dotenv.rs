//! Recoverable ownership of the proxy portion of CODEX_HOME/.env.
//! Never move CODEX_HOME or copy auth/history. Recovery material is encrypted,
//! bounded, and kept outside the client profile; no plaintext .env.bak is made.
use super::{atomic_write, process::CodexLaunchProxy, secure_account_storage};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

const ERROR: &str = "PROXY_ENV_STORAGE";
const CONFLICT: &str = "PROXY_ENV_CHANGED";
const BEGIN: &str = "# >>> Cockpit account proxy (managed)";
const END: &str = "# <<< Cockpit account proxy (managed)";
const MAX_DOCUMENT: usize = 128 * 1024;
const MAX_STATE_BYTES: usize = 32 * 1024 * 1024;
static WRITES: Mutex<()> = Mutex::new(());

#[derive(Clone, Default, Serialize, Deserialize)]
struct State {
    version: u32,
    #[serde(default)]
    last_account: Option<String>,
    defaults: BTreeMap<String, Option<String>>,
    active: Option<Owned>,
    pending: Option<Pending>,
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Owned {
    account: String,
    original: Option<String>,
    block: String,
    #[serde(default)]
    replace_proxy: bool,
}
#[derive(Clone, Serialize, Deserialize)]
struct Pending {
    before: Option<String>,
    after: Option<String>,
    #[serde(default)]
    previous: Option<PreviousOwnership>,
}

#[derive(Clone, Serialize, Deserialize)]
struct PreviousOwnership {
    account: Option<String>,
    active: Option<Owned>,
}

fn read_document(path: &Path) -> Result<Option<String>, String> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Ok(meta)
            if meta.is_file()
                && !meta.file_type().is_symlink()
                && meta.len() <= MAX_DOCUMENT as u64 =>
        {
            ()
        }
        _ => return Err(ERROR.into()),
    }
    fs::read_to_string(path).map(Some).map_err(|_| ERROR.into())
}

fn key(line: &str) -> Option<&str> {
    let line = line.trim_start_matches('\u{feff}').trim_start();
    let line = line.strip_prefix("export ").unwrap_or(line).trim_start();
    let (key, _) = line.split_once('=')?;
    let key = key.trim();
    ["http_proxy", "https_proxy", "all_proxy", "no_proxy"]
        .iter()
        .any(|k| key.eq_ignore_ascii_case(k))
        .then_some(key)
}

// Group multiline quoted values before looking for proxy assignments. A line
// inside an unrelated quoted value must never be mistaken for an assignment.
fn parts(document: &str) -> Result<Vec<(&str, bool)>, String> {
    let mut result = Vec::new();
    let mut start = 0;
    let mut quote = None;
    let mut escaped = false;
    let mut is_proxy = false;
    let mut offset = 0;
    for line in document.split_inclusive('\n') {
        let fresh = quote.is_none();
        if fresh {
            start = offset;
            is_proxy = key(line).is_some();
        }
        let line_start = line.trim_start_matches('\u{feff}').trim_start();
        let value = if fresh && line_start.starts_with('#') {
            ""
        } else if fresh {
            line_start
                .strip_prefix("export ")
                .unwrap_or(line_start)
                .split_once('=')
                .map(|(_, value)| value)
                .unwrap_or("")
        } else {
            line
        };
        if fresh && !value.trim_start().starts_with(['\'', '"']) {
            if is_proxy && value.trim_end().ends_with('\\') {
                return Err("PROXY_ENV_UNSUPPORTED".into());
            }
            offset += line.len();
            result.push((&document[start..offset], is_proxy));
            continue;
        }
        for ch in value.chars() {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' && quote != Some('\'') {
                escaped = true;
                continue;
            }
            match quote {
                Some(q) if ch == q => quote = None,
                None if ch == '#' => break,
                None if ch == '\'' || ch == '"' => quote = Some(ch),
                _ => (),
            }
        }
        offset += line.len();
        if quote.is_none() {
            result.push((&document[start..offset], is_proxy));
        }
    }
    if quote.is_some() || escaped {
        return Err("PROXY_ENV_UNSUPPORTED".into());
    }
    Ok(result)
}

// Account defaults only restore proxy assignments. The profile's current
// document and active ownership record preserve the other entries.
fn account_defaults(document: Option<&str>) -> Result<Option<String>, String> {
    document
        .map(|text| {
            Ok(parts(text)?
                .into_iter()
                .filter(|(_, is_proxy)| *is_proxy)
                .map(|(entry, _)| entry)
                .collect())
        })
        .transpose()
}

fn merge_defaults(current: Option<&str>, saved: Option<&str>) -> Result<Option<String>, String> {
    let current_proxy: String = parts(current.unwrap_or(""))?
        .into_iter()
        .filter(|(_, proxy)| *proxy)
        .map(|(text, _)| text)
        .collect();
    let saved_proxy: String = parts(saved.unwrap_or(""))?
        .into_iter()
        .filter(|(_, proxy)| *proxy)
        .map(|(text, _)| text)
        .collect();
    if current_proxy == saved_proxy {
        return Ok(if current.unwrap_or("").is_empty() {
            saved.map(|_| String::new())
        } else {
            current.map(str::to_owned)
        });
    }
    let mut text: String = parts(current.unwrap_or(""))?
        .into_iter()
        .filter(|(_, proxy)| !proxy)
        .map(|(text, _)| text)
        .collect();
    let proxy: String = parts(saved.unwrap_or(""))?
        .into_iter()
        .filter(|(_, proxy)| *proxy)
        .map(|(text, _)| text)
        .collect();
    if !text.is_empty() && !text.ends_with('\n') && !proxy.is_empty() {
        text.push('\n');
    }
    text.push_str(&proxy);
    Ok(if text.is_empty() && saved.is_none() {
        None
    } else {
        Some(text)
    })
}

fn strip_managed_proxy(document: &str, active: Option<&Owned>) -> Result<(String, bool), String> {
    let entries = parts(document)?;
    let mut text = String::with_capacity(document.len());
    let mut begin = None;
    let mut offset = 0;
    let mut removed_block = false;
    for (index, &(entry, _)) in entries.iter().enumerate() {
        let end = offset + entry.len();
        match entry.trim() {
            BEGIN => begin = Some((index, offset, text.len())),
            END => {
                if let Some((start_index, start, prefix_len)) = begin.take() {
                    let exact = active.is_some_and(|active| {
                        start
                            .checked_sub(1)
                            .and_then(|start| document.get(start..end))
                            == Some(active.block.as_str())
                    });
                    // The generated block includes its leading newline. Preserve
                    // the original EOF when removing an intact block.
                    let prefix = &text[..prefix_len];
                    let prefix_len = if let Some(original) = prefix.strip_suffix('\n') {
                        if exact
                            && (end == document.len()
                                || original.is_empty()
                                || original.ends_with('\n'))
                        {
                            original.len()
                        } else {
                            prefix_len
                        }
                    } else {
                        prefix_len
                    };
                    text.truncate(prefix_len);
                    for &(entry, _) in entries[start_index + 1..index]
                        .iter()
                        .filter(|(_, is_proxy)| !is_proxy)
                    {
                        text.push_str(entry);
                    }
                    removed_block = true;
                }
            }
            _ => text.push_str(entry),
        }
        offset = end;
    }
    Ok((text, removed_block))
}

fn client_document(
    current: Option<&str>,
    active: Option<&Owned>,
    original: Option<&str>,
) -> Result<Option<String>, String> {
    let Some(current) = current else {
        return Ok(None);
    };
    let (mut text, removed_block) = strip_managed_proxy(current, active)?;
    if !removed_block {
        let Some(active) = active else {
            return Ok(Some(text));
        };
        // An editor can remove the marker comments while leaving every generated
        // assignment behind. Only reclaim unmarked entries when all of them match.
        let generated = proxy_assignments(Some(&active.block))?;
        if generated.is_empty() || proxy_assignments(Some(&text))? != generated {
            return Ok(Some(text));
        }
        text = merge_defaults(Some(&text), Some(""))?.unwrap_or_default();
    }
    if active.is_some_and(|active| active.replace_proxy) || (active.is_none() && original.is_some())
    {
        let stripped_original = merge_defaults(original, Some(""))?;
        if text == stripped_original.as_deref().unwrap_or("") {
            return Ok(original.map(str::to_owned));
        }

        // Proxy assignments outside the managed block are new client edits.
        // Restore hidden original assignments only for keys the user did not edit.
        let mut existing = BTreeSet::new();
        let mut proxy = String::new();
        for (entry, _) in parts(&text)?.into_iter().filter(|(_, is_proxy)| *is_proxy) {
            existing.insert(key(entry).ok_or(ERROR)?.to_ascii_lowercase());
            proxy.push_str(entry);
        }
        for (entry, _) in parts(original.unwrap_or(""))?
            .into_iter()
            .filter(|(_, is_proxy)| *is_proxy)
        {
            if !existing.contains(&key(entry).ok_or(ERROR)?.to_ascii_lowercase()) {
                if !proxy.is_empty() && !proxy.ends_with('\n') {
                    proxy.push('\n');
                }
                proxy.push_str(entry);
            }
        }
        let saved = (original.is_some() || !proxy.is_empty()).then_some(proxy.as_str());
        return merge_defaults(Some(&text), saved);
    }
    Ok(if text.is_empty() && original.is_none() {
        None
    } else {
        Some(text)
    })
}

fn recover_pending(state: &mut State, current: Option<String>) -> Result<Option<String>, String> {
    let Some(pending) = state.pending.take() else {
        return Ok(current);
    };
    if current == pending.before {
        return Ok(pending.after);
    }
    if current != pending.after {
        if let Some(previous) = pending.previous {
            // The journal was saved first. Unless the assignments we intended
            // to write are already present, attribute edits to the old owner.
            if proxy_assignments(current.as_deref())?
                != proxy_assignments(pending.after.as_deref())?
            {
                state.last_account = previous.account;
                state.active = previous.active;
            }
        }
    }
    Ok(current)
}

fn account_transition(
    state: State,
    current: Option<String>,
    account: &str,
    proxy: &CodexLaunchProxy,
) -> Result<(State, Option<String>), String> {
    let saved = if matches!(proxy, CodexLaunchProxy::ClientDefaults) {
        super::codex_proxy_env::saved_document(account)?
    } else {
        None
    };
    transition_with_env(state, current, account, proxy, saved.as_deref())
}
fn transition_with_env(
    mut state: State,
    current: Option<String>,
    account: &str,
    proxy: &CodexLaunchProxy,
    saved: Option<&str>,
) -> Result<(State, Option<String>), String> {
    let active = state.active.take();
    let stored_original = match &active {
        Some(active) => active.original.as_deref(),
        None => state
            .last_account
            .as_ref()
            .and_then(|account| state.defaults.get(account).and_then(Option::as_deref)),
    };
    let original = client_document(current.as_deref(), active.as_ref(), stored_original)?;
    if let Some(active) = active {
        state
            .defaults
            .insert(active.account, account_defaults(original.as_deref())?);
    }
    if let Some(previous) = state.last_account.as_ref() {
        state
            .defaults
            .insert(previous.clone(), account_defaults(original.as_deref())?);
    }
    let original = if state.last_account.as_deref() == Some(account) {
        original
    } else if let Some(saved) = state.defaults.get(account) {
        merge_defaults(original.as_deref(), saved.as_deref())?
    } else {
        original
    };
    state
        .defaults
        .insert(account.to_owned(), account_defaults(original.as_deref())?);
    let manual = matches!(proxy, CodexLaunchProxy::ClientDefaults) && saved.is_some();
    let pairs: Vec<(String, String)> = if manual {
        super::codex_proxy_env::normalize_document(saved.unwrap_or_default())?;
        parse_proxy_variables(saved.unwrap_or_default())?
            .into_iter()
            .flat_map(|(name, value)| [(name.to_ascii_uppercase(), value.clone()), (name, value)])
            .collect()
    } else {
        proxy
            .dotenv_overrides()?
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect()
    };
    // Keep only one authoritative set of proxy assignments. Different dotenv
    // loaders disagree about duplicate keys; preserving old entries here could
    // make the client use a different route from the launch preflight.
    let replace_proxy = manual || !pairs.is_empty();
    let projected_original = if replace_proxy {
        merge_defaults(original.as_deref(), Some(""))?
    } else {
        original.clone()
    };
    let after = if pairs.is_empty() && !manual {
        original
    } else {
        let mut block = String::from("\n");
        block.push_str(BEGIN);
        block.push('\n');
        for (name, value) in pairs {
            // Values are generated local endpoints or explicit empty/direct values.
            if value.contains(['\n', '\r', '\'', '"', '$', '\\']) {
                return Err(ERROR.into());
            }
            block.push_str(&format!("{name}='{value}'\n"));
        }
        block.push_str(END);
        block.push('\n');
        let projected = format!("{}{block}", projected_original.as_deref().unwrap_or(""));
        if projected.len() > MAX_DOCUMENT {
            return Err(ERROR.into());
        }
        state.active = Some(Owned {
            account: account.into(),
            original,
            block,
            replace_proxy,
        });
        Some(projected)
    };
    state.last_account = Some(account.to_owned());
    state.version = 1;
    Ok((state, after))
}

fn state_path(home: &Path) -> Result<PathBuf, String> {
    let home = fs::canonicalize(home).map_err(|_| ERROR)?;
    let identity = home.to_string_lossy();
    let identity = if cfg!(windows) {
        identity.replace('\\', "/").to_lowercase()
    } else {
        identity.into_owned()
    };
    let hash = format!("{:x}", Sha256::digest(identity.as_bytes()));
    Ok(super::account::get_data_dir()
        .map_err(|_| ERROR)?
        .join("codex-client-network")
        .join(format!("{hash}.json")))
}
fn read_state(path: &Path) -> Result<State, String> {
    let Some(raw) = read_document_with_limit(path, MAX_STATE_BYTES as u64)? else {
        return Ok(State::default());
    };
    let state: State =
        secure_account_storage::deserialize_encrypted_snapshot(&raw).map_err(|_| ERROR)?;
    if state.version != 1 {
        return Err(ERROR.into());
    }
    Ok(state)
}
fn read_document_with_limit(path: &Path, limit: u64) -> Result<Option<String>, String> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() && meta.len() <= limit => (),
        _ => return Err(ERROR.into()),
    }
    fs::read_to_string(path).map(Some).map_err(|_| ERROR.into())
}
fn write_state(path: &Path, state: &State) -> Result<(), String> {
    let raw = secure_account_storage::serialize_account_file("codex-client-network", state)
        .map_err(|_| ERROR)?;
    if raw.len() > MAX_STATE_BYTES {
        return Err(ERROR.into());
    }
    atomic_write::write_secret_string_atomic(path, &raw).map_err(|_| ERROR.into())
}

pub(crate) struct LaunchProjection {
    home: PathBuf,
    ownership: Owned,
}

/// Apply the desktop route before the GUI or app-server can start. Keep
/// successful launch routing on disk for later direct client launches.
pub(crate) async fn apply_for_launch(
    home: &Path,
    account: &str,
    proxy: &CodexLaunchProxy,
) -> Result<Option<LaunchProjection>, String> {
    if !cfg!(any(windows, target_os = "macos")) {
        return Ok(None);
    }
    let (home, account, proxy) = (home.to_path_buf(), account.to_owned(), proxy.clone());
    tokio::task::spawn_blocking(move || {
        if !projects_desktop_proxy(&home, &account, &proxy)? {
            return Ok(None);
        }
        apply_inner(&home, &account, &proxy)
    })
    .await
    .map_err(|_| ERROR)?
}

fn projects_desktop_proxy(home: &Path, account: &str, proxy: &CodexLaunchProxy) -> Result<bool, String> {
    if cfg!(windows) {
        return Ok(true);
    }
    // Once managed, later mode changes must reconcile the previous .env values.
    // For a guarded managed/direct route, Codex's .env loader must not override
    // the launch environment with a different proxy after we probe the exit.
    if cfg!(target_os = "macos") {
        return Ok(matches!(proxy, CodexLaunchProxy::ClientDefaults)
            || state_path(home)?.try_exists().map_err(|_| ERROR)?
            || (matches!(proxy, CodexLaunchProxy::Managed(_) | CodexLaunchProxy::Direct)
                && super::codex_proxy_launch_guard::policy(account)?.expected_country.is_some()));
    }
    Ok(false)
}

/// Reconcile only profiles whose recovery journal proves this account owns
/// the injected assignments. The user can reopen Codex without using Cockpit.
pub(crate) async fn apply_removed_binding(
    account_id: String,
    proxy: CodexLaunchProxy,
    write_guard: tokio::sync::OwnedMutexGuard<()>,
) -> Result<(), String> {
    if !cfg!(any(windows, target_os = "macos")) {
        return Ok(());
    }
    tokio::task::spawn_blocking(move || {
        let _write_guard = write_guard;
        let store = super::codex_instance::load_instance_store()?;
        let default_home = super::codex_instance::get_default_codex_home()?;
        let default_binding = if store.default_settings.follow_local_account {
            super::codex_account::read_managed_projection_account_id_from_dir(&default_home)
        } else {
            store.default_settings.bind_account_id
        };
        let homes = std::iter::once((default_home, default_binding)).chain(
            store.instances.into_iter().map(|instance| {
                (PathBuf::from(instance.user_data_dir), instance.bind_account_id)
            }),
        );
        for (home, binding) in homes {
            match owned_binding_for_profile(&home, &account_id) {
                Ok(Some(_)) => {}
                Ok(None) => continue,
                Err(error) if binding.as_deref().is_some_and(|id| binding_matches(id, &account_id)) => {
                    return Err(error);
                }
                Err(error) => {
                    super::logger::log_warn(&format!(
                        "[CodexProxy] Cannot verify ownership in another profile: {error}"
                    ));
                    continue;
                }
            }
            let _lease = super::codex_account::try_acquire_profile_mutation_lease(
                &home, "proxy-binding-removed",
            )?;
            if let Some(owner) = owned_binding_for_profile(&home, &account_id)? {
                apply_inner(&home, &owner, &proxy)?;
            }
        }
        Ok(())
    })
    .await
    .map_err(|_| ERROR)?
}

fn owned_binding_for_profile(home: &Path, account_id: &str) -> Result<Option<String>, String> {
    if !home.try_exists().map_err(|_| ERROR)? {
        return Ok(None);
    }
    let state = read_state(&state_path(home)?)?;
    Ok(managed_binding_owner(&state, account_id).map(str::to_owned))
}

fn binding_matches(binding: &str, account_id: &str) -> bool {
    binding == account_id
        || super::codex_instance::parse_provider_gateway_bind_account_id(binding).as_deref()
            == Some(account_id)
}

fn managed_binding_owner<'a>(state: &'a State, account_id: &str) -> Option<&'a str> {
    let owner = state.active.as_ref().map(|active| active.account.as_str())
        .or_else(|| {
            // A cancelled write can leave the new, inactive state with the
            // previous managed assignments still present in the file.
            state.pending.as_ref().and_then(|pending| pending.previous.as_ref())
                .and_then(|previous| previous.active.as_ref())
                .map(|active| active.account.as_str())
        })?;
    binding_matches(owner, account_id).then_some(owner)
}

fn apply_inner(
    home: &Path,
    account: &str,
    proxy: &CodexLaunchProxy,
) -> Result<Option<LaunchProjection>, String> {
    let _write = WRITES.lock().map_err(|_| ERROR)?;
    let path = state_path(home)?;
    let env = home.join(".env");
    let mut current = read_document(&env)?;
    let mut state = read_state(&path)?;
    let recovered = recover_pending(&mut state, current.clone())?;
    if recovered != current {
        // Finish an interrupted write against its unchanged preimage before
        // staging a new account transition.
        if !atomic_write::replace_private_string_if_matches(
            &env,
            current.as_deref(),
            recovered.as_deref(),
        )
        .map_err(|_| ERROR)?
        {
            return Err(CONFLICT.into());
        }
        current = recovered;
        write_state(&path, &state)?;
    }

    // Leave an unmanaged file alone unless it has markers from a prior install.
    if state.active.is_none()
        && proxy.dotenv_overrides()?.is_empty()
        && !path.exists()
        && !current
            .as_deref()
            .is_some_and(|text| text.contains(BEGIN) || text.contains(END))
        && super::codex_proxy_env::saved_document(account)?.is_none()
    {
        return Ok(None);
    }
    let previous = PreviousOwnership {
        account: state.last_account.clone(),
        active: state.active.clone(),
    };
    let (next, after) = account_transition(state, current.clone(), account, proxy)?;
    let applied = next.active.clone().map(|ownership| LaunchProjection {
        home: home.to_path_buf(),
        ownership,
    });
    write_projection(&path, &env, current, after, next, previous)?;
    Ok(applied)
}

/// Remove the cancelled launch's managed route without overwriting client
/// edits or a different projection written since this launch.
pub(crate) fn revert_launch(applied: LaunchProjection) -> Result<(), String> {
    let _write = WRITES.lock().map_err(|_| ERROR)?;
    let path = state_path(&applied.home)?;
    let state = read_state(&path)?;
    let env = applied.home.join(".env");
    let current = read_document(&env)?;
    let previous = PreviousOwnership {
        account: state.last_account.clone(),
        active: state.active.clone(),
    };
    let (state, after) = cancelled_projection(state, current.as_deref(), &applied.ownership)?;
    write_projection(&path, &env, current, after, state, previous)
}

fn cancelled_projection(
    mut state: State,
    current: Option<&str>,
    ownership: &Owned,
) -> Result<(State, Option<String>), String> {
    if state.pending.is_some() {
        return Err(CONFLICT.into());
    }
    let active = state.active.take().filter(|active| active == ownership).ok_or(CONFLICT)?;
    let after = client_document(current, Some(&active), active.original.as_deref())?;
    Ok((state, after))
}

fn write_projection(
    path: &Path,
    env: &Path,
    current: Option<String>,
    after: Option<String>,
    mut next: State,
    previous: PreviousOwnership,
) -> Result<(), String> {
    if current == after {
        return write_state(path, &next);
    }
    next.pending = Some(Pending {
        before: current.clone(),
        after: after.clone(),
        previous: Some(previous),
    });
    // Write-ahead journal makes a crash between .env and state writes recoverable.
    write_state(path, &next)?;
    if !atomic_write::replace_private_string_if_matches(env, current.as_deref(), after.as_deref())
        .map_err(|_| ERROR)?
    {
        return Err(CONFLICT.into());
    }
    next.pending = None;
    write_state(path, &next)
}

pub fn verify(home: &Path, account: &str, proxy: &CodexLaunchProxy) -> Result<(), String> {
    if !projects_desktop_proxy(home, account, proxy)? {
        return Ok(());
    }
    if proxy.dotenv_overrides()?.is_empty()
        && !(matches!(proxy, CodexLaunchProxy::ClientDefaults)
            && super::codex_proxy_env::saved_document(account)?.is_some())
    {
        return Ok(());
    }
    let _write = WRITES.lock().map_err(|_| ERROR)?;
    let state = read_state(&state_path(home)?)?;
    if state.pending.is_some() {
        return Err(CONFLICT.into());
    }
    if state
        .active
        .as_ref()
        .is_none_or(|active| active.account != account)
    {
        return Err(CONFLICT.into());
    }
    let current = read_document(&home.join(".env"))?;
    let (_, expected) = account_transition(state, current.clone(), account, proxy)?;
    if proxy_assignments(current.as_deref())? != proxy_assignments(expected.as_deref())? {
        return Err(CONFLICT.into());
    }
    Ok(())
}

/// Resolve the proxy assignments the existing launch transaction will apply,
/// without changing the profile or recovery journal.
pub(crate) fn preview_proxy_variables(
    home: &Path,
    account: &str,
    proxy: &CodexLaunchProxy,
) -> Result<BTreeMap<String, String>, String> {
    let _write = WRITES.lock().map_err(|_| ERROR)?;
    let mut state = if home.exists() {
        read_state(&state_path(home)?)?
    } else {
        State::default()
    };
    let current = recover_pending(&mut state, read_document(&home.join(".env"))?)?;
    let (_, projected) = account_transition(state, current, account, proxy)?;
    parse_proxy_variables(projected.as_deref().unwrap_or(""))
}

// Keep order, duplicates, and casing so that different dotenv loaders
// cannot pick a route that differs from the one Cockpit projected.
fn proxy_assignments(document: Option<&str>) -> Result<Vec<&str>, String> {
    Ok(parts(document.unwrap_or(""))?
        .into_iter()
        .filter(|(_, is_proxy)| *is_proxy)
        .map(|(entry, _)| entry.trim_end_matches(['\r', '\n']))
        .collect())
}

#[cfg(test)]
#[path = "codex_proxy_dotenv_recovery_tests.rs"]
mod recovery_tests;

pub(crate) fn parse_proxy_variables(document: &str) -> Result<BTreeMap<String, String>, String> {
    let mut variables = BTreeMap::new();
    for (part, is_proxy) in parts(document)? {
        if !is_proxy {
            continue;
        }
        let name = key(part).ok_or(ERROR)?.to_ascii_lowercase();
        let (_, raw) = part.split_once('=').ok_or(ERROR)?;
        let raw = raw.trim();
        let value = if raw.starts_with(['\'', '"']) {
            let q = raw.chars().next().ok_or(ERROR)?;
            let end = raw[1..].find(q).ok_or("PROXY_COUNTRY_ROUTE_UNKNOWN")? + 1;
            let tail = raw[end + 1..].trim();
            if !tail.is_empty() && !tail.starts_with('#') {
                return Err("PROXY_COUNTRY_ROUTE_UNKNOWN".into());
            }
            raw[1..end].to_owned()
        } else {
            raw.split_once(" #")
                .map_or(raw, |(v, _)| v)
                .trim()
                .to_owned()
        };
        // Do not guess interpolation or escape semantics. Never check a different
        // route from the client just because parsing a custom .env is difficult.
        if value.contains(['$', '\\', '\n', '\r']) {
            return Err("PROXY_COUNTRY_ROUTE_UNKNOWN".into());
        }
        variables.insert(name, value);
    }
    Ok(variables)
}
