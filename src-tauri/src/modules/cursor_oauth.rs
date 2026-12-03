use base64::Engine;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};

use crate::models::cursor::CursorImportPayload;
use crate::modules::logger;

const CURSOR_LOGIN_URL: &str = "https://cursor.com/loginDeepControl";
const CURSOR_POLL_ENDPOINT: &str = "https://api2.cursor.sh/auth/poll";
const OAUTH_POLL_INTERVAL_MS: u64 = 2000;
const OAUTH_MAX_POLLS: u32 = 150;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CursorOAuthStartResponse {
    pub login_id: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval_seconds: u64,
}

#[derive(Debug, Clone)]
struct PendingOAuthState {
    login_id: String,
    uuid: String,
    code_verifier: String,
    expires_at: i64,
    completing: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PollResponse {
    #[serde(alias = "access_token")]
    access_token: Option<String>,
    #[serde(alias = "refresh_token")]
    refresh_token: Option<String>,
    #[serde(alias = "auth_id")]
    auth_id: Option<String>,
    #[serde(alias = "token_type")]
    token_type: Option<String>,
}

lazy_static::lazy_static! {
    static ref PENDING_OAUTH_STATE: Arc<Mutex<Option<PendingOAuthState>>> = Arc::new(Mutex::new(None));
}

fn now_timestamp() -> i64 {
    chrono::Utc::now().timestamp()
}

fn generate_code_verifier() -> String {
    let mut rng = rand::thread_rng();
    let bytes: Vec<u8> = (0..32).map(|_| rng.gen::<u8>()).collect();
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn generate_code_challenge(code_verifier: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(code_verifier.as_bytes());
    let digest = hasher.finalize();
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
}

fn generate_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub fn start_login() -> Result<CursorOAuthStartResponse, String> {
    let code_verifier = generate_code_verifier();
    let code_challenge = generate_code_challenge(&code_verifier);
    let login_uuid = generate_uuid();
    let login_id = login_uuid.clone();

    let verification_uri = format!(
        "{}?challenge={}&uuid={}&mode=login",
        CURSOR_LOGIN_URL, code_challenge, login_uuid
    );

    let now = now_timestamp();
    let state = PendingOAuthState {
        login_id: login_id.clone(),
        uuid: login_uuid,
        code_verifier,
        expires_at: now + 300,
        completing: false,
    };

    *PENDING_OAUTH_STATE
        .lock()
        .map_err(|_| "获取 OAuth 状态锁失败")? = Some(state);

    logger::log_info(&format!(
        "[Cursor OAuth] 登录会话已创建: login_id={}",
        login_id
    ));

    Ok(CursorOAuthStartResponse {
        login_id,
        verification_uri,
        expires_in: 300,
        interval_seconds: 2,
    })
}

fn require_active_login<'a>(
    pending: &'a mut Option<PendingOAuthState>,
    login_id: &str,
) -> Result<&'a mut PendingOAuthState, String> {
    let state = pending
        .as_mut()
        .filter(|state| state.login_id == login_id)
        .ok_or("Cursor 登录已取消或已更换")?;
    if now_timestamp() >= state.expires_at {
        return Err("Cursor 登录会话已过期".into());
    }
    Ok(state)
}

struct CompletionGuard<'a>(&'a str);

impl Drop for CompletionGuard<'_> {
    fn drop(&mut self) {
        let _ = cancel_login(Some(self.0));
    }
}

fn poll_payload(response: PollResponse) -> Result<CursorImportPayload, String> {
    let device_bound = response
        .token_type
        .as_deref()
        .is_some_and(|kind| kind.eq_ignore_ascii_case("DPoP"))
        || response
            .refresh_token
            .as_deref()
            .is_some_and(|token| token.starts_with("session_rt_"));
    if device_bound {
        return Err("CURSOR_OAUTH_DEVICE_BOUND".into());
    }
    let access_token = response
        .access_token
        .filter(|token| !token.is_empty())
        .ok_or("Cursor 登录响应缺少 access token")?;
    let refresh_token = response
        .refresh_token
        .filter(|token| !token.is_empty())
        .ok_or("Cursor 登录响应缺少 refresh token")?;
    let email = response
        .auth_id
        .as_deref()
        .filter(|value| value.contains('@'))
        .unwrap_or("")
        .to_owned();
    let mut auth_raw = serde_json::json!({
        "accessToken": access_token,
        "refreshToken": refresh_token,
    });
    if let Some(auth_id) = response.auth_id.as_ref() {
        auth_raw["authId"] = serde_json::Value::String(auth_id.clone());
    }
    Ok(CursorImportPayload {
        email,
        auth_id: response.auth_id,
        name: None,
        access_token,
        refresh_token: Some(refresh_token),
        membership_type: None,
        subscription_status: None,
        sign_up_type: None,
        cursor_auth_raw: Some(auth_raw),
        cursor_usage_raw: None,
        status: None,
        status_reason: None,
    })
}

pub async fn complete_login(login_id: &str) -> Result<CursorImportPayload, String> {
    let (uuid, code_verifier) = {
        let mut pending = PENDING_OAUTH_STATE
            .lock()
            .map_err(|_| "获取 OAuth 状态锁失败")?;
        let state = require_active_login(&mut pending, login_id)?;
        if state.completing {
            return Err("Cursor 登录请求已在处理中".into());
        }
        state.completing = true;
        (state.uuid.clone(), state.code_verifier.clone())
    };
    let _guard = CompletionGuard(login_id);

    logger::log_info(&format!(
        "[Cursor OAuth] 开始轮询: login_id={}, uuid={}",
        login_id, uuid
    ));

    let client = crate::utils::http::platform_client_builder("cursor")?
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败: {}", e))?;

    let request = serde_json::json!({ "uuid": uuid, "verifier": code_verifier });
    for attempt in 0..OAUTH_MAX_POLLS {
        {
            let mut pending = PENDING_OAUTH_STATE
                .lock()
                .map_err(|_| "获取 OAuth 状态锁失败")?;
            require_active_login(&mut pending, login_id)?;
        }

        let response = client
            .post(CURSOR_POLL_ENDPOINT)
            .header("Accept", "application/json")
            .json(&request)
            .send()
            .await;

        match response {
            Ok(resp) if resp.status() == reqwest::StatusCode::NOT_FOUND => {
                if attempt % 15 == 0 {
                    logger::log_info("[Cursor OAuth] 等待用户完成登录");
                }
                tokio::time::sleep(std::time::Duration::from_millis(OAUTH_POLL_INTERVAL_MS)).await;
            }
            Ok(resp)
                if resp.status().is_server_error()
                    || resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS =>
            {
                let status = resp.status();
                logger::log_warn(&format!("[Cursor OAuth] 轮询暂不可用: HTTP {status}"));
                tokio::time::sleep(std::time::Duration::from_millis(OAUTH_POLL_INTERVAL_MS * 2))
                    .await;
            }
            Ok(resp) => {
                let status = resp.status();
                if !status.is_success() {
                    return Err(format!("Cursor 登录轮询失败: HTTP {status}"));
                }
                let response = resp
                    .json::<PollResponse>()
                    .await
                    .map_err(|error| format!("解析 Cursor 登录响应失败: {error}"))?;
                let mut pending = PENDING_OAUTH_STATE
                    .lock()
                    .map_err(|_| "获取 OAuth 状态锁失败")?;
                require_active_login(&mut pending, login_id)?;
                let payload = poll_payload(response)?;
                *pending = None;
                return Ok(payload);
            }
            Err(error) => {
                logger::log_warn(&format!("[Cursor OAuth] 轮询请求失败: {error}"));
                tokio::time::sleep(std::time::Duration::from_millis(OAUTH_POLL_INTERVAL_MS * 2))
                    .await;
            }
        }
    }

    Err("Cursor 登录轮询超时，请重试".into())
}

pub fn cancel_login(login_id: Option<&str>) -> Result<(), String> {
    let mut pending = PENDING_OAUTH_STATE
        .lock()
        .map_err(|_| "获取 OAuth 状态锁失败")?;
    if pending
        .as_ref()
        .is_some_and(|state| login_id.is_none() || login_id == Some(state.login_id.as_str()))
    {
        *pending = None;
    }
    Ok(())
}

#[cfg(test)]
mod platform_authorization_tests {
    use super::*;

    #[test]
    fn accepts_bearer_tokens_and_blocks_device_bound_tokens() {
        let payload = poll_payload(
            serde_json::from_str(
                r#"{
            "accessToken":"access","refreshToken":"refresh","authId":"user@example.com"
        }"#,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(payload.email, "user@example.com");
        assert_eq!(payload.refresh_token.as_deref(), Some("refresh"));

        for body in [
            r#"{"token_type":"DPoP","access_token":"access","refresh_token":"refresh"}"#,
            r#"{"accessToken":"access","refreshToken":"session_rt_example"}"#,
        ] {
            let response = serde_json::from_str(body).unwrap();
            assert_eq!(
                poll_payload(response).err().as_deref(),
                Some("CURSOR_OAUTH_DEVICE_BOUND")
            );
        }
    }

    #[test]
    fn old_browser_login_cannot_consume_a_replacement() {
        let mut pending = Some(PendingOAuthState {
            login_id: "new".into(),
            uuid: "new".into(),
            code_verifier: "verifier".into(),
            expires_at: now_timestamp() + 30,
            completing: false,
        });
        assert!(require_active_login(&mut pending, "old").is_err());
        assert!(require_active_login(&mut pending, "new").is_ok());
    }
}
