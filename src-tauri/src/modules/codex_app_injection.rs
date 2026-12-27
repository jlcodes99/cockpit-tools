//! Codex/ChatGPT renderer 的 Cockpit Tools 额度显示与语音创建接入。
//!
//! 以下注入共用同一套 loopback CDP 通道：
//! - API 服务绑定：底栏自适应胶囊中的额度、会话输出速度与缓存命中率；
//! - DeepSeek 账号绑定（网关列出 / CDP 注入 / 直连官方）：该账号的余额。
//! - API 服务及混合模型路由：前端语音创建请求转入实例网关。
//!
//! 该模块只连接实例自己的 loopback CDP 端口，不修改官方 app.asar，
//! 也不修改官方额度或速度逻辑。输出速度与缓存命中率在后台读取真实请求记录，
//! 严格关联当前聊天、实例、API Key、所选模型与速度档位。

#[path = "codex_app_injection_acp.rs"]
mod acp;

#[path = "codex_app_injection_recent_account.rs"]
mod recent_account;

#[path = "codex_app_injection_usage.rs"]
mod usage;

#[path = "codex_app_injection_output_speed.rs"]
mod output_speed;

#[path = "codex_app_injection_dialog_data.rs"]
pub(super) mod dialog_data;
#[path = "codex_app_injection_remote.rs"]
mod remote_view;

pub(crate) fn remote_key_session_metrics(conn: &rusqlite::Connection, key: &str,
    query: &crate::modules::codex_remote_service::KeyQuery) -> Result<serde_json::Value, String> {
    output_speed::key_session_metrics(conn,key,query.thread_id.as_deref().ok_or("session requires threadId")?,
        query.instance_id.as_deref(),query.installation_id.as_deref(),query.model.as_deref(),query.service_tier.as_deref())
}

#[path = "codex_app_injection_pool.rs"]
mod pool;

#[path = "codex_app_injection_live.rs"]
mod live;

#[path = "codex_app_injection_binding.rs"]
mod binding;

#[path = "codex_app_injection_transport.rs"]
mod transport;

#[path = "codex_app_injection_profile.rs"]
mod profile;

#[path = "codex_app_injection_diagnostics.rs"]
mod diagnostics;

#[path = "codex_app_injection_resume.rs"]
mod resume;
#[path = "codex_app_injection_wakeup.rs"]
pub(crate) mod wakeup;
#[path = "codex_quota_resume.rs"]
pub(crate) mod quota_resume;
pub(crate) use resume::{
    capture_desktop_resume_anchor, capture_quota_switch, finish_quota_switch,
    clear_desktop_resume_retry, retry_desktop_resume,
    schedule_desktop_quota_recovery, observe_desktop_recovery, run_active_desktop_recovery, run_desktop_resume, schedule_desktop_resume,
    take_pending as cancel_pending_resume, DesktopResumeAnchor,
};

#[path = "codex_app_injection_activity.rs"]
mod activity;
pub(crate) use activity::{
    capture_active_desktop_threads, capture_before_desktop_stop, capture_before_profile_switch,
    capture_default_desktop_thread,
    capture_desktop_thread_for_guardian_repair, default_desktop_activity, desktop_composers_clear,
    record_after_desktop_stop, reload_extensions, reopen_desktop_thread_after_switch,
    DesktopActivity, DesktopStop,
};

use crate::commands::codex::{
    codex_model_provider_deepseek_balance_url, query_deepseek_balance_snapshot,
    DeepSeekBalanceSnapshot,
};
use crate::models::codex::CodexAccount;
use crate::models::t3code::{T3CodeQuotaRemaining, T3CodeQuotaWindowView};
use crate::modules::{
    app_lifecycle, codex_account, codex_local_access, codex_quota, config, i18n, logger,
};
use futures_util::{SinkExt, StreamExt};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::net::{IpAddr, TcpListener};
use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, UNIX_EPOCH};
#[cfg(not(target_os = "macos"))]
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use tauri::AppHandle;
use tokio::task::JoinSet;
use tokio::time::{timeout, Duration};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use toml_edit::Document;

const CDP_CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const INJECTION_INTERVAL: Duration = Duration::from_secs(2);
const QUOTA_REFRESH_INTERVAL: Duration = Duration::from_secs(15);
/// DeepSeek 余额变化很慢，保持较长的刷新间隔，避免无谓的上游请求。
const DEEPSEEK_BALANCE_REFRESH_INTERVAL: Duration = Duration::from_secs(60);
const DEEPSEEK_BALANCE_QUERY_TIMEOUT: Duration = Duration::from_secs(8);
/// 绑定账号有变更（模型列表、接入方式等）时最多延迟这么久生效，避免每 2 秒读取账号文件。
const BOUND_PROVIDER_CACHE_TTL: Duration = Duration::from_secs(15);
/// 页面读不到当前模型时，用实例 config.toml 兜底刷新的最小间隔，避免每轮都读文件。
const MODEL_RESYNC_INTERVAL: Duration = Duration::from_secs(10);
/// 新文档脚本按「脚本种类 | CDP target」记录，同一实例可同时运行多套注入。
const QUOTA_SCRIPT_KIND: &str = "api-service-quota";
const DEEPSEEK_MODEL_SCRIPT_KIND: &str = "deepseek-model-picker";
const DEEPSEEK_BALANCE_SCRIPT_KIND: &str = "deepseek-balance";
const VOICE_SCRIPT_KIND: &str = "voice-create";
const AUTH_DIAGNOSTIC_INTERVAL: Duration = Duration::from_secs(5);
const AUTH_NETWORK_DIAGNOSTIC_INTERVAL: Duration = Duration::from_secs(30);
const AUTH_SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(1);
const AUTH_NETWORK_CAPTURE_WINDOW: Duration = Duration::from_secs(4);
const AUTH_NETWORK_BODY_PREVIEW_LIMIT: usize = 4096;

#[derive(Debug, Clone)]
pub struct CodexAppInjectionLaunch {
    pub args: Vec<String>,
    pub port: Option<u16>,
}

struct InjectionRuntime {
    task: tauri::async_runtime::JoinHandle<()>,
}

struct AuthDiagnosticRuntime {
    task: tauri::async_runtime::JoinHandle<()>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AppServerDiagnosticObservation {
    pids: Vec<u32>,
    sockets: String,
    stdio: String,
    auth_file: String,
}

fn runtimes() -> &'static Mutex<HashMap<String, InjectionRuntime>> {
    static RUNTIMES: OnceLock<Mutex<HashMap<String, InjectionRuntime>>> = OnceLock::new();
    RUNTIMES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn auth_diagnostic_runtimes() -> &'static Mutex<HashMap<String, AuthDiagnosticRuntime>> {
    static RUNTIMES: OnceLock<Mutex<HashMap<String, AuthDiagnosticRuntime>>> = OnceLock::new();
    RUNTIMES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn profile_key(profile_dir: &Path) -> String {
    fs::canonicalize(profile_dir)
        .unwrap_or_else(|_| profile_dir.to_path_buf())
        .to_string_lossy()
        .trim()
        .to_ascii_lowercase()
}

fn reserve_cdp_port() -> Result<u16, String> {
    TcpListener::bind("127.0.0.1:0")
        .map_err(|error| format!("分配 Codex CDP 端口失败: {}", error))?
        .local_addr()
        .map(|address| address.port())
        .map_err(|error| format!("读取 Codex CDP 端口失败: {}", error))
}

fn is_debug_arg(value: &str, name: &str) -> bool {
    value == name || value.starts_with(&format!("{}=", name))
}

pub fn build_launch_args(
    existing: &[String],
    enabled: bool,
) -> Result<CodexAppInjectionLaunch, String> {
    if !enabled {
        return Ok(CodexAppInjectionLaunch {
            args: existing.to_vec(),
            port: None,
        });
    }

    let mut args = Vec::with_capacity(existing.len() + 2);
    let mut skip_next = false;
    for value in existing {
        if skip_next {
            skip_next = false;
            continue;
        }
        if is_debug_arg(value, "--remote-debugging-port")
            || is_debug_arg(value, "--remote-debugging-address")
        {
            if value == "--remote-debugging-port" || value == "--remote-debugging-address" {
                skip_next = true;
            }
            continue;
        }
        args.push(value.clone());
    }

    let port = reserve_cdp_port()?;
    args.push("--remote-debugging-address=127.0.0.1".to_string());
    args.push(format!("--remote-debugging-port={}", port));
    Ok(CodexAppInjectionLaunch {
        args,
        port: Some(port),
    })
}

pub fn enabled_for_app() -> bool {
    config::get_user_config().codex_app_ui_injection_enabled
}

/// 只读诊断用于排障与官方明确的设备限制反馈；页面信号不产生账号认证状态。
fn auth_diagnostics_enabled(bind_account_id: Option<&str>) -> bool {
    observed_oauth_account_id(bind_account_id).is_some()
}

pub fn supports_bind_account(bind_account_id: Option<&str>) -> bool {
    bind_account_id.is_some_and(crate::modules::codex_instance::is_api_service_bind_account_id)
}

/// 绑定账号是否选择了「CDP 注入」（官方 DeepSeek 与第三方供应商同一语义）。
pub fn bind_uses_cdp_model_injection(bind_account_id: Option<&str>) -> bool {
    let Some(bind) = bind_account_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return false;
    };
    if crate::modules::codex_instance::is_api_service_bind_account_id(bind) {
        return false;
    }
    let account_id = crate::modules::codex_instance::parse_provider_gateway_bind_account_id(bind)
        .unwrap_or_else(|| bind.to_string());
    crate::modules::codex_account::load_account(&account_id).is_some_and(|account| {
        crate::modules::codex_account::account_uses_cdp_model_injection(&account)
    })
}

/// 绑定账号（含 `__provider_gateway__:` 前缀）对应的 API Key 供应商账号。
fn bound_api_key_account(bind_account_id: Option<&str>) -> Option<CodexAccount> {
    let account_id = bind_account_id_value(bind_account_id)?;
    let account = crate::modules::codex_account::load_account(&account_id)?;
    account.is_api_key_auth().then_some(account)
}

/// 绑定账号（含 `__provider_gateway__:` 前缀）对应的 DeepSeek 账号。
///
/// DeepSeek 的余额注入与接入方式无关：网关列出、CDP 注入、直连官方都要显示，
/// 因此这里只解析绑定账号本身，不看 `api_instance_access_mode`。
fn deepseek_bound_account(bind_account_id: Option<&str>) -> Option<CodexAccount> {
    let account_id = bind_account_id_value(bind_account_id)?;
    let account = crate::modules::codex_account::load_account(&account_id)?;
    crate::modules::codex_account::is_deepseek_account(&account).then_some(account)
}

/// DeepSeek 余额接口地址；非官方 host（第三方中转）返回 `None`，此时不注入余额。
fn deepseek_balance_endpoint(account: &CodexAccount) -> Option<String> {
    let base_url = account
        .api_base_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())?;
    codex_model_provider_deepseek_balance_url(base_url)
        .ok()
        .flatten()
}

fn bind_uses_deepseek_balance_injection(bind_account_id: Option<&str>) -> bool {
    deepseek_bound_account(bind_account_id)
        .is_some_and(|account| deepseek_balance_endpoint(&account).is_some())
}

pub fn should_enable_injection(bind_account_id: Option<&str>) -> bool {
    (enabled_for_app() && supports_bind_account(bind_account_id))
        || (enabled_for_app() && bound_api_key_account(bind_account_id)
            .is_some_and(|account| codex_account::acp_source(&account).is_some()
                || crate::modules::codex_remote_service::account_statusline(&account).is_some()
                || crate::modules::codex_remote_service::for_routing_account(&account).is_some()))
        || bind_uses_cdp_model_injection(bind_account_id)
        || (enabled_for_app() && bind_uses_deepseek_balance_injection(bind_account_id))
}

/// API 服务订阅提示、可选增强、认证观察、额度与模型适配共用实例的 loopback CDP。
pub fn should_enable_cdp(bind_account_id: Option<&str>) -> bool {
    supports_bind_account(bind_account_id)
        || auth_diagnostics_enabled(bind_account_id)
        || should_enable_injection(bind_account_id)
        || crate::modules::codex_app_enhancements::enabled()
}

fn observed_oauth_account_id(bind_account_id: Option<&str>) -> Option<String> {
    let bind = bind_account_id?.trim();
    if bind.is_empty() || crate::modules::codex_instance::is_api_service_bind_account_id(bind) {
        return None;
    }
    let account_id = crate::modules::codex_instance::parse_provider_gateway_bind_account_id(bind)
        .unwrap_or_else(|| bind.to_string());
    let account = codex_account::load_account(&account_id)?;
    if account.is_api_key_auth() {
        account.bound_oauth_account_id
    } else if account.is_agent_identity_auth() || account.is_web_session_auth() {
        None
    } else {
        Some(account.id)
    }
}

/// 当前 profile 的官方 OAuth 身份核对结果。
///
/// `Matched` 才允许把 CDP 页面状态写回本地账号；`Mismatched` 和 `Unknown`
/// 只用于诊断，避免 profile 串号或落盘尚未完成时污染账号状态。
#[derive(Debug, Clone, PartialEq, Eq)]
enum ProfileOAuthIdentityObservation {
    Matched {
        account_id: String,
        observed: crate::modules::codex_account::CodexOfficialOAuthIdentity,
    },
    Mismatched {
        account_id: String,
        observed: crate::modules::codex_account::CodexOfficialOAuthIdentity,
    },
    Unknown {
        account_id: Option<String>,
        reason: &'static str,
    },
}

/// 在阻塞线程读取官方 auth.json/Keychain，避免认证存储访问卡住 Tokio 任务。
async fn observe_profile_oauth_identity(
    profile_dir: PathBuf,
    bind_account_id: Option<String>,
    gate: std::sync::Arc<tokio::sync::Semaphore>,
) -> ProfileOAuthIdentityObservation {
    let fallback_account_id = bind_account_id.as_deref().and_then(|bind| {
        if bind.is_empty() || crate::modules::codex_instance::is_api_service_bind_account_id(bind) {
            return None;
        }
        Some(
            crate::modules::codex_instance::parse_provider_gateway_bind_account_id(bind)
                .unwrap_or_else(|| bind.to_string()),
        )
    });
    let Ok(permit) = gate.try_acquire_owned() else {
        return ProfileOAuthIdentityObservation::Unknown {
            account_id: fallback_account_id,
            reason: "official_identity_read_in_progress",
        };
    };
    let result = timeout(
        CDP_CONNECT_TIMEOUT,
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let Some(account_id) = observed_oauth_account_id(bind_account_id.as_deref()) else {
                return ProfileOAuthIdentityObservation::Unknown {
                    account_id: None,
                    reason: "no_oauth_binding",
                };
            };
            let Some(account) = codex_account::load_account(&account_id) else {
                return ProfileOAuthIdentityObservation::Unknown {
                    account_id: Some(account_id),
                    reason: "local_account_missing",
                };
            };
            let Some(identity) = codex_account::read_official_oauth_identity(&profile_dir) else {
                return ProfileOAuthIdentityObservation::Unknown {
                    account_id: Some(account_id),
                    reason: "official_identity_unavailable",
                };
            };
            match codex_account::compare_official_oauth_identity(&identity, &account) {
                codex_account::CodexOfficialOAuthIdentityMatch::Matched => {
                    ProfileOAuthIdentityObservation::Matched {
                        account_id,
                        observed: identity,
                    }
                }
                codex_account::CodexOfficialOAuthIdentityMatch::Mismatched => {
                    ProfileOAuthIdentityObservation::Mismatched {
                        account_id,
                        observed: identity,
                    }
                }
                codex_account::CodexOfficialOAuthIdentityMatch::Unknown => {
                    ProfileOAuthIdentityObservation::Unknown {
                        account_id: Some(account_id),
                        reason: "official_identity_incomplete",
                    }
                }
            }
        }),
    )
    .await;

    match result {
        Ok(Ok(observation)) => observation,
        _ => ProfileOAuthIdentityObservation::Unknown {
            account_id: fallback_account_id,
            reason: "official_identity_read_timeout",
        },
    }
}

fn bind_account_id_value(bind_account_id: Option<&str>) -> Option<String> {
    let bind = bind_account_id
        .map(str::trim)
        .filter(|value| !value.is_empty())?;
    if crate::modules::codex_instance::is_api_service_bind_account_id(bind) {
        return None;
    }
    Some(
        crate::modules::codex_instance::parse_provider_gateway_bind_account_id(bind)
            .unwrap_or_else(|| bind.to_string()),
    )
}

fn remote_debugging_port_from_command_line(command_line: &str) -> Option<u16> {
    let mut tokens = command_line.split_whitespace();
    while let Some(token) = tokens.next() {
        let token = token.trim_matches(['"', '\'']);
        if token == "--remote-debugging-port" {
            return tokens
                .next()
                .map(|value| value.trim_matches(['"', '\'']))
                .and_then(|value| value.parse::<u16>().ok())
                .filter(|port| *port > 0);
        }
        if let Some(value) = token.strip_prefix("--remote-debugging-port=") {
            return value
                .trim_matches(['"', '\''])
                .parse::<u16>()
                .ok()
                .filter(|port| *port > 0);
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn remote_debugging_port_for_pid(pid: u32) -> Option<u16> {
    let output = Command::new("ps")
        .args(["-ww", "-p", &pid.to_string(), "-o", "command="])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    remote_debugging_port_from_command_line(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(not(target_os = "macos"))]
fn remote_debugging_port_for_pid(pid: u32) -> Option<u16> {
    let pid = Pid::from_u32(pid);
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::OnlyIfNotSet),
    );
    let command_line = system
        .process(pid)?
        .cmd()
        .iter()
        .map(|value| value.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ");
    remote_debugging_port_from_command_line(&command_line)
}

pub fn restore_running_profiles(app: AppHandle) -> Result<usize, String> {
    let store = crate::modules::codex_instance::load_instance_store()?;
    let default_dir = crate::modules::codex_instance::get_default_codex_home()?;
    let process_entries = crate::modules::process::collect_codex_process_entries();
    let mut candidates = Vec::new();

    if store.default_settings.launch_mode == crate::models::InstanceLaunchMode::App
        && should_enable_cdp(store.default_settings.bind_account_id.as_deref())
    {
        if let Some(pid) = crate::modules::process::resolve_codex_pid_from_entries(
            store.default_settings.last_pid,
            None,
            &process_entries,
        ) {
            candidates.push((
                "__default__".to_string(),
                default_dir,
                pid,
                store.default_settings.bind_account_id.clone(),
            ));
        }
    }

    for instance in store.instances {
        if instance.launch_mode != crate::models::InstanceLaunchMode::App
            || !should_enable_cdp(instance.bind_account_id.as_deref())
        {
            continue;
        }
        let Some(pid) = crate::modules::process::resolve_codex_pid_from_entries(
            instance.last_pid,
            Some(&instance.user_data_dir),
            &process_entries,
        ) else {
            continue;
        };
        candidates.push((
            instance.id,
            PathBuf::from(instance.user_data_dir),
            pid,
            instance.bind_account_id,
        ));
    }

    let mut restored = 0;
    for (instance_id, profile_dir, pid, bind_account_id) in candidates {
        let Some(port) = remote_debugging_port_for_pid(pid) else {
            if should_enable_cdp(bind_account_id.as_deref()) {
                logger::log_codex_auth_diagnostic(&format!(
                    "[Codex Auth CDP] restore_skipped: instance_id={}, pid={}, reason=missing_remote_debugging_port",
                    instance_id, pid
                ));
            }
            continue;
        };
        let injection_enabled =
            should_enable_profile_injection(&profile_dir, bind_account_id.as_deref());
        start_for_profile(
            app.clone(),
            instance_id.clone(),
            profile_dir,
            Some(port),
            bind_account_id.clone(),
        );
        restored += 1;
        logger::log_codex_auth_diagnostic(&format!(
            "[Codex Auth CDP] restored_running_instance: instance_id={}, pid={}, port={}, injection_enabled={}, auth_diagnostics_enabled={}",
            instance_id,
            pid,
            port,
            injection_enabled,
            auth_diagnostics_enabled(bind_account_id.as_deref()),
        ));
    }

    Ok(restored)
}

pub fn stop_for_profile(profile_dir: &Path) {
    crate::modules::codex_app_enhancements::stop_for_profile(profile_dir);
    stop_auth_diagnostics_for_profile(profile_dir);
    stop_injection_for_profile(profile_dir);
}

fn stop_injection_for_profile(profile_dir: &Path) {
    let key = profile_key(profile_dir);
    if let Ok(mut items) = runtimes().lock() {
        if let Some(runtime) = items.remove(&key) {
            runtime.task.abort();
        }
    }
}

fn stop_auth_diagnostics_for_profile(profile_dir: &Path) {
    let key = profile_key(profile_dir);
    if let Ok(mut items) = auth_diagnostic_runtimes().lock() {
        if let Some(runtime) = items.remove(&key) {
            runtime.task.abort();
        }
    }
}

pub fn stop_all() {
    crate::modules::codex_app_enhancements::stop_all();
    if let Ok(mut items) = runtimes().lock() {
        for (_, runtime) in items.drain() {
            runtime.task.abort();
        }
    }
    if let Ok(mut items) = auth_diagnostic_runtimes().lock() {
        for (_, runtime) in items.drain() {
            runtime.task.abort();
        }
    }
}

fn start_auth_diagnostics_for_profile(
    app: AppHandle,
    instance_id: &str,
    profile_dir: &Path,
    port: u16,
    bind_account_id: Option<&str>,
) {
    stop_auth_diagnostics_for_profile(profile_dir);
    let key = profile_key(profile_dir);
    let instance_id = instance_id.to_string();
    let profile_key_for_task = key.clone();
    let profile_dir_for_task = profile_dir.to_path_buf();
    let bind_account_id = bind_account_id.map(str::to_string);
    let task = tauri::async_runtime::spawn(async move {
        logger::log_codex_auth_diagnostic(&format!(
            "[Codex Auth Diagnostic] started: instance_id={}, profile={}, port={}, bind_account_id={}",
            instance_id,
            profile_key_for_task,
            port,
            bind_account_id.as_deref().unwrap_or(""),
        ));
        run_auth_diagnostic_loop(
            app,
            instance_id,
            profile_key_for_task,
            profile_dir_for_task,
            port,
            bind_account_id,
        )
        .await;
    });
    if let Ok(mut items) = auth_diagnostic_runtimes().lock() {
        items.insert(key, AuthDiagnosticRuntime { task });
    }
}

pub fn start_for_profile(
    app: AppHandle,
    instance_id: String,
    profile_dir: PathBuf,
    port: Option<u16>,
    bind_account_id: Option<String>,
) {
    start_profile(app, instance_id, profile_dir, port, bind_account_id, false);
}

/// Only the unified launch transaction may arm first-document adaptation.
pub fn start_for_launched_profile(
    app: AppHandle,
    instance_id: String,
    profile_dir: PathBuf,
    port: Option<u16>,
    bind_account_id: Option<String>,
) {
    start_profile(app, instance_id, profile_dir, port, bind_account_id, true);
}

fn start_profile(
    app: AppHandle,
    instance_id: String,
    profile_dir: PathBuf,
    port: Option<u16>,
    bind_account_id: Option<String>,
    fresh_launch: bool,
) {
    let Some(port) = port else { return };
    crate::modules::codex_app_enhancements::start_for_profile(
        profile_dir.clone(),
        instance_id.clone(),
        port,
        fresh_launch,
        bind_account_id
            .as_deref()
            .is_some_and(crate::modules::codex_instance::is_api_service_bind_account_id),
    );
    if auth_diagnostics_enabled(bind_account_id.as_deref()) {
        start_auth_diagnostics_for_profile(
            app.clone(),
            &instance_id,
            &profile_dir,
            port,
            bind_account_id.as_deref(),
        );
    }
    if !should_enable_profile_injection(&profile_dir, bind_account_id.as_deref()) {
        return;
    }
    stop_injection_for_profile(&profile_dir);
    let key = profile_key(&profile_dir);
    let task_profile = profile_dir.clone();
    let task_bind = bind_account_id.clone();
    let task = tauri::async_runtime::spawn(async move {
        run_injection_loop(app, instance_id, task_profile, port, task_bind).await;
    });
    if let Ok(mut items) = runtimes().lock() {
        items.insert(key, InjectionRuntime { task });
    }
}

#[derive(Debug, Clone)]
struct ProfileGatewayConfig {
    base_url: String,
    api_key: String,
    provider_name: String,
    managed_voice: bool,
}

fn read_profile_gateway_config(profile_dir: &Path) -> Option<ProfileGatewayConfig> {
    profile::read_profile(profile_dir).ok()?.gateway
}

pub(super) fn profile_uses_api_key(profile_dir: &Path, key: &str) -> bool {
    read_profile_gateway_config(profile_dir).is_some_and(|gateway| gateway.api_key == key)
}

fn should_enable_profile_injection(profile_dir: &Path, bind_account_id: Option<&str>) -> bool {
    if should_enable_injection(bind_account_id) {
        return true;
    }
    if !enabled_for_app() {
        return false;
    }
    match codex_local_access::profile_uses_mixed_model_gateway(profile_dir) {
        Ok(enabled) => enabled,
        Err(_) => {
            logger::log_warn("[Codex Voice] 无法读取实例的混合模型路由状态，未启动语音接入");
            false
        }
    }
}

fn voice_injection_script(
    profile_dir: &Path,
    bind_account_id: Option<&str>,
) -> Result<Option<String>, String> {
    if !enabled_for_app() {
        return Ok(None);
    }
    if !supports_bind_account(bind_account_id)
        && !codex_local_access::profile_uses_mixed_model_gateway(profile_dir)
            .map_err(|_| "无法读取实例的混合模型路由状态".to_string())?
    {
        return Ok(None);
    }
    let gateway = read_profile_gateway_config(profile_dir)
        .ok_or_else(|| "无法读取实例网关配置".to_string())?;
    if !gateway.managed_voice {
        return Ok(None);
    }
    let mut endpoint =
        reqwest::Url::parse(&gateway.base_url).map_err(|_| "实例网关地址无效".to_string())?;
    if !matches!(endpoint.scheme(), "http" | "https")
        || !endpoint.username().is_empty()
        || endpoint.password().is_some()
        || endpoint.query().is_some()
        || endpoint.fragment().is_some()
        || endpoint.path().trim_end_matches('/') != "/v1"
    {
        return Ok(None);
    }
    endpoint.set_path("/v1/live");
    let config_json =
        json!({ "endpoint": endpoint.as_str(), "apiKey": gateway.api_key }).to_string();
    Ok(Some(
        VOICE_INSTALL_SCRIPT.replace("__COCKPIT_VOICE_CONFIG__", &config_json),
    ))
}

const VOICE_INSTALL_SCRIPT: &str = r#"(() => {
  if (location.protocol !== "app:" || location.host !== "-" || typeof MessagePort === "undefined") return false;
  const key = Symbol.for("cockpit.voice.transport");
  if (globalThis[key]) return MessagePort.prototype.postMessage === globalThis[key];
  const config = __COCKPIT_VOICE_CONFIG__;
  const original = MessagePort.prototype.postMessage;
  const wrapper = function(...args) {
    const forward = () => Reflect.apply(original, this, args);
    const message = args[0];
    if (!Array.isArray(message) || message[0] !== "push") return forward();
    const operation = message[1];
    if (!Array.isArray(operation) || operation[0] !== "pipeline") return forward();
    const path = operation[2], params = operation[3];
    if (!Array.isArray(path) || path[path.length - 1] !== "fetch" || !Array.isArray(params)) return forward();
    const request = params[1];
    if (!request || typeof request !== "object" || String(request.method).toUpperCase() !== "POST" || typeof request.body !== "string") return forward();
    let headers;
    try { headers = new Headers(request.headers); } catch { return forward(); }
    const alpha = headers.get("OpenAI-Alpha") || "";
    if (!alpha.split(/[;,\s]+/).some(value => /^quicksilver=.+$/.test(value))) return forward();
    let body;
    try { body = JSON.parse(request.body); } catch { return forward(); }
    if (!body || typeof body.sdp !== "string" || !body.sdp.trim() || !body.session || typeof body.session !== "object" || Array.isArray(body.session)) return forward();
    const target = request.url;
    const validTarget = typeof target === "string" && target.startsWith("/") && !target.startsWith("//") && !/[\\#\u0000-\u0020\u007f]/.test(target);
    const allowed = new Set(["content-type", "openai-alpha", "thread-id", "session-id", "x-session-id", "voice-session-id", "x-codex-turn-metadata", "originator"]);
    const nextHeaders = {};
    headers.forEach((value, name) => { if (allowed.has(name.toLowerCase())) nextHeaders[name] = value; });
    nextHeaders.Authorization = "Bearer " + config.apiKey;
    // Let the gateway reject an invalid target without aborting the shared RPC connection.
    nextHeaders["X-Cockpit-Voice-Target"] = validTarget ? target : "";
    const nextRequest = { ...request, url: config.endpoint, headers: nextHeaders };
    delete nextRequest.expectedIdentity;
    const nextParams = params.slice(); nextParams[1] = nextRequest;
    const nextOperation = operation.slice(); nextOperation[3] = nextParams;
    const nextMessage = message.slice(); nextMessage[1] = nextOperation;
    const nextArgs = args.slice(); nextArgs[0] = nextMessage;
    return Reflect.apply(original, this, nextArgs);
  };
  MessagePort.prototype.postMessage = wrapper;
  globalThis[key] = wrapper;
  return true;
})()"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InjectionBadgeKind {
    Platform(&'static str),
    CodexQuota,
    GrokQuota,
    DeepSeekBalance,
}

impl InjectionBadgeKind {
    fn as_js_str(self) -> &'static str {
        match self {
            Self::Platform(platform) => platform,
            Self::CodexQuota => "codex",
            Self::GrokQuota => "grok",
            Self::DeepSeekBalance => "deepseek",
        }
    }
}

fn pool_model_platform(model: &str) -> Option<&'static str> {
    let lower = model.trim().to_ascii_lowercase();
    ["workbuddy", "antigravity"].into_iter().find(|platform| {
        lower.starts_with(&format!("{platform} · ")) || lower.split('/').any(|part| part == *platform)
    })
}

fn normalize_injection_model_slug(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if pool_model_platform(trimmed).is_some() {
        return Some(trimmed.to_owned());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("deepseek") {
        return Some(
            if lower.contains("vision") {
                "deepseek-v4-flash-vision-exp"
            } else if lower.contains("pro") {
                "deepseek-v4-pro"
            } else if lower.contains("v4.1") || lower.contains("v4-1") {
                "deepseek-flash"
            } else if lower.contains("v4-flash") || lower.contains("v4.flash") {
                "deepseek-v4-flash"
            } else {
                "deepseek-flash"
            }
            .to_string(),
        );
    }
    if lower.contains("grok") {
        for official in crate::modules::codex_account::GROK_CODEX_MODELS {
            let needle = official.to_ascii_lowercase();
            let compact = needle.replace('.', "");
            if lower.contains(&needle) || lower.replace('.', "").contains(&compact) {
                return Some((*official).to_string());
            }
        }
        return Some((*crate::modules::codex_account::GROK_CODEX_MODELS.first()?).to_string());
    }
    let slug = lower
        .split_whitespace()
        .next()
        .unwrap_or(&lower)
        .trim_matches(|ch: char| {
            !ch.is_ascii_alphanumeric() && ch != '-' && ch != '.' && ch != '_'
        });
    if slug.is_empty() {
        None
    } else {
        Some(slug.to_string())
    }
}

fn injection_badge_kind_for_model(model: Option<&str>) -> InjectionBadgeKind {
    let Some(model) = model.map(str::trim).filter(|value| !value.is_empty()) else {
        return InjectionBadgeKind::CodexQuota;
    };
    if let Some(platform) = pool_model_platform(model) {
        return InjectionBadgeKind::Platform(platform);
    }
    let lower = model.to_ascii_lowercase();
    if lower.contains("deepseek") {
        InjectionBadgeKind::DeepSeekBalance
    } else if lower.contains("grok") {
        InjectionBadgeKind::GrokQuota
    } else {
        InjectionBadgeKind::CodexQuota
    }
}

fn local_quota_url(base_url: &str) -> Result<reqwest::Url, String> {
    let mut url = reqwest::Url::parse(base_url.trim()).map_err(|_| "实例网关地址无效")?;
    if !matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")) {
        return Err("实例网关地址不是本机回环地址".into());
    }
    let path = url.path().trim_end_matches('/');
    let next_path = if path.ends_with("/v1") {
        format!("{}/cockpit/quota", path)
    } else {
        format!("{}/v1/cockpit/quota", path)
    };
    url.set_path(&next_path);
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

#[derive(Debug, Deserialize, Serialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
struct QuotaPlanSummary {
    plan: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    official: bool,
    count: i64,
    weekly_remaining_percent: Option<i64>,
    five_hour_remaining_percent: Option<i64>,
}

/// API 服务账号池里可查官方余额的 DeepSeek 账号汇总（按币种统计金额及贡献账号数）。
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct InjectionBalanceLine {
    currency: Option<String>,
    total_balance: f64,
    account_count: usize,
}

/// API 服务账号池里的 Grok 共享额度或旧 GrokBuild 额度。
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct InjectionGrokQuotaLine {
    product: String,
    count: i64,
    remaining_percent: i64,
}

#[derive(Debug, Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
struct QuotaResponse {
    resume_ready: Option<bool>,
    resume_reset_at: Option<i64>,
    #[serde(default)]
    remote: Option<Value>,
    weekly_remaining_percent: Option<i64>,
    five_hour_remaining_percent: Option<i64>,
    weekly_capacity_percent: Option<i64>,
    five_hour_capacity_percent: Option<i64>,
    account_count: Option<i64>,
    available_account_count: Option<i64>,
    abnormal_account_count: Option<i64>,
    cooldown_account_count: Option<i64>,
    #[serde(default)]
    plans: Vec<QuotaPlanSummary>,
    #[serde(default)]
    acp_pools: Vec<Value>,
    #[serde(default)]
    provider_quotas: Vec<crate::modules::codex_provider_pool_quota::ProviderPoolQuota>,
}

impl QuotaResponse {
    fn empty_pool() -> Self {
        Self {
            resume_ready: None,
            resume_reset_at: None,
            remote: None,
            weekly_remaining_percent: None,
            five_hour_remaining_percent: None,
            weekly_capacity_percent: None,
            five_hour_capacity_percent: None,
            account_count: Some(0),
            available_account_count: Some(0),
            abnormal_account_count: Some(0),
            cooldown_account_count: Some(0),
            plans: Vec::new(),
            acp_pools: Vec::new(),
            provider_quotas: Vec::new(),
        }
    }

    fn normalize_empty_pool(self) -> Self {
        if self.account_count == Some(0) && self.acp_pools.is_empty() {
            Self { provider_quotas: self.provider_quotas, ..Self::empty_pool() }
        } else {
            self
        }
    }
}

async fn fetch_quota(
    client: &Client,
    gateway: &ProfileGatewayConfig,
    remote: bool,
) -> Result<QuotaResponse, String> {
    if remote {
        let remote = crate::modules::codex_remote_service::display_snapshot(
            &gateway.base_url, &gateway.api_key, true,
        )
        .await
        .map_err(|_| "远程服务发现失败")?;
        return Ok(QuotaResponse {
            remote: Some(remote),
            ..Default::default()
        });
    }
    fetch_local_quota(client, &gateway.base_url, &gateway.api_key).await
}

async fn fetch_local_quota(
    client: &Client,
    base_url: &str,
    api_key: &str,
) -> Result<QuotaResponse, String> {
    let url = local_quota_url(base_url)?;
    let port = url.port_or_known_default().ok_or("实例网关端口无效")?;
    let response = client
        .get(url)
        .bearer_auth(api_key)
        .timeout(CDP_CONNECT_TIMEOUT)
        .send()
        .await
        .map_err(|error| local_request_error(error, port))?;
    if !response.status().is_success() {
        return Err(format!("端口 {port} HTTP {}", response.status()));
    }
    response
        .json::<QuotaResponse>()
        .await
        .map_err(|error| local_request_error(error, port))
        .map(QuotaResponse::normalize_empty_pool)
}

pub(crate) async fn read_t3code_api_service_quota() -> Option<Vec<T3CodeQuotaWindowView>> {
    let Some((base_url, api_key)) = codex_local_access::running_api_service_connection().await else {
        return Some(Vec::new());
    };
    let client = Client::builder().no_proxy().build().ok()?;
    let quota = fetch_local_quota(&client, &base_url, &api_key).await.ok()?;
    Some(t3code_api_service_quota_windows(&quota))
}

fn t3code_api_service_quota_windows(quota: &QuotaResponse) -> Vec<T3CodeQuotaWindowView> {
    let mut windows = [
        ("5h", "5h", quota.five_hour_remaining_percent),
        ("weekly", "7d", quota.weekly_remaining_percent),
    ]
    .into_iter()
    .filter_map(|(id, label, remaining)| {
        let remaining_percent = i32::try_from(remaining?).ok()?;
        Some(T3CodeQuotaWindowView {
            id: id.to_owned(),
            label: label.to_owned(),
            remaining: T3CodeQuotaRemaining::Percent { remaining_percent },
            reset_time: None,
        })
    })
    .collect();
    if !quota.acp_pools.is_empty() {
        let locale = crate::modules::config::get_user_config().language;
        acp::append_pool_windows(&mut windows, &quota.acp_pools, &locale);
    }
    windows
}

fn t3code_gateway_windows(quota: &QuotaResponse) -> Value {
    json!([
        {"id": "5h", "label": "5h", "remainingPercent": quota.five_hour_remaining_percent,
            "capacityPercent": quota.five_hour_capacity_percent},
        {"id": "weekly", "label": "7d", "remainingPercent": quota.weekly_remaining_percent,
            "capacityPercent": quota.weekly_capacity_percent},
    ])
}

pub(super) async fn t3code_gateway_usage(
    client: &Client,
    profile: PathBuf,
    model: Option<&str>,
    locale: &str,
) -> Option<Value> {
    let (mut gateway, binding, api_count) = tokio::task::spawn_blocking({
        let profile = profile.clone();
        move || {
            let binding = output_speed::binding_snapshot(&profile).ok()?;
            let gateway = read_profile_gateway_config(&profile)?;
            let count = recent_account::read_only_data_dir()
                .ok()
                .and_then(|dir| pool::read_count(&dir, &gateway));
            Some((gateway, binding, count))
        }
    }).await.ok()??;
    // Report the live endpoint so the composer can detect when its client is still on the old port.
    if let Some((base_url, api_key)) = codex_local_access::running_api_service_connection().await {
        gateway.base_url = base_url;
        gateway.api_key = api_key;
    }
    let origin = reqwest::Url::parse(&gateway.base_url).ok()?.origin().ascii_serialization();
    let quota = fetch_quota(client, &gateway, false).await.ok();
    let kind = injection_badge_kind_for_model(model);
    let (balance_lines, grok_lines) = match (kind, quota.is_some()) {
        (InjectionBadgeKind::DeepSeekBalance, true) => (fetch_api_service_balance_lines(client).await, None),
        (InjectionBadgeKind::GrokQuota, true) => (None, api_service_grok_quota_lines(locale).await),
        _ => (None, None),
    };
    let current_binding = tokio::task::spawn_blocking(move || output_speed::binding_snapshot(&profile))
        .await.ok()?.ok()?;
    if binding != current_binding {
        return None;
    }
    let Some(quota) = quota else {
        return Some(json!({
            "origin": origin,
            "binding": binding,
            "badgeKind": kind.as_js_str(),
            "serviceStopped": true,
            "windows": [],
            "plans": [],
            "providerQuotas": [],
            "balanceLines": [],
            "grokLines": [],
        }));
    };
    Some(json!({
        "origin": origin,
        "binding": binding,
        "badgeKind": kind.as_js_str(),
        "serviceStopped": false,
        "quotaUpdatedAt": chrono::Utc::now().timestamp(),
        "accountCount": quota.account_count,
        "availableAccountCount": quota.available_account_count.or(quota.account_count),
        "abnormalAccountCount": quota.abnormal_account_count.unwrap_or(0),
        "cooldownAccountCount": quota.cooldown_account_count.unwrap_or(0),
        "plans": quota.plans,
        "acpPools": quota.acp_pools,
        "gptApiKeyCount": api_count,
        "balanceLines": balance_lines.unwrap_or_default(),
        "grokLines": grok_lines.unwrap_or_default(),
        "windows": t3code_gateway_windows(&quota),
        "providerQuotas": quota.provider_quotas,
    }))
}

pub(super) fn t3code_gateway_speed(
    profile: &Path,
    native_thread_id: &str,
    model: Option<String>,
) -> Option<Value> {
    let selection = output_speed::OutputSpeedSelection {
        model,
        service_tier: None,
    };
    let speed = output_speed::read_output_speed_with_selection(profile, native_thread_id, &selection)
        .result
        .ok()??;
    serde_json::to_value(speed).ok()
}

pub(super) async fn refresh_t3code_gateway_quota() -> Result<(), &'static str> {
    let (_, bearer) = codex_local_access::running_api_service_connection().await.ok_or("refreshFailed")?;
    let app = crate::get_app_handle().ok_or("refreshFailed")?;
    match timeout(Duration::from_secs(120), refresh_api_service_quota_pool(app, &bearer)).await {
        Ok(Ok(Some((success, total)))) if (success as usize) < total => Err("refreshPartial"),
        Ok(Ok(Some(_))) => Ok(()),
        _ => Err("refreshFailed"),
    }
}

/// 查询绑定账号的 DeepSeek 余额；失败时保留上一次的有效快照，不清空已显示的额度。
async fn fetch_deepseek_balance(
    client: &Client,
    account: &CodexAccount,
) -> Option<DeepSeekBalanceSnapshot> {
    let url = deepseek_balance_endpoint(account)?;
    let api_key = account
        .openai_api_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())?;
    match query_deepseek_balance_snapshot(client, &url, api_key).await {
        Ok(snapshot) => Some(snapshot),
        Err(error) => {
            logger::log_warn(&format!(
                "[Codex App Injection] DeepSeek 余额查询失败: {}",
                error
            ));
            None
        }
    }
}

/// API 服务账号池里的 Grok 额度汇总：共享池或旧 GrokBuild，多账号取最优剩余额度。
///
/// 数据来自 Cockpit 本地保存的 Grok 平台账号额度（账号保活会定期刷新），
/// 因此这里不发额外网络请求；池里没有 Grok 账号时返回空列表，弹框不显示该行。
#[path = "codex_app_injection_grok_quota.rs"]
mod grok_quota;

async fn api_service_grok_quota_lines(locale: &str) -> Option<Vec<InjectionGrokQuotaLine>> {
    let state = codex_local_access::get_local_access_state().await.ok()?;
    let Some(collection) = state.collection else {
        return Some(Vec::new());
    };
    let shared_label = i18n::translate(locale, "common.apiBudget.sharedPool", &[]);
    match tauri::async_runtime::spawn_blocking(move || {
        let mut grouped: std::collections::BTreeMap<String, (i64, i64)> =
            std::collections::BTreeMap::new();
        for account_id in collection.account_ids {
            let Some(account) = codex_account::load_account(&account_id) else {
                return None;
            };
            if !codex_account::is_grok_upstream_provider(&account) {
                continue;
            }
            let Some(grok_account_id) = account
                .upstream_grok_account_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            else {
                continue;
            };
            let Some(grok_account) = crate::modules::grok_account::load_account(grok_account_id)
            else {
                return None;
            };
            let Some(quota) = grok_account.quota else {
                continue;
            };
            for (product, remaining_percent) in grok_quota::quota_lines(&quota, &shared_label) {
                let entry = grouped.entry(product).or_insert((0, remaining_percent));
                entry.0 += 1;
                entry.1 = entry.1.max(remaining_percent);
            }
        }
        Some(
            grouped
                .into_iter()
                .map(
                    |(product, (count, remaining_percent))| InjectionGrokQuotaLine {
                        product,
                        count,
                        remaining_percent,
                    },
                )
                .collect(),
        )
    })
    .await
    {
        Ok(lines) => lines,
        Err(error) => {
            logger::log_warn(&format!(
                "[Codex App Injection] Grok 额度读取任务失败: {}",
                error
            ));
            None
        }
    }
}

/// API 服务账号池里的 DeepSeek 官方余额汇总（按币种合并成一行），供点击弹框显示。
///
/// - 池里没有可查余额的账号：返回空列表，选中 DeepSeek 时展示未知余额；
/// - 池里账号全部查询失败：返回 `None`，保留上一次的有效结果。
async fn fetch_api_service_balance_lines(client: &Client) -> Option<Vec<InjectionBalanceLine>> {
    let state = codex_local_access::get_local_access_state().await.ok()?;
    let collection = state.collection?;
    let accounts = tauri::async_runtime::spawn_blocking(move || {
        let mut accounts = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for account_id in collection.account_ids {
            if !seen.insert(account_id.clone()) {
                continue;
            }
            let Some(account) = codex_account::load_account(&account_id) else {
                continue;
            };
            if deepseek_balance_endpoint(&account).is_some() {
                accounts.push(account);
            }
        }
        accounts
    })
    .await
    .ok()?;
    if accounts.is_empty() {
        return Some(Vec::new());
    }
    let mut tasks = JoinSet::new();
    for account in accounts {
        let client = client.clone();
        tasks.spawn(async move {
            let snapshot = fetch_deepseek_balance(&client, &account).await?;
            Some((account.id, snapshot))
        });
    }
    let mut snapshots = Vec::new();
    while let Some(result) = tasks.join_next().await {
        if let Ok(Some(snapshot)) = result {
            snapshots.push(snapshot);
        }
    }
    aggregate_api_service_balances(snapshots)
}

fn aggregate_api_service_balances(
    snapshots: impl IntoIterator<Item = (String, DeepSeekBalanceSnapshot)>,
) -> Option<Vec<InjectionBalanceLine>> {
    let mut totals: Vec<InjectionBalanceLine> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (account_id, snapshot) in snapshots {
        let Some(total_balance) = snapshot.total_balance else {
            continue;
        };
        if !total_balance.is_finite() || !seen.insert((account_id, snapshot.currency.clone())) {
            continue;
        }
        match totals
            .iter_mut()
            .find(|line| line.currency == snapshot.currency)
        {
            Some(line) => {
                line.total_balance += total_balance;
                line.account_count += 1;
            }
            None => totals.push(InjectionBalanceLine {
                currency: snapshot.currency,
                total_balance,
                account_count: 1,
            }),
        }
    }
    totals.sort_by(|a, b| a.currency.cmp(&b.currency));
    (!totals.is_empty()).then_some(totals)
}

#[derive(Debug, Clone, Deserialize)]
struct CdpTarget {
    #[serde(rename = "id", default)]
    target_id: String,
    #[serde(rename = "type")]
    target_type: String,
    #[serde(default)]
    url: String,
    #[serde(rename = "webSocketDebuggerUrl")]
    websocket_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct AuthPageSnapshot {
    #[serde(skip)]
    device_limit_observed: bool,
    #[serde(skip)]
    device_limit_account_id: Option<String>,
    #[serde(default)]
    route: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    ready_state: String,
    #[serde(default)]
    physical_url: String,
    #[serde(default)]
    route_source: String,
    #[serde(default)]
    login_ui_signal: bool,
    #[serde(default)]
    login_ui_markers: Vec<String>,
}

impl AuthPageSnapshot {
    fn login_signal(&self) -> bool {
        // 官方桌面端使用 MemoryRouter，物理 pathname 通常保持 /index.html。
        // 只有完整 LoginRoute 组合特征才作为 /login 的等价证据；单独的标题或
        // 普通错误文字不参与状态判定。
        is_official_login_route(&self.route) || self.has_login_ui_signal()
    }

    fn has_login_ui_signal(&self) -> bool {
        self.login_ui_signal && has_login_route_markers(&self.login_ui_markers)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AuthDiagnosticObservation {
    cdp_available: bool,
    target_count: usize,
    route: String,
    route_source: String,
    title: String,
    ready_state: String,
    login_route: bool,
    login_ui_signal: bool,
    login_ui_markers: Vec<String>,
}

impl AuthDiagnosticObservation {
    fn unavailable() -> Self {
        Self {
            cdp_available: false,
            target_count: 0,
            route: String::new(),
            route_source: String::new(),
            title: String::new(),
            ready_state: String::new(),
            login_route: false,
            login_ui_signal: false,
            login_ui_markers: Vec::new(),
        }
    }

    fn login_signal(&self) -> bool {
        self.login_route || self.login_ui_signal
    }

}

fn is_official_login_route(route: &str) -> bool {
    route.trim_end_matches('/') == "/login"
}

fn has_login_route_markers(markers: &[String]) -> bool {
    markers.iter().any(|marker| marker == "login_title")
        && markers
            .iter()
            .any(|marker| marker == "login_primary_action")
}

const AUTH_DIAGNOSTIC_SCRIPT: &str = r#"
(() => {
  const href = String(location.href || "");
  const path = String(location.pathname || "");
  const hash = String(location.hash || "").split(/[?#]/, 1)[0];
  const normalizeRoute = (value) => {
    const normalized = String(value || "").replace(/^#/, "").split(/[?#]/, 1)[0].replace(/\/+$/, "");
    return normalized || "/";
  };
  const pathRoute = normalizeRoute(path);
  const hashRoute = normalizeRoute(hash);
  const route = (hash && hashRoute !== "/" ? hashRoute : pathRoute).slice(0, 160);
  const textOf = (selector) => Array.from(document.querySelectorAll(selector))
    .map((node) => String(node.textContent || "").replace(/\s+/g, " ").trim().slice(0, 160))
    .filter(Boolean);
  const headings = textOf("h1,h2").join(" ");
  const controls = textOf("button,a").join(" ");
  const loginUiMarkers = [];
  if (/sign in to chatgpt|登录 chatgpt/i.test(headings)) loginUiMarkers.push("login_title");
  if (/continue to sign in|继续登录|sign in with chatgpt|使用 chatgpt 登录/i.test(controls)) {
    loginUiMarkers.push("login_primary_action");
  }
  if (/sign in another way|使用其他方式登录|sign up|注册/i.test(controls)) {
    loginUiMarkers.push("login_secondary_action");
  }
  return {
    route,
    title: String(document.title || "").slice(0, 160),
    readyState: String(document.readyState || ""),
    physicalUrl: href.slice(0, 512),
    routeSource: hash && hashRoute !== "/" ? "hash" : "pathname",
    loginUiSignal: loginUiMarkers.length > 0,
    loginUiMarkers,
  };
})()
"#;

fn deepseek_model_injection_script(
    payload: &Value,
    handled_selected_model: Option<&str>,
) -> transport::RendererUpdate<'static> {
    static REASONING: OnceLock<Value> = OnceLock::new();
    transport::RendererUpdate {
        kind: DEEPSEEK_MODEL_SCRIPT_KIND,
        definition: include_str!("codex_app_injection_model_picker.js"),
        configuration_key: "model-inputs-v2",
        configuration: REASONING
            .get_or_init(|| json!(crate::modules::codex_protocol::DEEPSEEK_REASONING_EFFORTS)),
        payload: std::sync::Arc::new(
            json!({"payload": payload, "handledSelectedModel": handled_selected_model}),
        ),
        install_before_document: true,
    }
}

include!("codex_app_injection_statusline.rs");
include!("codex_app_injection_usage_poll.rs");
include!("codex_app_injection_dialog_poll.rs");

/// DeepSeek 账号余额徽标：与 API 服务额度徽标同位置、同交互，但只展示账号余额。
///
/// 独立的 `window.__cockpitDeepSeekBalance` 命名空间与 `data-cockpit-deepseek-balance*`
/// 标记，避免与 CDP 模式下的模型列表注入脚本互相覆盖渲染函数。
#[derive(Default)]
struct BalanceLocale {
    locale: String,
    labels: Value,
}

impl BalanceLocale {
    fn update(&mut self, locale: &str) {
        if self.locale == locale && !self.labels.is_null() {
            return;
        }
        self.locale = locale.to_owned();
        let translate = |key| i18n::translate(locale, key, &[]);
        self.labels = json!({
            "balanceLabel": translate("codex.modelProviders.usage.fields.balance"),
            "accountBalanceLabel": translate("codex.modelProviders.usage.accountBalance"),
            "totalBalanceLabel": translate("codex.modelProviders.usage.fields.totalBalance"),
            "grantedBalanceLabel": translate("codex.modelProviders.usage.fields.grantedBalance"),
            "toppedUpBalanceLabel": translate("codex.modelProviders.usage.fields.toppedUpBalance"),
            "availableLabel": translate("codex.localAccess.healthAvailable"),
            "unavailableLabel": translate("codex.localAccess.healthUnavailable"),
            "refreshLabel": translate("common.shared.refreshQuota"),
            "closeLabel": translate("common.close"),
        });
    }

    fn script(
        &self,
        balance: Option<&DeepSeekBalanceSnapshot>,
        handled_refresh_token: Option<&str>,
    ) -> transport::RendererUpdate<'_> {
        static BALANCE: OnceLock<String> = OnceLock::new();
        transport::RendererUpdate {
            kind: DEEPSEEK_BALANCE_SCRIPT_KIND,
            definition: BALANCE.get_or_init(|| {
                include_str!("codex_app_injection_balance.js")
                    .replace(
                        "__COCKPIT_BADGE_LAYOUT__",
                        include_str!("codex_app_injection_layout.js"),
                    )
                    .replace(
                        "__COCKPIT_USAGE_METRICS__",
                        include_str!("codex_app_injection_usage.js"),
                    )
            }),
            configuration_key: &self.locale,
            configuration: &self.labels,
            payload: std::sync::Arc::new(
                json!({"balance": balance, "refreshInProgress": false, "handledRefreshToken": handled_refresh_token}),
            ),
            install_before_document: false,
        }
    }
}

fn refresh_request_token_from_cdp_response(value: &Value) -> Option<String> {
    value
        .pointer("/result/result/value/refreshRequestToken")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn selected_model_from_cdp_response(value: &Value) -> Option<String> {
    value
        .pointer("/result/result/value/selectedModel")
        .and_then(Value::as_str)
        .and_then(normalize_injection_model_slug)
}

#[derive(Debug, Default)]
struct InjectionEvalResult {
    runtime_help: bool,
    refresh_request_token: Option<String>,
    selected_model: Option<String>,
    thread_id: Option<String>,
    dialog_request: Option<dialog_data::DialogQuery>,
    usage_selection: Option<output_speed::OutputSpeedSelection>,
}

fn usage_selection_from_cdp_response(value: &Value) -> Option<output_speed::OutputSpeedSelection> {
    let selected = value
        .pointer("/result/result/value/usageSelection")?
        .as_object()?;
    let model = selected
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|model| {
            !model.is_empty() && model.len() <= 256 && !model.chars().any(char::is_control)
        })
        .map(str::to_string);
    let service_tier = selected
        .get("serviceTier")
        .and_then(Value::as_str)
        .and_then(output_speed::normalize_service_tier);
    // Explicit null represents an unconfirmed native selection. It must not
    // fall back to the previous model/tier while the picker is changing.
    Some(output_speed::OutputSpeedSelection {
        model,
        service_tier,
    })
}

impl InjectionEvalResult {
    fn from_cdp(value: &Value) -> Self {
        Self {
            runtime_help: value.pointer("/result/result/value/runtimeHelp") == Some(&Value::Bool(true)),
            refresh_request_token: refresh_request_token_from_cdp_response(value),
            selected_model: selected_model_from_cdp_response(value),
            usage_selection: usage_selection_from_cdp_response(value),
            dialog_request: value
                .pointer("/result/result/value/dialogRequest")
                .and_then(dialog_data::parse_query),
            thread_id: value
                .pointer("/result/result/value/threadId")
                .and_then(Value::as_str)
                .filter(|id| uuid::Uuid::parse_str(id).is_ok())
                .map(str::to_owned),
        }
    }
}

async fn query_targets(client: &Client, port: u16) -> Vec<CdpTarget> {
    let response = client
        .get(format!("http://127.0.0.1:{}/json/list", port))
        .timeout(CDP_CONNECT_TIMEOUT)
        .send()
        .await;
    let response = match response {
        Ok(response) => response,
        Err(error) => {
            logger::log_codex_auth_diagnostic(&format!(
                "[Codex Auth CDP] target_query_failed: endpoint=/json/list, reason={}",
                local_request_error(error, port),
            ));
            return Vec::new();
        }
    };
    let status = response.status();
    if !status.is_success() {
        logger::log_codex_auth_diagnostic(&format!(
            "[Codex Auth CDP] target_query_failed: port={}, endpoint=/json/list, status={}, reason=http_error",
            port, status,
        ));
        return Vec::new();
    }
    let mut targets = match response.json::<Vec<CdpTarget>>().await {
        Ok(targets) => targets,
        Err(error) => {
            logger::log_codex_auth_diagnostic(&format!(
                "[Codex Auth CDP] target_query_failed: port={}, endpoint=/json/list, reason=json_decode_error, error={}",
                port,
                sanitize_cdp_text(&error.to_string()),
            ));
            return Vec::new();
        }
    };
    for target in &mut targets {
        if target
            .websocket_url
            .as_deref()
            .is_some_and(|url| !is_safe_cdp_websocket_url(url, port))
        {
            target.websocket_url = None;
        }
    }
    targets
}

fn is_codex_app_target(target: &CdpTarget) -> bool {
    matches!(target.target_type.as_str(), "page" | "webview") && target.url.starts_with("app://-/")
}

fn is_sensitive_cdp_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    [
        "access_token",
        "refresh_token",
        "id_token",
        "authorization",
        "cookie",
        "set-cookie",
        "token",
        "api_key",
        "apikey",
        "x-api-key",
        "x-openai-api-key",
        "openai-api-key",
        "client_secret",
        "password",
        "private_key",
        "secret",
    ]
    .iter()
    .any(|part| key == *part || key.contains(part))
}

fn sanitize_cdp_json(value: &Value, depth: usize) -> Value {
    if depth > 8 {
        return Value::String("<nested-value-redacted>".to_string());
    }
    match value {
        Value::Object(object) => {
            let mut sanitized = serde_json::Map::new();
            for (key, value) in object {
                if is_sensitive_cdp_key(key) {
                    sanitized.insert(key.clone(), Value::String("<redacted>".to_string()));
                } else {
                    sanitized.insert(key.clone(), sanitize_cdp_json(value, depth + 1));
                }
            }
            Value::Object(sanitized)
        }
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| sanitize_cdp_json(item, depth + 1))
                .collect(),
        ),
        Value::String(text) => {
            let lower = text.to_ascii_lowercase();
            if lower.starts_with("bearer ") || lower.starts_with("rt.") || lower.starts_with("eyj")
            {
                Value::String("<redacted>".to_string())
            } else {
                Value::String(text.chars().take(AUTH_NETWORK_BODY_PREVIEW_LIMIT).collect())
            }
        }
        _ => value.clone(),
    }
}

fn sanitize_cdp_headers(value: Option<&Value>) -> Value {
    value
        .map(|value| sanitize_cdp_json(value, 0))
        .unwrap_or_else(|| json!({}))
}

fn sanitize_cdp_text(raw: &str) -> String {
    sanitize_cdp_json(&Value::String(raw.to_string()), 0)
        .as_str()
        .unwrap_or("")
        .to_string()
}

/// 从官方 renderer/app-server 通过 console 或 Log domain 暴露的文本中提取认证错误码。
/// 这里只返回固定白名单信号，避免把 token、Cookie 或完整日志写入诊断文件。
fn auth_diagnostic_error_signal(raw: &str) -> Option<&'static str> {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("invalid_refresh_token") || lower.contains("invalid refresh token") {
        return Some("invalid_refresh_token");
    }
    if lower.contains("auth_token_missing") {
        return Some("auth_token_missing");
    }
    if lower.contains("no_token_attached") {
        return Some("no_token_attached");
    }
    if lower.contains("cloud_requirements_auth_error") {
        return Some("cloud_requirements_auth_error");
    }
    // getAuthStatus 在 refresh 失败后会返回 requiresOpenaiAuth=true；只识别明确的
    // JSON/日志形式，避免把普通页面文本中的同名字段误报为认证失效。
    if lower.contains("requiresopenaiauth=true")
        || lower.contains("requires_openai_auth=true")
        || lower.contains("\"requiresopenaiauth\":true")
    {
        return Some("requiresOpenaiAuth");
    }
    None
}

fn cdp_console_auth_signal(params: &Value) -> Option<&'static str> {
    let args = params.get("args")?.as_array()?;
    for arg in args {
        for candidate in [
            arg.get("value").and_then(Value::as_str),
            arg.get("description").and_then(Value::as_str),
            arg.get("unserializableValue").and_then(Value::as_str),
        ]
        .into_iter()
        .flatten()
        {
            if let Some(signal) = auth_diagnostic_error_signal(candidate) {
                return Some(signal);
            }
        }
    }
    None
}

fn sanitize_cdp_url(raw: &str) -> String {
    let Ok(parsed) = url::Url::parse(raw) else {
        return raw.chars().take(512).collect();
    };
    let mut result = format!(
        "{}://{}{}",
        parsed.scheme(),
        parsed.host_str().unwrap_or(""),
        parsed.path()
    );
    if parsed.query().is_some() {
        result.push_str("?<redacted-query>");
    }
    result.chars().take(768).collect()
}

fn is_auth_diagnostic_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    [
        "cloudrequirements",
        "cloud-requirements",
        "cloudconfigbundle",
        "cloud-config-bundle",
        "oauth",
        "/auth",
        "login",
        "relogin",
    ]
    .iter()
    .any(|part| lower.contains(part))
}

fn should_capture_cdp_response_body(url: &str, status: u64) -> bool {
    is_auth_diagnostic_url(url) || status == 401 || status == 403
}

fn cdp_body_preview(value: &Value) -> Option<String> {
    let body = value.pointer("/result/body")?.as_str()?;
    let body_len = body.len();
    let preview = serde_json::from_str::<Value>(body)
        .map(|json| sanitize_cdp_json(&json, 0))
        .ok()
        .and_then(|json| serde_json::to_string(&json).ok())
        .unwrap_or_else(|| "<non-json-body-redacted>".to_string());
    Some(format!("body_len={}, body_preview={}", body_len, preview))
}

/// 复刻官方客户端对 cloudRequirements/cloudConfigBundle 响应的认证判定。
/// 这里只返回诊断结论，不把响应当作启动前的可用性保证。
fn cdp_auth_signal(value: &Value) -> Option<&'static str> {
    let body = value.pointer("/result/body")?.as_str()?;
    let payload = serde_json::from_str::<Value>(body).ok()?;
    if let Ok(serialized) = serde_json::to_string(&payload) {
        if let Some(signal) = auth_diagnostic_error_signal(&serialized) {
            return Some(signal);
        }
    }
    let data = payload.get("data")?;
    let reason = data.get("reason").and_then(Value::as_str).unwrap_or("");
    if !matches!(reason, "cloudRequirements" | "cloudConfigBundle") {
        return None;
    }
    if data.get("errorCode").and_then(Value::as_str) == Some("Auth") {
        return Some("auth_error_code");
    }
    if data.get("action").and_then(Value::as_str) == Some("relogin") {
        return Some("relogin_action");
    }
    None
}

fn confirmed_device_limit_subject(
    before: &ProfileOAuthIdentityObservation, after: &ProfileOAuthIdentityObservation, request_account: Option<&str>,
) -> Option<String> {
    if before != after { return None; }
    match after {
        ProfileOAuthIdentityObservation::Matched { account_id, observed }
            if request_account.is_some() && request_account == observed.account_id.as_deref() => Some(account_id.clone()),
        _ => None,
    }
}

fn official_device_limit_response(url: &str, response: &Value) -> bool {
    let Ok(url) = url::Url::parse(url) else { return false; };
    let official = url.scheme() == "https" && match url.host_str() {
        Some("auth.openai.com") => url.path().starts_with("/api/accounts/") || url.path() == "/oauth/token",
        Some("chatgpt.com") => url.path().starts_with("/backend-api/accounts/check"),
        _ => false,
    };
    official && response.pointer("/result/base64Encoded").and_then(Value::as_bool) != Some(true)
        && response.pointer("/result/body").and_then(Value::as_str)
            .is_some_and(crate::modules::codex_device_restrictions::explicit_message)
}

async fn monitor_cdp_target(
    instance_id: &str,
    profile_key: &str,
    target: &CdpTarget,
) -> Option<AuthPageSnapshot> {
    let Some(websocket_url) = target.websocket_url.as_deref() else {
        logger::log_codex_auth_diagnostic(&format!(
            "[Codex Auth CDP] target_skipped: instance_id={}, profile={}, target_id={}, target_type={}, target_url={}, reason=missing_safe_websocket_url",
            instance_id,
            profile_key,
            target.target_id,
            target.target_type,
            sanitize_cdp_url(&target.url),
        ));
        return None;
    };
    let socket = timeout(CDP_CONNECT_TIMEOUT, connect_async(websocket_url)).await;
    let Ok(Ok((mut socket, _))) = socket else {
        logger::log_codex_auth_diagnostic(&format!(
            "[Codex Auth CDP] target_attach_failed: instance_id={}, profile={}, target_id={}, target_type={}, target_url={}, websocket_url={}, reason=connect_or_timeout",
            instance_id,
            profile_key,
            target.target_id,
            target.target_type,
            sanitize_cdp_url(&target.url),
            sanitize_cdp_url(websocket_url),
        ));
        return None;
    };

    let mut device_limit_observed = false;
    let mut device_limit_account_id = None;
    let mut request_accounts: HashMap<String, String> = HashMap::new();
    let mut next_command_id = 100i64;
    let mut pending_body_requests: HashMap<i64, (String, String)> = HashMap::new();
    let mut body_candidates: HashMap<String, (String, u64)> = HashMap::new();
    let mut request_started: HashMap<String, Instant> = HashMap::new();
    let target_label = if target.target_id.is_empty() {
        "unknown"
    } else {
        target.target_id.as_str()
    };
    logger::log_codex_auth_diagnostic(&format!(
        "[Codex Auth Network] target_attached: instance_id={}, profile={}, target_id={}, target_type={}, target_url={}",
        instance_id,
        profile_key,
        target_label,
        target.target_type,
        sanitize_cdp_url(&target.url),
    ));

    let _ = socket
        .send(Message::Text(
            json!({
                "id": 1,
                "method": "Network.enable",
                "params": {
                    "maxTotalBufferSize": 4 * 1024 * 1024,
                    "maxResourceBufferSize": 512 * 1024,
                    "maxPostDataSize": 0
                }
            })
            .to_string()
            .into(),
        ))
        .await;

    for (id, method) in [(2, "Runtime.enable"), (3, "Log.enable")] {
        let _ = socket
            .send(Message::Text(
                json!({"id": id, "method": method, "params": {}})
                    .to_string()
                    .into(),
            ))
            .await;
    }

    if target.target_type == "page" || target.target_type == "webview" {
        let _ = socket
            .send(Message::Text(
                json!({
                    "id": 4,
                    "method": "Page.enable",
                    "params": {}
                })
                .to_string()
                .into(),
            ))
            .await;
        let _ = socket
            .send(Message::Text(
                json!({
                    "id": 5,
                    "method": "Page.setLifecycleEventsEnabled",
                    "params": {"enabled": true}
                })
                .to_string()
                .into(),
            ))
            .await;
        let _ = socket
            .send(Message::Text(
                json!({
                    "id": 6,
                    "method": "Runtime.evaluate",
                    "params": {
                        "expression": AUTH_DIAGNOSTIC_SCRIPT,
                        "returnByValue": true,
                        "awaitPromise": false
                    }
                })
                .to_string()
                .into(),
            ))
            .await;
    }

    let mut snapshot = None;
    let capture_until = Instant::now() + AUTH_NETWORK_CAPTURE_WINDOW;
    loop {
        let remaining = capture_until.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        let message = match timeout(remaining, socket.next()).await {
            Ok(Some(Ok(message))) => message,
            _ => break,
        };
        let Message::Text(text) = message else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };

        if let Some(command_id) = value.get("id").and_then(Value::as_i64) {
            if command_id == 6 {
                snapshot = value
                    .pointer("/result/result/value")
                    .cloned()
                    .and_then(|result| serde_json::from_value::<AuthPageSnapshot>(result).ok());
            } else if let Some((request_id, url)) = pending_body_requests.remove(&command_id) {
                // Only structured errors from official authentication endpoints; never
                // console output, chat text or the absence of login UI.
                if official_device_limit_response(&url, &value) {
                    device_limit_observed = true;
                    device_limit_account_id = request_accounts.get(&request_id).cloned();
                }
                let body =
                    cdp_body_preview(&value).unwrap_or_else(|| "body_unavailable=true".to_string());
                let auth_signal = cdp_auth_signal(&value).unwrap_or("none");
                logger::log_codex_auth_diagnostic(&format!(
                    "[Codex Auth Network] response_body: instance_id={}, profile={}, target_id={}, request_id={}, url={}, auth_signal={}, {}",
                    instance_id,
                    profile_key,
                    target_label,
                    request_id,
                    sanitize_cdp_url(&url),
                    auth_signal,
                    body,
                ));
            }
            continue;
        }

        let Some(method) = value.get("method").and_then(Value::as_str) else {
            continue;
        };
        let Some(params) = value.get("params") else {
            continue;
        };
        match method {
            "Network.requestWillBeSent" => {
                let request_id = params
                    .get("requestId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let request = params.get("request").cloned().unwrap_or_else(|| json!({}));
                let url = request.get("url").and_then(Value::as_str).unwrap_or("");
                if request_accounts.len() < 64 {
                    if let Some(id) = request.get("headers").and_then(Value::as_object).and_then(|headers|
                        headers.iter().find(|(name, _)| name.eq_ignore_ascii_case("chatgpt-account-id"))
                            .and_then(|(_, value)| value.as_str()).filter(|id| id.len() <= 160)) {
                        request_accounts.insert(request_id.clone(), id.to_owned());
                    }
                }
                request_started.insert(request_id.clone(), Instant::now());
                logger::log_codex_auth_diagnostic(&format!(
                    "[Codex Auth Network] request: instance_id={}, profile={}, target_id={}, request_id={}, type={}, method={}, url={}, has_post_data={}, headers={}",
                    instance_id,
                    profile_key,
                    target_label,
                    request_id,
                    params.get("type").and_then(Value::as_str).unwrap_or(""),
                    request.get("method").and_then(Value::as_str).unwrap_or(""),
                    sanitize_cdp_url(url),
                    request.get("hasPostData").and_then(Value::as_bool).unwrap_or(false),
                    sanitize_cdp_headers(request.get("headers")),
                ));
            }
            "Network.requestWillBeSentExtraInfo" | "Network.responseReceivedExtraInfo" => {
                logger::log_codex_auth_diagnostic(&format!(
                    "[Codex Auth Network] {}: instance_id={}, profile={}, target_id={}, request_id={}, headers={}",
                    method,
                    instance_id,
                    profile_key,
                    target_label,
                    params.get("requestId").and_then(Value::as_str).unwrap_or(""),
                    sanitize_cdp_headers(params.get("headers")),
                ));
            }
            "Network.responseReceived" => {
                let request_id = params
                    .get("requestId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let response = params.get("response").cloned().unwrap_or_else(|| json!({}));
                let url = response.get("url").and_then(Value::as_str).unwrap_or("");
                let status = response.get("status").and_then(Value::as_u64).unwrap_or(0);
                let duration_ms = request_started
                    .get(&request_id)
                    .map(|started| started.elapsed().as_millis());
                logger::log_codex_auth_diagnostic(&format!(
                    "[Codex Auth Network] response: instance_id={}, profile={}, target_id={}, request_id={}, status={}, duration_ms={:?}, url={}, mime_type={}, headers={}",
                    instance_id,
                    profile_key,
                    target_label,
                    request_id,
                    status,
                    duration_ms,
                    sanitize_cdp_url(url),
                    response.get("mimeType").and_then(Value::as_str).unwrap_or(""),
                    sanitize_cdp_headers(response.get("headers")),
                ));
                if !request_id.is_empty() && should_capture_cdp_response_body(url, status) {
                    // Auth endpoints can return HTTP 200 with {errorCode: "Auth", action:
                    // "relogin"}; defer getResponseBody until loadingFinished so this case is
                    // captured as reliably as a 401/403 response.
                    body_candidates.insert(request_id, (url.to_string(), status));
                }
            }
            "Network.loadingFinished" => {
                let request_id = params
                    .get("requestId")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let Some((url, status)) = body_candidates.remove(request_id) else {
                    continue;
                };
                let command_id = next_command_id;
                next_command_id += 1;
                pending_body_requests.insert(command_id, (request_id.to_string(), url.clone()));
                logger::log_codex_auth_diagnostic(&format!(
                    "[Codex Auth Network] body_capture: instance_id={}, profile={}, target_id={}, request_id={}, status={}, url={}, encoded_data_length={}",
                    instance_id,
                    profile_key,
                    target_label,
                    request_id,
                    status,
                    sanitize_cdp_url(&url),
                    params
                        .get("encodedDataLength")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                ));
                let _ = socket
                    .send(Message::Text(
                        json!({
                            "id": command_id,
                            "method": "Network.getResponseBody",
                            "params": {"requestId": request_id}
                        })
                        .to_string()
                        .into(),
                    ))
                    .await;
            }
            "Network.loadingFailed" => {
                let request_id = params
                    .get("requestId")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                body_candidates.remove(request_id);
                let duration_ms = request_started
                    .get(request_id)
                    .map(|started| started.elapsed().as_millis());
                logger::log_codex_auth_diagnostic(&format!(
                    "[Codex Auth Network] loading_failed: instance_id={}, profile={}, target_id={}, request_id={}, duration_ms={:?}, error_text={}, canceled={}, blocked_reason={}",
                    instance_id,
                    profile_key,
                    target_label,
                    request_id,
                    duration_ms,
                    sanitize_cdp_text(
                        params.get("errorText").and_then(Value::as_str).unwrap_or(""),
                    ),
                    params.get("canceled").and_then(Value::as_bool).unwrap_or(false),
                    params.get("blockedReason").and_then(Value::as_str).unwrap_or(""),
                ));
            }
            "Network.webSocketCreated"
            | "Network.webSocketWillSendHandshakeRequest"
            | "Network.webSocketHandshakeResponseReceived"
            | "Network.webSocketClosed"
            | "Network.webSocketFrameError" => {
                let response = params.get("response").unwrap_or(&Value::Null);
                let url = params
                    .get("url")
                    .and_then(Value::as_str)
                    .or_else(|| response.get("url").and_then(Value::as_str))
                    .unwrap_or("");
                logger::log_codex_auth_diagnostic(&format!(
                    "[Codex Auth Network] {}: instance_id={}, profile={}, target_id={}, request_id={}, url={}, status={}, error={}",
                    method,
                    instance_id,
                    profile_key,
                    target_label,
                    params
                        .get("requestId")
                        .and_then(Value::as_str)
                        .unwrap_or(""),
                    sanitize_cdp_url(url),
                    response.get("status").and_then(Value::as_u64).unwrap_or(0),
                    sanitize_cdp_text(
                        params
                            .get("errorMessage")
                            .and_then(Value::as_str)
                            .unwrap_or(""),
                    ),
                ));
            }
            "Network.webSocketFrameSent" | "Network.webSocketFrameReceived" => {
                let response = params.get("response").unwrap_or(&Value::Null);
                logger::log_codex_auth_diagnostic(&format!(
                    "[Codex Auth Network] {}: instance_id={}, profile={}, target_id={}, request_id={}, opcode={}, payload_bytes={}",
                    method,
                    instance_id,
                    profile_key,
                    target_label,
                    params
                        .get("requestId")
                        .and_then(Value::as_str)
                        .unwrap_or(""),
                    response.get("opcode").and_then(Value::as_u64).unwrap_or(0),
                    response
                        .get("payloadData")
                        .and_then(Value::as_str)
                        .map(str::len)
                        .unwrap_or(0),
                ));
            }
            "Page.frameNavigated" => {
                let frame = params.get("frame").unwrap_or(&Value::Null);
                logger::log_codex_auth_diagnostic(&format!(
                    "[Codex Auth CDP] frame_navigated: instance_id={}, profile={}, target_id={}, frame_id={}, url={}, name={}",
                    instance_id,
                    profile_key,
                    target_label,
                    frame.get("id").and_then(Value::as_str).unwrap_or(""),
                    sanitize_cdp_url(frame.get("url").and_then(Value::as_str).unwrap_or("")),
                    sanitize_cdp_text(frame.get("name").and_then(Value::as_str).unwrap_or("")),
                ));
            }
            "Page.lifecycleEvent" => {
                logger::log_codex_auth_diagnostic(&format!(
                    "[Codex Auth CDP] lifecycle: instance_id={}, profile={}, target_id={}, frame_id={}, loader_id={}, name={}",
                    instance_id,
                    profile_key,
                    target_label,
                    params.get("frameId").and_then(Value::as_str).unwrap_or(""),
                    params.get("loaderId").and_then(Value::as_str).unwrap_or(""),
                    params.get("name").and_then(Value::as_str).unwrap_or(""),
                ));
            }
            "Runtime.consoleAPICalled" => {
                logger::log_codex_auth_diagnostic(&format!(
                    "[Codex Auth CDP] console: instance_id={}, profile={}, target_id={}, type={}, execution_context_id={}, arg_count={}",
                    instance_id,
                    profile_key,
                    target_label,
                    params.get("type").and_then(Value::as_str).unwrap_or(""),
                    params
                        .get("executionContextId")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                    params
                        .get("args")
                        .and_then(Value::as_array)
                        .map(Vec::len)
                        .unwrap_or(0),
                ));
                if let Some(signal) = cdp_console_auth_signal(params) {
                    logger::log_warn(&format!(
                        "[Codex Auth CDP] 捕获官方认证错误信号: instance_id={}, profile={}, target_id={}, source=console, code={}",
                        instance_id, profile_key, target_label, signal,
                    ));
                    logger::log_codex_auth_diagnostic(&format!(
                        "[Codex Auth CDP] auth_error_signal: instance_id={}, profile={}, target_id={}, source=console, code={}",
                        instance_id, profile_key, target_label, signal,
                    ));
                }
            }
            "Runtime.exceptionThrown" => {
                let details = params.get("exceptionDetails").unwrap_or(&Value::Null);
                logger::log_codex_auth_diagnostic(&format!(
                    "[Codex Auth CDP] exception: instance_id={}, profile={}, target_id={}, text={}, url={}, line={}, column={}",
                    instance_id,
                    profile_key,
                    target_label,
                    sanitize_cdp_text(details.get("text").and_then(Value::as_str).unwrap_or("")),
                    sanitize_cdp_url(details.get("url").and_then(Value::as_str).unwrap_or("")),
                    details.get("lineNumber").and_then(Value::as_i64).unwrap_or(-1),
                    details
                        .get("columnNumber")
                        .and_then(Value::as_i64)
                        .unwrap_or(-1),
                ));
            }
            "Log.entryAdded" => {
                let entry = params.get("entry").unwrap_or(&Value::Null);
                logger::log_codex_auth_diagnostic(&format!(
                    "[Codex Auth CDP] log_entry: instance_id={}, profile={}, target_id={}, level={}, source={}, text={}, url={}",
                    instance_id,
                    profile_key,
                    target_label,
                    entry.get("level").and_then(Value::as_str).unwrap_or(""),
                    entry.get("source").and_then(Value::as_str).unwrap_or(""),
                    sanitize_cdp_text(entry.get("text").and_then(Value::as_str).unwrap_or("")),
                    sanitize_cdp_url(entry.get("url").and_then(Value::as_str).unwrap_or("")),
                ));
                if let Some(signal) = auth_diagnostic_error_signal(
                    entry.get("text").and_then(Value::as_str).unwrap_or(""),
                ) {
                    logger::log_warn(&format!(
                        "[Codex Auth CDP] 捕获官方认证错误信号: instance_id={}, profile={}, target_id={}, source=log, code={}",
                        instance_id, profile_key, target_label, signal,
                    ));
                    logger::log_codex_auth_diagnostic(&format!(
                        "[Codex Auth CDP] auth_error_signal: instance_id={}, profile={}, target_id={}, source=log, code={}",
                        instance_id, profile_key, target_label, signal,
                    ));
                }
            }
            _ => {}
        }
    }
    if device_limit_observed {
        let snapshot = snapshot.get_or_insert_with(AuthPageSnapshot::default);
        snapshot.device_limit_observed = true;
        snapshot.device_limit_account_id = device_limit_account_id;
    }
    if let Some(snapshot) = snapshot.as_ref() {
        logger::log_codex_auth_diagnostic(&format!(
            "[Codex Auth CDP] target_snapshot: instance_id={}, profile={}, target_id={}, target_type={}, target_url={}, physical_url={}, route={}, route_source={}, title={}, ready_state={}, official_login_route={}, login_signal={}, login_ui_signal={}, login_ui_markers={:?}",
            instance_id,
            profile_key,
            target_label,
            target.target_type,
            sanitize_cdp_url(&target.url),
            sanitize_cdp_url(&snapshot.physical_url),
            snapshot.route,
            snapshot.route_source,
            sanitize_cdp_text(&snapshot.title),
            snapshot.ready_state,
            is_official_login_route(&snapshot.route),
            snapshot.login_signal(),
            snapshot.has_login_ui_signal(),
            snapshot.login_ui_markers,
        ));
    } else {
        logger::log_codex_auth_diagnostic(&format!(
            "[Codex Auth CDP] target_snapshot_missing: instance_id={}, profile={}, target_id={}, target_type={}, target_url={}, reason=no_runtime_snapshot",
            instance_id,
            profile_key,
            target_label,
            target.target_type,
            sanitize_cdp_url(&target.url),
        ));
    }
    snapshot
}

/// 轻量读取当前页面认证快照。
///
/// 实时状态判断只需要一次 `Runtime.evaluate`，不启用 `Network`、`Log` 或页面生命周期
/// 事件，避免每轮轮询把官方客户端的全部网络事件复制到本地。完整网络诊断由低频后台任务
/// 单独执行。
async fn monitor_cdp_target_snapshot(
    instance_id: &str,
    profile_key: &str,
    target: &CdpTarget,
) -> Option<AuthPageSnapshot> {
    let Some(websocket_url) = target.websocket_url.as_deref() else {
        return None;
    };
    let socket = timeout(CDP_CONNECT_TIMEOUT, connect_async(websocket_url)).await;
    let Ok(Ok((mut socket, _))) = socket else {
        return None;
    };
    // Arm IME tracking before the first quota-triggered switch. No composer
    // content is included in the authentication snapshot.
    let expression = if instance_id == crate::commands::codex_instance::DEFAULT_INSTANCE_ID
        && config::get_user_config().codex_auto_switch_enabled
    {
        format!("({})(true);\n{AUTH_DIAGNOSTIC_SCRIPT}", activity::DRAFT_SCRIPT)
    } else {
        AUTH_DIAGNOSTIC_SCRIPT.to_owned()
    };
    let _ = socket
        .send(Message::Text(
            json!({
                "id": 1,
                "method": "Runtime.evaluate",
                "params": {
                    "expression": expression,
                    "returnByValue": true,
                    "awaitPromise": false
                }
            })
            .to_string()
            .into(),
        ))
        .await;
    let capture_until = Instant::now() + AUTH_SNAPSHOT_TIMEOUT;
    loop {
        let remaining = capture_until.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return None;
        }
        let message = match timeout(remaining, socket.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => text,
            _ => return None,
        };
        let Ok(value) = serde_json::from_str::<Value>(&message) else {
            continue;
        };
        if value.get("id").and_then(Value::as_i64) != Some(1) {
            continue;
        }
        let snapshot = value
            .pointer("/result/result/value")
            .cloned()
            .and_then(|result| serde_json::from_value::<AuthPageSnapshot>(result).ok());
        if snapshot.is_none() {
            logger::log_codex_auth_diagnostic(&format!(
                "[Codex Auth CDP] lightweight_snapshot_missing: instance_id={}, profile={}, target_id={}, target_url={}, reason=runtime_evaluate_empty",
                instance_id,
                profile_key,
                target.target_id,
                sanitize_cdp_url(&target.url),
            ));
        }
        return snapshot;
    }
}

fn is_safe_cdp_websocket_url(raw: &str, expected_port: u16) -> bool {
    let Ok(parsed) = url::Url::parse(raw) else {
        return false;
    };
    if !matches!(parsed.scheme(), "ws" | "wss") {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let Ok(address) = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<IpAddr>()
    else {
        return false;
    };
    address.is_loopback() && parsed.port() == Some(expected_port)
}

fn auth_diagnostic_observation(
    targets: &[CdpTarget],
    snapshot: Option<AuthPageSnapshot>,
) -> AuthDiagnosticObservation {
    let Some(snapshot) = snapshot else {
        return AuthDiagnosticObservation::unavailable();
    };
    let login_route = is_official_login_route(&snapshot.route);
    let login_ui_signal = snapshot.has_login_ui_signal();
    let login_ui_markers = snapshot.login_ui_markers.clone();
    AuthDiagnosticObservation {
        cdp_available: true,
        target_count: targets.len(),
        route: snapshot.route,
        route_source: snapshot.route_source,
        title: snapshot.title,
        ready_state: snapshot.ready_state,
        login_route,
        login_ui_signal,
        login_ui_markers,
    }
}

async fn run_auth_diagnostic_loop(
    _app: AppHandle,
    instance_id: String,
    profile_key: String,
    profile_dir: PathBuf,
    port: u16,
    bind_account_id: Option<String>,
) {
    let Some(client) = activity::local_desktop_client() else {
        logger::log_warn("[Codex App Injection] 无法创建本机直连客户端");
        return;
    };
    let mut previous: Option<AuthDiagnosticObservation> = None;
    let mut previous_app_server: Option<AppServerDiagnosticObservation> = None;
    let mut app_server_poller = diagnostics::AppServerPoller::default();
    let mut last_network_diagnostic_at: Option<Instant> = None;
    let mut checked_login = false;
    let mut network_diagnostic = JoinSet::new();
    let oauth_read_gate = std::sync::Arc::new(tokio::sync::Semaphore::new(1));
    loop {
        if app_lifecycle::is_shutdown_started() {
            return;
        }

        // 只观察官方 Codex 应用页面，忽略 devtools、错误页和其它外部 target。
        // 这些页面的 URL/文字不能代表客户端是否跳转到登录页。
        let discovered_targets = query_targets(&client, port).await;
        logger::log_codex_auth_diagnostic(&format!(
            "[Codex Auth CDP] target_scan: instance_id={}, profile={}, bind_account_id={}, port={}, discovered_count={}, discovered_targets={}",
            instance_id,
            profile_key,
            bind_account_id.as_deref().unwrap_or(""),
            port,
            discovered_targets.len(),
            discovered_targets
                .iter()
                .map(|target| format!(
                    "{}:{}:{}:{}",
                    target.target_id,
                    target.target_type,
                    sanitize_cdp_url(&target.url),
                    target.websocket_url.is_some()
                ))
                .collect::<Vec<_>>()
                .join("|"),
        ));
        let targets: Vec<CdpTarget> = discovered_targets
            .into_iter()
            .filter(is_codex_app_target)
            .collect();
        if targets.is_empty() {
            logger::log_warn(&format!(
                "[Codex Auth CDP] no_codex_app_target: instance_id={}, profile={}, bind_account_id={}, port={}, reason=filtered_all_targets",
                instance_id,
                profile_key,
                bind_account_id.as_deref().unwrap_or(""),
                port,
            ));
        }
        // 轻量快照只用于诊断日志，不判断或写入账号的授权状态。
        let mut snapshot_tasks = JoinSet::new();
        for target in targets.iter().cloned() {
            let instance_id = instance_id.clone();
            let profile_key = profile_key.clone();
            snapshot_tasks.spawn(async move {
                let snapshot =
                    monitor_cdp_target_snapshot(&instance_id, &profile_key, &target).await;
                (target, snapshot)
            });
        }
        let mut selected_snapshot = None;
        while let Some(result) = snapshot_tasks.join_next().await {
            let Ok((target, snapshot)) = result else {
                logger::log_warn(&format!(
                    "[Codex Auth CDP] lightweight_snapshot_task_failed: instance_id={}, profile={}, reason=join_error",
                    instance_id, profile_key,
                ));
                continue;
            };
            logger::log_codex_auth_diagnostic(&format!(
                "[Codex Auth CDP] lightweight_snapshot_result: instance_id={}, profile={}, target_id={}, target_type={}, target_url={}, snapshot_present={}, snapshot_route={}, snapshot_official_login_route={}, snapshot_login_signal={}, snapshot_login_ui_signal={}, snapshot_login_ui_markers={}",
                instance_id,
                profile_key,
                target.target_id,
                target.target_type,
                sanitize_cdp_url(&target.url),
                snapshot.is_some(),
                snapshot.as_ref().map(|value| value.route.as_str()).unwrap_or(""),
                snapshot
                    .as_ref()
                    .is_some_and(|value| is_official_login_route(&value.route)),
                snapshot.as_ref().is_some_and(AuthPageSnapshot::login_signal),
                snapshot
                    .as_ref()
                    .is_some_and(AuthPageSnapshot::has_login_ui_signal),
                snapshot
                    .as_ref()
                    .map(|value| format!("{:?}", value.login_ui_markers))
                    .unwrap_or_default(),
            ));
            let Some(snapshot) = snapshot else {
                continue;
            };
            if snapshot.has_login_ui_signal() && !is_official_login_route(&snapshot.route) {
                logger::log_codex_auth_diagnostic(&format!(
                    "[Codex Auth CDP] login_ui_route_mismatch: instance_id={}, profile={}, target_id={}, physical_url={}, observed_route={}, route_source={}, markers={:?}, reason=official_desktop_uses_memory_router",
                    instance_id,
                    profile_key,
                    target.target_id,
                    sanitize_cdp_url(&snapshot.physical_url),
                    snapshot.route,
                    snapshot.route_source,
                    snapshot.login_ui_markers,
                ));
            }
            if selected_snapshot.is_none() || snapshot.login_signal() {
                selected_snapshot = Some(snapshot);
            }
            if selected_snapshot
                .as_ref()
                .is_some_and(AuthPageSnapshot::login_signal)
            {
                // 不能提前取消其它 target：它们可能仍在读取当前实例的页面状态。
            }
        }
        let network_diagnostic_due = last_network_diagnostic_at
            .map(|started_at| started_at.elapsed() >= AUTH_NETWORK_DIAGNOSTIC_INTERVAL)
            .unwrap_or(true);
        while network_diagnostic.try_join_next().is_some() {}
        if network_diagnostic_due && !targets.is_empty() && network_diagnostic.is_empty() {
            let check_login = !checked_login && selected_snapshot.as_ref()
                .is_some_and(|snapshot| snapshot.ready_state == "complete");
            checked_login |= check_login;
            last_network_diagnostic_at = Some(Instant::now());
            logger::log_codex_auth_diagnostic(&format!(
                "[Codex Auth Network] capture_scheduled: instance_id={}, profile={}, target_count={}, interval_secs={}",
                instance_id,
                profile_key,
                targets.len(),
                AUTH_NETWORK_DIAGNOSTIC_INTERVAL.as_secs(),
            ));
            network_diagnostic.spawn(diagnostics::capture_auth_network(
                instance_id.clone(),
                profile_key.clone(),
                profile_dir.clone(),
                bind_account_id.clone(),
                targets.clone(),
                oauth_read_gate.clone(),
                check_login,
            ));
        }

        if let Some(app_server) = app_server_poller.tick(&profile_dir).await {
            if previous_app_server.as_ref() != Some(&app_server) {
                logger::log_codex_auth_diagnostic(&format!(
                    "[Codex AppServer Diagnostic] state: instance_id={}, profile={}, bind_account_id={}, app_server_pids={:?}, sockets={}, stdio={}, auth_file={}",
                    instance_id,
                    profile_key,
                    bind_account_id.as_deref().unwrap_or(""),
                    app_server.pids,
                    app_server.sockets,
                    app_server.stdio,
                    app_server.auth_file,
                ));
                previous_app_server = Some(app_server);
            }
        }
        let observation = auth_diagnostic_observation(&targets, selected_snapshot);
        let changed = previous.as_ref() != Some(&observation);
        if changed {
            logger::log_codex_auth_diagnostic(&format!(
                "[Codex Auth CDP] 页面认证路由状态变化: instance_id={}, profile={}, bind_account_id={}, cdp_available={}, target_count={}, route={}, route_source={}, title={}, ready_state={}, login_route={}, login_ui_signal={}, login_ui_markers={:?}",
                instance_id,
                profile_key,
                bind_account_id.as_deref().unwrap_or(""),
                observation.cdp_available,
                observation.target_count,
                observation.route,
                observation.route_source,
                observation.title,
                observation.ready_state,
                observation.login_route,
                observation.login_ui_signal,
                observation.login_ui_markers,
            ));
            if observation.login_signal() {
                logger::log_warn(&format!(
                    "[Codex Auth CDP] 检测到官方登录状态: instance_id={}, route={}, login_route={}, login_ui_signal={}, login_signal={}",
                    instance_id,
                    observation.route,
                    observation.login_route,
                    observation.login_ui_signal,
                    observation.login_signal(),
                ));
            }
            previous = Some(observation.clone());
        }

        tokio::time::sleep(AUTH_DIAGNOSTIC_INTERVAL).await;
    }
}

include!("codex_app_injection_quota.rs");

async fn run_injection_loop(
    app: AppHandle,
    instance_id: String,
    profile_dir: PathBuf,
    port: u16,
    bind_account_id: Option<String>,
) {
    // Resolve the profile before starting any shared API Service pollers. A
    // platform model called DeepSeek or GPT still belongs to the bound source.
    let mut bound_provider_cache = None;
    if let Some(binding) = bind_account_id.clone() {
        let account = tokio::task::spawn_blocking(move || bound_api_key_account(Some(&binding)))
            .await
            .ok()
            .flatten();
        if let Some(account) = account {
            if let Some((platform, source)) = codex_account::acp_source(&account) {
                acp::run(port, &profile_dir, platform, source, &account.acp_models).await;
                return;
            }
            bound_provider_cache = Some(account);
        }
    }
    // 语音配置只在注入任务启动时读取一次。
    let voice_profile = profile_dir.clone();
    let voice_binding = bind_account_id.clone();
    let voice_script = match tokio::task::spawn_blocking(move || {
        voice_injection_script(&voice_profile, voice_binding.as_deref())
    })
    .await
    .unwrap_or_else(|_| Err("语音配置读取任务异常结束".into()))
    {
        Ok(script) => script,
        Err(error) => {
            logger::log_warn(&format!(
                "[Codex Voice] 读取启动配置失败: instance_id={}, error={}",
                instance_id, error
            ));
            None
        }
    };
    let Some(client) = activity::local_desktop_client() else {
        logger::log_warn("[Codex App Injection] 无法创建本机直连客户端");
        return;
    };
    // 余额接口是上游网络请求，必须自带超时，不能让注入循环被拖住。
    let balance_client = Client::builder()
        .timeout(DEEPSEEK_BALANCE_QUERY_TIMEOUT)
        .build()
        .unwrap_or_else(|_| Client::new());
    let mut last_quota_at = Instant::now() - QUOTA_REFRESH_INTERVAL;
    let mut last_balance_at = Instant::now() - DEEPSEEK_BALANCE_REFRESH_INTERVAL;
    let mut last_api_service_balance_at = Instant::now() - DEEPSEEK_BALANCE_REFRESH_INTERVAL;
    let mut quota = QuotaResponse::default();
    let mut balance: Option<DeepSeekBalanceSnapshot> = None;
    let mut api_service_balance_lines: Vec<InjectionBalanceLine> = Vec::new();
    let mut api_service_grok_lines: Vec<InjectionGrokQuotaLine> = Vec::new();
    let mut handled_refresh_token: Option<String> = None;
    let mut handled_balance_token: Option<String> = None;
    let mut bound_provider_at = if bound_provider_cache.is_some() {
        Instant::now()
    } else {
        Instant::now() - BOUND_PROVIDER_CACHE_TTL
    };
    let mut observed_model = None;
    let mut profile_poller = profile::ProfilePoller::new(&profile_dir);
    let mut last_model_resync_at = Instant::now() - MODEL_RESYNC_INTERVAL;
    let mut refresh_tasks = JoinSet::new();
    let mut quota_fetch_tasks = JoinSet::new();
    let mut balance_fetch_tasks = JoinSet::new();
    let mut quota_fetch_due = true;
    let mut quota_read = QuotaReadState::default();
    let mut monitor = quota_resume::Monitor::new(&instance_id);
    let mut balance_fetch_due = true;
    let mut balance_snapshot_pending = false;
    let mut snapshot_wait_started: Option<Instant> = None;
    let mut usage_poller = InjectionUsagePoller::new(&profile_dir);
    let mut pool_poller = pool::PoolPoller::default();
    let mut binding_poller = binding::BindingPoller::new(&profile_dir);
    let live_dialog = live::LiveDialogBridge::new(&profile_dir);
    let mut quota_refresh_error: Option<&str> = None;
    let mut voice_failure_logged = false;
    let mut transport = transport::Transport::default();
    let mut statusline_locale = StatuslineLocale::default();
    let mut activity = crate::modules::codex_native_api::acp_activity::Subscription::new(&profile_dir);
    let mut balance_locale = BalanceLocale::default();
    loop {
        if app_lifecycle::is_shutdown_started() {
            tokio::time::sleep(Duration::from_millis(50)).await;
            continue;
        }
        let mut polled_targets = None;
        if let Some(script) = &voice_script {
            let targets = transport.targets(&client, port, &mut polled_targets).await;
            let mut failed = false;
            for target in targets.iter().filter(|target| is_codex_app_target(target)) {
                failed |= !transport.voice(target, script).await;
            }
            if failed && !voice_failure_logged {
                logger::log_warn(&format!("[Codex Voice] 页面接入失败: instance_id={}, reason=cdp_install_or_evaluation_failed", instance_id));
            }
            voice_failure_logged = failed;
        }
        let mut refreshed_empty_pool = false;
        let mut received_snapshot = false;
        let mut usage_state = usage_poller.collect();
        if let Some(state) = usage_state.as_object_mut() {
            state.insert("__dialog".into(), live_dialog.collect());
            state.insert("__binding".into(), binding_poller.collect());
        }
        if let Some(result) = quota_fetch_tasks.try_join_next() {
            // A manual refresh supersedes the old in-flight snapshot, including its errors.
            if !quota_fetch_due {
                let result = result.unwrap_or_else(|_| Err("快照任务异常结束".into()));
                received_snapshot = result.is_ok();
                quota_read.finish(result, &mut quota);
            }
        }
        if let Some(result) = balance_fetch_tasks.try_join_next() {
            if !balance_fetch_due {
                if let Ok((lines, grok_lines)) = result {
                    if let Some(lines) = lines {
                        api_service_balance_lines = lines;
                    } else if balance_snapshot_pending && quota_refresh_error.is_none() {
                        quota_refresh_error = Some("refreshFailed");
                    }
                    if let Some(lines) = grok_lines {
                        api_service_grok_lines = lines;
                    } else if balance_snapshot_pending && quota_refresh_error.is_none() {
                        quota_refresh_error = Some("refreshFailed");
                    }
                } else if balance_snapshot_pending && quota_refresh_error.is_none() {
                    quota_refresh_error = Some("refreshFailed");
                }
                balance_snapshot_pending = false;
            }
        }
        if let Some(result) = refresh_tasks.try_join_next() {
            quota_fetch_due = true;
            quota_read.begin(matches!(&result, Ok(Ok(Some((count, total))))
                if *total > 0 && *count as usize == *total));
            balance_fetch_due = true;
            balance_snapshot_pending = true;
            snapshot_wait_started = Some(Instant::now());
            quota_refresh_error = match &result {
                Ok(Ok(Some((success_count, total)))) if (*success_count as usize) < *total => {
                    Some("refreshPartial")
                }
                Ok(Err(_)) | Err(_) => Some("accountRefreshFailed"),
                _ => None,
            };
            match result {
                Ok(Ok(Some((0, 0)))) => {
                    refreshed_empty_pool = true;
                    logger::log_info("[Codex App Injection] API 服务账号池为空，额度已归零");
                }
                Ok(Ok(Some((success_count, total)))) if success_count as usize == total => {
                    logger::log_info(&format!(
                        "[Codex App Injection] API 服务额度刷新完成: success={}/{}",
                        success_count, total
                    ));
                }
                Ok(Ok(Some((success_count, total)))) => {
                    logger::log_warn(&format!(
                        "[Codex App Injection] API 服务额度部分刷新完成: success={}/{}",
                        success_count, total
                    ));
                }
                Ok(Ok(None)) => {
                    logger::log_info("[Codex App Injection] 已等待另一个实例完成 API 服务额度刷新")
                }
                Ok(Err(error)) => logger::log_warn(&format!(
                    "[Codex App Injection] API 服务额度刷新失败: {}",
                    error
                )),
                Err(error) => logger::log_warn(&format!(
                    "[Codex App Injection] API 服务额度刷新任务异常结束: {}",
                    error
                )),
            }
        }
        if (quota_read.pending || balance_snapshot_pending)
            && snapshot_wait_started
                .is_some_and(|started| started.elapsed() >= Duration::from_secs(20))
        {
            // Keep stalled workers single-flight, but never leave the user's
            // refresh button permanently loading while disk/state locks wait.
            if quota_read.pending {
                quota_read.finish(Err("等待额度快照超时（20 秒）".into()), &mut quota);
            } else if quota_refresh_error.is_none() {
                quota_refresh_error = Some("refreshFailed");
            }
            snapshot_wait_started = None;
            if balance_snapshot_pending {
                balance_snapshot_pending = false;
                logger::log_warn("[Codex App Injection] 等待余额快照超时（20 秒）");
            }
        }
        let locale = config::get_user_config().language;
        // DeepSeek 绑定（网关列出 / CDP 注入 / 直连官方）统一在底部显示账号余额；
        // 只有 CDP 接入方式才需要额外的模型列表注入；官方 DeepSeek 仍额外注入余额。
        if bound_provider_at.elapsed() >= BOUND_PROVIDER_CACHE_TTL {
            bound_provider_at = Instant::now();
            // 账号文件短暂读取失败时保留上一份快照，不因为一次读取失败就撤掉余额。
            if let Some(account) = bound_api_key_account(bind_account_id.as_deref()) {
                bound_provider_cache = Some(account);
            }
        }
        // 只有「CDP 模型注入」或「可查官方余额」时才需要进入注入分支：
        // 第三方中转没有官方余额接口，只做模型清单注入。
        let relay = bound_provider_cache.as_ref()
            .and_then(crate::modules::codex_remote_service::account_statusline);
        let remote_account = bound_provider_cache.as_ref().filter(|account| {
            relay.is_some()
                || crate::modules::codex_remote_service::for_routing_account(account).is_some()
        });
        let deepseek_account = bound_provider_cache.as_ref().filter(|account| {
            crate::modules::codex_account::account_uses_cdp_model_injection(account)
                || deepseek_balance_endpoint(account).is_some()
        });
        if let Some(deepseek_account) = deepseek_account {
            let deepseek_cdp =
                crate::modules::codex_account::account_uses_cdp_model_injection(deepseek_account);
            if deepseek_cdp {
                let account_id = Some(deepseek_account.id.clone());
                let payload = crate::modules::codex_account::provider_injection_model_payload(
                    deepseek_account,
                );
                let script =
                    deepseek_model_injection_script(&payload, handled_refresh_token.as_deref());
                let targets = transport.targets(&client, port, &mut polled_targets).await;
                let mut pending_model = None;
                for target in targets {
                    if let Some(result) = transport.update(target, &script).await {
                        if let Some(model) = result.selected_model {
                            if handled_refresh_token.as_deref() != Some(model.as_str()) {
                                pending_model = Some(model);
                            }
                        }
                    }
                }
                if let (Some(account_id), Some(model)) = (account_id, pending_model) {
                    let profile_dir = profile_dir.clone();
                    let applied_model = model.clone();
                    match tauri::async_runtime::spawn_blocking(move || {
                        crate::modules::codex_account::apply_deepseek_cdp_startup_model(
                            &account_id,
                            &applied_model,
                            &profile_dir,
                        )
                    })
                    .await
                    {
                        Ok(Ok(_)) => {
                            handled_refresh_token = Some(model.clone());
                            observed_model = Some(model.clone());
                            logger::log_info(&format!(
                                "[Codex App Injection] DeepSeek CDP 已切换启动模型: model={}",
                                model
                            ));
                        }
                        Ok(Err(error)) => logger::log_warn(&format!(
                            "[Codex App Injection] DeepSeek CDP 切换模型失败: {}",
                            error
                        )),
                        Err(error) => logger::log_warn(&format!(
                            "[Codex App Injection] DeepSeek CDP 切换模型任务异常: {}",
                            error
                        )),
                    }
                }
            }
            if enabled_for_app() && remote_account.is_none() {
                if last_balance_at.elapsed() >= DEEPSEEK_BALANCE_REFRESH_INTERVAL {
                    if let Some(value) =
                        fetch_deepseek_balance(&balance_client, deepseek_account).await
                    {
                        balance = Some(value);
                    }
                    last_balance_at = Instant::now();
                }
                balance_locale.update(&locale);
                let script =
                    balance_locale.script(balance.as_ref(), handled_balance_token.as_deref());
                let targets = transport.targets(&client, port, &mut polled_targets).await;
                let mut pending_refresh_token = None;
                for target in targets {
                    if let Some(result) = transport.update(target, &script).await {
                        if let Some(token) = result.refresh_request_token {
                            if handled_balance_token.as_deref() != Some(token.as_str()) {
                                pending_refresh_token = Some(token);
                            }
                        }
                    }
                }
                if let Some(token) = pending_refresh_token {
                    handled_balance_token = Some(token);
                    if let Some(value) =
                        fetch_deepseek_balance(&balance_client, deepseek_account).await
                    {
                        balance = Some(value);
                    }
                    last_balance_at = Instant::now();
                    // 立刻重绘一次，让刷新按钮结束 loading 状态。
                    let refreshed_script =
                        balance_locale.script(balance.as_ref(), handled_balance_token.as_deref());
                    for target in targets {
                        let _ = transport.update(target, &refreshed_script).await;
                    }
                }
            }
            if remote_account.is_none() {
                tokio::time::sleep(INJECTION_INTERVAL).await;
                continue;
            }
        }
        if (!supports_bind_account(bind_account_id.as_deref()) && remote_account.is_none())
            || (remote_account.is_some() && !enabled_for_app())
        {
            tokio::time::sleep(INJECTION_INTERVAL).await;
            continue;
        }
        if refreshed_empty_pool {
            quota = QuotaResponse::empty_pool();
        }
        if (quota_fetch_due || last_quota_at.elapsed() >= QUOTA_REFRESH_INTERVAL)
            && quota_fetch_tasks.is_empty()
        {
            quota_fetch_due = false;
            last_quota_at = Instant::now();
            let client = client.clone();
            let profile = profile_dir.clone();
            let remote_account = remote_account.cloned();
            quota_fetch_tasks.spawn(async move {
                let remote = remote_account.is_some();
                // Prefer the actual profile hop. Remote bindings can supply their own endpoint.
                let gateway = tauri::async_runtime::spawn_blocking(move || {
                    profile::read_profile(&profile)
                        .map_err(|error| format!("实例配置读取失败: {:?}", error.kind()))?
                        .gateway
                        .ok_or_else(|| "未找到实例网关配置".to_owned())
                })
                .await
                .unwrap_or_else(|_| Err("实例配置读取任务异常结束".into()))
                .or_else(|reason| {
                    let Some(account) = remote_account else { return Err(reason) };
                    let (Some(base_url), Some(api_key)) = (account.api_base_url, account.openai_api_key)
                    else { return Err(reason) };
                    Ok(ProfileGatewayConfig {
                        base_url,
                        api_key,
                        provider_name: "Cockpit Tools".into(),
                        managed_voice: false,
                    })
                })?;
                let value = fetch_quota(&client, &gateway, remote).await?;
                if value.account_count == Some(0)
                    && value.acp_pools.is_empty()
                    && value.provider_quotas.is_empty()
                {
                    match api_service_account_pool_is_empty(&gateway).await {
                        Ok(Some(true)) => {}
                        Ok(Some(false)) => return Err("返回空快照，但账号池非空".into()),
                        Ok(None) => return Err("返回空快照，未匹配到账号池".into()),
                        Err(_) => return Err("返回空快照，账号池状态读取失败".into()),
                    }
                }
                Ok(value)
            });
        }
        // Slow balance requests must never delay the usage status line or its heartbeat.
        if remote_account.is_none()
            && (balance_fetch_due
                || last_api_service_balance_at.elapsed() >= DEEPSEEK_BALANCE_REFRESH_INTERVAL)
        {
            if balance_fetch_tasks.is_empty() {
                let client = balance_client.clone();
                let locale = locale.clone();
                balance_fetch_tasks.spawn(async move {
                    tokio::join!(
                        fetch_api_service_balance_lines(&client),
                        api_service_grok_quota_lines(&locale)
                    )
                });
                balance_fetch_due = false;
                last_api_service_balance_at = Instant::now();
            }
        }
        let profile = profile_poller.tick().await;
        let gateway = profile.gateway.as_ref();
        if let Some(state) = usage_state.as_object_mut() {
            if let Some(error) = quota_read.error {
                state.insert("__quotaReadError".into(), json!(error));
            }
            // Use the current binding's descriptor even during the first refresh.
            // A late quota response for a previous Key cannot replace it.
            if let Some(view) = relay {
                state.insert("__remoteService".into(), json!(view));
            } else {
                if let Some(remote) = &quota.remote {
                    state.insert("__remoteService".into(), remote.clone());
                }
                state.insert("__accountPool".into(), pool_poller.collect(gateway));
            }
            state.insert("__acpProgress".into(), activity.snapshot());
        }
        let provider_name = gateway
            .map(|value| value.provider_name.as_str())
            .unwrap_or("Codex");
        if observed_model.is_none() {
            observed_model = profile.selected_model.clone();
        }
        let badge_kind = injection_badge_kind_for_model(observed_model.as_deref());
        statusline_locale.update(&locale);
        let script = injection_script(
            provider_name,
            &quota,
            &statusline_locale,
            !refresh_tasks.is_empty() || quota_read.pending || balance_snapshot_pending,
            handled_refresh_token.as_deref(),
            &api_service_balance_lines,
            &api_service_grok_lines,
            badge_kind,
            observed_model.as_deref(),
            &usage_state,
            quota_refresh_error,
        );
        let targets = transport.targets(&client, port, &mut polled_targets).await;
        live_dialog.reconcile(targets, port);
        if received_snapshot && supports_bind_account(bind_account_id.as_deref())
            && quota.remote.is_none() && quota.acp_pools.is_empty() && quota.provider_quotas.is_empty()
        {
            monitor.poll(targets, quota.resume_ready, quota.resume_reset_at);
        }
        let mut refresh_request_token = None;
        let mut visible_model = None;
        let mut model_reported = false;
        let mut visible_threads = Vec::new();
        let mut dialog_requests = Vec::new();
        for target in targets {
            if let Some(result) = transport.update(target, &script).await {
                if !live_dialog.ready(target) {
                    if let Some(query) = result.dialog_request {
                        dialog_requests.push(query);
                    }
                }
                if let Some(thread_id) = result.thread_id {
                    if result.runtime_help {
                        activity.open_help(&thread_id);
                    }
                    visible_threads.push((
                        thread_id,
                        result
                            .usage_selection
                            .unwrap_or_else(|| binding_poller.selection()),
                    ));
                }
                if let Some(token) = result.refresh_request_token {
                    if handled_refresh_token.as_deref() != Some(token.as_str()) {
                        refresh_request_token = Some(token);
                    }
                }
                if result.selected_model.is_some() {
                    visible_model = result.selected_model;
                }
            }
        }
        usage_poller.request_with_selection(visible_threads);
        live_dialog.request(dialog_requests);
        if let Some(model) = visible_model {
            model_reported = true;
            if observed_model.as_deref() != Some(model.as_str()) {
                observed_model = Some(model);
                let next_kind = injection_badge_kind_for_model(observed_model.as_deref());
                if next_kind != badge_kind {
                    let switched_script = injection_script(
                        provider_name,
                        &quota,
                        &statusline_locale,
                        !refresh_tasks.is_empty()
                            || quota_read.pending
                            || balance_snapshot_pending,
                        handled_refresh_token.as_deref(),
                        &api_service_balance_lines,
                        &api_service_grok_lines,
                        next_kind,
                        observed_model.as_deref(),
                        &usage_state,
                        quota_refresh_error,
                    );
                    for target in targets {
                        let _ = transport.update(target, &switched_script).await;
                    }
                }
            }
        }
        // 页面读不到模型名（选择器展开、界面尚未渲染完）时，用实例 config.toml 的
        // 已选模型兜底刷新，避免底部徽章长期停在切换前的模型上。
        if !model_reported && last_model_resync_at.elapsed() >= MODEL_RESYNC_INTERVAL {
            last_model_resync_at = Instant::now();
            if let Some(model) = &profile.selected_model {
                observed_model = Some(model.clone());
            }
        }
        if let Some(token) = refresh_request_token.filter(|_| refresh_tasks.is_empty()) {
            handled_refresh_token = Some(token);
            if remote_account.is_some() {
                quota_fetch_due = true;
                quota_read.begin(false);
                snapshot_wait_started = Some(Instant::now());
                quota_refresh_error = None;
                continue;
            }
            pool_poller.refresh();
            quota_refresh_error = None;
            // 手动刷新同时把余额与 Grok 额度快照请求一次，点刷新不会只更新账号池。
            balance_fetch_due = true;
            let refreshing_kind = injection_badge_kind_for_model(observed_model.as_deref());
            let refreshing_script = injection_script(
                provider_name,
                &quota,
                &statusline_locale,
                true,
                handled_refresh_token.as_deref(),
                &api_service_balance_lines,
                &api_service_grok_lines,
                refreshing_kind,
                observed_model.as_deref(),
                &usage_state,
                quota_refresh_error,
            );
            for target in targets {
                let _ = transport.update(target, &refreshing_script).await;
            }
            let app = app.clone();
            let profile = profile_dir.clone();
            refresh_tasks.spawn(async move {
                timeout(
                    Duration::from_secs(120),
                    refresh_profile_quota(&app, profile),
                )
                .await
                .unwrap_or_else(|_| Err("API 服务额度刷新超时".to_string()))
            });
        }
        tokio::select! {
            _ = activity.changed() => {},
            _ = tokio::time::sleep(INJECTION_INTERVAL) => {},
        }
    }
}
