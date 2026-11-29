//! Mount the status capsule in Cockpit-launched Antigravity desktop windows.

use std::collections::HashMap;
use std::net::TcpListener;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde_json::json;
use tauri::Emitter;

use super::{app_cdp, app_lifecycle, config, i18n, logger};

const POLL_INTERVAL: Duration = Duration::from_secs(2);
const CONNECTION_GRACE: Duration = Duration::from_secs(45);
const LIVE_QUOTA_TTL: Duration = Duration::from_secs(45);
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

struct Attachment {
    port: u16,
    attached_account_id: Option<String>,
    task: tauri::async_runtime::JoinHandle<()>,
}

#[derive(Clone)]
struct LiveCdpQuotaSnapshot {
    observed_at: Instant,
    attached_account_id: Option<String>,
    email: Option<String>,
    quota: crate::models::quota::QuotaData,
}

static ATTACHMENTS: OnceLock<Mutex<HashMap<String, Attachment>>> = OnceLock::new();
static LATEST_CDP_QUOTA: OnceLock<Mutex<Option<LiveCdpQuotaSnapshot>>> = OnceLock::new();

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
    if !needs_cdp_attachment(&config::get_user_config()) {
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
        return start(args);
    }
    let port = match TcpListener::bind("127.0.0.1:0").and_then(|socket| socket.local_addr()) {
        Ok(address) => address.port(),
        Err(error) => {
            logger::log_warn(&format!(
                "[Antigravity Composer] 无法准备本地调试端口: {error}"
            ));
            return start(args);
        }
    };

    let mut launch_args = args[..split].to_vec();
    launch_args.push("--remote-debugging-address=127.0.0.1".into());
    launch_args.push(format!("--remote-debugging-port={port}"));
    launch_args.extend_from_slice(&args[split..]);
    let pid = start(&launch_args)?;
    start_attachment(profile, port);
    Ok(pid)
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
    if let Some(cache) = LATEST_CDP_QUOTA.get() {
        *cache.lock().unwrap_or_else(|error| error.into_inner()) = None;
    }
    attachments.insert(
        profile.to_owned(),
        Attachment {
            port,
            attached_account_id: initial_account_id.clone(),
            task: tauri::async_runtime::spawn(attach(port, initial_account_id)),
        },
    );
}

pub fn stop_all() {
    if let Some(cache) = LATEST_CDP_QUOTA.get() {
        *cache.lock().unwrap_or_else(|error| error.into_inner()) = None;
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
                    futures_util::future::join_all(targets.iter().map(|target| {
                        app_cdp::evaluate_target::<bool>(target, DISPOSE_SCRIPT, false)
                    }))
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
                url.scheme() == "https"
                    && url.host_str() == Some("127.0.0.1")
                    && url.port().is_some()
            })
        })
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawComposerQuotaSnapshot {
    updated_at: i64,
    #[serde(default)]
    summary: Option<serde_json::Value>,
    #[serde(default)]
    status: Option<serde_json::Value>,
}

fn store_live_cdp_quota(
    attached_account_id: Option<String>,
    email: Option<String>,
    quota: crate::models::quota::QuotaData,
) {
    let cache = LATEST_CDP_QUOTA.get_or_init(|| Mutex::new(None));
    *cache.lock().unwrap_or_else(|error| error.into_inner()) = Some(LiveCdpQuotaSnapshot {
        observed_at: Instant::now(),
        attached_account_id,
        email,
        quota,
    });
}

fn live_snapshot_matches_account(
    snapshot: &LiveCdpQuotaSnapshot,
    account: &crate::models::Account,
) -> bool {
    match snapshot
        .email
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(email) => email.eq_ignore_ascii_case(account.email.trim()),
        None => snapshot.attached_account_id.as_deref() == Some(account.id.as_str()),
    }
}

pub(crate) async fn try_live_quota_for_account(
    account: &crate::models::Account,
) -> Option<crate::models::quota::QuotaData> {
    if let Some(cache) = LATEST_CDP_QUOTA.get() {
        let guard = cache.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(snapshot) = guard.as_ref() {
            if snapshot.observed_at.elapsed() <= LIVE_QUOTA_TTL
                && live_snapshot_matches_account(snapshot, account)
            {
                return Some(snapshot.quota.clone());
            }
        }
    }

    let targets_info: Vec<(u16, Option<String>)> = ATTACHMENTS
        .get()?
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .values()
        .filter(|attachment| !attachment.task.inner().is_finished())
        .map(|attachment| (attachment.port, attachment.attached_account_id.clone()))
        .collect();
    if targets_info.is_empty() {
        return None;
    }

    let client = Client::builder().no_proxy().build().ok()?;
    for (port, attached_account_id) in targets_info {
        let Some(targets) = app_cdp::query_targets(&client, port, is_chat_target).await else {
            continue;
        };
        for target in targets {
            let Some(raw) = app_cdp::evaluate_target::<RawComposerQuotaSnapshot>(
                &target,
                "window.__cockpitAntigravityComposer?.quotaSnapshot?.(0) ?? null",
                false,
            )
            .await
            else {
                continue;
            };
            let Some(parsed) = crate::modules::quota::quota_data_from_composer_snapshot(
                raw.summary.as_ref(),
                raw.status.as_ref(),
            ) else {
                continue;
            };
            store_live_cdp_quota(
                attached_account_id.clone(),
                parsed.email.clone(),
                parsed.quota.clone(),
            );
            let snapshot = LiveCdpQuotaSnapshot {
                observed_at: Instant::now(),
                attached_account_id: attached_account_id.clone(),
                email: parsed.email,
                quota: parsed.quota,
            };
            if live_snapshot_matches_account(&snapshot, account) {
                return Some(snapshot.quota);
            }
        }
    }
    None
}

async fn process_cdp_quota_snapshot(
    raw: RawComposerQuotaSnapshot,
    attached_account_id: Option<String>,
    last_auto_switch_eval_ms: &mut i64,
) {
    let Some(parsed) = crate::modules::quota::quota_data_from_composer_snapshot(
        raw.summary.as_ref(),
        raw.status.as_ref(),
    ) else {
        return;
    };
    store_live_cdp_quota(
        attached_account_id.clone(),
        parsed.email.clone(),
        parsed.quota.clone(),
    );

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
            logger::log_warn(&format!("[Antigravity Composer] 同步 CDP 额度失败: {error}"));
            return;
        }
        Err(error) => {
            logger::log_warn(&format!(
                "[Antigravity Composer] CDP 额度同步任务异常: {error}"
            ));
            return;
        }
    };

    let now_ms = chrono::Utc::now().timestamp_millis();
    match outcome {
        crate::modules::account::CdpQuotaSyncOutcome::Updated { .. } => {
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
        crate::modules::account::CdpQuotaSyncOutcome::Unchanged { .. } => {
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
        | crate::modules::account::CdpQuotaSyncOutcome::SkippedIdentityMismatch => {}
    }
}

async fn attach(port: u16, attached_account_id: Option<String>) {
    let Ok(client) = Client::builder().no_proxy().build() else {
        return;
    };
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
                match app_cdp::evaluate_target::<String>(target, &expression, false)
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
            let (status_ready, language_ready) =
                app_cdp::evaluate_target::<(bool, bool)>(target, &refresh, false)
                    .await
                    .unwrap_or_default();
            let status_ready = if let Some(script) = install.as_deref() {
                status_ready
                    || app_cdp::evaluate_target::<bool>(target, script, false).await == Some(true)
            } else {
                false
            };
            if !language_ready && chinese_enabled {
                app_cdp::evaluate_target::<bool>(target, LOCALIZATION_SCRIPT, false).await;
            }
            let snapshot = if status_ready {
                app_cdp::evaluate_target::<RawComposerQuotaSnapshot>(target, &snapshot_expr, false)
                    .await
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
                    snapshot,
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
    use config::{AntigravityDesktopLayout, AntigravityDesktopPermission};

    fn client_defaults() -> config::UserConfig {
        config::UserConfig {
            antigravity_desktop_chinese_enabled: false,
            antigravity_desktop_quota_capsule_enabled: false,
            antigravity_desktop_layout: AntigravityDesktopLayout::SoftwareEngineering,
            antigravity_desktop_permission: AntigravityDesktopPermission::RequestReview,
            ..Default::default()
        }
    }

    #[test]
    fn client_defaults_skip_cdp_attachment() {
        assert!(!needs_cdp_attachment(&client_defaults()));
    }

    #[test]
    fn each_desktop_enhancement_requires_cdp_attachment() {
        for cfg in [
            config::UserConfig {
                antigravity_desktop_chinese_enabled: true,
                ..client_defaults()
            },
            config::UserConfig {
                antigravity_desktop_quota_capsule_enabled: true,
                ..client_defaults()
            },
            config::UserConfig {
                antigravity_desktop_layout: AntigravityDesktopLayout::KnowledgeWork,
                ..client_defaults()
            },
            config::UserConfig {
                antigravity_desktop_permission: AntigravityDesktopPermission::Auto,
                ..client_defaults()
            },
        ] {
            assert!(needs_cdp_attachment(&cfg));
        }
    }

    #[test]
    fn stop_all_aborts_polling_and_disposes_the_chat_target() {
        use axum::extract::ws::{Message, WebSocketUpgrade};
        use axum::{routing::get, Json, Router};

        let (sent, mut observed) = tokio::sync::oneshot::channel();
        let sent = std::sync::Arc::new(Mutex::new(Some(sent)));
        let (port, server) = tauri::async_runtime::block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let app = Router::new()
                .route(
                    "/json/list",
                    get(move || async move {
                        Json(json!([{
                            "type": "page",
                            "url": "https://127.0.0.1:12345/",
                            "webSocketDebuggerUrl": format!("ws://127.0.0.1:{port}/chat")
                        }]))
                    }),
                )
                .route(
                    "/chat",
                    get(move |upgrade: WebSocketUpgrade| async move {
                        upgrade.on_upgrade(move |mut socket| async move {
                            let Some(Ok(Message::Text(request))) = socket.recv().await else {
                                return;
                            };
                            let request: serde_json::Value =
                                serde_json::from_str(&request).unwrap();
                            if let Some(sent) = sent.lock().unwrap().take() {
                                let _ = sent.send(request.clone());
                            }
                            let response = json!({
                                "id": request["id"],
                                "result": {"result": {"value": true}}
                            });
                            let _ = socket
                                .send(Message::Text(response.to_string().into()))
                                .await;
                        })
                    }),
                );
            let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
            (port, server)
        });
        let task = tauri::async_runtime::spawn(std::future::pending());
        let poller = task.inner().abort_handle();
        ATTACHMENTS
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap()
            .insert(
                "test-profile".into(),
                Attachment {
                    port,
                    attached_account_id: None,
                    task,
                },
            );

        stop_all();
        server.abort();

        assert!(poller.is_finished());
        let request = observed
            .try_recv()
            .expect("cleanup must reach the chat target");
        assert_eq!(request["method"], "Runtime.evaluate");
        let expression = request["params"]["expression"].as_str().unwrap();
        assert!(expression.contains("window.__cockpitAntigravityComposer?.dispose?.()"));
        assert!(expression.contains("window.__cockpitAntigravityLocalization?.setEnabled?.(false)"));
        assert!(ATTACHMENTS.get().unwrap().lock().unwrap().is_empty());
    }

    #[test]
    fn live_cdp_quota_matches_by_email_and_falls_back_to_attached_id() {
        let account = crate::models::Account::new(
            "acc-1".into(),
            "User@Example.Test".into(),
            crate::models::TokenData::new("a".into(), "r".into(), 3600, None, None, None),
        );
        let with_email = LiveCdpQuotaSnapshot {
            observed_at: Instant::now(),
            attached_account_id: Some("other".into()),
            email: Some("user@example.test".into()),
            quota: crate::models::quota::QuotaData::new(),
        };
        assert!(live_snapshot_matches_account(&with_email, &account));

        let mismatched_email = LiveCdpQuotaSnapshot {
            observed_at: Instant::now(),
            attached_account_id: Some("acc-1".into()),
            email: Some("other@example.test".into()),
            quota: crate::models::quota::QuotaData::new(),
        };
        assert!(!live_snapshot_matches_account(&mismatched_email, &account));

        let no_email_same_id = LiveCdpQuotaSnapshot {
            observed_at: Instant::now(),
            attached_account_id: Some("acc-1".into()),
            email: None,
            quota: crate::models::quota::QuotaData::new(),
        };
        assert!(live_snapshot_matches_account(&no_email_same_id, &account));

        let no_email_other_id = LiveCdpQuotaSnapshot {
            observed_at: Instant::now(),
            attached_account_id: Some("acc-2".into()),
            email: None,
            quota: crate::models::quota::QuotaData::new(),
        };
        assert!(!live_snapshot_matches_account(&no_email_other_id, &account));
    }
}
