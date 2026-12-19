use std::future::Future;
use std::time::Duration;

use serde_json::Value;

use crate::models::workbuddy::WorkbuddyAccount;
use crate::modules::codebuddy_cn_oauth::{CheckinResponse, CheckinStatusResponse};
use crate::modules::{logger, platform_account_proxy, workbuddy_ai_account, workbuddy_ai_oauth};

const WORKBUDDY_AI_MISSING_SESSION: &str = "WORKBUDDY_AI_MISSING_SESSION";
const REFRESH_IN_PROGRESS: &str = "WORKBUDDY_AI_REFRESH_IN_PROGRESS";
const REFRESH_WAIT_STEP: Duration = Duration::from_millis(400);
const REFRESH_WAIT_MAX: Duration = Duration::from_secs(20);

#[derive(Debug, Clone)]
pub(crate) struct WorkbuddyAiCheckinFailure {
    pub message: String,
    pub terminal: bool,
}

impl WorkbuddyAiCheckinFailure {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            terminal: false,
        }
    }

    fn terminal(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            terminal: true,
        }
    }
}

impl From<String> for WorkbuddyAiCheckinFailure {
    fn from(message: String) -> Self {
        Self::new(message)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct WorkbuddyAiCheckinExecution {
    pub response: CheckinResponse,
    pub terminal: bool,
}

async fn load_account(account_id: &str) -> Result<WorkbuddyAccount, WorkbuddyAiCheckinFailure> {
    let id = account_id.to_string();
    tauri::async_runtime::spawn_blocking(move || workbuddy_ai_account::load(&id))
        .await
        .map_err(|error| {
            WorkbuddyAiCheckinFailure::new(format!("WorkBuddy AI 账号读取任务失败: {error}"))
        })?
        .map_err(WorkbuddyAiCheckinFailure::from)
}

fn access_token_of(session: &Value) -> Option<&str> {
    session
        .pointer("/auth/accessToken")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty())
}

fn refresh_token_of(session: &Value) -> Option<&str> {
    session
        .pointer("/auth/refreshToken")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty())
}

fn missing_session() -> WorkbuddyAiCheckinFailure {
    WorkbuddyAiCheckinFailure::terminal(WORKBUDDY_AI_MISSING_SESSION)
}

fn oauth_failure(error: workbuddy_ai_oauth::WorkbuddyAiCheckinError) -> WorkbuddyAiCheckinFailure {
    WorkbuddyAiCheckinFailure {
        message: error.message,
        terminal: error.terminal,
    }
}

async fn with_session_renewal<T, F, Fut>(
    account_id: &str,
    op: F,
) -> Result<T, WorkbuddyAiCheckinFailure>
where
    T: Send,
    F: Fn(Value) -> Fut + Send + Sync,
    Fut: Future<Output = Result<T, workbuddy_ai_oauth::WorkbuddyAiCheckinError>> + Send,
{
    let account = load_account(account_id).await?;
    let session = account.auth_raw.clone().ok_or_else(missing_session)?;
    let stored_access = access_token_of(&session).unwrap_or_default().to_string();
    match op(session.clone()).await {
        Ok(value) => Ok(value),
        Err(error) if error.unauthorized => {
            if refresh_token_of(&session).is_none() {
                return Err(WorkbuddyAiCheckinFailure::terminal(error.message));
            }
            let mut waited = Duration::ZERO;
            let guard = loop {
                match workbuddy_ai_account::RefreshGuard::acquire(account_id) {
                    Ok(guard) => break guard,
                    Err(acquire_error) if acquire_error == REFRESH_IN_PROGRESS => {
                        let latest = load_account(account_id).await?;
                        let latest_session = latest.auth_raw.clone().ok_or_else(missing_session)?;
                        if access_token_of(&latest_session) != Some(stored_access.as_str()) {
                            return op(latest_session).await.map_err(|retry_error| {
                                WorkbuddyAiCheckinFailure {
                                    message: retry_error.message,
                                    terminal: retry_error.terminal || retry_error.unauthorized,
                                }
                            });
                        }
                        if waited >= REFRESH_WAIT_MAX {
                            return Err(WorkbuddyAiCheckinFailure::new(format!(
                                "WorkBuddy AI 登录凭据正在刷新，请稍后重试 ({})",
                                error.message
                            )));
                        }
                        tokio::time::sleep(REFRESH_WAIT_STEP).await;
                        waited += REFRESH_WAIT_STEP;
                    }
                    Err(acquire_error) => {
                        return Err(WorkbuddyAiCheckinFailure::new(acquire_error));
                    }
                }
            };
            let latest = load_account(account_id).await?;
            let latest_session = latest.auth_raw.clone().ok_or_else(missing_session)?;
            let latest_access = access_token_of(&latest_session)
                .unwrap_or_default()
                .to_string();
            let renewed_session = if latest_access != stored_access {
                latest_session
            } else {
                let renewed = match workbuddy_ai_oauth::renew_auth_checked(&latest_session).await {
                    Ok(renewed) => renewed,
                    Err(renew_error) => {
                        if renew_error.auth_rejected {
                            return Err(WorkbuddyAiCheckinFailure::terminal(format!(
                                "WorkBuddy AI 登录已失效，请重新授权账号 ({})",
                                renew_error.message
                            )));
                        }
                        return Err(WorkbuddyAiCheckinFailure::new(format!(
                            "WorkBuddy AI Token 刷新失败: {}",
                            renew_error.message
                        )));
                    }
                };
                let renewed_access = access_token_of(&renewed).unwrap_or_default().to_string();
                if renewed_access.is_empty() || renewed_access == stored_access {
                    return Err(WorkbuddyAiCheckinFailure::terminal(format!(
                        "WorkBuddy AI 登录已失效，请重新授权账号 ({})",
                        error.message
                    )));
                }
                let previous = latest.clone();
                let to_store = renewed.clone();
                let saved = tauri::async_runtime::spawn_blocking(move || {
                    workbuddy_ai_account::store_refreshed_session(&previous, to_store)
                })
                .await
                .map_err(|join_error| {
                    WorkbuddyAiCheckinFailure::new(format!(
                        "WorkBuddy AI Token 刷新保存任务失败: {join_error}"
                    ))
                })?;
                if let Err(save_error) = saved {
                    return Err(WorkbuddyAiCheckinFailure::new(format!(
                        "WorkBuddy AI Token 刷新保存失败: {save_error}"
                    )));
                }
                logger::log_info(&format!(
                    "[WorkBuddy AI Checkin] Token 已过期，自动刷新后重试: account_id={account_id}"
                ));
                renewed
            };
            drop(guard);
            match op(renewed_session).await {
                Ok(value) => Ok(value),
                Err(retry_error) => {
                    let terminal = retry_error.terminal || retry_error.unauthorized;
                    Err(WorkbuddyAiCheckinFailure {
                        message: retry_error.message,
                        terminal,
                    })
                }
            }
        }
        Err(error) => Err(oauth_failure(error)),
    }
}

pub(crate) async fn get_checkin_status(
    account_id: &str,
) -> Result<CheckinStatusResponse, WorkbuddyAiCheckinFailure> {
    platform_account_proxy::with_route_error(
        "workbuddy_ai",
        account_id,
        with_session_renewal(account_id, |session| {
            workbuddy_ai_oauth::get_checkin_status(session)
        }),
    )
    .await
}

pub(crate) async fn perform_checkin(
    account_id: &str,
) -> Result<WorkbuddyAiCheckinExecution, WorkbuddyAiCheckinFailure> {
    shared_checkin(account_id, || perform_checkin_once(account_id)).await
}

type CheckinResult = Result<WorkbuddyAiCheckinExecution, WorkbuddyAiCheckinFailure>;

async fn shared_checkin<F: Future<Output = CheckinResult>>(
    account_id: &str,
    run: impl FnOnce() -> F,
) -> CheckinResult {
    use std::collections::HashMap;
    use std::sync::{Arc, LazyLock, Mutex, Weak};
    use tokio::sync::OnceCell;
    type Flights = HashMap<String, Weak<OnceCell<CheckinResult>>>;
    static FLIGHTS: LazyLock<Mutex<Flights>> = LazyLock::new(Default::default);
    let flight = {
        let mut flights = FLIGHTS
            .lock()
            .map_err(|_| WorkbuddyAiCheckinFailure::new("CHECKIN_LOCK_FAILED"))?;
        flights.retain(|_, cell| cell.strong_count() > 0);
        let entry = flights.entry(account_id.to_owned()).or_default();
        entry.upgrade().unwrap_or_else(|| {
            let cell = Arc::new(OnceCell::new());
            *entry = Arc::downgrade(&cell);
            cell
        })
    };
    flight.get_or_init(run).await.clone()
}

async fn perform_checkin_once(account_id: &str) -> CheckinResult {
    let outcome = platform_account_proxy::with_route_error(
        "workbuddy_ai",
        account_id,
        with_session_renewal(account_id, |session| {
            workbuddy_ai_oauth::perform_checkin(session)
        }),
    )
    .await?;
    let workbuddy_ai_oauth::WorkbuddyAiCheckinOutcome {
        mut response,
        terminal,
    } = outcome;
    if response.success {
        let streak = response
            .streak_days
            .and_then(|value| i32::try_from(value).ok());
        let reward = response.reward.clone().or_else(|| {
            response
                .credit
                .map(|credit| serde_json::json!({ "credit": credit }))
        });
        let id = account_id.to_string();
        let saved = tauri::async_runtime::spawn_blocking(move || {
            workbuddy_ai_account::update_checkin_info(
                &id,
                Some(chrono::Utc::now().timestamp()),
                streak,
                reward,
            )
        })
        .await;
        match saved {
            Ok(Err(error)) => {
                logger::log_warn(&format!(
                    "[WorkBuddy AI Checkin] 更新签到信息失败: account_id={}, error={}",
                    account_id, error
                ));
                response.warning = Some(format!("签到成功，但签到信息保存失败: {error}"));
            }
            Err(error) => {
                logger::log_warn(&format!(
                    "[WorkBuddy AI Checkin] 保存签到信息任务失败: account_id={}, error={}",
                    account_id, error
                ));
                response.warning = Some(format!("签到成功，但签到信息保存任务失败: {error}"));
            }
            Ok(Ok(_)) => {}
        }
    }
    Ok(WorkbuddyAiCheckinExecution { response, terminal })
}

#[tokio::test]
async fn concurrent_checkins_share_result_and_allow_retry() {
    use std::cell::Cell;
    let calls = Cell::new(0);
    let run = || async {
        calls.set(calls.get() + 1);
        tokio::task::yield_now().await;
        Err(WorkbuddyAiCheckinFailure::new("test"))
    };
    let (a, b, c) = tokio::join!(
        shared_checkin("a", run),
        shared_checkin("a", run),
        shared_checkin("b", run)
    );
    assert!(a.is_err() && b.is_err() && c.is_err());
    assert_eq!(calls.get(), 2);
    assert!(shared_checkin("a", run).await.is_err());
    assert_eq!(calls.get(), 3);
}
