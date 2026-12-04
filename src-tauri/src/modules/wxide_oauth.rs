//! 微信开发者工具扫码登录。授权结果由 CodeBuddy CN 账号池保存。

use std::future::Future;
use std::sync::Mutex;
use std::time::Duration;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};
use tokio::sync::watch;
use tokio::time::Instant;

use crate::models::codebuddy::{CodebuddyOAuthCompletePayload, CodebuddyOAuthStartResponse};
use crate::modules::logger;

const WXIDE_API_ENDPOINT: &str = "https://copilot.tencent.com";
/// 微信开发者工具官方的开放平台登录 appid（网页扫码登录）
const DEVTOOLS_QR_APPID: &str = "wxde40e023744664cb";
const DEVTOOLS_LOGIN_REDIRECT: &str = "https://mp.weixin.qq.com/debug/cgi-bin/webdebugger/qrcode";
const SERVICE_WECHAT: &str = "https://servicewechat.com";
/// 宿主消息框架把空 payload 展开成 undefined，拼进 gitgentmpcode 的真实值
const WXIDE_PLUGIN_ID: &str = "undefined";
/// 宿主请求自动补的客户端版本参数（服务端接受任意值，这里用 2026-11 的 DevTools 版本）
const DEVTOOLS_CLIENT_VERSION: &str = "2022611272";
const OAUTH_TIMEOUT_SECONDS: u64 = 600;
const OAUTH_POLL_INTERVAL: Duration = Duration::from_secs(2);
const MAX_QR_IMAGE_BYTES: usize = 512 * 1024;

struct QrSession {
    uuid: String,
    deadline: Instant,
}

struct PendingOAuthState {
    login_id: String,
    cancelled: watch::Sender<()>,
    qr: Option<QrSession>,
}

static PENDING_OAUTH_STATE: Mutex<Option<PendingOAuthState>> = Mutex::new(None);

fn pending_login() -> Result<std::sync::MutexGuard<'static, Option<PendingOAuthState>>, String> {
    PENDING_OAUTH_STATE
        .lock()
        .map_err(|_| "获取登录状态失败".to_string())
}

async fn until_cancelled<T>(
    mut cancelled: watch::Receiver<()>,
    operation: impl Future<Output = Result<T, String>>,
) -> Result<T, String> {
    tokio::select! {
        biased;
        _ = cancelled.changed() => Err("登录已取消".to_string()),
        result = operation => result,
    }
}

fn build_client() -> Result<reqwest::Client, String> {
    crate::utils::http::platform_client_builder("codebuddy_cn")?
        .timeout(Duration::from_secs(30))
        .https_only(true)
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 {
                return attempt.error("too many redirects");
            }
            if attempt
                .previous()
                .last()
                .is_some_and(|url| url.origin() == attempt.url().origin())
            {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .user_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
             (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
        )
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败: {}", request_error_summary(&e)))
}

fn token_expiry_at(data: &Value) -> Option<i64> {
    let parse = |value: Option<&Value>| {
        value.and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_str()?.trim().parse::<i64>().ok())
        })
    };
    parse(data.get("expiresAt").or_else(|| data.get("expires_at")))
        .map(|value| {
            if value > 0 && value < 100_000_000_000 {
                value.saturating_mul(1000)
            } else {
                value
            }
        })
        .or_else(|| {
            parse(data.get("expiresIn").or_else(|| data.get("expires_in"))).map(|seconds| {
                chrono::Utc::now()
                    .timestamp_millis()
                    .saturating_add(seconds.saturating_mul(1000))
            })
        })
}

fn devtools_login_page_url() -> String {
    let redirect = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("appid", DEVTOOLS_QR_APPID)
        .append_pair("redirect_uri", DEVTOOLS_LOGIN_REDIRECT)
        .append_pair("response_type", "code")
        .append_pair("state", "login")
        .append_pair("scope", "snsapi_login")
        .finish();
    format!("https://open.weixin.qq.com/connect/qrconnect?{redirect}")
}

/// 从开发者工具登录页 HTML 中提取二维码 uuid。
fn extract_login_uuid(page_html: &str) -> Option<String> {
    let marker = "uuid=";
    let idx = page_html.find(marker)?;
    let rest = &page_html[idx + marker.len()..];
    let value: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    if value.len() >= 6 {
        Some(value)
    } else {
        None
    }
}

/// 二维码图片地址（open.weixin.qq.com 直接渲染的扫码图）。
fn qrcode_image_url(uuid: &str) -> String {
    format!("https://open.weixin.qq.com/connect/qrcode/{uuid}")
}

async fn fetch_qr_session(client: &reqwest::Client) -> Result<(QrSession, String), String> {
    let page_html = client
        .get(devtools_login_page_url())
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("请求开发者工具登录页失败: {}", request_error_summary(&e)))?
        .text()
        .await
        .map_err(|e| format!("读取开发者工具登录页失败: {}", request_error_summary(&e)))?;
    let uuid = extract_login_uuid(&page_html)
        .ok_or_else(|| "开发者工具登录页缺少二维码 uuid".to_string())?;
    let deadline = Instant::now() + Duration::from_secs(OAUTH_TIMEOUT_SECONDS);
    let mut response = client
        .get(qrcode_image_url(&uuid))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("请求登录二维码失败: {}", request_error_summary(&e)))?;
    let mut image = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| format!("读取登录二维码失败: {}", request_error_summary(&e)))?
    {
        if image.len() + chunk.len() > MAX_QR_IMAGE_BYTES {
            return Err("登录二维码超过大小限制".to_string());
        }
        image.extend_from_slice(&chunk);
    }
    let mime = if image.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if image.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else if image.starts_with(b"GIF87a") || image.starts_with(b"GIF89a") {
        "image/gif"
    } else {
        return Err("登录二维码图片格式无效".to_string());
    };
    let data_url = format!("data:{mime};base64,{}", STANDARD.encode(image));
    Ok((QrSession { uuid, deadline }, data_url))
}

pub async fn start_login() -> Result<CodebuddyOAuthStartResponse, String> {
    let client = build_client()?;
    let login_id = uuid::Uuid::new_v4().to_string();
    let (cancelled, receiver) = watch::channel(());
    *pending_login()? = Some(PendingOAuthState {
        login_id: login_id.clone(),
        cancelled,
        qr: None,
    });

    let (qr, image) = match until_cancelled(receiver, fetch_qr_session(&client)).await {
        Ok(qr) => qr,
        Err(error) => {
            cancel_login(&login_id)?;
            return Err(error);
        }
    };
    let expires_in = qr
        .deadline
        .saturating_duration_since(Instant::now())
        .as_secs();
    let mut pending = pending_login()?;
    let state = pending
        .as_mut()
        .filter(|state| state.login_id == login_id)
        .ok_or_else(|| "登录已取消".to_string())?;
    state.qr = Some(qr);

    Ok(CodebuddyOAuthStartResponse {
        login_id,
        verification_uri: image,
        verification_uri_complete: None,
        expires_in,
        interval_seconds: OAUTH_POLL_INTERVAL.as_secs(),
    })
}

/// 解析 long-poll 响应：`window.wx_errcode=…; window.wx_code='…';`
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LoginPollOutcome {
    pub errcode: i64,
    pub wx_code: String,
}

fn parse_login_poll(body: &str) -> LoginPollOutcome {
    let errcode = body
        .split("wx_errcode=")
        .nth(1)
        .and_then(|rest| {
            rest.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<i64>()
                .ok()
        })
        .unwrap_or(0);
    let wx_code = body
        .split("wx_code='")
        .nth(1)
        .and_then(|rest| rest.split('\'').next())
        .unwrap_or("")
        .to_string();
    LoginPollOutcome { errcode, wx_code }
}

/// 轮询结果决策（纯函数，便于表驱动测试）。
#[derive(Debug, Clone, PartialEq)]
enum PollDecision {
    Continue,
    Succeeded(String),
    Cancelled,
}

fn poll_decision(errcode: i64, wx_code: &str) -> PollDecision {
    match errcode {
        405 if !wx_code.is_empty() => PollDecision::Succeeded(wx_code.to_string()),
        402 | 403 => PollDecision::Cancelled,
        _ => PollDecision::Continue,
    }
}

/// reqwest 的 Display 会附带完整请求 URL；带 code/newticket/tmpCode 的查询串
/// 会因此进入持久日志。错误文本只保留 status、超时与错误类别。
fn request_error_summary(error: &reqwest::Error) -> String {
    let kind = if error.is_timeout() {
        "timeout"
    } else if error.is_connect() {
        "connect"
    } else if error.is_body() {
        "body"
    } else if error.is_decode() {
        "decode"
    } else if error.is_redirect() {
        "redirect"
    } else if error.is_builder() {
        "builder"
    } else {
        "request"
    };
    match error.status() {
        Some(status) => format!("http={}, kind={kind}", status.as_u16()),
        None => format!("kind={kind}"),
    }
}

/// 从 webdebugger 响应头取开发者票据（debugger-newticket）。
fn newticket_from_headers(headers: &reqwest::header::HeaderMap) -> Result<String, String> {
    headers
        .get("debugger-newticket")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|ticket| !ticket.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "开发者登录响应缺少 debugger-newticket".to_string())
}

/// 用 wx_code 换取开发者票据（newticket）。
async fn fetch_devtools_ticket(client: &reqwest::Client, wx_code: &str) -> Result<String, String> {
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("code", wx_code)
        .append_pair("state", "login")
        .finish();
    let url = format!("{DEVTOOLS_LOGIN_REDIRECT}?{query}");
    let resp = client
        .get(&url)
        .header("Referer", "https://open.weixin.qq.com/")
        .send()
        .await
        .map_err(|e| format!("请求开发者登录态失败: {}", request_error_summary(&e)))?;
    newticket_from_headers(resp.headers())
}

async fn service_wechat_json(client: &reqwest::Client, url: &str) -> Result<Value, String> {
    let resp = client
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("请求微信接口失败: {}", request_error_summary(&e)))?;
    resp.json::<Value>()
        .await
        .map_err(|e| format!("解析微信接口响应失败: {}", request_error_summary(&e)))
}

/// getweappmember 响应里的第一个非空 appid；空列表/缺字段返回 None。
fn member_appid(body: &Value) -> Option<String> {
    body.get("appinfo_list")
        .and_then(Value::as_array)
        .and_then(|list| {
            list.iter()
                .filter_map(|item| item.get("appid").and_then(Value::as_str))
                .find(|id| !id.is_empty())
        })
        .map(str::to_string)
}

/// getsandbox 响应里的 appid。
fn sandbox_appid(body: &Value) -> Option<String> {
    body.get("appid")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

/// appid 回退链的纯决策：测试号优先、正式列表兜底，两处都空时说明来源。
fn resolve_appid_from_bodies(
    sandbox: Option<&Value>,
    member: Option<&Value>,
) -> Result<String, String> {
    if let Some(appid) = sandbox.and_then(sandbox_appid) {
        return Ok(appid);
    }
    if let Some(appid) = member.and_then(member_appid) {
        return Ok(appid);
    }
    let sandbox_state = if sandbox.is_some() {
        "空列表"
    } else {
        "请求失败"
    };
    let member_state = if member.is_some() {
        "空列表"
    } else {
        "请求失败"
    };
    Err(format!(
        "该微信名下没有可用的 appid（getsandbox: {sandbox_state}; getweappmember: {member_state}）"
    ))
}

/// 取该微信名下的任意可用 appid：先小程序测试号，再正式列表。
async fn resolve_plugin_appid(client: &reqwest::Client, ticket: &str) -> Result<String, String> {
    let sandbox_url = format!(
        "{SERVICE_WECHAT}/wxa-dev-logic/getsandbox?tab=miniprogram&newticket={}&os=win&clientversion={}",
        url::form_urlencoded::byte_serialize(ticket.as_bytes()).collect::<String>(),
        DEVTOOLS_CLIENT_VERSION
    );
    let sandbox = service_wechat_json(client, &sandbox_url).await.ok();
    if let Some(appid) = sandbox.as_ref().and_then(sandbox_appid) {
        return Ok(appid);
    }

    let member_url = format!(
        "{SERVICE_WECHAT}/wxa-dev-logic/getweappmember?newticket={}&os=win&clientversion={}",
        url::form_urlencoded::byte_serialize(ticket.as_bytes()).collect::<String>(),
        DEVTOOLS_CLIENT_VERSION
    );
    let member = service_wechat_json(client, &member_url).await.ok();
    resolve_appid_from_bodies(sandbox.as_ref(), member.as_ref())
}

/// gitgentmpcode 响应解释：base_resp.ret 必须为 0 且 tmpcode 非空。
fn tmpcode_from_response(body: &Value) -> Result<String, String> {
    let ret = body
        .pointer("/base_resp/ret")
        .and_then(Value::as_i64)
        .unwrap_or(-1);
    if ret != 0 {
        return Err(format!("gitgentmpcode 失败 (ret={ret})"));
    }
    body.get("tmpcode")
        .and_then(Value::as_str)
        .filter(|tmpcode| !tmpcode.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("gitgentmpcode 响应缺少 tmpcode (ret={ret})"))
}

/// 票据 → tmpcode。调用必须紧接在票据获取之后（票据可能很快失效）。
async fn fetch_tmpcode(
    client: &reqwest::Client,
    ticket: &str,
    appid: &str,
) -> Result<String, String> {
    let url = format!(
        "{SERVICE_WECHAT}/wxa-dev-qbase/gitgentmpcode?codetype=6&appid={appid}&pluginid={WXIDE_PLUGIN_ID}&projectid=&os=win&clientversion={DEVTOOLS_CLIENT_VERSION}&newticket={}",
        url::form_urlencoded::byte_serialize(ticket.as_bytes()).collect::<String>()
    );
    let body = service_wechat_json(client, &url).await?;
    tmpcode_from_response(&body)
}

/// 兑换响应解释：code 必须为 0/200 且 data 存在。
fn token_from_exchange_response(body: &Value) -> Result<Value, String> {
    let code = body.get("code").and_then(Value::as_i64).unwrap_or(-1);
    if code != 0 && code != 200 {
        return Err(format!("兑换匿名号 token 失败 (code={code})"));
    }
    body.get("data")
        .cloned()
        .ok_or_else(|| format!("兑换响应缺少 data (code={code})"))
}

/// tmpcode → 匿名号 token。
async fn exchange_tmpcode(client: &reqwest::Client, tmpcode: &str) -> Result<Value, String> {
    let url = format!(
        "{WXIDE_API_ENDPOINT}/v2/auth/token/wxide?tmpCode={}",
        url::form_urlencoded::byte_serialize(tmpcode.as_bytes()).collect::<String>()
    );
    let resp = client
        .post(&url)
        .header("X-Domain", "copilot.tencent.com")
        .header("Content-Type", "application/json")
        .json(&json!({}))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("兑换匿名号 token 失败: {}", request_error_summary(&e)))?;
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析兑换响应失败: {}", request_error_summary(&e)))?;
    token_from_exchange_response(&body)
}

/// 从匿名号 JWT 解析身份（sub/nickname/preferred_username/exp）。
fn payload_from_wxide_token(data: &Value) -> Result<CodebuddyOAuthCompletePayload, String> {
    let access_token = data
        .get("accessToken")
        .or_else(|| data.get("access_token"))
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
        .ok_or_else(|| "兑换响应缺少 accessToken".to_string())?
        .to_string();
    let refresh_token = data
        .get("refreshToken")
        .or_else(|| data.get("refresh_token"))
        .and_then(Value::as_str)
        .map(|s| s.to_string());
    let claims = decode_access_token_claims(&access_token)
        .ok_or_else(|| "兑换响应缺少账号身份".to_string())?;
    let expires_at = claims
        .get("exp")
        .and_then(Value::as_i64)
        .map(|exp| exp.saturating_mul(1000))
        .or_else(|| token_expiry_at(data));
    let uid = claims
        .get("sub")
        .and_then(Value::as_str)
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| "兑换响应缺少账号 ID".to_string())?
        .to_string();
    let nickname = claims
        .get("nickname")
        .and_then(Value::as_str)
        .map(|s| s.to_string());
    let preferred_username = claims
        .get("preferred_username")
        .and_then(Value::as_str)
        .map(|s| s.to_string());
    let email = nickname
        .clone()
        .or_else(|| preferred_username.clone())
        .unwrap_or_else(|| uid.clone());

    Ok(CodebuddyOAuthCompletePayload {
        email,
        uid: Some(uid),
        nickname,
        enterprise_id: None,
        enterprise_name: None,
        access_token,
        refresh_token,
        token_type: data
            .get("tokenType")
            .or_else(|| data.get("token_type"))
            .and_then(Value::as_str)
            .map(|s| s.to_string())
            .or_else(|| Some("Bearer".to_string())),
        expires_at,
        domain: data
            .get("domain")
            .and_then(Value::as_str)
            .filter(|d| !d.is_empty())
            .map(|d| d.to_string()),
        plan_type: None,
        dosage_notify_code: None,
        dosage_notify_zh: None,
        dosage_notify_en: None,
        payment_type: None,
        quota_raw: None,
        auth_raw: Some(data.clone()),
        profile_raw: Some(claims),
        usage_raw: None,
        status: Some("normal".to_string()),
        status_reason: None,
        last_checkin_time: None,
        checkin_streak: 0,
        checkin_rewards: None,
    })
}

async fn poll_and_exchange(
    client: &reqwest::Client,
    uuid: &str,
) -> Result<CodebuddyOAuthCompletePayload, String> {
    let wx_code = loop {
        let response = client
            .get("https://lp.open.weixin.qq.com/connect/l/qrconnect")
            .query(&[("uuid", uuid)])
            .header("Referer", "https://open.weixin.qq.com/")
            .send()
            .await
            .and_then(reqwest::Response::error_for_status);
        let body = match response {
            Ok(response) => response.text().await,
            Err(error) => Err(error),
        };
        match body {
            Ok(body) => {
                let outcome = parse_login_poll(&body);
                match poll_decision(outcome.errcode, &outcome.wx_code) {
                    PollDecision::Succeeded(code) => break code,
                    PollDecision::Cancelled => {
                        return Err("二维码已取消或过期，请重新发起扫码".to_string())
                    }
                    PollDecision::Continue => {}
                }
            }
            Err(error) => {
                logger::log_warn(&format!(
                    "[CodeBuddy CN] 扫码轮询失败: {}",
                    request_error_summary(&error)
                ));
            }
        }
        tokio::time::sleep(OAUTH_POLL_INTERVAL).await;
    };

    let ticket = fetch_devtools_ticket(client, &wx_code).await?;
    let appid = resolve_plugin_appid(client, &ticket).await?;
    let tmpcode = fetch_tmpcode(client, &ticket, &appid).await?;
    let token = exchange_tmpcode(client, &tmpcode).await?;
    payload_from_wxide_token(&token)
}

pub async fn complete_login(login_id: &str) -> Result<CodebuddyOAuthCompletePayload, String> {
    let client = build_client()?;
    let (qr, cancelled) = {
        let mut pending = pending_login()?;
        let state = pending
            .as_mut()
            .filter(|state| state.login_id == login_id)
            .ok_or_else(|| "没有待处理的登录请求".to_string())?;
        let qr = state
            .qr
            .take()
            .ok_or_else(|| "二维码未就绪或正在等待扫码".to_string())?;
        (qr, state.cancelled.subscribe())
    };

    let result = until_cancelled(cancelled, async {
        tokio::time::timeout_at(qr.deadline, poll_and_exchange(&client, &qr.uuid))
            .await
            .map_err(|_| "二维码已过期，请重新发起扫码".to_string())?
    })
    .await;

    if !cancel_login(login_id)? {
        return Err("登录已取消".to_string());
    }
    result
}

pub fn cancel_login(login_id: &str) -> Result<bool, String> {
    let mut pending = pending_login()?;
    if pending
        .as_ref()
        .is_some_and(|state| state.login_id == login_id)
    {
        // Dropping the sender wakes in-flight network requests and polling sleeps.
        *pending = None;
        return Ok(true);
    }
    Ok(false)
}

/// 解码 accessToken（JWT）取 sub / nickname / exp。
/// 仅做本地解码，不发起网络请求；非 JWT 或解码失败返回 None。
fn decode_access_token_claims(access_token: &str) -> Option<Value> {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine;

    let payload_b64 = access_token.split('.').nth(1)?;
    let payload_json = URL_SAFE_NO_PAD.decode(payload_b64).ok()?;
    serde_json::from_slice(&payload_json).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cancelling_a_session_stops_an_in_flight_operation() {
        let (sender, receiver) = watch::channel(());
        let task = tokio::spawn(until_cancelled(
            receiver,
            std::future::pending::<Result<(), String>>(),
        ));
        drop(sender);
        let result = tokio::time::timeout(Duration::from_secs(1), task)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(result.unwrap_err(), "登录已取消");
    }

    #[test]
    fn decodes_jwt_claims_for_identity_and_expiry() {
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        use base64::Engine;
        let header = URL_SAFE_NO_PAD.encode(b"{\"alg\":\"RS256\"}");
        let claims = URL_SAFE_NO_PAD.encode(
            br#"{"sub":"sub-0001","nickname":"gh_test000000","exp":1790000000,"preferred_username":"wxide-test"}"#,
        );
        let token = format!("{header}.{claims}.sig");
        let parsed = decode_access_token_claims(&token).unwrap();
        assert_eq!(parsed["sub"], "sub-0001");
        assert_eq!(parsed["nickname"], "gh_test000000");
        assert_eq!(parsed["exp"], 1_790_000_000);
        assert!(decode_access_token_claims("not-a-jwt").is_none());
    }

    #[test]
    fn token_expiry_at_covers_expires_in_and_boundaries() {
        let before = chrono::Utc::now().timestamp_millis();
        let got = token_expiry_at(&json!({"expiresIn": 3600})).unwrap();
        let after = chrono::Utc::now().timestamp_millis();
        assert!(got >= before + 3_600_000 && got <= after + 3_600_000);
        assert_eq!(
            token_expiry_at(&json!({"expiresAt": 100_000_000_000i64})),
            Some(100_000_000_000)
        );
        assert_eq!(
            token_expiry_at(&json!({"expiresAt": 99_999_999_999i64})),
            Some(99_999_999_999_000)
        );
        assert_eq!(token_expiry_at(&json!({"expiresAt": 0})), Some(0));
        assert_eq!(token_expiry_at(&json!({"expiresAt": -5})), Some(-5));
    }

    #[test]
    fn decode_access_token_claims_rejects_invalid_payloads() {
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        use base64::Engine;
        let not_json = URL_SAFE_NO_PAD.encode(b"definitely-not-json");
        assert!(decode_access_token_claims(&format!("h.{not_json}.s")).is_none());
        assert!(decode_access_token_claims("h.!!!invalid!!!.s").is_none());
        assert!(decode_access_token_claims("onlyone").is_none());
    }

    #[test]
    fn parses_login_poll_status() {
        let waiting = parse_login_poll("window.wx_errcode=408;window.wx_code='';");
        assert_eq!(waiting.errcode, 408);
        assert!(waiting.wx_code.is_empty());
        let success = parse_login_poll(
            "window.wx_errcode=405;window.wx_code='091jPmFa1INwSM0YcoHa1a6TBw4jPmFq';",
        );
        assert_eq!(success.errcode, 405);
        assert_eq!(success.wx_code, "091jPmFa1INwSM0YcoHa1a6TBw4jPmFq");
        let cancelled = parse_login_poll("window.wx_errcode=402;window.wx_code='';");
        assert_eq!(cancelled.errcode, 402);
    }

    #[test]
    fn poll_decision_table_covers_waiting_success_and_cancel() {
        let cases = [
            (408, "", PollDecision::Continue),
            (0, "", PollDecision::Continue),
            (405, "", PollDecision::Continue),
            (
                405,
                "wx-code",
                PollDecision::Succeeded("wx-code".to_string()),
            ),
            (402, "", PollDecision::Cancelled),
            (403, "", PollDecision::Cancelled),
        ];
        for (errcode, code, expected) in cases {
            assert_eq!(
                poll_decision(errcode, code),
                expected,
                "errcode={errcode} code={code}"
            );
        }
    }

    #[test]
    fn newticket_header_parser_rejects_missing_or_empty() {
        let mut headers = reqwest::header::HeaderMap::new();
        assert!(newticket_from_headers(&headers)
            .unwrap_err()
            .contains("debugger-newticket"));
        headers.insert("debugger-newticket", "".parse().unwrap());
        assert!(newticket_from_headers(&headers).is_err());
        headers.insert("debugger-newticket", "ticket-1".parse().unwrap());
        assert_eq!(newticket_from_headers(&headers).unwrap(), "ticket-1");
    }

    #[test]
    fn appid_prefers_sandbox_and_falls_back_to_member_list() {
        let member_empty = json!({"appinfo_list": []});
        let member_missing = json!({"appinfo_list": [{"appid": ""}, {}]});
        let member_ok = json!({"appinfo_list": [{"appid": ""}, {"appid": "wx-member"}]});
        let sandbox_ok = json!({"appid": "wx-sandbox"});
        let sandbox_empty = json!({"appid": ""});

        assert_eq!(
            resolve_appid_from_bodies(Some(&sandbox_ok), Some(&member_ok)).unwrap(),
            "wx-sandbox"
        );
        assert_eq!(
            resolve_appid_from_bodies(Some(&sandbox_empty), Some(&member_ok)).unwrap(),
            "wx-member"
        );
        assert_eq!(
            resolve_appid_from_bodies(None, Some(&member_ok)).unwrap(),
            "wx-member"
        );
        let both_empty_missing =
            resolve_appid_from_bodies(Some(&sandbox_empty), Some(&member_missing)).unwrap_err();
        assert!(both_empty_missing.contains("getweappmember: 空列表"));
        let both_empty =
            resolve_appid_from_bodies(Some(&sandbox_empty), Some(&member_empty)).unwrap_err();
        assert!(both_empty.contains("getsandbox"));
        assert!(both_empty.contains("getweappmember"));
        assert!(both_empty.contains("空列表"));
        let both_failed = resolve_appid_from_bodies(None, None).unwrap_err();
        assert!(both_failed.contains("请求失败"));
    }

    #[test]
    fn gitgentmpcode_failures_keep_raw_ret_and_explain_missing_tmpcode() {
        for ret in [40001, 41001] {
            let error = tmpcode_from_response(&json!({"base_resp": {"ret": ret}})).unwrap_err();
            assert!(error.contains(&ret.to_string()), "{error}");
        }
        let missing =
            tmpcode_from_response(&json!({"base_resp": {"ret": 0}, "tmpcode": ""})).unwrap_err();
        assert!(missing.contains("tmpcode"));
        assert!(missing.contains("ret=0"));
        assert_eq!(
            tmpcode_from_response(&json!({"base_resp": {"ret": 0}, "tmpcode": "tc-1"})).unwrap(),
            "tc-1"
        );
    }

    #[test]
    fn exchange_failures_keep_raw_code_and_data_expectation() {
        let rejected =
            token_from_exchange_response(&json!({"code": 12101, "msg": "invalid tmpcode"}))
                .unwrap_err();
        assert!(rejected.contains("12101"), "{rejected}");
        assert!(!rejected.contains("invalid tmpcode"));
        let missing = token_from_exchange_response(&json!({"code": 0})).unwrap_err();
        assert!(missing.contains("data"));
        assert!(missing.contains("code=0"));
        assert_eq!(
            token_from_exchange_response(&json!({"code": 200, "data": {"accessToken": "at"}}))
                .unwrap()["accessToken"],
            "at"
        );
    }

    #[test]
    fn extracts_login_uuid_from_page() {
        let html = r#"<img src="https://open.weixin.qq.com/connect/qrcode/031P8Jzd25Njll2u"><script>var u='https://long.open.weixin.qq.com/connect/l/qrconnect?uuid=031P8Jzd25Njll2u'</script>"#;
        assert_eq!(
            extract_login_uuid(html).as_deref(),
            Some("031P8Jzd25Njll2u")
        );
        assert!(extract_login_uuid("no uuid here").is_none());
        assert!(extract_login_uuid("uuid=abc").is_none());
    }

    #[test]
    fn qrcode_image_and_login_page_urls_are_devtools_shaped() {
        assert_eq!(
            qrcode_image_url("abc123456"),
            "https://open.weixin.qq.com/connect/qrcode/abc123456"
        );
        let page = devtools_login_page_url();
        assert!(page.starts_with("https://open.weixin.qq.com/connect/qrconnect?"));
        assert!(page.contains("appid=wxde40e023744664cb"));
        assert!(page.contains("scope=snsapi_login"));
        assert!(page.contains("webdebugger%2Fqrcode"));
    }

    #[test]
    fn wxide_plugin_id_is_literal_undefined() {
        // 宿主消息框架把空 payload 展开为 undefined 并拼进 URL；空串会被兑换端拒绝 12101。
        assert_eq!(WXIDE_PLUGIN_ID, "undefined");
    }

    #[test]
    fn payload_from_wxide_token_maps_jwt_identity() {
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        use base64::Engine;
        let header = URL_SAFE_NO_PAD.encode(b"{\"alg\":\"RS256\"}");
        let claims = URL_SAFE_NO_PAD.encode(
            br#"{"sub":"00000000-0000-0000-0000-000000000000","nickname":"gh_000000000000","preferred_username":"wxide-testaccount","exp":1798431137,"azp":"apisix"}"#,
        );
        let at = format!("{header}.{claims}.sig");
        let payload = payload_from_wxide_token(&json!({
            "accessToken": at, "refreshToken": "rt", "expiresIn": 2592000, "domain": null
        }))
        .unwrap();
        assert_eq!(payload.email, "gh_000000000000");
        assert_eq!(
            payload.uid.as_deref(),
            Some("00000000-0000-0000-0000-000000000000")
        );
        assert_eq!(payload.nickname.as_deref(), Some("gh_000000000000"));
        assert_eq!(payload.expires_at, Some(1_798_431_137_000));
        assert_eq!(payload.refresh_token.as_deref(), Some("rt"));
        assert_eq!(payload.status.as_deref(), Some("normal"));
        assert_eq!(payload.checkin_streak, 0);
        assert!(payload.last_checkin_time.is_none());
        assert!(payload.checkin_rewards.is_none());
    }
}
