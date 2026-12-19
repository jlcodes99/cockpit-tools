use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tauri::Emitter;
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};
use uuid::Uuid;

use crate::models::orca::{
    OrcaAgentRuntimeOverrideView, OrcaCodexSwitchConsent, OrcaEnvVar, OrcaNativeSettingsPatch,
    OrcaNativeSettingsView, OrcaProviderBindingView, OrcaSwitchView, OrcaWorkspaceView,
};
use crate::models::t3code::T3CodeBindableAccountView;
use crate::modules::t3code_provider_bindings::{
    self, T3CodeTrayProviderSummary, DRIVER_ANTIGRAVITY, DRIVER_CLAUDE, DRIVER_CODEX,
};
use crate::modules::{
    account, antigravity_credential, atomic_write, claude_account, codex_account, codex_instance,
    logger,
};

use super::paths_and_process::{
    default_user_data_dir, detect_executable, read_live_runtime_connection, resolve_executable,
    resolve_running_state, start_or_restart_orca, OrcaRuntimeConnection,
};
use super::profile_writers::{
    check_driver_cli_installed, driver_meta, managed_env_keys_for_driver,
    prepare_orca_driver_profile, ALL_ORCA_DRIVERS,
};
use super::runtime_rpc::{
    add_current_live_antigravity_account, add_live_codex_from_home, apply_agent_launch_to_orca,
    find_remote_account_id_by_email, list_live_antigravity_accounts,
    list_live_codex_and_claude_accounts, read_effective_native_preferences,
    register_live_claude_account, remove_live_antigravity_account, remove_live_claude_account,
    remove_live_codex_account, select_live_antigravity_account, select_live_claude_account,
    select_live_codex_account, update_native_settings, OrcaAgentApplyPayload,
};

const ORCA_BINDINGS_STATE_FILE: &str = "orca_cockpit_bindings.json";
const ORCA_WRITE_TIMEOUT: Duration = Duration::from_secs(45);

static ORCA_WRITE_GATE: LazyLock<Arc<AsyncMutex<()>>> =
    LazyLock::new(|| Arc::new(AsyncMutex::new(())));
static STATE_FILE_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));
static BACKGROUND_RECONCILE_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

pub async fn reserve_orca_mutation() -> Result<OwnedMutexGuard<()>, String> {
    tokio::time::timeout(ORCA_WRITE_TIMEOUT, ORCA_WRITE_GATE.clone().lock_owned())
        .await
        .map_err(|_| "Orca 配置同步正忙，请稍后重试".to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedOrcaBindingRecord {
    pub binding_id: String,
    pub driver: String,
    pub account_id: String,
    pub account_email: String,
    #[serde(default)]
    pub account_plan: String,
    #[serde(default)]
    pub is_api_service: bool,
    pub updated_at: i64,
    #[serde(default, rename = "liveSyncConfirmed")]
    pub applied_live: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_error: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub isolated_codex_launch: bool,
    #[serde(default)]
    pub orca_account_id: Option<String>,
    #[serde(default)]
    pub home_path: Option<String>,
    #[serde(default)]
    pub wrapper_path: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedOrcaRuntimeOverride {
    #[serde(default)]
    pub command_override: String,
    #[serde(default)]
    pub extra_args: String,
    #[serde(default)]
    pub extra_env: Vec<OrcaEnvVar>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedOrcaState {
    #[serde(default)]
    pub bindings: Vec<PersistedOrcaBindingRecord>,
    /// Keyed by slot key (`driver_meta.shared_slot_group.unwrap_or(driver)`).
    #[serde(default)]
    pub active_by_slot: HashMap<String, String>,
    /// Keyed by `driver`.
    #[serde(default)]
    pub runtime_overrides: HashMap<String, PersistedOrcaRuntimeOverride>,
    #[serde(default)]
    pub native_prefs: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub remember_codex_default_switch: bool,
}

fn state_file_path() -> Result<PathBuf, String> {
    Ok(account::get_data_dir()?.join(ORCA_BINDINGS_STATE_FILE))
}

pub(crate) fn stored_account_bindings(platform: &str) -> Result<Vec<String>, String> {
    let bytes = match fs::read(state_file_path()?) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.to_string()),
    };
    let state: PersistedOrcaState = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    Ok(state.bindings.into_iter().filter(|b| b.driver == platform).map(|b| b.account_id).collect())
}

fn load_state() -> PersistedOrcaState {
    let _guard = STATE_FILE_LOCK.lock().ok();
    let Ok(path) = state_file_path() else {
        return PersistedOrcaState::default();
    };
    let Ok(raw) = fs::read_to_string(&path) else {
        return PersistedOrcaState::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_state(state: &PersistedOrcaState) -> Result<(), String> {
    let _binding = crate::modules::provider_identity::binding_writes(
        &account::get_data_dir()?,
        state.bindings.iter().map(|binding| binding.driver.as_str()),
    )?;
    let _guard = STATE_FILE_LOCK
        .lock()
        .map_err(|_| "获取 Orca 状态存储锁失败".to_string())?;
    let path = state_file_path()?;
    let serialized = serde_json::to_string_pretty(state)
        .map_err(|e| format!("序列化 Orca 绑定状态失败: {e}"))?;
    atomic_write::write_string_atomic(&path, &serialized)
}

fn slot_key_for_driver(driver: &str) -> Option<String> {
    let meta = driver_meta(driver)?;
    Some(meta.shared_slot_group.unwrap_or(meta.driver).to_string())
}

fn emit_orca_binding_changed() {
    if let Some(app) = crate::get_app_handle() {
        let _ = app.emit("orca-provider-binding-changed", "__default__");
    }
}

fn find_bindable_account<'a>(
    driver: &str,
    account_id: &str,
    codex: &'a [T3CodeBindableAccountView],
    ag: &'a [T3CodeBindableAccountView],
    claude: &'a [T3CodeBindableAccountView],
    extra: &'a HashMap<String, Vec<T3CodeBindableAccountView>>,
) -> Option<&'a T3CodeBindableAccountView> {
    match driver {
        DRIVER_CODEX => codex.iter().find(|a| a.id == account_id),
        DRIVER_ANTIGRAVITY => ag.iter().find(|a| a.id == account_id),
        DRIVER_CLAUDE => claude.iter().find(|a| a.id == account_id),
        other => extra
            .get(other)
            .and_then(|list| list.iter().find(|a| a.id == account_id)),
    }
}

fn clear_antigravity_keyring_fallback_marker() {
    if let Some(home) = dirs::home_dir() {
        let marker = home
            .join(".gemini")
            .join("antigravity-cli")
            .join("cache")
            .join("antigravity-keyring-unavailable");
        if marker.exists() {
            let _ = fs::remove_file(marker);
        }
    }
}

async fn write_antigravity_native_cli_login(
    account_id: &str,
) -> Result<crate::models::Account, String> {
    let prepared = account::prepare_account_for_injection(account_id).await?;
    let prepared_clone = prepared.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        // Serialize just the shared credential write. Both Orca RPCs can take
        // 20 seconds and must not hold the switch permit. The caller checks
        // the account returned by Orca before recording the binding.
        let _permit = account::try_begin_antigravity_switch(&account::ANTIGRAVITY_SWITCH_GATE)?;
        clear_antigravity_keyring_fallback_marker();
        antigravity_credential::write_antigravity_cli_switch_credentials(&prepared_clone)
    })
    .await
    .map_err(|e| format!("写入 Antigravity 原生凭据失败: {e}"))??;
    Ok(prepared)
}

fn orca_message(key: &str) -> String {
    crate::modules::i18n::translate(
        &crate::modules::config::get_user_config().language,
        key,
        &[],
    )
}

fn codex_registration_requires_isolated_launch(error: &str) -> bool {
    error.starts_with(
        "Orca cannot add a Codex OAuth account while ~/.codex/config.toml pins the custom provider ",
    )
}

fn waits_for_manual_sync(record: &PersistedOrcaBindingRecord) -> bool {
    record.sync_error.as_deref().is_some_and(|error| {
        record.driver != DRIVER_CODEX || !codex_registration_requires_isolated_launch(error)
    })
}

fn codex_system_home_has_custom_provider(home: &Path) -> bool {
    fs::read_to_string(home.join("config.toml"))
        .ok()
        .and_then(|raw| raw.parse::<toml_edit::Document>().ok())
        .and_then(|config| config.get("model_provider")?.as_str().map(str::to_owned))
        .is_some_and(|provider| is_custom_codex_provider(&provider))
}

fn is_custom_codex_provider(provider: &str) -> bool {
    let provider = provider.trim();
    !provider.is_empty() && provider != "openai"
}

fn set_system_codex_provider_to_openai(home: &Path) -> Result<bool, String> {
    let config_path = home.join("config.toml");
    let config_path = match fs::canonicalize(config_path) {
        Ok(path) => path,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.to_string()),
    };
    let config = fs::read_to_string(&config_path).map_err(|error| error.to_string())?;
    let mut document = config.parse::<toml_edit::Document>().map_err(|error| error.message().to_string())?;
    let Some(value) = document.get_mut("model_provider").and_then(toml_edit::Item::as_value_mut) else {
        return Ok(false);
    };
    if !value.as_str().is_some_and(is_custom_codex_provider) {
        return Ok(false);
    }
    let mut openai = toml_edit::Value::from("openai");
    *openai.decor_mut() = value.decor().clone();
    *value = openai;

    let updated = document.to_string();
    if !atomic_write::replace_string_if_matches(&config_path, Some(&config), Some(&updated))? {
        return Err(orca_message("orca.codexNative.configChanged"));
    }
    Ok(true)
}

/// Returns the confirmed Orca account ID. Bindings that use their own CLI profile
/// exclusively have no entry in the native account list.
async fn ensure_registered_in_live_orca_roster(
    conn: &OrcaRuntimeConnection,
    record: &mut PersistedOrcaBindingRecord,
) -> Result<Option<String>, String> {
    let driver = record.driver.as_str();
    if !matches!(driver, DRIVER_ANTIGRAVITY | DRIVER_CODEX | DRIVER_CLAUDE) {
        return Ok(None);
    }

    let connection = conn.clone();
    let account_id = record.account_id.clone();
    let driver = driver.to_string();
    let is_api_service = record.is_api_service;
    let existing_id = record.orca_account_id.clone();
    let email = record.account_email.clone();
    let home_path = record.home_path.clone().map(PathBuf::from);
    let driver_for_lookup = driver.clone();
    let is_codex = driver == DRIVER_CODEX;

    let (native_supported, existing_id, isolated_codex_launch) =
        tokio::task::spawn_blocking(move || {
            let roster = match driver_for_lookup.as_str() {
                DRIVER_ANTIGRAVITY => list_live_antigravity_accounts(&connection)?,
                DRIVER_CODEX => {
                    if is_api_service || codex_instance::is_api_service_bind_account_id(&account_id)
                    {
                        return Ok((false, None, false));
                    }
                    let codex = codex_account::load_account(&account_id)
                        .ok_or_else(|| orca_message("orca.messages.accountUnavailable"))?;
                    if codex.is_api_key_auth() {
                        return Ok((false, None, false));
                    }
                    if dirs::home_dir().is_some_and(|home| {
                        codex_system_home_has_custom_provider(&home.join(".codex"))
                    }) {
                        return Ok((false, None, true));
                    }
                    list_live_codex_and_claude_accounts(&connection)?.0
                }
                DRIVER_CLAUDE => {
                    let claude = claude_account::load_account(&account_id)
                        .ok_or_else(|| orca_message("orca.messages.accountUnavailable"))?;
                    if claude.auth_mode == crate::models::claude::ClaudeAuthMode::ApiKey {
                        return Ok((false, None, false));
                    }
                    list_live_codex_and_claude_accounts(&connection)?.1
                }
                _ => unreachable!(),
            };
            let id = existing_id
                .filter(|id| roster.accounts.iter().any(|entry| entry.id == *id))
                .or_else(|| find_remote_account_id_by_email(&roster, &email));
            Ok::<_, String>((true, id, false))
        })
        .await
        .map_err(|err| err.to_string())??;

    if !native_supported || existing_id.is_some() {
        record.orca_account_id.clone_from(&existing_id);
        record.isolated_codex_launch = isolated_codex_launch;
        return Ok(existing_id);
    }

    if driver == DRIVER_ANTIGRAVITY {
        let connection = conn.clone();
        // Preserve the current CLI login before writing the new one.
        tokio::task::spawn_blocking(move || add_current_live_antigravity_account(&connection))
            .await
            .map_err(|err| err.to_string())?
            .inspect_err(|err| {
                logger::log_warn(&format!("[Orca] 保存现有 Antigravity 登录失败: {err}"))
            })
            .ok();
        let prepared = write_antigravity_native_cli_login(&record.account_id).await?;
        record.account_email = prepared.email;
    }

    let connection = conn.clone();
    let account_id = record.account_id.clone();
    let email = record.account_email.clone();
    let added = tokio::task::spawn_blocking(move || match driver.as_str() {
        DRIVER_ANTIGRAVITY => add_current_live_antigravity_account(&connection),
        DRIVER_CODEX => {
            let home = home_path.ok_or_else(|| orca_message("orca.messages.accountUnavailable"))?;
            add_live_codex_from_home(&connection, &home)
        }
        DRIVER_CLAUDE => register_live_claude_account(&connection, &email, |config_dir| {
            t3code_provider_bindings::restrict_dir(config_dir);
            claude_account::inject_to_claude_config(&account_id, Some(config_dir)).map(|_| ())
        }),
        _ => unreachable!(),
    })
    .await
    .map_err(|err| err.to_string())?;
    // Orca applies this check to its native account list, even when sourceHome is isolated.
    // Its custom launch command can run the account's private CODEX_HOME independently.
    let added = match added {
        Err(error) if is_codex && codex_registration_requires_isolated_launch(&error) => {
            record.orca_account_id = None;
            record.isolated_codex_launch = true;
            return Ok(None);
        }
        other => other?,
    };
    let id = find_remote_account_id_by_email(&added, &record.account_email)
        .ok_or_else(|| orca_message("orca.messages.selectionNotConfirmed"))?;
    record.orca_account_id = Some(id.clone());
    record.isolated_codex_launch = false;
    Ok(Some(id))
}

fn schedule_live_reconcile_if_needed() {
    if BACKGROUND_RECONCILE_IN_FLIGHT
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let _ = reconcile_all_bindings_with_live_orca().await;
        BACKGROUND_RECONCILE_IN_FLIGHT.store(false, Ordering::SeqCst);
    });
}

async fn reconcile_all_bindings_with_live_orca() -> Result<(), String> {
    let _gate = reserve_orca_mutation().await?;
    let user_data_dir = default_user_data_dir()?;
    let Some(_) = read_live_runtime_connection(&user_data_dir) else {
        return Ok(());
    };
    let mut state = load_state();
    let changed = sync_all_state_to_live_orca(&user_data_dir, &mut state, false).await;
    if changed {
        save_state(&state)?;
        emit_orca_binding_changed();
    }
    Ok(())
}

pub fn get_orca_workspace() -> Result<OrcaWorkspaceView, String> {
    let user_data_dir = default_user_data_dir()?;
    let (orca_running, _, conn) = resolve_running_state(&user_data_dir);
    let runtime_connected = conn.is_some();
    let exe_opt = detect_executable();
    let orca_installed = exe_opt.is_some() || user_data_dir.exists();

    let (mut codex_accounts, codex_switchable, codex_unverified_count) =
        t3code_provider_bindings::build_codex_bindable_accounts(codex_account::list_accounts());
    let state = load_state();
    let bound_codex_ids: HashSet<&str> = state
        .bindings
        .iter()
        .filter(|b| b.driver == DRIVER_CODEX)
        .map(|b| b.account_id.as_str())
        .collect();
    codex_accounts.retain(|item| {
        item.is_api_service
            || codex_switchable.contains(&item.id)
            || bound_codex_ids.contains(item.id.as_str())
    });

    let api_fallback_windows = t3code_provider_bindings::build_t3_api_service_fallback_windows();
    for acc in &mut codex_accounts {
        if acc.is_api_service && acc.windows.is_empty() {
            acc.windows = api_fallback_windows.clone();
        }
    }

    let antigravity_accounts = t3code_provider_bindings::build_antigravity_bindable_accounts();
    let claude_accounts = t3code_provider_bindings::build_claude_bindable_accounts();
    let extra_accounts =
        t3code_provider_bindings::extensions::build_extra_bindable_accounts(ALL_ORCA_DRIVERS);

    let mut cli_cache: HashMap<String, bool> = HashMap::new();
    for &drv in ALL_ORCA_DRIVERS {
        let override_cmd = state
            .runtime_overrides
            .get(drv)
            .map(|r| r.command_override.trim())
            .filter(|s| !s.is_empty());
        let installed = match override_cmd {
            Some(p) => Path::new(p).is_file(),
            None => check_driver_cli_installed(drv, &user_data_dir),
        };
        cli_cache.insert(drv.to_string(), installed);
    }

    let mut needs_live_reconcile = false;
    let mut binding_views = Vec::with_capacity(state.bindings.len());
    for record in &state.bindings {
        let Some(meta) = driver_meta(&record.driver) else {
            continue;
        };
        let slot = meta.shared_slot_group.unwrap_or(meta.driver);
        let is_active_default = state
            .active_by_slot
            .get(slot)
            .is_some_and(|id| id == &record.binding_id);

        let matched = find_bindable_account(
            &record.driver,
            &record.account_id,
            &codex_accounts,
            &antigravity_accounts,
            &claude_accounts,
            &extra_accounts,
        );

        if runtime_connected
            && !record.applied_live
            && !waits_for_manual_sync(record)
            && (is_active_default
                || !record.isolated_codex_launch
                    && matched.is_some_and(|account| account.auth_mode == "oauth")
                    && matches!(
                        record.driver.as_str(),
                        DRIVER_CODEX | DRIVER_CLAUDE | DRIVER_ANTIGRAVITY
                    ))
        {
            needs_live_reconcile = true;
        }

        let is_api_service = record.is_api_service
            || codex_instance::is_api_service_bind_account_id(&record.account_id);
        let windows = if is_api_service {
            matched
                .map(|m| m.windows.clone())
                .filter(|w| !w.is_empty())
                .unwrap_or_else(|| api_fallback_windows.clone())
        } else {
            matched.map(|m| m.windows.clone()).unwrap_or_default()
        };

        binding_views.push(OrcaProviderBindingView {
            binding_id: record.binding_id.clone(),
            driver: record.driver.clone(),
            orca_agent_id: meta.orca_agent_id.to_string(),
            integration_mode: if record.isolated_codex_launch {
                "isolated_codex".to_string()
            } else {
                meta.integration_mode.to_string()
            },
            shared_slot_group: meta.shared_slot_group.map(str::to_string),
            display_name: meta.display_name.to_string(),
            is_active_default,
            bound_account_id: record.account_id.clone(),
            bound_account_email: matched
                .map(|m| m.email.clone())
                .unwrap_or_else(|| record.account_email.clone()),
            bound_account_display_name: matched.and_then(|m| m.display_name.clone()),
            bound_account_plan: matched
                .map(|m| m.plan_badge.clone())
                .unwrap_or_else(|| record.account_plan.clone()),
            bound_is_api_service: is_api_service,
            bound_account_workspace_id: matched.and_then(|m| m.workspace_id.clone()),
            bound_updated_at: record.updated_at,
            applied_live: runtime_connected && record.applied_live,
            orca_account_id: record.orca_account_id.clone(),
            home_path: record.home_path.clone(),
            wrapper_path: record.wrapper_path.clone(),
            cli_installed: cli_cache.get(&record.driver).copied().unwrap_or(false),
            status_message: record.sync_error.clone(),
            windows,
            quota_summary_groups: matched.and_then(|m| m.quota_summary_groups.clone()),
            provider_quota: matched.and_then(|m| m.provider_quota.clone()),
        });
    }

    if needs_live_reconcile {
        schedule_live_reconcile_if_needed();
    }

    let mut runtime_overrides = HashMap::new();
    for &drv in ALL_ORCA_DRIVERS {
        if let Some(meta) = driver_meta(drv) {
            let saved = state
                .runtime_overrides
                .get(drv)
                .cloned()
                .unwrap_or_default();
            runtime_overrides.insert(
                drv.to_string(),
                OrcaAgentRuntimeOverrideView {
                    driver: drv.to_string(),
                    orca_agent_id: meta.orca_agent_id.to_string(),
                    command_override: saved.command_override,
                    extra_args: saved.extra_args,
                    extra_env: saved.extra_env,
                },
            );
        }
    }

    Ok(OrcaWorkspaceView {
        user_data_dir: user_data_dir.to_string_lossy().into_owned(),
        orca_running,
        runtime_connected,
        orca_installed,
        orca_executable_path: exe_opt.map(|p| p.to_string_lossy().into_owned()),
        bindings: binding_views,
        runtime_overrides,
        codex_accounts,
        codex_unverified_count,
        antigravity_accounts,
        claude_accounts,
        extra_accounts,
    })
}

async fn materialize_binding_profile(
    user_data_dir: &Path,
    record: &mut PersistedOrcaBindingRecord,
    override_cfg: Option<&PersistedOrcaRuntimeOverride>,
) -> Result<super::profile_writers::PreparedOrcaProfile, String> {
    let cmd_override = override_cfg
        .map(|o| o.command_override.as_str())
        .filter(|s| !s.trim().is_empty());
    let prepared = prepare_orca_driver_profile(
        user_data_dir,
        &record.binding_id,
        &record.driver,
        &record.account_id,
        cmd_override,
    )
    .await?;
    record.account_email = prepared.email.clone();
    record.home_path = prepared
        .home_path
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned());
    record.wrapper_path = prepared
        .wrapper_path
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned());
    record.updated_at = Utc::now().timestamp();
    Ok(prepared)
}

async fn apply_record_to_orca(
    user_data_dir: &Path,
    record: &mut PersistedOrcaBindingRecord,
    override_cfg: Option<&PersistedOrcaRuntimeOverride>,
) -> Result<bool, String> {
    let meta = driver_meta(&record.driver)
        .ok_or_else(|| format!("不支持的 Orca 关联平台: {}", record.driver))?;

    record.applied_live = false;
    record.sync_error = None;
    let prepared = materialize_binding_profile(user_data_dir, record, override_cfg).await?;

    let user_cmd_override = override_cfg
        .map(|o| o.command_override.as_str())
        .filter(|s| !s.trim().is_empty());
    let user_args = override_cfg.map(|o| o.extra_args.clone());

    let mut effective_cmd = prepared
        .command_for_orca()
        .or_else(|| user_cmd_override.map(str::to_string));
    let mut combined_env = prepared.managed_env;
    let mut reset_codex_to_system = prepared.reset_codex_to_system;
    let mut reset_claude_to_system = prepared.reset_claude_to_system;

    let live_conn = read_live_runtime_connection(user_data_dir);
    if let Some(conn) = live_conn.as_ref().filter(|_| user_cmd_override.is_none()) {
        if let Some(id) = ensure_registered_in_live_orca_roster(conn, record).await? {
            let connection = conn.clone();
            let driver = record.driver.clone();
            tokio::task::spawn_blocking(move || match driver.as_str() {
                DRIVER_ANTIGRAVITY => select_live_antigravity_account(&connection, &id),
                DRIVER_CODEX => select_live_codex_account(&connection, Some(&id)),
                DRIVER_CLAUDE => select_live_claude_account(&connection, Some(&id)),
                _ => unreachable!(),
            })
            .await
            .map_err(|err| err.to_string())??;

            // Native account selection supplies the account directory. Clear our previous
            // CLI override unless the user explicitly configured a command.
            effective_cmd = None;
            reset_codex_to_system = false;
            reset_claude_to_system = false;
            combined_env.retain(|var| {
                !matches!(
                    var.name.as_str(),
                    "AGY_CLI_FORCE_FILE_TOKEN_STORAGE" | "CODEX_HOME" | "CLAUDE_CONFIG_DIR"
                )
            });
        }
    }

    if record.isolated_codex_launch && effective_cmd.is_none() {
        return Err("CLI_PATH_NOT_FOUND:codex_cli".to_string());
    }

    if let Some(ov) = override_cfg {
        for user_var in &ov.extra_env {
            let key = user_var.name.trim();
            if key.is_empty() {
                continue;
            }
            combined_env.retain(|item| item.name != key);
            combined_env.push(OrcaEnvVar {
                name: key.to_string(),
                value: user_var.value.clone(),
            });
        }
    }

    let user_data_dir = user_data_dir.to_path_buf();
    let applied_live = tokio::task::spawn_blocking(move || {
        apply_agent_launch_to_orca(
            &user_data_dir,
            &OrcaAgentApplyPayload {
                orca_agent_id: meta.orca_agent_id,
                command_path: effective_cmd.as_deref(),
                user_args: user_args.as_deref(),
                set_env: &combined_env,
                remove_env: &prepared.managed_remove_env,
                reset_codex_to_system,
                reset_claude_to_system,
            },
        )
    })
    .await
    .map_err(|err| err.to_string())??;
    record.applied_live = applied_live;
    Ok(applied_live)
}

async fn sync_all_state_to_live_orca(
    user_data_dir: &Path,
    state: &mut PersistedOrcaState,
    all: bool,
) -> bool {
    let Some(conn) = read_live_runtime_connection(user_data_dir) else {
        return false;
    };
    let mut changed = false;
    let active_ids: HashSet<String> = state.active_by_slot.values().cloned().collect();

    // Orca selects a new import. Reapply the affected default only after registering its candidates.
    let mut changed_slots = HashSet::new();
    for record in &mut state.bindings {
        if active_ids.contains(&record.binding_id)
            || !matches!(
                record.driver.as_str(),
                DRIVER_ANTIGRAVITY | DRIVER_CODEX | DRIVER_CLAUDE
            )
            || (!all
                && (record.applied_live
                    || record.isolated_codex_launch
                    || waits_for_manual_sync(record)))
        {
            continue;
        }
        let was_isolated = record.isolated_codex_launch;
        let result = ensure_registered_in_live_orca_roster(&conn, record).await;
        record.applied_live = matches!(&result, Ok(Some(_)));
        record.sync_error = result.err();
        changed |= record.applied_live
            || record.sync_error.is_some()
            || was_isolated != record.isolated_codex_launch;
        if record.applied_live {
            changed_slots.extend(slot_key_for_driver(&record.driver));
        }
    }

    for record in &mut state.bindings {
        if !active_ids.contains(&record.binding_id)
            || driver_meta(&record.driver).is_none()
            || (!all
                && (record.applied_live || waits_for_manual_sync(record))
                && !slot_key_for_driver(&record.driver)
                    .is_some_and(|slot| changed_slots.contains(&slot)))
        {
            continue;
        }
        let override_cfg = state.runtime_overrides.get(&record.driver);
        if let Err(error) = apply_record_to_orca(user_data_dir, record, override_cfg).await {
            logger::log_warn(&format!(
                "[Orca] 同步默认绑定 ({}) 失败: {error}",
                record.driver
            ));
            record.sync_error = Some(error);
        }
        changed = true;
    }

    if all && !state.native_prefs.is_empty() {
        let surface = state
            .native_prefs
            .get("agentDefaultSurface")
            .map(String::as_str);
        let agent = state
            .native_prefs
            .get("defaultTuiAgent")
            .map(|s| Some(s.as_str()));
        let lang = state.native_prefs.get("uiLanguage").map(String::as_str);
        let _ = update_native_settings(user_data_dir, surface, agent, lang);
    }

    changed
}

fn build_switch_view(applied_live: bool, pending_key: &str) -> Result<OrcaSwitchView, String> {
    let workspace = get_orca_workspace()?;
    let restart_required = !applied_live
        && workspace.orca_running
        && !workspace.runtime_connected
        && pending_key == "orca.messages.savedForNextLaunch";
    let key = if applied_live {
        "orca.messages.appliedLive"
    } else {
        pending_key
    };
    Ok(OrcaSwitchView {
        workspace,
        applied_live,
        restart_required,
        message: orca_message(key),
    })
}

fn binding_message_key(is_default: bool) -> &'static str {
    if is_default {
        "orca.messages.savedForNextLaunch"
    } else {
        "common.saved"
    }
}

async fn prepare_standby_binding(
    user_data_dir: &Path,
    record: &mut PersistedOrcaBindingRecord,
    override_cfg: Option<&PersistedOrcaRuntimeOverride>,
) -> Result<bool, String> {
    materialize_binding_profile(user_data_dir, record, override_cfg).await?;
    record.applied_live = false;
    record.sync_error = None;
    if let Some(conn) = read_live_runtime_connection(user_data_dir) {
        record.applied_live = ensure_registered_in_live_orca_roster(&conn, record)
            .await?
            .is_some();
    }
    Ok(record.applied_live)
}

async fn restore_slot_default(
    user_data_dir: &Path,
    state: &mut PersistedOrcaState,
    slot: &str,
) -> Result<(), String> {
    if let Some(active_id) = state.active_by_slot.get(slot) {
        if let Some(record) = state
            .bindings
            .iter_mut()
            .find(|record| &record.binding_id == active_id)
        {
            let override_cfg = state.runtime_overrides.get(&record.driver);
            apply_record_to_orca(user_data_dir, record, override_cfg).await?;
        }
    }
    Ok(())
}

async fn cleanup_binding_profile(user_data_dir: &Path, record: &PersistedOrcaBindingRecord) {
    let profile = user_data_dir
        .join("cockpit-providers")
        .join(&record.driver)
        .join(&record.binding_id);
    let _ = tokio::task::spawn_blocking(move || {
        if let Err(error) = fs::remove_dir_all(profile) {
            if error.kind() != std::io::ErrorKind::NotFound {
                logger::log_warn(&format!("[Orca] 清理账号配置目录失败: {error}"));
            }
        }
    })
    .await;
}

pub async fn add_orca_provider_account(
    driver: &str,
    account_id: &str,
    consent: Option<&OrcaCodexSwitchConsent>,
) -> Result<OrcaSwitchView, String> {
    let _gate = reserve_orca_mutation().await?;
    let slot =
        slot_key_for_driver(driver).ok_or_else(|| format!("不支持的 Orca 关联平台: {driver}"))?;
    let user_data_dir = default_user_data_dir()?;

    let mut state = load_state();
    if state
        .bindings
        .iter()
        .any(|b| b.driver == driver && b.account_id == account_id)
    {
        return Err("该账号已添加到 Orca 列表".to_string());
    }

    let is_api_service = codex_instance::is_api_service_bind_account_id(account_id);
    let binding_id = format!(
        "cockpit-{}-{}",
        driver,
        &Uuid::new_v4().simple().to_string()[..8]
    );
    let mut record = PersistedOrcaBindingRecord {
        binding_id: binding_id.clone(),
        driver: driver.to_string(),
        account_id: account_id.to_string(),
        account_email: String::new(),
        account_plan: String::new(),
        is_api_service,
        updated_at: Utc::now().timestamp(),
        applied_live: false,
        sync_error: None,
        isolated_codex_launch: false,
        orca_account_id: None,
        home_path: None,
        wrapper_path: None,
    };

    let override_cfg = state.runtime_overrides.get(driver).cloned();
    let should_activate = !state.active_by_slot.contains_key(&slot);
    if driver == DRIVER_CODEX {
        prepare_default_codex_for_orca(&mut state, account_id, consent, false).await?;
    }
    let sync = if should_activate {
        apply_record_to_orca(&user_data_dir, &mut record, override_cfg.as_ref()).await
    } else {
        match prepare_standby_binding(&user_data_dir, &mut record, override_cfg.as_ref()).await {
            Ok(true) => restore_slot_default(&user_data_dir, &mut state, &slot)
                .await
                .map(|()| true),
            other => other,
        }
    };
    let applied_live = match sync {
        Ok(live) => live,
        Err(error) => {
            cleanup_binding_profile(&user_data_dir, &record).await;
            return Err(error);
        }
    };

    if should_activate {
        state.active_by_slot.insert(slot, binding_id);
    }
    state.bindings.push(record);
    save_state(&state)?;
    emit_orca_binding_changed();
    build_switch_view(applied_live, binding_message_key(should_activate))
}

pub async fn activate_orca_provider_binding(
    binding_id: &str,
    consent: Option<&OrcaCodexSwitchConsent>,
) -> Result<OrcaSwitchView, String> {
    let _gate = reserve_orca_mutation().await?;
    let user_data_dir = default_user_data_dir()?;
    let mut state = load_state();
    let idx = state
        .bindings
        .iter()
        .position(|b| b.binding_id == binding_id)
        .ok_or_else(|| "未找到指定的 Orca 绑定项".to_string())?;
    let driver = state.bindings[idx].driver.clone();
    let slot =
        slot_key_for_driver(&driver).ok_or_else(|| format!("不支持的 Orca 关联平台: {driver}"))?;
    let override_cfg = state.runtime_overrides.get(&driver).cloned();
    if driver == DRIVER_CODEX {
        let account_id = state.bindings[idx].account_id.clone();
        prepare_default_codex_for_orca(&mut state, &account_id, consent, false).await?;
    }

    let applied_live = match apply_record_to_orca(
        &user_data_dir,
        &mut state.bindings[idx],
        override_cfg.as_ref(),
    )
    .await
    {
        Ok(applied_live) => applied_live,
        Err(error) => {
            if state
                .active_by_slot
                .get(&slot)
                .is_some_and(|id| id == binding_id)
            {
                state.bindings[idx].sync_error = Some(error.clone());
                save_state(&state)?;
                emit_orca_binding_changed();
            }
            return Err(error);
        }
    };
    state.active_by_slot.insert(slot, binding_id.to_string());
    save_state(&state)?;
    emit_orca_binding_changed();
    build_switch_view(applied_live, binding_message_key(true))
}

pub async fn switch_orca_provider_binding_account(
    binding_id: &str,
    new_account_id: &str,
    consent: Option<&OrcaCodexSwitchConsent>,
) -> Result<OrcaSwitchView, String> {
    let _gate = reserve_orca_mutation().await?;
    let user_data_dir = default_user_data_dir()?;
    let mut state = load_state();
    let idx = state
        .bindings
        .iter()
        .position(|b| b.binding_id == binding_id)
        .ok_or_else(|| "未找到指定的 Orca 绑定项".to_string())?;
    let driver = state.bindings[idx].driver.clone();
    if state
        .bindings
        .iter()
        .any(|b| b.binding_id != binding_id && b.driver == driver && b.account_id == new_account_id)
    {
        return Err("该账号已在当前平台关联列表中".to_string());
    }

    let slot =
        slot_key_for_driver(&driver).ok_or_else(|| format!("不支持的 Orca 关联平台: {driver}"))?;
    let is_active = state
        .active_by_slot
        .get(&slot)
        .is_some_and(|active_id| active_id == binding_id);
    let override_cfg = state.runtime_overrides.get(&driver).cloned();
    if driver == DRIVER_CODEX {
        prepare_default_codex_for_orca(&mut state, new_account_id, consent, false).await?;
    }

    let old_orca_id = state.bindings[idx].orca_account_id.take();
    state.bindings[idx].account_id = new_account_id.to_string();
    state.bindings[idx].is_api_service =
        codex_instance::is_api_service_bind_account_id(new_account_id);

    let applied_live = if is_active {
        apply_record_to_orca(
            &user_data_dir,
            &mut state.bindings[idx],
            override_cfg.as_ref(),
        )
        .await?
    } else {
        let live = prepare_standby_binding(
            &user_data_dir,
            &mut state.bindings[idx],
            override_cfg.as_ref(),
        )
        .await?;
        if live {
            restore_slot_default(&user_data_dir, &mut state, &slot).await?;
        }
        live
    };

    if let (Some(conn), Some(old_id)) = (read_live_runtime_connection(&user_data_dir), old_orca_id)
    {
        if state.bindings[idx].orca_account_id.as_deref() != Some(old_id.as_str()) {
            remove_remote_orca_account(&conn, &driver, &old_id).await;
        }
    }
    save_state(&state)?;
    emit_orca_binding_changed();
    build_switch_view(applied_live, binding_message_key(is_active))
}

async fn remove_remote_orca_account(
    conn: &OrcaRuntimeConnection,
    driver: &str,
    orca_account_id: &str,
) {
    let conn_clone = conn.clone();
    let drv = driver.to_string();
    let id = orca_account_id.to_string();
    let _ = tokio::task::spawn_blocking(move || match drv.as_str() {
        DRIVER_ANTIGRAVITY => {
            let _ = remove_live_antigravity_account(&conn_clone, &id);
        }
        DRIVER_CODEX => {
            let _ = remove_live_codex_account(&conn_clone, &id);
        }
        DRIVER_CLAUDE => {
            let _ = remove_live_claude_account(&conn_clone, &id);
        }
        _ => {}
    })
    .await;
}

pub async fn remove_orca_provider_binding(binding_id: &str) -> Result<OrcaSwitchView, String> {
    let _gate = reserve_orca_mutation().await?;
    let user_data_dir = default_user_data_dir()?;
    let mut state = load_state();
    let idx = state
        .bindings
        .iter()
        .position(|b| b.binding_id == binding_id)
        .ok_or_else(|| "未找到指定的 Orca 绑定项".to_string())?;
    let removed = state.bindings.remove(idx);
    let slot = slot_key_for_driver(&removed.driver).unwrap_or_else(|| removed.driver.clone());

    let was_active = state
        .active_by_slot
        .get(&slot)
        .is_some_and(|id| id == binding_id);

    let mut applied_live = false;
    if was_active {
        state.active_by_slot.remove(&slot);
        if let Some(next_idx) = state
            .bindings
            .iter()
            .position(|b| slot_key_for_driver(&b.driver).as_deref() == Some(slot.as_str()))
        {
            let next_driver = state.bindings[next_idx].driver.clone();
            let next_id = state.bindings[next_idx].binding_id.clone();
            let ov = state.runtime_overrides.get(&next_driver).cloned();
            applied_live =
                apply_record_to_orca(&user_data_dir, &mut state.bindings[next_idx], ov.as_ref())
                    .await?;
            state.active_by_slot.insert(slot, next_id);
        } else if let Some(meta) = driver_meta(&removed.driver) {
            let remove_keys = managed_env_keys_for_driver(&removed.driver);
            let ov = state.runtime_overrides.get(&removed.driver);
            let fallback_cmd = ov
                .map(|o| o.command_override.as_str())
                .filter(|s| !s.trim().is_empty());
            let fallback_args = ov.map(|o| o.extra_args.as_str());
            let fallback_env = ov.map(|o| o.extra_env.as_slice()).unwrap_or(&[]);
            applied_live = apply_agent_launch_to_orca(
                &user_data_dir,
                &OrcaAgentApplyPayload {
                    orca_agent_id: meta.orca_agent_id,
                    command_path: fallback_cmd,
                    user_args: fallback_args,
                    set_env: fallback_env,
                    remove_env: &remove_keys,
                    reset_codex_to_system: removed.driver == DRIVER_CODEX,
                    reset_claude_to_system: removed.driver == DRIVER_CLAUDE,
                },
            )?;
        }
    }

    save_state(&state)?;
    if let (Some(conn), Some(id)) = (
        read_live_runtime_connection(&user_data_dir),
        removed.orca_account_id.as_deref(),
    ) {
        remove_remote_orca_account(&conn, &removed.driver, id).await;
    }
    cleanup_binding_profile(&user_data_dir, &removed).await;
    emit_orca_binding_changed();
    build_switch_view(applied_live, "orca.messages.bindingRemoved")
}

pub async fn update_orca_agent_runtime(
    driver: &str,
    command_override: String,
    extra_args: String,
    extra_env: Vec<OrcaEnvVar>,
) -> Result<OrcaSwitchView, String> {
    let _gate = reserve_orca_mutation().await?;
    let meta = driver_meta(driver).ok_or_else(|| format!("不支持的 Orca 关联平台: {driver}"))?;
    let slot = slot_key_for_driver(driver).unwrap();
    let user_data_dir = default_user_data_dir()?;

    let mut state = load_state();
    let cleaned_env: Vec<OrcaEnvVar> = extra_env
        .into_iter()
        .filter_map(|item| {
            let k = item.name.trim().to_string();
            if k.is_empty() {
                None
            } else {
                Some(OrcaEnvVar {
                    name: k,
                    value: item.value,
                })
            }
        })
        .collect();

    let override_entry = PersistedOrcaRuntimeOverride {
        command_override: command_override.trim().to_string(),
        extra_args: extra_args.trim().to_string(),
        extra_env: cleaned_env,
    };
    state
        .runtime_overrides
        .insert(driver.to_string(), override_entry.clone());

    let mut applied_live = false;
    if let Some(active_id) = state.active_by_slot.get(&slot).cloned() {
        if let Some(idx) = state
            .bindings
            .iter()
            .position(|b| b.binding_id == active_id && b.driver == driver)
        {
            applied_live = apply_record_to_orca(
                &user_data_dir,
                &mut state.bindings[idx],
                Some(&override_entry),
            )
            .await?;
        }
    } else {
        let cmd_opt = Some(override_entry.command_override.as_str()).filter(|s| !s.is_empty());
        applied_live = apply_agent_launch_to_orca(
            &user_data_dir,
            &OrcaAgentApplyPayload {
                orca_agent_id: meta.orca_agent_id,
                command_path: cmd_opt,
                user_args: Some(override_entry.extra_args.as_str()),
                set_env: &override_entry.extra_env,
                remove_env: &[],
                reset_codex_to_system: false,
                reset_claude_to_system: false,
            },
        )?;
    }

    save_state(&state)?;
    emit_orca_binding_changed();
    build_switch_view(applied_live, binding_message_key(true))
}

pub async fn refresh_orca_binding_quota(binding_id: &str) -> Result<OrcaWorkspaceView, String> {
    let state = load_state();
    let record = state
        .bindings
        .iter()
        .find(|b| b.binding_id == binding_id && driver_meta(&b.driver).is_some())
        .cloned()
        .ok_or_else(|| "未找到指定的 Orca 绑定项".to_string())?;

    t3code_provider_bindings::refresh_bound_account_quota(&record.driver, &record.account_id)
        .await?;
    emit_orca_binding_changed();
    get_orca_workspace()
}

pub fn read_orca_native_settings() -> Result<OrcaNativeSettingsView, String> {
    let user_data_dir = default_user_data_dir()?;
    let (orca_running, _, conn) = resolve_running_state(&user_data_dir);
    let exe = detect_executable();
    let state = load_state();
    let (surface, default_agent, ui_language) =
        read_effective_native_preferences(&user_data_dir, &state.native_prefs);

    Ok(OrcaNativeSettingsView {
        agent_default_surface: surface,
        default_tui_agent: default_agent,
        ui_language,
        runtime_connected: conn.is_some(),
        orca_running,
        orca_installed: exe.is_some() || user_data_dir.exists(),
        orca_executable_path: exe.map(|p| p.to_string_lossy().into_owned()),
        user_data_dir: user_data_dir.to_string_lossy().into_owned(),
    })
}

pub async fn save_orca_native_settings(
    patch: OrcaNativeSettingsPatch,
) -> Result<OrcaNativeSettingsView, String> {
    let _gate = reserve_orca_mutation().await?;
    tokio::task::spawn_blocking(move || {
        let user_data_dir = default_user_data_dir()?;
        let mut state = load_state();
        if let Some(ref surface) = patch.agent_default_surface {
            let norm = if surface == "terminal" {
                "terminal"
            } else {
                "chat"
            };
            state
                .native_prefs
                .insert("agentDefaultSurface".to_string(), norm.to_string());
        }
        if let Some(ref agent_opt) = patch.default_tui_agent {
            match agent_opt {
                Some(agent) if !agent.trim().is_empty() => {
                    state
                        .native_prefs
                        .insert("defaultTuiAgent".to_string(), agent.trim().to_string());
                }
                _ => {
                    state.native_prefs.remove("defaultTuiAgent");
                }
            }
        }
        if let Some(ref lang) = patch.ui_language {
            if !lang.trim().is_empty() {
                state
                    .native_prefs
                    .insert("uiLanguage".to_string(), lang.trim().to_string());
            }
        }
        save_state(&state)?;

        let default_agent_ref = patch.default_tui_agent.as_ref().map(|o| o.as_deref());
        let _ = update_native_settings(
            &user_data_dir,
            patch.agent_default_surface.as_deref(),
            default_agent_ref,
            patch.ui_language.as_deref(),
        )?;

        read_orca_native_settings()
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Launches or restarts the Orca desktop app, waits for its local runtime RPC socket to come up,
/// and immediately synchronizes all Cockpit-bound accounts (including multi-account rosters and
/// active defaults) into the live Orca instance.
pub async fn launch_or_restart_orca(
    restart_if_running: bool,
) -> Result<OrcaWorkspaceView, String> {
    let _gate = reserve_orca_mutation().await?;
    let user_data_dir = default_user_data_dir()?;
    let mut state = load_state();

    let account_id = active_codex_binding(&state).map(|binding| binding.account_id.clone());
    let config_updated = match account_id.as_deref() {
        Some(account_id) => {
            prepare_default_codex_for_orca(&mut state, account_id, None, true).await?
        }
        None => false,
    };

    let dir_for_launch = user_data_dir.clone();
    tokio::task::spawn_blocking(move || start_or_restart_orca(&dir_for_launch, restart_if_running))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| {
            if config_updated {
                format!("{} {error}", orca_message("orca.codexNative.updatedLaunchFailed"))
            } else {
                error
            }
        })?;

    let changed = sync_all_state_to_live_orca(&user_data_dir, &mut state, true).await;
    if config_updated {
        save_state(&state)?;
    } else if changed {
        let _ = save_state(&state);
    }
    emit_orca_binding_changed();

    let workspace = tokio::task::spawn_blocking(get_orca_workspace)
        .await
        .map_err(|error| error.to_string())??;
    let active = active_codex_binding(&state);
    if config_updated
        && (!workspace.runtime_connected || !active.is_some_and(|binding| {
            binding.applied_live && binding.orca_account_id.is_some() && binding.sync_error.is_none()
        }))
    {
        let details = active
            .and_then(|binding| binding.sync_error.as_deref())
            .unwrap_or_default();
        let message = orca_message("orca.codexNative.unconfirmed");
        return Err(format!("{message} {details}").trim_end().to_string());
    }
    Ok(workspace)
}

fn active_codex_binding(state: &PersistedOrcaState) -> Option<&PersistedOrcaBindingRecord> {
    let active_id = state.active_by_slot.get(DRIVER_CODEX)?;
    state.bindings.iter().find(|binding| {
        &binding.binding_id == active_id && binding.driver == DRIVER_CODEX
    })
}

fn check_codex_default_switch_consent(
    account_id: &str,
    remembered: bool,
    consent: Option<&OrcaCodexSwitchConsent>,
) -> Result<(), String> {
    if remembered || consent.is_some_and(|consent| consent.account_id == account_id) {
        Ok(())
    } else {
        Err(format!("ORCA_CODEX_DEFAULT_SWITCH_REQUIRED:{account_id}"))
    }
}

async fn prepare_default_codex_for_orca(
    state: &mut PersistedOrcaState,
    account_id: &str,
    consent: Option<&OrcaCodexSwitchConsent>,
    launching: bool,
) -> Result<bool, String> {
    if codex_instance::is_api_service_bind_account_id(account_id)
        || state.runtime_overrides.get(DRIVER_CODEX)
            .is_some_and(|runtime| !runtime.command_override.trim().is_empty())
    {
        return Ok(false);
    }

    let id = account_id.to_string();
    let system_home = tokio::task::spawn_blocking(move || {
        let system_home = dirs::home_dir()?.join(".codex");
        if !codex_system_home_has_custom_provider(&system_home) {
            return None;
        }
        let account = codex_account::load_account(&id)?;
        (!account.is_api_key_auth() && !account.is_agent_identity_auth() && !account.is_web_session_auth())
            .then_some(system_home)
    })
    .await
    .map_err(|error| error.to_string())?;
    let Some(system_home) = system_home else {
        return Ok(false);
    };
    if !launching {
        check_codex_default_switch_consent(account_id, state.remember_codex_default_switch, consent)?;
    }

    let updated = tokio::task::spawn_blocking(move || {
        if launching {
            resolve_executable()?;
        }
        set_system_codex_provider_to_openai(&system_home)
    })
    .await
    .map_err(|error| error.to_string())??;

    if updated && consent.is_some_and(|consent| consent.remember && consent.account_id == account_id) {
        state.remember_codex_default_switch = true;
    }
    Ok(updated)
}

pub(crate) fn list_orca_tray_summaries() -> Vec<T3CodeTrayProviderSummary> {
    let Ok(workspace) = get_orca_workspace() else {
        return Vec::new();
    };
    workspace
        .bindings
        .into_iter()
        .filter(|b| b.is_active_default)
        .map(|b| T3CodeTrayProviderSummary {
            instance_id: b.binding_id,
            driver: b.driver,
            display_name: b.display_name,
            bound_account_id: Some(b.bound_account_id),
            bound_account_email: Some(b.bound_account_email),
            bound_account_plan: Some(b.bound_account_plan),
            bound_is_api_service: b.bound_is_api_service,
            bound_updated_at: Some(b.bound_updated_at),
            windows: b.windows,
            quota_summary_groups: b.quota_summary_groups,
            provider_quota: b.provider_quota,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::orca::paths_and_process::default_user_data_dir_for;
    use crate::modules::orca::runtime_rpc::{
        apply_agent_launch_to_orca, patch_existing_orca_data_json, OrcaAgentApplyPayload,
    };
    use serde_json::json;

    #[test]
    fn user_data_dir_matches_orca_upstream_platform_conventions() {
        let home = PathBuf::from("/Users/tester");
        let mac = default_user_data_dir_for("macos", Some(&home), None, None, None).unwrap();
        assert_eq!(
            mac,
            PathBuf::from("/Users/tester/Library/Application Support/orca")
        );

        let app_data = PathBuf::from("C:\\Users\\tester\\AppData\\Roaming");
        let win = default_user_data_dir_for("windows", None, Some(&app_data), None, None).unwrap();
        assert_eq!(win, app_data.join("orca"));

        let linux = default_user_data_dir_for("linux", Some(&home), None, None, None).unwrap();
        assert_eq!(linux, PathBuf::from("/Users/tester/.config/orca"));

        let overridden = default_user_data_dir_for(
            "macos",
            Some(&home),
            None,
            None,
            Some("/custom/orca-profile"),
        )
        .unwrap();
        assert_eq!(overridden, PathBuf::from("/custom/orca-profile"));
    }

    #[test]
    fn only_supported_orca_drivers_have_slots() {
        assert_eq!(ALL_ORCA_DRIVERS.len(), 9);
        for driver in ["workbuddy", "workbuddy_ai"] {
            assert!(!ALL_ORCA_DRIVERS.contains(&driver));
            assert!(slot_key_for_driver(driver).is_none());
        }
        for &drv in ALL_ORCA_DRIVERS {
            let meta = driver_meta(drv).expect("driver meta");
            assert_eq!(meta.driver, drv);
            assert!(!meta.orca_agent_id.is_empty());
        }
        assert_eq!(
            slot_key_for_driver("codebuddy"),
            Some("codebuddy".to_string())
        );
        assert_eq!(
            slot_key_for_driver("codebuddy_cn"),
            Some("codebuddy".to_string())
        );
    }

    #[tokio::test]
    async fn orca_rejects_workbuddy_account_bindings_and_runtime_overrides() {
        for driver in ["workbuddy", "workbuddy_ai"] {
            let expected = format!("不支持的 Orca 关联平台: {driver}");
            assert_eq!(
                add_orca_provider_account(driver, "account", None)
                    .await
                    .err()
                    .as_deref(),
                Some(expected.as_str())
            );
            assert_eq!(
                update_orca_agent_runtime(driver, String::new(), String::new(), Vec::new())
                    .await
                    .err()
                    .as_deref(),
                Some(expected.as_str())
            );
        }
    }

    #[test]
    fn codex_custom_provider_uses_the_isolated_launch_path() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("config.toml");
        assert!(!codex_system_home_has_custom_provider(temp.path()));
        for (config, expected) in [
            ("model_provider = \"codex_local_access\"\n", true),
            ("model_provider = \"openai\"\n", false),
            (
                "[profiles.custom]\nmodel_provider = \"codex_local_access\"\n",
                false,
            ),
        ] {
            fs::write(&file, config).unwrap();
            assert_eq!(codex_system_home_has_custom_provider(temp.path()), expected);
            assert_eq!(fs::read_to_string(&file).unwrap(), config);
        }
        assert!(codex_registration_requires_isolated_launch(
            "Orca cannot add a Codex OAuth account while ~/.codex/config.toml pins the custom provider \"codex_local_access\"."
        ));
        assert!(!codex_registration_requires_isolated_launch(
            "Codex credentials are invalid"
        ));
    }

    #[test]
    fn codex_provider_update_only_changes_the_top_level_value() {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("config.toml");
        let auth = home.path().join("auth.json");
        let original = "model_provider = 'codex_local_access' # active provider\nmodel = 'gpt-5'\n\n[profiles.local]\nmodel_provider = 'codex_local_access'\n";
        fs::write(&config, original).unwrap();
        fs::write(&auth, "existing credentials").unwrap();

        assert!(set_system_codex_provider_to_openai(home.path()).unwrap());
        assert_eq!(
            fs::read_to_string(&config).unwrap(),
            original.replacen("'codex_local_access'", "\"openai\"", 1),
        );
        assert_eq!(fs::read_to_string(&auth).unwrap(), "existing credentials");
        assert!(!set_system_codex_provider_to_openai(home.path()).unwrap());

        fs::write(&config, original).unwrap();
        assert!(set_system_codex_provider_to_openai(home.path()).unwrap());
        assert!(!codex_system_home_has_custom_provider(home.path()));
    }

    #[test]
    fn default_codex_switch_requires_consent_for_the_exact_account() {
        let mut consent = OrcaCodexSwitchConsent { account_id: "a".into(), remember: false };
        assert_eq!(
            check_codex_default_switch_consent("a", false, None).unwrap_err(),
            "ORCA_CODEX_DEFAULT_SWITCH_REQUIRED:a"
        );
        assert!(check_codex_default_switch_consent("a", false, Some(&consent)).is_ok());
        consent.remember = true;
        assert!(check_codex_default_switch_consent("b", false, Some(&consent)).is_err());
        assert!(check_codex_default_switch_consent("b", true, None).is_ok());
    }

    #[test]
    fn legacy_binding_success_is_not_a_confirmed_live_sync() {
        let state: PersistedOrcaState = serde_json::from_value(json!({
            "bindings": [{
                "bindingId": "old",
                "driver": "codex",
                "accountId": "account",
                "accountEmail": "account@example.test",
                "updatedAt": 1,
                "appliedLive": true
            }],
            "activeBySlot": {"codex": "old"}
        }))
        .unwrap();
        assert_eq!(
            state.active_by_slot.get("codex").map(String::as_str),
            Some("old")
        );
        assert!(!state.bindings[0].applied_live);
        assert!(state.bindings[0].sync_error.is_none());
    }

    #[test]
    fn offline_sqlite_profile_ignores_old_json_launch_settings() {
        let temp = tempfile::tempdir().unwrap();
        let profile = temp.path().join("profiles/local-default");
        fs::create_dir_all(&profile).unwrap();
        fs::File::create(profile.join("profile-state.db")).unwrap();
        let old_json = temp.path().join("orca-data.json");
        let original = r#"{"settings":{"agentCmdOverrides":{"grok":"old-command"}}}"#;
        fs::write(&old_json, original).unwrap();
        let applied = apply_agent_launch_to_orca(
            temp.path(),
            &OrcaAgentApplyPayload {
                orca_agent_id: "grok",
                command_path: Some("new-command"),
                user_args: None,
                set_env: &[],
                remove_env: &[],
                reset_codex_to_system: false,
                reset_claude_to_system: false,
            },
        )
        .unwrap();
        assert!(!applied);
        assert_eq!(fs::read_to_string(old_json).unwrap(), original);
    }

    #[test]
    fn offline_orca_data_patch_preserves_existing_state_and_skips_uninitialized_dir() {
        let temp = tempfile::tempdir().expect("tempdir");
        let written = patch_existing_orca_data_json(temp.path(), |s| {
            s.insert("agentDefaultSurface".to_string(), json!("chat"));
        })
        .unwrap();
        assert!(!written);
        assert!(!temp.path().join("orca-data.json").exists());

        let initial = json!({
            "schemaVersion": 42,
            "repos": [{"id": "repo-1"}],
            "settings": {
                "theme": "dark",
                "activeCodexManagedAccountId": "old-id",
                "agentDefaultEnv": {
                    "codex": {
                        "OLD_PROXY": "http://127.0.0.1:9999",
                        "KEEP_ME": "yes"
                    }
                }
            }
        });
        fs::write(
            temp.path().join("orca-data.json"),
            serde_json::to_string_pretty(&initial).unwrap(),
        )
        .unwrap();

        let applied_live = apply_agent_launch_to_orca(
            temp.path(),
            &OrcaAgentApplyPayload {
                orca_agent_id: "codex",
                command_path: Some("/tmp/cockpit/run-codex"),
                user_args: Some("--full-auto"),
                set_env: &[OrcaEnvVar {
                    name: "CODEX_HOME".to_string(),
                    value: "/tmp/cockpit/codex-home".to_string(),
                }],
                remove_env: &["OLD_PROXY".to_string()],
                reset_codex_to_system: true,
                reset_claude_to_system: false,
            },
        )
        .unwrap();
        assert!(!applied_live);

        let updated: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(temp.path().join("orca-data.json")).unwrap())
                .unwrap();
        assert_eq!(updated["schemaVersion"], json!(42));
        assert_eq!(updated["repos"][0]["id"], json!("repo-1"));
        assert_eq!(updated["settings"]["theme"], json!("dark"));
        assert!(updated["settings"]["activeCodexManagedAccountId"].is_null());
        assert_eq!(
            updated["settings"]["agentCmdOverrides"]["codex"],
            json!("/tmp/cockpit/run-codex")
        );
        assert_eq!(
            updated["settings"]["agentDefaultArgs"]["codex"],
            json!("--full-auto")
        );
        assert_eq!(
            updated["settings"]["agentDefaultEnv"]["codex"]["CODEX_HOME"],
            json!("/tmp/cockpit/codex-home")
        );
        assert_eq!(
            updated["settings"]["agentDefaultEnv"]["codex"]["KEEP_ME"],
            json!("yes")
        );
        assert!(updated["settings"]["agentDefaultEnv"]["codex"]
            .get("OLD_PROXY")
            .is_none());
    }
}
