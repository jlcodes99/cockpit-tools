//! WXIDE（微信开发者工具 CodeBuddy 匿名号）登录链路。
//!
//! 账号只能由「微信开发者工具渠道」注册，但整条签发链路可以纯 HTTP 复刻，
//! 不需要运行开发者工具客户端（2026-11-30 实测到匿名号 token）：
//!
//! 1. `GET open.weixin.qq.com/connect/qrconnect?appid=wxde40e023744664cb
//!    &redirect_uri=https://mp.weixin.qq.com/debug/cgi-bin/webdebugger/qrcode
//!    &scope=snsapi_login` → 页面内提取 `uuid`，二维码图片为
//!    `https://open.weixin.qq.com/connect/qrcode/<uuid>`；
//! 2. 用户微信扫码确认 → 轮询 `https://lp.open.weixin.qq.com/connect/l/qrconnect?uuid=…`
//!    → `window.wx_errcode=405; window.wx_code='…'`（408=等待，402=取消，403=过期）；
//! 3. `GET mp.weixin.qq.com/debug/cgi-bin/webdebugger/qrcode?code=<wx_code>&state=login`
//!    → 响应头 `debugger-newticket`（开发者票据，约 2 小时）；
//! 4. `GET servicewechat.com/wxa-dev-qbase/gitgentmpcode?codetype=6&appid=…&pluginid=undefined&…
//!    &newticket=<票据>` → tmpcode（pluginid 必须是字面量 "undefined"，这是宿主消息
//!    框架把空 payload 展开后的真实形态；空字符串会被 copilot 兑换端拒绝 12101）；
//! 5. `POST copilot.tencent.com/v2/auth/token/wxide?tmpCode=<tmpcode>`
//!    → 匿名号 accessToken/refreshToken（preferred_username=wxide-…，azp=apisix）。
//!
//! appid 用该微信名下的任意小程序/小游戏（含测试号）：先 `getsandbox` 取测试号，
//! 取不到再退回 `getweappmember` 列表。匿名号按微信身份唯一，与 appid 类型无关。

use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

use crate::models::wxide::{WxideOAuthCompletePayload, WxideOAuthStartResponse};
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
const OAUTH_POLL_INTERVAL_MS: u64 = 1500;

#[derive(Clone)]
struct PendingOAuthState {
    login_id: String,
    uuid: String,
    cancelled: bool,
}

lazy_static::lazy_static! {
    static ref PENDING_OAUTH_STATE: Arc<Mutex<Option<PendingOAuthState>>> = Arc::new(Mutex::new(None));
}

fn now_timestamp() -> i64 {
    chrono::Utc::now().timestamp()
}

fn generate_login_id() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let bytes: Vec<u8> = (0..16).map(|_| rng.gen::<u8>()).collect();
    format!(
        "wx_{}",
        bytes
            .iter()
            .map(|b| format!("{:02x}", b))
            .collect::<String>()
    )
}

fn build_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
             (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
        )
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败:{}", e))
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
            parse(data.get("expiresIn").or_else(|| data.get("expires_in")))
                .map(|seconds| chrono::Utc::now().timestamp_millis() + seconds.saturating_mul(1000))
        })
}

fn clear_pending_login(login_id: &str) -> Result<(), String> {
    let mut pending = PENDING_OAUTH_STATE
        .lock()
        .map_err(|_| "获取锁失败".to_string())?;
    if pending
        .as_ref()
        .map(|s| s.login_id == login_id)
        .unwrap_or(false)
    {
        *pending = None;
    }
    Ok(())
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

pub async fn start_login() -> Result<WxideOAuthStartResponse, String> {
    let client = build_client()?;
    let page_url = devtools_login_page_url();
    logger::log_info("[WXIDE OAuth] 请求开发者工具登录页");

    let resp = client.get(&page_url).send().await.map_err(|e| {
        format!(
            "请求开发者工具登录页失败: {}",
            e.status().map(|c| c.to_string()).unwrap_or_default()
        )
    })?;
    let page_html = resp
        .text()
        .await
        .map_err(|e| format!("读取开发者工具登录页失败:{}", e))?;
    let uuid =
        extract_login_uuid(&page_html).ok_or_else(|| "开发者工具登录页缺少二维码 uuid".to_string())?;

    let login_id = generate_login_id();
    {
        let mut pending = PENDING_OAUTH_STATE
            .lock()
            .map_err(|_| "获取锁失败".to_string())?;
        *pending = Some(PendingOAuthState {
            login_id: login_id.clone(),
            uuid: uuid.clone(),
            cancelled: false,
        });
    }

    logger::log_info(&format!(
        "[WXIDE OAuth] 扫码登录已启动: login_id={}",
        login_id
    ));

    let image_url = qrcode_image_url(&uuid);
    Ok(WxideOAuthStartResponse {
        login_id,
        verification_uri: image_url.clone(),
        verification_uri_complete: Some(image_url),
        expires_in: OAUTH_TIMEOUT_SECONDS,
        interval_seconds: OAUTH_POLL_INTERVAL_MS / 1000 + 1,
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
        let message = body
            .get("msg")
            .or_else(|| body.get("message"))
            .and_then(Value::as_str)
            .unwrap_or("unknown error");
        return Err(format!("兑换匿名号 token 失败 (code={code}): {message}"));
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
        .map_err(|e| format!("兑换匿名号 token 失败: {}", request_error_summary(&e)))?;
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析兑换响应失败: {}", request_error_summary(&e)))?;
    token_from_exchange_response(&body)
}

/// 从匿名号 JWT 解析身份（sub/nickname/preferred_username/exp）。
fn payload_from_wxide_token(data: &Value) -> Result<WxideOAuthCompletePayload, String> {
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
    let expires_at = decode_access_token_claims(&access_token)
        .and_then(|c| c.get("exp").and_then(Value::as_i64))
        .map(|exp| exp.saturating_mul(1000))
        .or_else(|| token_expiry_at(data));
    let claims = decode_access_token_claims(&access_token).unwrap_or(json!({}));
    let uid = claims
        .get("sub")
        .and_then(Value::as_str)
        .map(|s| s.to_string());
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
        .or_else(|| uid.clone())
        .unwrap_or_else(|| "unknown".to_string());

    Ok(WxideOAuthCompletePayload {
        email,
        uid,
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
    })
}

pub async fn complete_login(login_id: &str) -> Result<WxideOAuthCompletePayload, String> {
    let client = build_client()?;
    let start = now_timestamp();

    let uuid = {
        let pending = PENDING_OAUTH_STATE
            .lock()
            .map_err(|_| "获取锁失败".to_string())?;
        match pending.as_ref() {
            None => return Err("没有待处理的登录请求".to_string()),
            Some(s) => {
                if s.login_id != login_id {
                    return Err("login_id 不匹配".to_string());
                }
                if s.cancelled {
                    return Err("登录已取消".to_string());
                }
                s.uuid.clone()
            }
        }
    };

    // 基址保持 HTTPS 字面量，uuid 用查询构造器附加：这是微信协议要求的一次性
    // 扫码会话参数，也避免动态拼接字符串让静态分析误判为明文传输。
    let wx_code = loop {
        if now_timestamp() - start > OAUTH_TIMEOUT_SECONDS as i64 {
            let _ = clear_pending_login(login_id);
            return Err("登录超时".to_string());
        }
        match client
            .get("https://lp.open.weixin.qq.com/connect/l/qrconnect")
            .query(&[("uuid", uuid.as_str())])
            .header("Referer", "https://open.weixin.qq.com/")
            .send()
            .await
        {
            Ok(resp) => {
                if let Ok(body) = resp.text().await {
                    let outcome = parse_login_poll(&body);
                    match poll_decision(outcome.errcode, &outcome.wx_code) {
                        PollDecision::Succeeded(code) => break code,
                        PollDecision::Cancelled => {
                            let _ = clear_pending_login(login_id);
                            return Err("二维码已取消或过期，请重新发起扫码".to_string());
                        }
                        PollDecision::Continue => {}
                    }
                }
            }
            Err(e) => {
                logger::log_warn(&format!(
                    "[WXIDE OAuth] 扫码状态轮询失败: {}",
                    e.status().map(|c| c.to_string()).unwrap_or_default()
                ));
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(OAUTH_POLL_INTERVAL_MS)).await;
    };

    logger::log_info("[WXIDE OAuth] 微信扫码确认，开始换取开发者票据");
    let ticket = fetch_devtools_ticket(&client, &wx_code).await?;
    let appid = resolve_plugin_appid(&client, &ticket).await?;
    let tmpcode = fetch_tmpcode(&client, &ticket, &appid).await?;
    let token = exchange_tmpcode(&client, &tmpcode).await?;
    let payload = payload_from_wxide_token(&token)?;
    logger::log_info(&format!(
        "[WXIDE OAuth] 匿名号获取成功: nickname={}, uid={:?}",
        payload.email,
        payload.uid.as_deref().map(|s| &s[..s.len().min(8)])
    ));
    Ok(payload)
}

pub fn cancel_login(login_id: Option<&str>) -> Result<(), String> {
    let mut pending = PENDING_OAUTH_STATE
        .lock()
        .map_err(|_| "获取锁失败".to_string())?;
    if let Some(state) = pending.as_mut() {
        if login_id.is_none() || login_id == Some(state.login_id.as_str()) {
            state.cancelled = true;
            *pending = None;
        }
    }
    Ok(())
}

/// 解码 accessToken（JWT）取 sub / nickname / exp。
/// 仅做本地解码，不发起网络请求；非 JWT 或解码失败返回 None。
pub fn decode_access_token_claims(access_token: &str) -> Option<Value> {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine;

    let payload_b64 = access_token.split('.').nth(1)?;
    let payload_json = URL_SAFE_NO_PAD.decode(payload_b64).ok()?;
    serde_json::from_slice(&payload_json).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let success =
            parse_login_poll("window.wx_errcode=405;window.wx_code='091jPmFa1INwSM0YcoHa1a6TBw4jPmFq';");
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
            (405, "wx-code", PollDecision::Succeeded("wx-code".to_string())),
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
        assert!(rejected.contains("invalid tmpcode"));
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
        assert_eq!(extract_login_uuid(html).as_deref(), Some("031P8Jzd25Njll2u"));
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
    }
}
