//! Mount the status capsule in Cockpit-launched Antigravity desktop windows.

use std::collections::HashMap;
use std::net::TcpListener;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde_json::json;
use tauri::Emitter;

use super::{app_cdp, app_lifecycle, config, i18n, logger};

const POLL_INTERVAL: Duration = Duration::from_secs(2);
const CONNECTION_GRACE: Duration = Duration::from_secs(45);
const QUOTA_SYNC_ACTIVE_TTL: Duration = Duration::from_secs(90);
const SHUTDOWN_CLEANUP_TIMEOUT: Duration = Duration::from_millis(550);
const DISPOSE_SCRIPT: &str = "window.__cockpitAntigravityComposer?.dispose?.(); \
    window.__cockpitAntigravityLocalization?.setEnabled?.(false); true";
const LOCALIZATION_SCRIPT: &str = concat!(
    "(",
    include_str!("antigravity_desktop_localization.js"),
    ")(",
    include_str!("antigravity_desktop_zh_cn.json"),
    ",",
    include_str!("antigravity_desktop_zh_cn_templates.json"),
    ")"
);

pub(crate) const QUOTA_CAPSULE_SYNC_CHANGED_EVENT: &str = "antigravity:quota-capsule-sync-changed";

struct Attachment {
    port: u16,
    task: tauri::async_runtime::JoinHandle<()>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LiveQuotaSyncEntry {
    account_id: String,
    last_synced_at: Instant,
}

struct LiveQuotaSyncGuard {
    attachment_id: u64,
}

impl Drop for LiveQuotaSyncGuard {
    fn drop(&mut self) {
        clear_live_quota_sync(self.attachment_id);
    }
}

static ATTACHMENTS: OnceLock<Mutex<HashMap<String, Attachment>>> = OnceLock::new();
static NEXT_ATTACHMENT_ID: AtomicU64 = AtomicU64::new(1);
static LIVE_QUOTA_SYNC: OnceLock<Mutex<HashMap<u64, LiveQuotaSyncEntry>>> = OnceLock::new();

fn live_quota_sync_map() -> &'static Mutex<HashMap<u64, LiveQuotaSyncEntry>> {
    LIVE_QUOTA_SYNC.get_or_init(|| Mutex::new(HashMap::new()))
}

fn emit_quota_capsule_sync_changed() {
    if let Some(app) = crate::get_app_handle().cloned() {
        let _ = app.emit(
            QUOTA_CAPSULE_SYNC_CHANGED_EVENT,
            json!({
                "platformId": "antigravity"
            }),
        );
    }
}

fn has_active_live_quota_sync_at(
    enabled: bool,
    entries: &HashMap<u64, LiveQuotaSyncEntry>,
    account_id: &str,
    now: Instant,
    ttl: Duration,
) -> bool {
    if !enabled || account_id.trim().is_empty() {
        return false;
    }
    entries.values().any(|entry| {
        entry.account_id == account_id && now.saturating_duration_since(entry.last_synced_at) <= ttl
    })
}

fn record_live_quota_sync_in(
    entries: &mut HashMap<u64, LiveQuotaSyncEntry>,
    attachment_id: u64,
    account_id: String,
    now: Instant,
    ttl: Duration,
) -> bool {
    if account_id.trim().is_empty() {
        return clear_live_quota_sync_in(entries, attachment_id, now, ttl);
    }
    let was_active_for_new = has_active_live_quota_sync_at(true, entries, &account_id, now, ttl);
    let previous = entries.insert(
        attachment_id,
        LiveQuotaSyncEntry {
            account_id: account_id.clone(),
            last_synced_at: now,
        },
    );
    let lost_previous_account = previous.as_ref().is_some_and(|prev| {
        prev.account_id != account_id
            && now.saturating_duration_since(prev.last_synced_at) <= ttl
            && !has_active_live_quota_sync_at(true, entries, &prev.account_id, now, ttl)
    });
    !was_active_for_new || lost_previous_account
}

fn clear_live_quota_sync_in(
    entries: &mut HashMap<u64, LiveQuotaSyncEntry>,
    attachment_id: u64,
    now: Instant,
    ttl: Duration,
) -> bool {
    let Some(removed) = entries.remove(&attachment_id) else {
        return false;
    };
    !has_active_live_quota_sync_at(true, entries, &removed.account_id, now, ttl)
}

fn prune_stale_live_quota_sync_in(
    entries: &mut HashMap<u64, LiveQuotaSyncEntry>,
    attachment_id: u64,
    now: Instant,
    ttl: Duration,
) -> bool {
    let is_stale = entries
        .get(&attachment_id)
        .is_some_and(|entry| now.saturating_duration_since(entry.last_synced_at) > ttl);
    if !is_stale {
        return false;
    }
    clear_live_quota_sync_in(entries, attachment_id, now, ttl)
}

fn record_live_quota_sync(attachment_id: u64, account_id: String) {
    let changed = {
        let mut entries = live_quota_sync_map()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        record_live_quota_sync_in(
            &mut entries,
            attachment_id,
            account_id,
            Instant::now(),
            QUOTA_SYNC_ACTIVE_TTL,
        )
    };
    if changed {
        emit_quota_capsule_sync_changed();
    }
}

fn clear_live_quota_sync(attachment_id: u64) {
    let changed = {
        let mut entries = live_quota_sync_map()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        clear_live_quota_sync_in(
            &mut entries,
            attachment_id,
            Instant::now(),
            QUOTA_SYNC_ACTIVE_TTL,
        )
    };
    if changed {
        emit_quota_capsule_sync_changed();
    }
}

fn prune_stale_live_quota_sync(attachment_id: u64) {
    let changed = {
        let mut entries = live_quota_sync_map()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        prune_stale_live_quota_sync_in(
            &mut entries,
            attachment_id,
            Instant::now(),
            QUOTA_SYNC_ACTIVE_TTL,
        )
    };
    if changed {
        emit_quota_capsule_sync_changed();
    }
}

/// Return true when Quota Capsule is enabled and has actively synced the given
/// account from a Cockpit-launched Antigravity session recently.
pub(crate) fn is_quota_capsule_sync_active_for_account(account_id: &str) -> bool {
    let enabled = config::get_user_config().antigravity_desktop_quota_capsule_enabled;
    if !enabled {
        return false;
    }
    let entries = live_quota_sync_map()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    has_active_live_quota_sync_at(
        enabled,
        &entries,
        account_id,
        Instant::now(),
        QUOTA_SYNC_ACTIVE_TTL,
    )
}

pub(crate) fn needs_cdp_attachment(cfg: &config::UserConfig) -> bool {
    cfg.antigravity_desktop_chinese_enabled
        || cfg.antigravity_desktop_quota_capsule_enabled
        || cfg.antigravity_desktop_layout != config::AntigravityDesktopLayout::SoftwareEngineering
        || cfg.antigravity_desktop_permission != config::AntigravityDesktopPermission::RequestReview
}

/// Keep a user-supplied debug configuration intact. Otherwise pass a
/// Cockpit-owned loopback port before any positional arguments.
pub(super) fn launch(
    profile: &str,
    args: &[String],
    start: impl FnOnce(&[String]) -> Result<u32, String>,
) -> Result<u32, String> {
    launch_with_readiness(profile, args, None, start)
}

pub(super) fn launch_with_readiness(
    profile: &str,
    args: &[String],
    expected_email: Option<&str>,
    start: impl FnOnce(&[String]) -> Result<u32, String>,
) -> Result<u32, String> {
    let attach = needs_cdp_attachment(&config::get_user_config());
    if !attach && expected_email.is_none() {
        return start(args);
    }
    let split = args
        .iter()
        .position(|arg| arg == "--")
        .unwrap_or(args.len());
    if args[..split].iter().any(|arg| {
        matches!(
            arg.split('=').next(),
            Some(
                "--remote-debugging-port"
                    | "--remote-debugging-address"
                    | "--remote-debugging-pipe"
            )
        )
    }) {
        let port_file = std::path::Path::new(profile).join("DevToolsActivePort");
        let previous = std::fs::read_to_string(&port_file).ok();
        let pid = start(args)?;
        if let Some(email) = expected_email {
            tauri::async_runtime::block_on(wait_for_desktop_account(
                pid,
                || {
                    let current = std::fs::read_to_string(&port_file).ok()?;
                    if previous.as_ref() == Some(&current) {
                        return None;
                    }
                    current.lines().next()?.parse().ok()
                },
                email,
            ))?;
        }
        return Ok(pid);
    }
    let port = match TcpListener::bind("127.0.0.1:0").and_then(|socket| socket.local_addr()) {
        Ok(address) => address.port(),
        Err(error) => {
            logger::log_warn(&format!(
                "[Antigravity Composer] 无法准备本地调试端口: {error}"
            ));
            return if expected_email.is_some() {
                Err(format!("无法准备 Antigravity 登录验证端口: {error}"))
            } else {
                start(args)
            };
        }
    };

    let mut launch_args = args[..split].to_vec();
    launch_args.push("--remote-debugging-address=127.0.0.1".into());
    launch_args.push(format!("--remote-debugging-port={port}"));
    launch_args.extend_from_slice(&args[split..]);
    let pid = start(&launch_args)?;
    if let Some(email) = expected_email {
        tauri::async_runtime::block_on(wait_for_desktop_account(pid, || Some(port), email))?;
    }
    if attach {
        start_attachment(profile, port);
    }
    Ok(pid)
}

async fn wait_for_desktop_account(
    pid: u32,
    port: impl Fn() -> Option<u16>,
    email: &str,
) -> Result<(), String> {
    let client = Client::builder()
        .no_proxy()
        .build()
        .map_err(|error| error.to_string())?;
    let expression = format!(
        "({})({})",
        include_str!("antigravity_desktop_readiness.js"),
        json!(email)
    );
    let mut observed = None;
    let ready = tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            if let Some(port) = port() {
                if let Some(targets) = app_cdp::query_targets(&client, port, is_chat_target).await {
                    for target in &targets {
                        if let Some(status) =
                            evaluate_on_hub::<String>(target, &expression, true).await
                        {
                            if status == "ready" {
                                return;
                            }
                            observed = Some(status);
                        }
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(350)).await;
        }
    })
    .await;
    let state = match (ready.is_ok(), observed.as_deref()) {
        (true, _) => "match",
        (_, Some("mismatch")) => "mismatch",
        (_, Some("unauthorized")) => "unauthorized",
        _ => "not_ready",
    };
    logger::log_info(&format!("[AG Switch] stage=desktop_readiness login={state}"));
    ready.map_err(|_| {
        let reason = match observed.as_deref() {
            Some("mismatch") => "客户端登录账号与目标账号不一致",
            Some("unauthorized") => "客户端未完成登录或服务拒绝访问，请检查账号授权",
            _ => "工作界面或登录状态未就绪",
        };
        format!("Antigravity 启动后 30 秒内未确认切号 (PID {pid})：{reason}")
    })
}

fn start_attachment(profile: &str, port: u16) {
    let initial_account_id = crate::modules::account::active_antigravity_desktop_account()
        .ok()
        .flatten()
        .map(|account| account.id);
    let mut attachments = ATTACHMENTS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if app_lifecycle::is_shutdown_started() {
        return;
    }
    attachments.retain(|_, attachment| !attachment.task.inner().is_finished());
    if let Some(attachment) = attachments.remove(profile) {
        attachment.task.abort();
    }
    attachments.insert(
        profile.to_owned(),
        Attachment {
            port,
            task: tauri::async_runtime::spawn(attach(
                port, initial_account_id, crate::modules::antigravity_switch_diagnostics::current(),
            )),
        },
    );
}

pub fn stop_all() {
    if let Some(entries) = LIVE_QUOTA_SYNC.get() {
        entries
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clear();
    }
    let Some(attachments) = ATTACHMENTS.get() else {
        return;
    };
    let active: Vec<_> = attachments
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .drain()
        .map(|(_, attachment)| {
            attachment.task.abort();
            attachment
        })
        .collect();
    if active.is_empty() {
        return;
    }

    let deadline = Instant::now() + SHUTDOWN_CLEANUP_TIMEOUT;
    let (done, completion) = std::sync::mpsc::channel();
    tauri::async_runtime::spawn(async move {
        let cleanup = async {
            let Ok(client) = Client::builder().no_proxy().build() else {
                return;
            };
            futures_util::future::join_all(active.into_iter().map(|attachment| {
                let client = &client;
                async move {
                    // Wait for cancellation so the poller cannot reinstall anything after cleanup.
                    let _ = attachment.task.await;
                    let Some(targets) =
                        app_cdp::query_targets(client, attachment.port, is_chat_target).await
                    else {
                        return;
                    };
                    futures_util::future::join_all(
                        targets
                            .iter()
                            .map(|target| evaluate_on_hub::<bool>(target, DISPOSE_SCRIPT, false)),
                    )
                    .await;
                }
            }))
            .await;
        };
        let _ = tokio::time::timeout_at(deadline.into(), cleanup).await;
        let _ = done.send(());
    });
    // The synchronous exit hooks can terminate the process as soon as they return.
    let _ = completion.recv_timeout(deadline.saturating_duration_since(Instant::now()));
}

fn is_chat_target(target: &app_cdp::CdpTarget) -> bool {
    target.target_type.as_deref() == Some("page")
        && target.url.as_deref().is_some_and(|raw| {
            reqwest::Url::parse(raw).is_ok_and(|url| {
                matches!(url.scheme(), "https" | "http")
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.host_str() == Some("127.0.0.1")
                    && url.port().is_some_and(|port| port != 0)
            })
        })
}

// A target can navigate between discovery and evaluation. Check the live page in
// the same evaluation as the script, including readiness, refresh and cleanup.
async fn evaluate_on_hub<T: serde::de::DeserializeOwned>(
    target: &app_cdp::CdpTarget,
    script: &str,
    await_promise: bool,
) -> Option<T> {
    let is_hub = include_str!("antigravity_hub_page.js");
    let guarded = format!("if (({is_hub})()) {{\n{script}\n}}");
    app_cdp::evaluate_target(target, &guarded, await_promise).await
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawComposerQuotaSnapshot {
    updated_at: i64,
    #[serde(default)]
    quota_responses_fresh: bool,
    #[serde(default)]
    summary: Option<serde_json::Value>,
    #[serde(default)]
    status: Option<serde_json::Value>,
}

impl RawComposerQuotaSnapshot {
    fn parse(&self) -> Option<crate::modules::quota::ComposerQuotaSnapshot> {
        let mut parsed = crate::modules::quota::quota_data_from_composer_snapshot(
            self.summary.as_ref(),
            self.status.as_ref(),
        )?;
        parsed.complete &= self.quota_responses_fresh;
        Some(parsed)
    }
}

async fn process_cdp_quota_snapshot(
    attachment_id: u64,
    raw: RawComposerQuotaSnapshot,
    switch_id: Option<u64>,
    attached_account_id: Option<String>,
    last_auto_switch_eval_ms: &mut i64,
) {
    let Some(parsed) = raw.parse() else {
        clear_live_quota_sync(attachment_id);
        return;
    };
    let snapshot_age_ms = chrono::Utc::now()
        .timestamp_millis()
        .saturating_sub(raw.updated_at);
    let complete = parsed.complete && snapshot_age_ms < QUOTA_SYNC_ACTIVE_TTL.as_millis() as i64;
    if !complete {
        clear_live_quota_sync(attachment_id);
    }
    if complete {
        if let (Some(id), Some(email)) = (switch_id, parsed.email.as_deref()) {
            crate::modules::antigravity_switch_diagnostics::client_snapshot(id, email);
        }
    }
    let email_for_sync = parsed.email;
    let quota_for_sync = parsed.quota;
    let attached_for_sync = attached_account_id;
    let outcome = match tauri::async_runtime::spawn_blocking(move || {
        crate::modules::account::sync_antigravity_quota_from_cdp(
            email_for_sync.as_deref(),
            attached_for_sync.as_deref(),
            quota_for_sync,
        )
    })
    .await
    {
        Ok(Ok(outcome)) => outcome,
        Ok(Err(error)) => {
            clear_live_quota_sync(attachment_id);
            logger::log_warn(&format!(
                "[Antigravity Composer] 同步 CDP 额度失败: {error}"
            ));
            return;
        }
        Err(error) => {
            clear_live_quota_sync(attachment_id);
            logger::log_warn(&format!(
                "[Antigravity Composer] CDP 额度同步任务异常: {error}"
            ));
            return;
        }
    };

    let now_ms = chrono::Utc::now().timestamp_millis();
    match outcome {
        crate::modules::account::CdpQuotaSyncOutcome::Updated { account_id } => {
            if complete {
                record_live_quota_sync(attachment_id, account_id);
            }
            *last_auto_switch_eval_ms = now_ms;
            if let Some(app) = crate::get_app_handle().cloned() {
                let _ = app.emit(
                    "accounts:changed",
                    json!({
                        "platformId": "antigravity",
                        "reason": "cdp-quota-sync"
                    }),
                );
                // Run post-update auto-switch off the attachment task because switching
                // Antigravity desktop replaces the running attachment.
                tauri::async_runtime::spawn(async move {
                    if let Err(error) =
                        crate::commands::account::evaluate_antigravity_after_quota_update(
                            &app,
                            Some("antigravity"),
                        )
                        .await
                    {
                        logger::log_warn(&format!(
                            "[Antigravity Composer] CDP 同步后评估切号/预警失败: {error}"
                        ));
                    }
                });
            }
        }
        crate::modules::account::CdpQuotaSyncOutcome::Unchanged { account_id } => {
            if complete {
                record_live_quota_sync(attachment_id, account_id);
            }
            if config::get_user_config().auto_switch_enabled
                && crate::modules::account::any_antigravity_candidate_reset_crossed(
                    *last_auto_switch_eval_ms,
                    now_ms,
                )
            {
                *last_auto_switch_eval_ms = now_ms;
                if let Some(app) = crate::get_app_handle().cloned() {
                    let _ = app.emit(
                        "accounts:changed",
                        json!({
                            "platformId": "antigravity",
                            "reason": "local-reset-elapsed"
                        }),
                    );
                    tauri::async_runtime::spawn(async move {
                        if let Err(error) =
                            crate::commands::account::evaluate_antigravity_after_quota_update(
                                &app,
                                Some("antigravity"),
                            )
                            .await
                        {
                            logger::log_warn(&format!(
                                "[Antigravity Composer] 重置时间到期后评估切号失败: {error}"
                            ));
                        }
                    });
                }
            }
        }
        crate::modules::account::CdpQuotaSyncOutcome::NoActiveAccount
        | crate::modules::account::CdpQuotaSyncOutcome::SkippedIdentityMismatch => {
            clear_live_quota_sync(attachment_id);
        }
    }
}

// Only accept known codes from the client. Never log arbitrary CDP output.
fn preference_restriction(value: &str) -> Option<(&str, &str)> {
    let (state, reason) = value.split_once(':')?;
    if matches!(state, "permission_restricted" | "restricted")
        && matches!(reason, "preset_disabled" | "option_disallowed" | "sandbox_unsupported" | "sandbox_unknown")
    {
        Some((state, reason))
    } else {
        None
    }
}

async fn attach(port: u16, attached_account_id: Option<String>, switch_id: Option<u64>) {
    let Ok(client) = Client::builder().no_proxy().build() else {
        return;
    };
    let attachment_id = NEXT_ATTACHMENT_ID.fetch_add(1, Ordering::Relaxed);
    let _live_sync_guard = LiveQuotaSyncGuard { attachment_id };
    let mut last_connection = Instant::now();
    let mut attachment_ready = false;
    let mut preferences_pending = true;
    let preferences_deadline = Instant::now() + CONNECTION_GRACE;
    let mut preferences_target: Option<app_cdp::CdpTarget> = None;
    let mut last_quota_snapshot_at: i64 = 0;
    let mut last_auto_switch_eval_ms: i64 = chrono::Utc::now().timestamp_millis();
    let mut tick = tokio::time::interval(POLL_INTERVAL);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tick.tick().await;
        if app_lifecycle::is_shutdown_started() {
            continue;
        }
        if !config::get_user_config().antigravity_desktop_quota_capsule_enabled {
            clear_live_quota_sync(attachment_id);
        } else {
            prune_stale_live_quota_sync(attachment_id);
        }
        let Some(targets) = app_cdp::query_targets(&client, port, is_chat_target).await else {
            if last_connection.elapsed() >= CONNECTION_GRACE {
                if !attachment_ready {
                    logger::log_warn("[Antigravity Composer] 启动后未连接到本地调试窗口");
                }
                return;
            }
            continue;
        };
        last_connection = Instant::now();
        if targets.is_empty() {
            continue;
        }
        let user_config = config::get_user_config();
        if preferences_pending && Instant::now() >= preferences_deadline {
            logger::log_warn("[Antigravity Preferences] 启动后未能确认客户端偏好设置");
            preferences_pending = false;
        }
        if preferences_pending {
            let preferences = json!({
                "layout": user_config.antigravity_desktop_layout,
                "permission": user_config.antigravity_desktop_permission,
            });
            let script = include_str!("antigravity_launch_preferences.js");
            let expression = format!("({script})({preferences})");
            let candidates = preferences_target
                .as_ref()
                .map(std::slice::from_ref)
                .unwrap_or(&targets);
            for target in candidates {
                match evaluate_on_hub::<String>(target, &expression, false)
                    .await
                    .as_deref()
                {
                    Some("applying") => {
                        preferences_target = Some(target.clone());
                        break;
                    }
                    Some("applied") => {
                        preferences_pending = false;
                        break;
                    }
                    Some(value) if value.contains(':') => {
                        if let Some((state, reason)) = preference_restriction(value) {
                            let run = switch_id.map(|id| format!(" run={id}")).unwrap_or_default();
                            logger::log_warn(&format!(
                                "[Antigravity Preferences]{run} status={state} reason={reason}"
                            ));
                            preferences_pending = false;
                            break;
                        }
                    }
                    Some(
                        status @ ("restricted"
                        | "layout_restricted"
                        | "permission_restricted"
                        | "unsupported"
                        | "failed"),
                    ) => {
                        logger::log_warn(&format!(
                            "[Antigravity Preferences] 客户端偏好设置结果: {status}"
                        ));
                        preferences_pending = false;
                        break;
                    }
                    _ => {}
                }
            }
        }
        let settings = user_config
            .antigravity_desktop_quota_capsule_enabled
            .then(|| script_settings(&user_config.language));
        let composer_refresh = match &settings {
            Some(settings) => {
                format!("window.__cockpitAntigravityComposer?.refresh?.({settings}) ?? false")
            }
            None => "window.__cockpitAntigravityComposer?.dispose?.() ?? false".into(),
        };
        let chinese_enabled = user_config.antigravity_desktop_chinese_enabled;
        let refresh = format!(
            "[{composer_refresh}, \
             window.__cockpitAntigravityLocalization?.setEnabled({chinese_enabled}) ?? {}]",
            !chinese_enabled
        );
        let install = settings.as_ref().map(build_script);
        let snapshot_expr = format!(
            "window.__cockpitAntigravityComposer?.quotaSnapshot?.({last_quota_snapshot_at}) ?? null"
        );
        let results = futures_util::future::join_all(targets.iter().map(|target| async {
            let Some((status_ready, language_ready)) =
                evaluate_on_hub::<(bool, bool)>(target, &refresh, false).await
            else {
                // Skip previews and navigating pages before sending the install scripts.
                return (false, None);
            };
            let status_ready = if let Some(script) = install.as_deref() {
                status_ready || evaluate_on_hub::<bool>(target, script, false).await == Some(true)
            } else {
                false
            };
            if !language_ready && chinese_enabled {
                evaluate_on_hub::<bool>(target, LOCALIZATION_SCRIPT, false).await;
            }
            let snapshot = if status_ready {
                evaluate_on_hub::<RawComposerQuotaSnapshot>(target, &snapshot_expr, false).await
            } else {
                None
            };
            (status_ready, snapshot)
        }))
        .await;
        let mut latest_snapshot: Option<RawComposerQuotaSnapshot> = None;
        let mut any_ready = false;
        for (ready, snapshot) in results {
            any_ready |= ready;
            if let Some(snapshot) = snapshot {
                if latest_snapshot
                    .as_ref()
                    .is_none_or(|current| snapshot.updated_at > current.updated_at)
                {
                    latest_snapshot = Some(snapshot);
                }
            }
        }
        attachment_ready |= settings.is_none() || any_ready;
        if let Some(snapshot) = latest_snapshot {
            if snapshot.updated_at > last_quota_snapshot_at {
                last_quota_snapshot_at = snapshot.updated_at;
                process_cdp_quota_snapshot(
                    attachment_id,
                    snapshot,
                    switch_id,
                    attached_account_id.clone(),
                    &mut last_auto_switch_eval_ms,
                )
                .await;
            }
        }
    }
}

fn script_settings(locale: &str) -> serde_json::Value {
    let tr = |key| i18n::translate(locale, key, &[]);
    json!({
        "title": tr("common.codexUsage.title"),
        "context": tr("common.codexUsage.contextShort"),
        "token": tr("common.codexUsage.token"),
        "noData": tr("common.noData"),
        "missing": tr("settings.general.codexAppUiInjectionMissingLabel"),
        "responseSpeed": tr("common.codexUsage.responseSpeed"),
        "overallSpeed": tr("common.codexUsage.overallSpeedWithThinking"),
        "streamingSpeed": tr("common.codexUsage.streamingSpeed"),
        "firstResponse": tr("common.codexUsage.firstResponse"),
        "weekly": tr("settings.general.codexAppUiInjectionWeeklyLabel"),
        "fiveHour": tr("settings.general.codexAppUiInjectionFiveHourLabel"),
        "close": tr("common.close"),
        "unknown": tr("common.unknown"),
        "quota": tr("common.codexUsage.quotaTitle"),
        "locale": locale,
    })
}

fn build_script(settings: &serde_json::Value) -> String {
    let styles = json!([
        include_str!("codex_app_injection_footer.css"),
        include_str!("antigravity_composer_status.css"),
    ]);
    let script = include_str!("antigravity_composer_status.js");
    let data = include_str!("antigravity_composer_data.js");
    let context_usage = include_str!("composer_context_usage.js");
    format!("({script})({settings}, {data}, {styles}, {context_usage})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preference_status_only_accepts_known_reasons() {
        assert!(super::preference_restriction("permission_restricted:preset_disabled").is_some());
        assert!(super::preference_restriction("restricted:sandbox_unknown").is_some());
        assert!(super::preference_restriction("permission_restricted:secret@example.org").is_none());
        assert!(super::preference_restriction("restricted:option_disallowed\nsecret").is_none());
    }

    #[test]
    fn chat_targets_accept_both_hub_origins_and_require_a_local_page() {
        let matches = |kind: &str, url: &str| {
            let target = serde_json::from_value(json!({ "type": kind, "url": url })).unwrap();
            is_chat_target(&target)
        };
        assert!(matches("page", "https://127.0.0.1:43210/"));
        assert!(matches("page", "http://127.0.0.1:54321/c/example?tab=chat"));
        assert!(!matches("webview", "http://127.0.0.1:54321/"));
        for url in [
            "http://127.0.0.1/",
            "https://127.0.0.1:0/",
            "http://localhost:54321/",
            "http://127.0.0.1.example.org:54321/",
            "http://user@127.0.0.1:54321/",
            "ws://127.0.0.1:54321/",
            "about:blank",
        ] {
            assert!(!matches("page", url), "{url}");
        }
    }

    #[test]
    fn only_fresh_complete_cdp_snapshots_qualify_to_pause_refresh() {
        let summary = json!({"response": {"groups": [{"buckets": [
            {"bucketId": "3p-5h", "remainingFraction": 0.5},
            {"bucketId": "3p-weekly", "remainingFraction": 0.0}
        ]}]}});

        let status = json!({"userStatus": {"cascadeModelConfigData": {"clientModelConfigs": [
            {"modelId": "claude-sonnet", "quotaInfo": {"remainingFraction": 0.5}}
        ]}}});

        let mut snapshot = RawComposerQuotaSnapshot {
            updated_at: 1,
            quota_responses_fresh: true,
            summary: Some(summary.clone()),
            status: Some(status.clone()),
        };
        assert!(snapshot.parse().unwrap().complete);

        // The page keeps a cached response for its own rendering on partial failure.
        snapshot.quota_responses_fresh = false;
        assert!(!snapshot.parse().unwrap().complete);
        snapshot.quota_responses_fresh = true;

        snapshot.status = Some(json!({"userStatus": {}}));
        assert!(!snapshot.parse().unwrap().complete);
        snapshot.status = Some(status);
        snapshot.summary = Some(json!({"response": {"groups": []}}));
        assert!(!snapshot.parse().unwrap().complete);
        snapshot.summary = None;
        assert!(!snapshot.parse().unwrap().complete);

        let mut invalid_summary = summary;
        invalid_summary["response"]["groups"][0]["buckets"][1]["remainingFraction"] = json!(1.5);
        snapshot.summary = Some(invalid_summary);
        assert!(!snapshot.parse().unwrap().complete);
    }

    #[test]
    fn live_quota_sync_tracks_freshness_disable_and_replacement() {
        let mut entries = HashMap::new();
        let ttl = Duration::from_secs(90);
        let t0 = Instant::now();

        assert!(record_live_quota_sync_in(
            &mut entries,
            1,
            "acc-a".to_string(),
            t0,
            ttl
        ));
        assert!(!record_live_quota_sync_in(
            &mut entries,
            1,
            "acc-a".to_string(),
            t0 + Duration::from_secs(30),
            ttl
        ));
        assert!(has_active_live_quota_sync_at(
            true,
            &entries,
            "acc-a",
            t0 + Duration::from_secs(60),
            ttl
        ));
        assert!(!has_active_live_quota_sync_at(
            false,
            &entries,
            "acc-a",
            t0 + Duration::from_secs(60),
            ttl
        ));

        // Second attachment does not drop active state when first closes.
        assert!(!record_live_quota_sync_in(
            &mut entries,
            2,
            "acc-a".to_string(),
            t0 + Duration::from_secs(40),
            ttl
        ));
        assert!(!clear_live_quota_sync_in(
            &mut entries,
            1,
            t0 + Duration::from_secs(50),
            ttl
        ));
        assert!(has_active_live_quota_sync_at(
            true,
            &entries,
            "acc-a",
            t0 + Duration::from_secs(50),
            ttl
        ));

        // Pruning expires stale entries past TTL.
        assert!(!prune_stale_live_quota_sync_in(
            &mut entries,
            2,
            t0 + Duration::from_secs(120),
            ttl
        ));
        assert!(prune_stale_live_quota_sync_in(
            &mut entries,
            2,
            t0 + Duration::from_secs(131),
            ttl
        ));
        assert!(!has_active_live_quota_sync_at(
            true,
            &entries,
            "acc-a",
            t0 + Duration::from_secs(131),
            ttl
        ));
    }
}
