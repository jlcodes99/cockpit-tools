//! Shared account-scoped T3 projection for Antigravity, Codex and Qoder.
//! Only loopback ingress is exported; backups are sealed.
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::{
    antigravity_proxy_env::{self, ProxyEnvironmentState},
    bindings_meta_path, extensions, live, persist_provider_entry,
    read_t3_settings_json, reserve_provider_write, resolve_t3_running_for_instance,
    save_provider_binding, t3code_account, t3code_app_injection, t3code_instance,
    PersistedBindingsMap, PersistedProviderBinding, DRIVER_ANTIGRAVITY, DRIVER_CODEX,
};
use crate::modules::{
    antigravity_proxy, codex_proxy_desktop_router, platform_account_proxy, process,
    secure_account_storage,
};

const STATE_ERROR: &str = "T3_ANTIGRAVITY_PROXY_STATE_INVALID";
const SYNC_ERROR: &str = "T3_ANTIGRAVITY_PROXY_SYNC_FAILED";

pub(super) fn supports(driver: &str) -> bool {
    matches!(driver, DRIVER_ANTIGRAVITY | DRIVER_CODEX | extensions::PLATFORM_QODER)
}

pub(super) struct Prepared {
    pub environment: Option<Value>,
    pub sealed_state: Option<String>,
    pub overrides: Option<Vec<(String, String)>>,
}

pub(super) fn checked_bindings(state_dir: &Path) -> Result<PersistedBindingsMap, String> {
    match std::fs::read_to_string(bindings_meta_path(state_dir)) {
        Ok(raw) => serde_json::from_str(&raw).map_err(|_| STATE_ERROR.into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
        Err(_) => Err(STATE_ERROR.into()),
    }
}

// A write-ahead recovery candidate survives an interrupted RPC/file publish.
// Choose the snapshot whose managed rows best describe the entry actually on disk.
// Both candidates are encrypted at rest; neither is ever exported to T3.
fn effective_state(
    entry: &Map<String, Value>,
    binding: Option<&PersistedProviderBinding>,
) -> Result<(Option<ProxyEnvironmentState>, Option<String>), String> {
    let Some(binding) = binding.filter(|binding| supports(&binding.driver)) else {
        return Ok((None, None));
    };
    if binding.proxy_environment_recovery.len() > 1 {
        return Err(STATE_ERROR.into());
    }
    let mut selected = None;
    let mut best_score = None;
    for sealed in binding
        .proxy_environment
        .iter()
        .chain(binding.proxy_environment_recovery.iter())
    {
        if sealed.len() > 128 * 1024 {
            return Err(STATE_ERROR.into());
        }
        let state: ProxyEnvironmentState =
            secure_account_storage::deserialize_encrypted_snapshot(sealed)
                .map_err(|_| STATE_ERROR)?;
        let wire = serde_json::to_value(&state).map_err(|_| STATE_ERROR)?;
        let pairs = wire["applied"].as_array().ok_or(STATE_ERROR)?;
        let rows = entry.get("environment").and_then(Value::as_array);
        let score = pairs
            .iter()
            .filter(|pair| {
                rows.is_some_and(|rows| {
                    rows.iter()
                        .any(|row| row["name"] == pair[0] && row["value"] == pair[1])
                })
            })
            .count();
        if best_score.is_none_or(|best| score > best) {
            best_score = Some(score);
            selected = Some((state, sealed.clone()));
        }
    }
    Ok(match selected {
        Some((state, sealed)) => (Some(state), Some(sealed)),
        None => (None, None),
    })
}

pub(super) fn stage_binding(
    state_dir: &Path,
    id: &str,
    previous_entry: &Map<String, Value>,
    mut desired: PersistedProviderBinding,
) -> Result<PersistedProviderBinding, String> {
    if !supports(&desired.driver) {
        return Ok(desired);
    }
    let saved = checked_bindings(state_dir)?;
    let (_, before) = effective_state(previous_entry, saved.get(id))?;
    desired.proxy_environment_recovery.clear();
    if let Some(before) = before.filter(|before| Some(before) != desired.proxy_environment.as_ref())
    {
        desired.proxy_environment_recovery.push(before);
    }
    Ok(desired)
}

pub(super) fn finish_binding(mut binding: PersistedProviderBinding) -> PersistedProviderBinding {
    binding.proxy_environment_recovery.clear();
    binding
}

pub(super) fn restore_binding(
    state_dir: &Path,
    id: &str,
    previous: Option<PersistedProviderBinding>,
) -> Result<(), String> {
    let mut bindings = checked_bindings(state_dir)?;
    if let Some(previous) = previous {
        bindings.insert(id.to_owned(), previous);
    } else {
        bindings.remove(id);
    }
    super::save_persisted_bindings(state_dir, &bindings)
}

pub(super) fn has_owned_proxy(state_dir: &Path, id: &str) -> Result<bool, String> {
    Ok(checked_bindings(state_dir)?.get(id).is_some_and(|binding| {
        binding.proxy_environment.is_some() || !binding.proxy_environment_recovery.is_empty()
    }))
}

pub(super) fn clear_owned(
    state_dir: &Path,
    id: &str,
    entry: &mut Map<String, Value>,
) -> Result<(), String> {
    let saved = checked_bindings(state_dir)?;
    let (previous, _) = effective_state(entry, saved.get(id))?;
    if previous.is_some() {
        antigravity_proxy_env::project(entry, None, previous.as_ref())?;
    }
    Ok(())
}

pub(super) async fn prepare(
    state_dir: &Path,
    instance_id: &str,
    driver: &str,
    account_id: &str,
    entry: &Map<String, Value>,
) -> Result<Prepared, String> {
    let saved = checked_bindings(state_dir)?;
    let (previous, sealed) = effective_state(entry, saved.get(instance_id))?;
    // Install the stable entry, not a one-time engine endpoint. Every connection
    // validates the latest binding; stale/deleted nodes fail at that entry, never direct.
    let overrides = if driver == DRIVER_CODEX {
        super::codex_proxy::overrides(account_id).await?
    } else if driver == extensions::PLATFORM_QODER {
        platform_account_proxy::launch_url(driver, Some(account_id))
            .await?
            .as_deref()
            .map(loopback_proxy_overrides)
            .transpose()?
    } else if antigravity_proxy::is_forced_direct(account_id).await? {
        Some(process::antigravity_launch_proxy_pairs(&antigravity_proxy::LaunchProxy::Direct)
            .into_iter().map(|(key, value)| (key.to_owned(), value)).collect())
    } else if antigravity_proxy::has_managed_binding(account_id).await? {
        let endpoint = codex_proxy_desktop_router::ensure_account_entry(
            &antigravity_proxy::route_id(account_id),
        )
        .await?;
        // The shared ingress advertises SOCKS5H for native clients, but the same
        // listener also speaks HTTP CONNECT. T3/ACP must receive its HTTP form.
        Some(loopback_proxy_overrides(&endpoint)?)
    } else {
        // Legacy manual URLs are not exported as plaintext credentials to T3.
        None
    };
    let mut projected = entry.clone();
    let state =
        antigravity_proxy_env::project(&mut projected, overrides.as_deref(), previous.as_ref())?;
    let sealed_state = match state {
        None => None,
        Some(state) => {
            let unchanged = match &previous {
                Some(previous) => {
                    serde_json::to_value(previous).map_err(|_| STATE_ERROR)?
                        == serde_json::to_value(&state).map_err(|_| STATE_ERROR)?
                }
                None => false,
            };
            if unchanged {
                sealed
            } else {
                Some(
                    secure_account_storage::serialize_account_file(
                        match driver {
                            DRIVER_CODEX => "t3-codex-proxy-environment",
                            extensions::PLATFORM_QODER => "t3-qoder-proxy-environment",
                            _ => "t3-antigravity-proxy-environment",
                        },
                        &state,
                    )
                    .map_err(|_| STATE_ERROR)?,
                )
            }
        }
    };
    Ok(Prepared {
        environment: projected.get("environment").cloned(),
        sealed_state,
        overrides,
    })
}

fn loopback_proxy_overrides(ingress: &str) -> Result<Vec<(String, String)>, String> {
    let endpoint = antigravity_proxy_env::http_connect_endpoint(ingress)?;
    Ok(process::account_proxy_env_pairs(&endpoint)
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect())
}

pub(super) fn ensure_entry_unchanged(
    state_dir: &Path,
    id: &str,
    expected: &Value,
) -> Result<(), String> {
    let settings = read_t3_settings_json(state_dir)?;
    let actual = settings["providerInstances"].get(id);
    // T3 synthesizes its enabled Codex default when there is no disk entry.
    // Accept only the exact fallback captured by ProviderControl::switch.
    let implicit_codex = id == DRIVER_CODEX && actual.is_none()
        && expected == &serde_json::json!({"driver": DRIVER_CODEX, "enabled": true, "config": {}});
    if actual != Some(expected) && !implicit_codex {
        return Err(SYNC_ERROR.into());
    }
    Ok(())
}

pub(super) async fn is_current(
    state_dir: &Path,
    instance_id: &str,
    driver: &str,
    account_id: &str,
) -> Result<bool, String> {
    let settings = read_t3_settings_json(state_dir)?;
    let fallback = serde_json::json!({"driver": driver, "enabled": true});
    let entry = settings["providerInstances"]
        .get(instance_id)
        .or_else(|| (instance_id == DRIVER_CODEX && driver == DRIVER_CODEX).then_some(&fallback))
        .and_then(Value::as_object)
        .ok_or(STATE_ERROR)?;
    let prepared = prepare(state_dir, instance_id, driver, account_id, entry).await?;
    let bindings = checked_bindings(state_dir)?;
    Ok(entry.get("environment") == prepared.environment.as_ref()
        && bindings
            .get(instance_id)
            .is_some_and(|binding| binding.proxy_environment_recovery.is_empty())
        && bindings
            .get(instance_id)
            .and_then(|binding| binding.proxy_environment.as_ref())
            == prepared.sealed_state.as_ref())
}

fn apply(entry: &mut Map<String, Value>, prepared: &Prepared) {
    match &prepared.environment {
        Some(environment) => {
            entry.insert("environment".into(), environment.clone());
        }
        None => {
            entry.remove("environment");
        }
    }
}

fn has_project_enable(settings: &Value, id: &str) -> bool {
    settings
        .get("projectSettingsOverrides")
        .and_then(Value::as_object)
        .is_some_and(|projects| {
            projects.values().any(|project| {
                project["providerInstances"]
                    .get(id)
                    .and_then(|entry| entry.get("enabled"))
                    == Some(&Value::Bool(true))
            })
        })
}

async fn sync_state(
    t3_id: &str,
    state_dir: &Path,
    account_filter: Option<&str>,
    allow_live: bool,
) -> Result<(), String> {
    if !bindings_meta_path(state_dir)
        .try_exists()
        .map_err(|_| STATE_ERROR)?
    {
        return Ok(());
    }
    let _reservation = reserve_provider_write(state_dir)?;
    let bindings = checked_bindings(state_dir)?;
    let bindings = bindings.into_iter().filter(|(_, binding)| {
        binding.driver == DRIVER_ANTIGRAVITY && !binding.unlinked
            && account_filter.is_none_or(|account| binding.account_id == account)
    }).collect();
    sync_entries(t3_id, state_dir, bindings, allow_live).await
}

/// Caller owns the per-state-directory write reservation. Reuse the same live
/// transaction/recovery path for each driver.
pub(super) async fn sync_entries(
    t3_id: &str,
    state_dir: &Path,
    bindings: PersistedBindingsMap,
    allow_live: bool,
) -> Result<(), String> {
    let settings = read_t3_settings_json(state_dir)?;
    for (id, mut binding) in bindings {
        // T3 recreates missing built-ins; a project can enable that implicit
        // Antigravity entry without any environment. Never silently skip it.
        if binding.driver == DRIVER_ANTIGRAVITY && id == DRIVER_ANTIGRAVITY
            && settings["providerInstances"].get(&id).is_none()
            && has_project_enable(&settings, &id)
            && antigravity_proxy::has_managed_binding(&binding.account_id).await?
        {
            return Err(SYNC_ERROR.into());
        }
        let existing = settings["providerInstances"].get(&id);
        let fallback = serde_json::json!({"driver": DRIVER_CODEX, "enabled": true});
        let previous = match existing {
            Some(entry) if binding.driver == extensions::PLATFORM_QODER => {
                if !matches_qoder_proxy_entry(state_dir, &id, &binding, entry) {
                    continue;
                }
                entry
            }
            Some(entry) if entry["driver"] == binding.driver
                || (id == binding.driver && entry.get("driver").is_none()) => entry,
            None if id == DRIVER_CODEX && binding.driver == DRIVER_CODEX => &fallback,
            _ => continue,
        };
        let Some(original) = previous.as_object() else {
            return Err(STATE_ERROR.into());
        };
        let prepared = prepare(state_dir, &id, &binding.driver, &binding.account_id, original).await?;
        let mut next = original.clone();
        apply(&mut next, &prepared);
        binding.proxy_environment = prepared.sealed_state;
        if existing.is_none() && prepared.overrides.is_none() && next == *original {
            continue;
        }
        if &next == original {
            // Node changes use the same stable ingress. Don't interrupt an ACP
            // session merely to rewrite an identical environment.
            let saved = checked_bindings(state_dir)?;
            if saved.get(&id).is_some_and(|saved| saved.account_id != binding.account_id)
                || saved.get(&id).and_then(|saved| saved.proxy_environment.as_ref())
                    != binding.proxy_environment.as_ref()
                || !binding.proxy_environment_recovery.is_empty()
            {
                save_provider_binding(state_dir, &id, finish_binding(binding))?;
            }
            continue;
        }
        next.entry("driver").or_insert_with(|| Value::String(binding.driver.clone()));
        // A project can enable a globally disabled provider. A running T3 must
        // always accept changed settings through live control, never an offline write.
        if allow_live && resolve_t3_running_for_instance(t3_id) {
            let workspace = super::get_provider_workspace(Some(t3_id))?;
            let provider = workspace
                .provider_instances
                .iter()
                .find(|provider| {
                    provider.instance_id == id && provider.driver == binding.driver
                })
                .ok_or(SYNC_ERROR)?;
            let mut control = live::ProviderControl::connect(t3_id, state_dir)
                .await?
                .ok_or(SYNC_ERROR)?;
            control.prepare_switch(state_dir, provider).await?;
            if read_t3_settings_json(state_dir)?["providerInstances"].get(&id) != existing {
                return Err(SYNC_ERROR.into());
            }
            binding.live_generation = None;
            binding = stage_binding(state_dir, &id, original, binding)?;
            save_provider_binding(state_dir, &id, binding.clone())?;
            let result = control.reload_entry_by_id(&id, Value::Object(next)).await;
            match result {
                Ok(generation) => {
                    binding.live_generation = Some(generation);
                    if save_provider_binding(state_dir, &id, finish_binding(binding)).is_err() {
                        let _ = control.reload_entry_by_id(&id, previous.clone()).await;
                        return Err(SYNC_ERROR.into());
                    }
                }
                Err(_) => {
                    // RPC acknowledgement can fail after T3 accepted the update.
                    let _ = control.reload_entry_by_id(&id, previous.clone()).await;
                    return Err(SYNC_ERROR.into());
                }
            }
        } else {
            binding.live_generation = None;
            let entry = if binding.driver == DRIVER_CODEX {
                live::with_generation(Value::Object(next), &uuid::Uuid::new_v4().to_string())?
            } else {
                Value::Object(next)
            };
            persist_provider_entry(state_dir, &id, entry, Some(binding))?;
        }
        t3code_app_injection::forget_provider_status(t3_id, &id);
    }
    Ok(())
}

fn matches_qoder_proxy_entry(
    state_dir: &Path,
    instance_id: &str,
    binding: &PersistedProviderBinding,
    entry: &Value,
) -> bool {
    entry["driver"].as_str() == extensions::t3_raw_driver_for_platform(&binding.driver)
        && extensions::QoderProvider::from_platform(&binding.driver).is_some_and(|provider| {
            provider.matches_binding(state_dir, instance_id, &binding.account_id, entry.as_object())
        })
}

pub(super) async fn sync_qoder_before_launch(t3_id: &str, state_dir: &Path) -> Result<(), String> {
    let _reservation = reserve_provider_write(state_dir)?;
    let bindings: PersistedBindingsMap = checked_bindings(state_dir)?
        .into_iter()
        .filter(|(_, binding)| binding.driver == extensions::PLATFORM_QODER && !binding.unlinked)
        .collect();
    if bindings.is_empty() {
        return Ok(());
    }
    sync_entries(t3_id, state_dir, bindings, true).await
}

#[cfg(test)]
mod qoder_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn qoder_proxy_sync_requires_the_bound_international_profile() {
        let directory = tempfile::tempdir().unwrap();
        let state_dir = directory.path();
        let instance_id = "qoder-fixture";
        let account_id = "account-fixture";
        let driver = extensions::PLATFORM_QODER;
        let provider = extensions::QoderProvider::from_platform(driver).unwrap();
        let files = provider.auth_paths(state_dir, instance_id, account_id);
        let profile_dir = files[0].parent().unwrap().parent().unwrap();
        std::fs::create_dir_all(files[0].parent().unwrap()).unwrap();
        for file in &files {
            std::fs::write(file, b"fixture").unwrap();
        }
        let binding = PersistedProviderBinding {
            driver: driver.to_owned(),
            account_id: account_id.to_owned(),
            ..Default::default()
        };
        let mut entry = json!({
            "driver": extensions::t3_raw_driver_for_platform(driver).unwrap(),
            "environment": [{ "name": "QODER_CONFIG_DIR", "value": profile_dir }],
        });
        assert!(supports(driver));
        assert!(!supports(extensions::PLATFORM_QODER_CN));
        assert!(matches_qoder_proxy_entry(state_dir, instance_id, &binding, &entry));
        entry["environment"][0]["value"] = json!(state_dir.join("another-profile"));
        assert!(!matches_qoder_proxy_entry(state_dir, instance_id, &binding, &entry));
    }

    #[test]
    fn qoder_proxy_projects_loopback_and_restores_the_original_environment() {
        let mut entry = json!({
            "environment": [
                { "name": "QODER_CONFIG_DIR", "value": "fixture-profile" },
                { "name": "HTTPS_PROXY", "value": "http://original.invalid:8000" },
            ],
        }).as_object().unwrap().clone();
        let original = entry.clone();
        let overrides = loopback_proxy_overrides("socks5h://127.0.0.1:12345").unwrap();
        let snapshot = antigravity_proxy_env::project(&mut entry, Some(&overrides), None)
            .unwrap().unwrap();
        let rows = entry["environment"].as_array().unwrap();
        assert!(rows.iter().any(|row| row["name"] == "HTTPS_PROXY"
            && row["value"] == "http://127.0.0.1:12345"));
        assert!(rows.iter().any(|row| row["name"] == "QODER_CONFIG_DIR"
            && row["value"] == "fixture-profile"));
        assert!(antigravity_proxy_env::project(&mut entry, None, Some(&snapshot))
            .unwrap().is_none());
        assert_eq!(entry, original);
    }
}

/// Keep the command transaction testable without touching any real account store.
pub(crate) async fn sync_binding_or_rollback<S, R, F>(sync: S, rollback: R) -> Result<(), String>
where
    S: std::future::Future<Output = Result<(), String>>,
    R: FnOnce() -> F,
    F: std::future::Future<Output = Result<(), String>>,
{
    if sync.await.is_ok() {
        return Ok(());
    }
    match rollback().await {
        Ok(()) => {
            Err("T3_ANTIGRAVITY_PROXY_SYNC_FAILED: 账号代理已回滚，请在 T3 中重新绑定后重试".into())
        }
        Err(_) => Err(
            "T3_ANTIGRAVITY_PROXY_ROLLBACK_FAILED: 请勿继续会话，请检查代理设置并重新绑定 T3"
                .into(),
        ),
    }
}

pub(crate) async fn sync_account(account_id: &str) -> Result<(), String> {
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
        if sync_state(&id, &state_dir, Some(account_id), true)
            .await
            .is_err()
        {
            failed = true;
        }
    }
    if failed {
        Err(SYNC_ERROR.into())
    } else {
        Ok(())
    }
}

pub(super) async fn before_launch(t3_id: &str, state_dir: &Path) -> Result<(), String> {
    let running = resolve_t3_running_for_instance(t3_id);
    // Invalid ownership metadata is not permission to edit unrelated entries.
    // Abort launch rather than guessing which unmanaged providers to quarantine.
    let bindings = checked_bindings(state_dir)?;
    let accounts: std::collections::HashSet<_> = bindings
        .values()
        .filter(|binding| binding.driver == DRIVER_ANTIGRAVITY && !binding.unlinked)
        .map(|binding| binding.account_id.clone())
        .collect();
    let mut failed = std::collections::HashSet::new();
    for account in accounts {
        if sync_state(t3_id, state_dir, Some(&account), running)
            .await
            .is_err()
        {
            failed.insert(account);
        }
    }
    if failed.is_empty() {
        return Ok(());
    }
    if running {
        return Err(SYNC_ERROR.into());
    }
    // Do not start an old, unproxied ACP after a failed migration. Quarantine
    // only failed owned accounts, retaining every other provider unchanged.
    let _reservation = reserve_provider_write(state_dir)?;
    let bindings = checked_bindings(state_dir)?;
    let mut settings = read_t3_settings_json(state_dir)?;
    let mut changed = false;
    let mut quarantined = Vec::new();
    // A removed built-in has no global entry to disable, but T3 synthesizes it.
    // Its default is disabled, so removing only its true project enables suffices.
    if settings["providerInstances"]
        .get(DRIVER_ANTIGRAVITY)
        .is_none()
        && bindings.get(DRIVER_ANTIGRAVITY).is_some_and(|binding| {
            binding.driver == DRIVER_ANTIGRAVITY
                && !binding.unlinked
                && failed.contains(&binding.account_id)
        })
    {
        quarantined.push(DRIVER_ANTIGRAVITY.to_owned());
    }
    if let Some(entries) = settings
        .get_mut("providerInstances")
        .and_then(Value::as_object_mut)
    {
        for (id, entry) in entries {
            if entry["driver"] != DRIVER_ANTIGRAVITY {
                continue;
            }
            if !bindings.get(id).is_some_and(|binding| {
                binding.driver == DRIVER_ANTIGRAVITY
                    && !binding.unlinked
                    && failed.contains(&binding.account_id)
            }) {
                continue;
            }
            quarantined.push(id.clone());
            if let Some(entry) = entry.as_object_mut() {
                if entry.get("enabled") != Some(&Value::Bool(false)) {
                    entry.insert("enabled".into(), Value::Bool(false));
                    changed = true;
                }
            }
        }
    }
    // T3 project-level enables take precedence over the global entry. Remove
    // only true overrides for the quarantined ids; retain false/manual fields.
    if let Some(projects) = settings
        .get_mut("projectSettingsOverrides")
        .and_then(Value::as_object_mut)
    {
        for project in projects.values_mut() {
            let Some(entries) = project
                .get_mut("providerInstances")
                .and_then(Value::as_object_mut)
            else {
                continue;
            };
            for id in &quarantined {
                if let Some(entry) = entries.get_mut(id).and_then(Value::as_object_mut) {
                    if entry.get("enabled") == Some(&Value::Bool(true)) {
                        entry.remove("enabled");
                        changed = true;
                    }
                }
            }
        }
    }
    if changed {
        super::write_t3_settings_json(state_dir, &settings)?;
    }
    crate::modules::logger::log_warn(
        "[T3 Code] Antigravity proxy preparation failed; affected providers disabled before launch",
    );
    Ok(())
}
