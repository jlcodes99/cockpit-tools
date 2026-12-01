//! Mount the status capsule in Cockpit-launched Antigravity desktop windows.

use std::collections::HashMap;
use std::net::TcpListener;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde_json::json;

use super::{app_cdp, app_lifecycle, config, i18n, logger};

const POLL_INTERVAL: Duration = Duration::from_secs(2);
const CONNECTION_GRACE: Duration = Duration::from_secs(45);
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
    task: tauri::async_runtime::JoinHandle<()>,
}

static ATTACHMENTS: OnceLock<Mutex<HashMap<String, Attachment>>> = OnceLock::new();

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
    let client = Client::builder().no_proxy().build().map_err(|error| error.to_string())?;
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
                            app_cdp::evaluate_target::<String>(target, &expression, true).await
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
            task: tauri::async_runtime::spawn(attach(port)),
        },
    );
}

pub fn stop_all() {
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

async fn attach(port: u16) {
    let Ok(client) = Client::builder().no_proxy().build() else {
        return;
    };
    let mut last_connection = Instant::now();
    let mut attachment_ready = false;
    let mut preferences_pending = true;
    let preferences_deadline = Instant::now() + CONNECTION_GRACE;
    let mut preferences_target: Option<app_cdp::CdpTarget> = None;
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
            status_ready
        }))
        .await;
        attachment_ready |= settings.is_none() || results.into_iter().any(|ready| ready);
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
            .insert("test-profile".into(), Attachment { port, task });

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
}
