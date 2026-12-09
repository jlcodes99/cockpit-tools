//! Codex proxy lifecycle projection into T3, including the implicit default home.
//! Do not await this from Codex account/token/gateway locks: schedule a reconciliation.
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, Weak};
use std::time::Duration;
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

use super::{
    antigravity_proxy, codex_instance, get_provider_workspace, reserve_provider_write,
    t3code_account, t3code_instance, PersistedBindingsMap, PersistedProviderBinding, DRIVER_CODEX,
};
use crate::modules::{logger, process};

const SYNC_ERROR: &str = "T3_CODEX_PROXY_SYNC_FAILED";
const LAUNCH_SYNC_TIMEOUT: Duration = Duration::from_secs(30);

static LAUNCH_SYNC_GATES: LazyLock<Mutex<HashMap<PathBuf, Weak<AsyncMutex<()>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(super) async fn reserve_launch_or_sync(
    state_dir: &Path,
) -> Result<OwnedMutexGuard<()>, String> {
    // Keep this separate from the provider write reservation, which both
    // launch preparation and background synchronization acquire internally.
    let gate = {
        let mut gates = LAUNCH_SYNC_GATES.lock().map_err(|_| SYNC_ERROR)?;
        if let Some(gate) = gates.get(state_dir).and_then(Weak::upgrade) {
            gate
        } else {
            gates.retain(|_, gate| gate.strong_count() > 0);
            let gate = Arc::new(AsyncMutex::new(()));
            gates.insert(state_dir.to_path_buf(), Arc::downgrade(&gate));
            gate
        }
    };
    tokio::time::timeout(LAUNCH_SYNC_TIMEOUT, gate.lock_owned())
        .await
        .map_err(|_| super::live::message("switchBusy"))
}

pub(super) fn managed_overrides(
    proxy: &process::CodexLaunchProxy,
) -> Result<Option<Vec<(String, String)>>, String> {
    match proxy {
        process::CodexLaunchProxy::Managed(0) => Err(SYNC_ERROR.into()),
        process::CodexLaunchProxy::Managed(port) => {
            // The stable listener supports HTTP CONNECT, as used by ChatGPT HTTPS.
            // Keep localhost API Service and MCP traffic out of that tunnel.
            let endpoint = format!("http://127.0.0.1:{port}");
            Ok(Some(
                process::account_proxy_env_pairs(&endpoint)
                    .into_iter()
                    .map(|(name, value)| (name.to_owned(), value))
                    .collect(),
            ))
        }
        // Do not copy Cockpit's process/system proxy into an unmanaged T3 provider.
        // None restores only our previous managed projection, if one exists.
        _ => Ok(None),
    }
}

pub(super) async fn overrides(account_id: &str) -> Result<Option<Vec<(String, String)>>, String> {
    if account_id.is_empty() {
        return Ok(None);
    }
    let proxy = codex_instance::resolve_egress_proxy_for_bind_account(Some(account_id)).await?;
    managed_overrides(&proxy)
}

/// Reuse T3's on-disk account detection: each explicit home stays independent,
/// while an implicit default follows ~/.codex (including API Service takeover).
fn reconcile_bindings(
    saved: &PersistedBindingsMap,
    rows: &[super::T3CodeProviderInstanceView],
    known_accounts: &HashSet<String>,
) -> Result<PersistedBindingsMap, String> {
    let mut bindings = PersistedBindingsMap::new();
    for row in rows.iter().filter(|row| row.driver == DRIVER_CODEX) {
        if saved
            .get(&row.instance_id)
            .is_some_and(|binding| binding.unlinked)
        {
            continue;
        }
        let previous = saved
            .get(&row.instance_id)
            .filter(|binding| binding.driver == DRIVER_CODEX);
        // Without a recognized current account, only restore a projection we own.
        if row.bound_account_id.is_none()
            && previous.is_none_or(|binding| {
                binding.proxy_environment.is_none() && binding.proxy_environment_recovery.is_empty()
            })
        {
            continue;
        }
        if row.bound_account_id.is_none()
            && previous.is_some_and(|binding| known_accounts.contains(&binding.account_id))
        {
            // An unreadable/ambiguous home is not proof of an account deletion.
            // Keep the owned proxy rather than silently reverting a valid login.
            return Err(SYNC_ERROR.into());
        }
        let mut binding = previous
            .cloned()
            .unwrap_or_else(|| PersistedProviderBinding {
                driver: DRIVER_CODEX.into(),
                updated_at: chrono::Utc::now().timestamp(),
                ..Default::default()
            });
        binding.account_id = row.bound_account_id.clone().unwrap_or_default();
        bindings.insert(row.instance_id.clone(), binding);
    }
    Ok(bindings)
}

async fn sync_state(t3_id: &str, state_dir: &Path, allow_live: bool) -> Result<(), String> {
    // Do not create T3 profiles for users who never installed/initialized T3.
    if !state_dir.try_exists().map_err(|_| SYNC_ERROR)? {
        return Ok(());
    }
    let _reservation = reserve_provider_write(state_dir)?;
    let saved = antigravity_proxy::checked_bindings(state_dir)?;
    // Workspace presentation deliberately tolerates individual account read
    // failures. A destructive proxy cleanup must instead see a complete store.
    let known_accounts = if saved.values().any(|binding| {
        binding.driver == DRIVER_CODEX
            && (binding.proxy_environment.is_some()
                || !binding.proxy_environment_recovery.is_empty())
    }) {
        crate::modules::codex_account::list_accounts_for_proxy_removal()?
            .into_iter()
            .map(|account| account.id)
            .collect()
    } else {
        HashSet::new()
    };
    let workspace = get_provider_workspace(Some(t3_id))?;
    let bindings = reconcile_bindings(&saved, &workspace.provider_instances, &known_accounts)?;
    antigravity_proxy::sync_entries(t3_id, state_dir, bindings, allow_live).await
}

pub(super) async fn before_launch(t3_id: &str, state_dir: &Path) -> Result<(), String> {
    sync_state(t3_id, state_dir, true).await
}

async fn sync_in_background(t3_id: &str, state_dir: &Path) -> Result<(), String> {
    let _launch_or_sync = reserve_launch_or_sync(state_dir).await?;
    sync_state(t3_id, state_dir, true).await
}

async fn sync_all() -> Result<(), String> {
    let mut locations: Vec<(String, PathBuf)> =
        vec![("__default__".into(), t3code_account::default_state_dir()?)];
    for instance in t3code_instance::load_instance_store()?.instances {
        locations.push((
            instance.id,
            t3code_account::state_dir_for_instance_root(Path::new(&instance.user_data_dir)),
        ));
    }
    let mut failed = false;
    for (id, state_dir) in locations {
        if sync_in_background(&id, &state_dir).await.is_err() {
            failed = true;
        }
    }
    if failed {
        Err(SYNC_ERROR.into())
    } else {
        Ok(())
    }
}

/// Coalesce lifecycle notifications. Retries cover an in-flight provider switch;
/// another launch/bind/sync also reconciles if live control is unavailable.
pub(crate) fn schedule() {
    // Core account fixtures/CLI callers must not spawn work against a user's T3.
    if crate::get_app_handle().is_none() {
        return;
    }
    static JOB: Mutex<(bool, bool)> = Mutex::new((false, false));
    let Ok(mut job) = JOB.lock() else { return };
    job.1 = true;
    if job.0 {
        return;
    }
    job.0 = true;
    drop(job);
    tauri::async_runtime::spawn(async move {
        loop {
            if let Ok(mut job) = JOB.lock() {
                job.1 = false;
            }
            let mut result = Ok(());
            for attempt in 0..3 {
                if attempt > 0 {
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                }
                result = sync_all().await;
                if result.is_ok() {
                    break;
                }
            }
            if result.is_err() {
                logger::log_warn(
                    "[T3 Code] Codex proxy sync failed; retry binding/sync or restart T3 Code",
                );
            }
            let Ok(mut job) = JOB.lock() else { return };
            if job.1 {
                continue;
            }
            job.0 = false;
            break;
        }
    });
}

#[cfg(test)]
#[path = "t3code_codex_proxy_tests.rs"]
mod tests;
