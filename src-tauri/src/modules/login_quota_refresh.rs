//! A saved login is usable before quota is known. Coalesce repeated updates
//! for each ID and keep slow providers independent of other platforms.
use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex};

use tauri::Emitter;

use crate::modules::{
    codebuddy_account, codebuddy_cn_account, codex_quota, github_copilot_account, logger,
    trae_account, workbuddy_account,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Login {
    Codex(u64),
    Workbuddy,
    Codebuddy,
    CodebuddyCn,
    GithubCopilot,
    Trae(&'static str),
}

impl Login {
    fn platform(self) -> &'static str {
        match self {
            Self::Codex(_) => "codex",
            Self::Workbuddy => "workbuddy",
            Self::Codebuddy => "codebuddy",
            Self::CodebuddyCn => "codebuddy_cn",
            Self::GithubCopilot => "github-copilot",
            Self::Trae(key) => key,
        }
    }

    async fn refresh(self, id: &str) -> Result<(), String> {
        match self {
            Self::Codex(generation) => {
                codex_quota::refresh_freshly_authorized_account_quota(id, generation)
                    .await
                    .map(drop)
            }
            Self::Workbuddy => workbuddy_account::refresh_account_token(id).await.map(drop),
            Self::Codebuddy => codebuddy_account::refresh_account_token(id).await.map(drop),
            Self::CodebuddyCn => codebuddy_cn_account::refresh_account_token(id)
                .await
                .map(drop),
            Self::GithubCopilot => github_copilot_account::refresh_account_token(id)
                .await
                .map(drop),
            Self::Trae(_) => trae_account::refresh_account_async(id).await.map(drop),
        }
    }

    fn check_alerts(self) -> Result<(), String> {
        match self {
            Self::Workbuddy => workbuddy_account::run_quota_alert_if_needed().map(drop),
            Self::Codebuddy => codebuddy_account::run_quota_alert_if_needed().map(drop),
            Self::CodebuddyCn => codebuddy_cn_account::run_quota_alert_if_needed().map(drop),
            _ => Ok(()),
        }
    }
}

#[derive(Default)]
struct Queue(HashMap<&'static str, BTreeMap<String, (Login, bool)>>);

impl Queue {
    fn enqueue(&mut self, login: Login, id: String, alerts: bool) -> bool {
        let platform = login.platform();
        let start = !self.0.contains_key(platform);
        let jobs = self.0.entry(platform).or_default();
        let previous = jobs.entry(id).or_insert((login, false));
        if let (Login::Codex(pending), Login::Codex(incoming)) = (&mut previous.0, login) {
            *pending = (*pending).max(incoming);
        }
        previous.1 |= alerts;
        start
    }

    fn next(&mut self, platform: &str) -> Option<(String, (Login, bool))> {
        let item = self.0.get_mut(platform)?.pop_first();
        if item.is_none() {
            self.0.remove(platform);
        }
        item
    }
}

static QUEUE: LazyLock<Mutex<Queue>> = LazyLock::new(Default::default);

pub(crate) fn schedule(login: Login, id: &str, alerts: bool) {
    if !QUEUE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .enqueue(login, id.into(), alerts)
    {
        return;
    }
    let platform = login.platform();
    tauri::async_runtime::spawn(async move {
        loop {
            let item = QUEUE
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .next(platform);
            let Some((id, (login, alerts))) = item else {
                return;
            };
            let refresh = match login {
                // These flows can rotate a token and then fetch several fields
                // before saving. Each request has its own 30-second timeout.
                Login::Workbuddy | Login::Codebuddy | Login::CodebuddyCn => {
                    login.refresh(&id).await
                }
                _ => tokio::time::timeout(std::time::Duration::from_secs(90), login.refresh(&id))
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r),
            };
            if let Err(error) = refresh {
                logger::log_warn(&format!(
                    "[{platform}] 登录后后台刷新失败: account_id={id}, {error}"
                ));
            }
            if let Some(app) = crate::get_app_handle() {
                let _ = app.emit(
                    "accounts:changed",
                    serde_json::json!({
                        "platformId": platform, "reason": "login-quota-refresh", "accountId": id,
                    }),
                );
                let _ = crate::modules::tray::update_tray_menu(app);
            }
            if alerts {
                let result = tokio::task::spawn_blocking(move || login.check_alerts())
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r);
                if let Err(error) = result {
                    logger::log_warn(&format!("[{platform}] 登录后预警检查失败: {error}"));
                }
            }
            tokio::task::yield_now().await;
        }
    });
}

#[cfg(test)]
#[test]
fn login_refresh_coalesces_pending_logins_without_losing_new_authorizations() {
    let mut queue = Queue::default();
    assert!(queue.enqueue(Login::Codex(1), "a".into(), false));
    assert!(queue.enqueue(Login::Workbuddy, "a".into(), true));
    assert!(!queue.enqueue(Login::Codex(2), "a".into(), false));
    assert!(!queue.enqueue(Login::Codex(1), "a".into(), false));
    assert_eq!(queue.next("codex").unwrap().1 .0, Login::Codex(2));
    assert!(!queue.enqueue(Login::Codex(3), "a".into(), false));
    assert_eq!(queue.next("codex").unwrap().1 .0, Login::Codex(3));
    assert!(queue.next("codex").is_none());
    assert_eq!(queue.next("workbuddy").unwrap().1, (Login::Workbuddy, true));
    assert!(queue.enqueue(Login::Codex(4), "a".into(), false));
}
