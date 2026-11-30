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
const WXIDE_API_PREFIX: &str = "/v2/plugin";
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
/// 资源查询分页契约：与桌面端 buddy_resource_api 保持一致（200/页、最多 10 页）
const RESOURCE_PAGE_SIZE: usize = 200;
const RESOURCE_MAX_PAGES: usize = 10;
const RESOURCE_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
const RESOURCE_GROUP_BYTES: usize = 4 * 1024 * 1024;
/// 付费资源包套餐代码
const RESOURCE_PAID_CODES: &[&str] = &[
    "TCACA_code_002_AkiJS3ZHF5",
    "TCACA_code_005_maRGyrHhw1",
    "TCACA_code_003_FAnt7lcmRT",
    "TCACA_code_023_4xbGhMrE6q",
    "TCACA_code_026_BaESVICNoi",
    "TCACA_code_027_0FCGVA6vSa",
    "TCACA_code_043_6oIkxT7Z0S",
    "TCACA_code_009_0XmEQc2xOf",
    "TCACA_code_038_OhvqZtiPKr",
    "TCACA_code_036_lupO5WgNdG",
];
/// 免费/体验资源包套餐代码
const RESOURCE_FREE_CODES: &[&str] = &[
    "TCACA_code_001_PqouKr6QWV",
    "TCACA_code_008_cfWoLwvjU4",
    "TCACA_code_035_ArVxJcGDsm",
    "TCACA_code_006_DbXS0lrypC",
    "TCACA_code_039_KRcQj7wUat",
    "TCACA_code_040_mi9rCYg46x",
    "TCACA_code_007_nzdH5h4Nl0",
    "TCACA_code_028_NtpWi0jzXs",
    "TCACA_code_037_WxOD3MpI2o",
    "TCACA_code_029_6wCGEWquYy",
    "TCACA_code_030_BjSt89qTvr",
];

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

fn user_resource_items(body: &Value) -> Option<&Vec<Value>> {
    [
        "/data/resources",
        "/data/data/resources",
        "/data/Response/Data/Accounts",
        "/data/data/Response/Data/Accounts",
        "/Response/Data/Accounts",
    ]
    .into_iter()
    .find_map(|path| body.pointer(path).and_then(Value::as_array))
}

fn user_resource_has_shape(body: &Value) -> bool {
    user_resource_items(body).is_some()
}

fn enterprise_usage_data(body: &Value) -> Option<&Value> {
    body.pointer("/data/data")
        .or_else(|| body.get("data"))
        .or(Some(body))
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

fn json_f64(value: Option<&Value>) -> Option<f64> {
    value.and_then(|v| {
        v.as_f64()
            .or_else(|| v.as_str()?.trim().parse::<f64>().ok())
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

pub fn clear_pending_oauth_login(login_id: &str) -> Result<(), String> {
    clear_pending_login(login_id)
}

/// 读取指定 login_id 的待登录二维码 uuid（供调试/UI 使用）。
pub fn pending_login_state(login_id: &str) -> Result<Option<String>, String> {
    let pending = PENDING_OAUTH_STATE
        .lock()
        .map_err(|_| "获取锁失败".to_string())?;
    Ok(pending
        .as_ref()
        .filter(|s| s.login_id == login_id && !s.cancelled)
        .map(|s| s.uuid.clone()))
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

fn token_refresh_request(
    client: &reqwest::Client,
    access_token: &str,
    refresh_token: &str,
    domain: Option<&str>,
) -> Result<reqwest::Request, String> {
    let url = url::Url::parse(&format!(
        "{WXIDE_API_ENDPOINT}{WXIDE_API_PREFIX}/auth/token/refresh"
    ))
    .map_err(|error| error.to_string())?;
    // 与桌面客户端一致：domain 缺省时回退到认证端点的 authority。
    let domain = domain.map(str::trim).filter(|value| !value.is_empty())
        .unwrap_or(url.authority());
    client.post(url.clone())
        .header("Authorization", format!("Bearer {access_token}"))
        .header("X-Refresh-Token", refresh_token)
        .header("X-Auth-Refresh-Source", "plugin")
        .header("X-Domain", domain)
        .json(&json!({}))
        .build()
        .map_err(|error| format!("构造刷新请求失败: {error}"))
}

pub async fn refresh_token(
    access_token: &str,
    refresh_token: &str,
    domain: Option<&str>,
) -> Result<Value, String> {
    let client = build_client()?;
    let request = token_refresh_request(&client, access_token, refresh_token, domain)?;
    let resp = client.execute(request).await.map_err(|e| format!("刷新 token 失败:{}", e))?;

    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析刷新响应失败:{}", e))?;

    let code = body.get("code").and_then(|v| v.as_i64()).unwrap_or(-1);
    if code != 0 && code != 200 {
        let msg = body
            .get("message")
            .or_else(|| body.get("msg"))
            .and_then(|v| v.as_str())
            .unwrap_or("unknown error");
        return Err(format!("刷新 token 失败 (code={}): {}", code, msg));
    }

    body.get("data")
        .cloned()
        .ok_or_else(|| "刷新响应缺少 data 字段".to_string())
}

fn billing_headers(
    access_token: &str,
    uid: Option<&str>,
    enterprise_id: Option<&str>,
    domain: Option<&str>,
    language: &'static str,
) -> Result<reqwest::header::HeaderMap, String> {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        "Authorization",
        format!("Bearer {}", access_token)
            .parse()
            .map_err(|e| format!("Invalid authorization header: {}", e))?,
    );
    headers.insert(
        "Accept",
        reqwest::header::HeaderValue::from_static("application/json"),
    );
    headers.insert(
        "Accept-Language",
        reqwest::header::HeaderValue::from_static(language),
    );
    headers.insert(
        "X-User-Id",
        uid.unwrap_or_default()
            .parse()
            .map_err(|e| format!("Invalid user header: {}", e))?,
    );
    if let Some(id) = enterprise_id {
        headers.insert(
            "X-Enterprise-Id",
            id.parse()
                .map_err(|e| format!("Invalid enterprise header: {}", e))?,
        );
        headers.insert(
            "X-Tenant-Id",
            id.parse()
                .map_err(|e| format!("Invalid tenant header: {}", e))?,
        );
    }
    if let Some(domain) = domain.filter(|value| !value.is_empty()) {
        headers.insert(
            "X-Domain",
            domain
                .parse()
                .map_err(|e| format!("Invalid domain header: {}", e))?,
        );
    }
    Ok(headers)
}

pub async fn fetch_dosage_notify(
    access_token: &str,
    uid: Option<&str>,
    enterprise_id: Option<&str>,
    domain: Option<&str>,
) -> Result<Value, String> {
    let client = build_client()?;
    let url = format!("{}/v2/billing/meter/get-dosage-notify", WXIDE_API_ENDPOINT);

    let mut req = client
        .post(&url)
        .header("Authorization", format!("Bearer {}", access_token))
        .header("Content-Type", "application/json");

    if let Some(u) = uid {
        req = req.header("X-User-Id", u);
    }
    if let Some(eid) = enterprise_id {
        req = req.header("X-Enterprise-Id", eid);
        req = req.header("X-Tenant-Id", eid);
    }
    if let Some(d) = domain {
        req = req.header("X-Domain", d);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("请求 dosage notify 失败:{}", e))?;

    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 dosage 响应失败:{}", e))?;

    Ok(body)
}

/// 资源查询分页请求体（付费组/免费组字段与桌面端一致）。
fn resource_page_body(paid: bool, page: usize, date: &str) -> Value {
    let mut body = json!({
        "PageNumber": page,
        "PageSize": RESOURCE_PAGE_SIZE,
        "PackageCodes": if paid { RESOURCE_PAID_CODES } else { RESOURCE_FREE_CODES },
        "Status": [0, 3]
    });
    if paid {
        body["NeedRenewInfo"] = json!(true);
    } else {
        body["SlicePeriodStartTime"] = json!(format!("{date} 00:00:00"));
        body["SlicePeriodEndTime"] = json!(format!("{date} 23:59:59"));
    }
    body
}

/// 解析单页 Accounts/TotalCount。
fn resource_accounts(data: &Value) -> Result<(&[Value], Option<u64>), String> {
    let accounts = match data.get("Accounts") {
        None | Some(Value::Null) => &[][..],
        Some(Value::Array(items)) => items.as_slice(),
        _ => return Err("resource Accounts 字段格式无效".to_string()),
    };
    let total = data
        .get("TotalCount")
        .and_then(|value| value.as_u64().or_else(|| value.as_str()?.parse().ok()))
        .filter(|count| *count > 0);
    Ok((accounts, total))
}

/// 追加一页；返回 true 表示总数已取满。
fn append_resource_page(
    items: &mut Vec<Value>,
    total: &mut Option<u64>,
    data: &Value,
) -> Result<bool, String> {
    let (accounts, page_total) = resource_accounts(data)?;
    *total = page_total.or(*total);
    if accounts.len() > RESOURCE_PAGE_SIZE
        || total.is_some_and(|count| count > (RESOURCE_PAGE_SIZE * RESOURCE_MAX_PAGES) as u64)
    {
        return Err("resource 分页超出上限".to_string());
    }
    items.extend(accounts.iter().cloned());
    match *total {
        Some(count) if items.len() as u64 >= count => Ok(true),
        Some(_) if accounts.is_empty() => Err("resource 分页提前结束".to_string()),
        Some(_) => Ok(false),
        None => Ok(accounts.len() < RESOURCE_PAGE_SIZE),
    }
}

/// 合并付费/免费两组资源，产出与 src-tauri 相同的 /data/resources 形状。
fn merge_resource_groups(summary: Value, paid: Vec<Value>, free: Vec<Value>) -> Value {
    let mut seen = std::collections::HashSet::new();
    let resources: Vec<_> = paid
        .into_iter()
        .chain(free)
        .filter(|item| {
            // 与桌面端一致：仅按 ResourceId 去重，匿名记录保留。
            let id = item.get("ResourceId").and_then(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .or_else(|| v.as_u64().map(|n| n.to_string()))
            });
            match id.filter(|id| !id.is_empty()) {
                Some(id) => seen.insert(id),
                None => true,
            }
        })
        .collect();
    json!({"code": 0, "data": {"resources": resources, "resourceSummary": summary}})
}

async fn post_resource_route(
    client: &reqwest::Client,
    base: &str,
    route: &str,
    headers: &reqwest::header::HeaderMap,
    body: &Value,
) -> Result<(Value, usize), String> {
    let mut response = client
        .post(format!(
            "{}/billing/meter/{}",
            base.trim_end_matches('/'),
            route
        ))
        .headers(headers.clone())
        .json(body)
        .send()
        .await
        .map_err(|e| format!("请求 {route} 失败: {}", request_error_summary(&e)))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("请求 {route} 失败 (http={})", status.as_u16()));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| format!("读取 {route} 响应失败: {}", request_error_summary(&e)))?
    {
        if bytes.len() + chunk.len() > RESOURCE_RESPONSE_BYTES {
            return Err("resource 响应超出大小上限".to_string());
        }
        bytes.extend_from_slice(&chunk);
    }
    let value: Value =
        serde_json::from_slice(&bytes).map_err(|e| format!("解析 {route} 响应失败: {e}"))?;
    if let Some(code) = value.get("code").and_then(Value::as_i64) {
        if code != 0 && code != 200 {
            return Err(format!("{route} 接口返回 code={code}"));
        }
    }
    let data = value
        .get("data")
        .filter(|v| v.is_object())
        .cloned()
        .ok_or_else(|| format!("{route} 响应缺少 data"))?;
    Ok((data, bytes.len()))
}

async fn fetch_resource_group(
    client: &reqwest::Client,
    headers: &reqwest::header::HeaderMap,
    paid: bool,
    date: &str,
) -> Result<Vec<Value>, String> {
    let route = if paid {
        "get-user-resource-paid-packages"
    } else {
        "get-user-resource-free-packages"
    };
    let mut items = Vec::new();
    let mut total = None;
    let mut bytes = 0usize;
    for page in 1..=RESOURCE_MAX_PAGES {
        let (data, size) = post_resource_route(
            client,
            WXIDE_API_ENDPOINT,
            route,
            headers,
            &resource_page_body(paid, page, date),
        )
        .await?;
        bytes += size;
        if bytes > RESOURCE_GROUP_BYTES {
            return Err("resource 分页响应总量超出上限".to_string());
        }
        if append_resource_page(&mut items, &mut total, &data)? {
            return Ok(items);
        }
        tokio::task::yield_now().await;
    }
    Err("resource 分页未在页数上限内取完".to_string())
}

async fn fetch_wxide_resources(
    client: &reqwest::Client,
    headers: reqwest::header::HeaderMap,
) -> Result<Value, String> {
    let date = chrono::Local::now().format("%Y-%m-%d").to_string();
    tokio::time::timeout(std::time::Duration::from_secs(30), async {
        let summary_request = json!({});
        let ((summary, _), paid, free) = tokio::try_join!(
            post_resource_route(
                client,
                WXIDE_API_ENDPOINT,
                "get-user-resource-summary",
                &headers,
                &summary_request
            ),
            fetch_resource_group(client, &headers, true, &date),
            fetch_resource_group(client, &headers, false, &date),
        )?;
        if summary
            .get("Packages")
            .is_some_and(|value| !value.is_array() && !value.is_null())
        {
            return Err("resource summary 响应缺少 Packages".to_string());
        }
        Ok(merge_resource_groups(summary, paid, free))
    })
    .await
    .map_err(|_| "resource 查询超时".to_string())?
}

/// 与桌面端 buddy_resource_api::fetch 同形：summary + 付费/免费分页，
/// 解析为 /data/resources（供 user_resource_has_shape 校验与前端复用）。
async fn post_user_resource(
    access_token: &str,
    uid: Option<&str>,
    enterprise_id: Option<&str>,
    domain: Option<&str>,
) -> Result<Value, String> {
    let client = build_client()?;
    let headers = billing_headers(access_token, uid, enterprise_id, domain, "zh")?;
    fetch_wxide_resources(&client, headers).await
}

async fn fetch_user_resource_with_access_token_default(
    access_token: &str,
    uid: Option<&str>,
    enterprise_id: Option<&str>,
    domain: Option<&str>,
) -> Result<Value, String> {
    let payload = post_user_resource(access_token, uid, enterprise_id, domain).await?;
    if user_resource_has_shape(&payload) {
        Ok(payload)
    } else {
        Err("user resource 响应缺少 resources/Accounts".to_string())
    }
}

/// 企业版用户用量（网页端 /profile/usage 实际使用的接口）
pub async fn fetch_enterprise_user_usage(
    access_token: &str,
    uid: Option<&str>,
    enterprise_id: &str,
    domain: Option<&str>,
) -> Result<Value, String> {
    let client = build_client()?;
    let url = format!(
        "{}/v2/billing/meter/get-enterprise-user-usage",
        WXIDE_API_ENDPOINT
    );

    let mut req = client
        .post(&url)
        .header("Accept", "application/json, text/plain, */*")
        .header("Accept-Language", "zh-CN,zh;q=0.9")
        .header("Authorization", format!("Bearer {}", access_token))
        .header("Content-Type", "application/json")
        .header("X-Enterprise-Id", enterprise_id)
        .header("X-Tenant-Id", enterprise_id);
    if let Some(uid) = uid {
        req = req.header("X-User-Id", uid);
    }
    if let Some(domain) = domain {
        req = req.header("X-Domain", domain);
    }

    let resp = req
        .json(&json!({}))
        .send()
        .await
        .map_err(|e| format!("请求 enterprise user usage 失败:{}", e))?;

    let status_code = resp.status();
    let body: Value = resp.json().await.map_err(|e| {
        format!(
            "解析 enterprise user usage 响应失败:{} (http={})",
            e,
            status_code.as_u16()
        )
    })?;

    if !status_code.is_success() {
        let message = body
            .get("message")
            .or_else(|| body.get("msg"))
            .and_then(|v| v.as_str())
            .unwrap_or("unknown error");
        return Err(format!(
            "请求 enterprise user usage 失败 (http={}):{}",
            status_code.as_u16(),
            message
        ));
    }

    if let Some(code) = body.get("code").and_then(|v| v.as_i64()) {
        if code != 0 && code != 200 {
            let message = body
                .get("message")
                .or_else(|| body.get("msg"))
                .and_then(|v| v.as_str())
                .unwrap_or("unknown error");
            return Err(format!(
                "请求 enterprise user usage 失败 (code={}):{}",
                code, message
            ));
        }
    }

    if enterprise_usage_data(&body)
        .and_then(|data| data.get("limit_num").or_else(|| data.get("limitNum")))
        .and_then(|value| json_f64(Some(value)))
        .is_none()
    {
        return Err("enterprise user usage 响应缺少 limit_num/limitNum".to_string());
    }

    Ok(body)
}

/// 从 accounts 响应中选择账号：优先 lastLogin=true，其次第一条；
/// 空列表返回 None（无效 token 的 200 错误体不得当作账号导入）。
fn select_token_account(accounts: Option<&Vec<Value>>) -> Option<&Value> {
    let accounts = accounts?;
    if accounts.is_empty() {
        return None;
    }
    accounts
        .iter()
        .find(|a| {
            a.get("lastLogin")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
        })
        .or_else(|| accounts.first())
}

/// 仅凭 accessToken 构建完整账号 payload：从网关拉账号资料与配额，
/// 用于 Token 导入和本机 token.json 导入。
pub async fn build_payload_from_token(
    access_token: &str,
) -> Result<WxideOAuthCompletePayload, String> {
    let client = build_client()?;

    let url = format!("{}{}/accounts", WXIDE_API_ENDPOINT, WXIDE_API_PREFIX);

    let resp = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", access_token))
        .send()
        .await
        .map_err(|e| format!("请求 accounts 失败: {}", e))?;

    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 accounts 响应失败:{}", e))?;

    let accounts = body
        .get("data")
        .and_then(|d| d.get("accounts"))
        .and_then(|a| a.as_array());

    let account_data = select_token_account(accounts)
        .cloned()
        .ok_or_else(|| "accounts 响应缺少账号信息（token 可能已失效）".to_string())?;

    let uid = account_data
        .get("uid")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let nickname = account_data
        .get("nickname")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let email = account_data
        .get("email")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let enterprise_id = account_data
        .get("enterpriseId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    let enterprise_name = account_data
        .get("enterpriseName")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    let dosage = fetch_dosage_notify(access_token, uid.as_deref(), enterprise_id.as_deref(), None)
        .await
        .ok();

    let payment = fetch_payment_type(access_token, uid.as_deref(), enterprise_id.as_deref(), None)
        .await
        .ok();

    let user_resource = fetch_user_resource_with_access_token_default(
        access_token,
        uid.as_deref(),
        enterprise_id.as_deref(),
        None,
    )
    .await
    .ok();

    let dosage_data = dosage.as_ref().and_then(|v| v.get("data"));
    let dosage_notify_code = dosage_data
        .and_then(|d| d.get("dosageNotifyCode"))
        .map(|v| match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => v.to_string(),
        });
    let dosage_notify_zh = dosage_data
        .and_then(|d| d.get("dosageNotifyZh"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let dosage_notify_en = dosage_data
        .and_then(|d| d.get("dosageNotifyEn"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    let payment_data = payment.as_ref().and_then(|v| v.get("data"));
    let payment_type = payment_data.and_then(|d| {
        d.as_str().map(|s| s.to_string()).or_else(|| {
            d.get("paymentType")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
    });

    let mut combined_quota = serde_json::Map::new();
    if let Some(payload) = dosage.as_ref() {
        combined_quota.insert("dosage".to_string(), payload.clone());
    }
    if let Some(payload) = payment.as_ref() {
        combined_quota.insert("payment".to_string(), payload.clone());
    }
    if let Some(payload) = user_resource.as_ref() {
        combined_quota.insert("userResource".to_string(), payload.clone());
    }
    let quota_raw = if combined_quota.is_empty() {
        None
    } else {
        Some(Value::Object(combined_quota))
    };

    let email_final = if email.is_empty() {
        nickname
            .clone()
            .or_else(|| uid.clone())
            .unwrap_or_else(|| "unknown".to_string())
    } else {
        email
    };

    Ok(WxideOAuthCompletePayload {
        email: email_final,
        uid,
        nickname,
        enterprise_id,
        enterprise_name,
        access_token: access_token.to_string(),
        refresh_token: None,
        token_type: Some("Bearer".to_string()),
        expires_at: None,
        domain: None,
        plan_type: None,
        dosage_notify_code,
        dosage_notify_zh,
        dosage_notify_en,
        payment_type,
        quota_raw,
        auth_raw: None,
        profile_raw: Some(account_data),
        usage_raw: user_resource,
        status: Some("normal".to_string()),
        status_reason: None,
    })
}

pub async fn fetch_payment_type(
    access_token: &str,
    uid: Option<&str>,
    enterprise_id: Option<&str>,
    domain: Option<&str>,
) -> Result<Value, String> {
    let client = build_client()?;
    let url = format!("{}/v2/billing/meter/get-payment-type", WXIDE_API_ENDPOINT);

    let mut req = client
        .post(&url)
        .header("Authorization", format!("Bearer {}", access_token))
        .header("Content-Type", "application/json");

    if let Some(u) = uid {
        req = req.header("X-User-Id", u);
    }
    if let Some(eid) = enterprise_id {
        req = req.header("X-Enterprise-Id", eid);
        req = req.header("X-Tenant-Id", eid);
    }
    if let Some(d) = domain {
        req = req.header("X-Domain", d);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("请求 payment type 失败:{}", e))?;

    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 payment type 响应失败:{}", e))?;

    Ok(body)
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
    fn resource_page_body_matches_src_tauri_pagination_contract() {
        let paid = resource_page_body(true, 2, "2026-11-30");
        assert_eq!(paid["PageNumber"], 2);
        assert_eq!(paid["PageSize"], RESOURCE_PAGE_SIZE);
        assert_eq!(paid["Status"], json!([0, 3]));
        assert_eq!(paid["NeedRenewInfo"], true);
        assert!(paid.get("SlicePeriodStartTime").is_none());
        let paid_codes = paid["PackageCodes"].as_array().unwrap();
        assert_eq!(paid_codes.len(), RESOURCE_PAID_CODES.len());
        assert!(paid_codes.contains(&json!(RESOURCE_PAID_CODES[0])));

        let free = resource_page_body(false, 1, "2026-11-30");
        assert_eq!(free["SlicePeriodStartTime"], "2026-11-30 00:00:00");
        assert_eq!(free["SlicePeriodEndTime"], "2026-11-30 23:59:59");
        assert!(free.get("NeedRenewInfo").is_none());
        assert_eq!(
            free["PackageCodes"].as_array().unwrap().len(),
            RESOURCE_FREE_CODES.len()
        );
    }

    #[test]
    fn resource_pagination_is_complete_or_fails() {
        let mut items = Vec::new();
        let mut total = None;
        assert!(!append_resource_page(
            &mut items,
            &mut total,
            &json!({"Accounts": [{"ResourceId": "one"}], "TotalCount": 2})
        )
        .unwrap());
        assert!(append_resource_page(&mut items, &mut total, &json!({"Accounts": []})).is_err());
        assert!(append_resource_page(
            &mut items,
            &mut total,
            &json!({"Accounts": [{"ResourceId": "two"}], "TotalCount": "2"})
        )
        .unwrap());
        assert!(append_resource_page(
            &mut Vec::new(),
            &mut None,
            &json!({"Accounts": [], "TotalCount": 2001})
        )
        .is_err());
        assert!(
            append_resource_page(&mut Vec::new(), &mut None, &json!({"Accounts": null})).unwrap()
        );
        assert!(append_resource_page(&mut Vec::new(), &mut None, &json!({"Accounts": {}})).is_err());
    }

    #[test]
    fn core_user_resource_fixture_is_accepted_by_shape_check() {
        let mut paid = Vec::new();
        let mut paid_total = None;
        assert!(append_resource_page(
            &mut paid,
            &mut paid_total,
            &json!({
                "Accounts": [{
                    "ResourceId": "paid-1",
                    "PackageCode": RESOURCE_PAID_CODES[0],
                    "CycleCapacityRemainPrecise": "12.5"
                }],
                "TotalCount": 1
            })
        )
        .unwrap());
        let mut free = Vec::new();
        let mut free_total = None;
        assert!(append_resource_page(
            &mut free,
            &mut free_total,
            &json!({
                "Accounts": [{
                    "ResourceId": "free-1",
                    "PackageCode": RESOURCE_FREE_CODES[0],
                    "CycleCapacitySize": 100
                }],
                "TotalCount": 1
            })
        )
        .unwrap());

        let merged = merge_resource_groups(json!({"Packages": []}), paid, free);
        assert!(user_resource_has_shape(&merged));
        assert_eq!(
            merged.pointer("/data/resources/0/ResourceId"),
            Some(&json!("paid-1"))
        );
        assert_eq!(
            merged.pointer("/data/resources/1/ResourceId"),
            Some(&json!("free-1"))
        );
        assert_eq!(
            merged.pointer("/data/resourceSummary/Packages"),
            Some(&json!([]))
        );
    }

    #[test]
    fn resource_merge_deduplicates_by_resource_id_and_keeps_anonymous() {
        let merged = merge_resource_groups(
            json!({"Packages": []}),
            vec![json!({"ResourceId": "same"}), json!({"PackageCode": "anon-a"})],
            vec![json!({"ResourceId": "same"}), json!({"PackageCode": "anon-b"})],
        );
        assert_eq!(
            merged
                .pointer("/data/resources")
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            3
        );
        assert!(user_resource_has_shape(&merged));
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

    #[test]
    fn token_refresh_request_sets_required_headers_and_domain_fallback() {
        let client = build_client().unwrap();
        let request = token_refresh_request(&client, "at", "rt", None).unwrap();
        let headers = request.headers();
        assert_eq!(
            headers.get("Authorization").unwrap().to_str().unwrap(),
            "Bearer at"
        );
        assert_eq!(
            headers.get("X-Refresh-Token").unwrap().to_str().unwrap(),
            "rt"
        );
        assert_eq!(
            headers.get("X-Auth-Refresh-Source").unwrap().to_str().unwrap(),
            "plugin"
        );
        assert_eq!(
            headers.get("X-Domain").unwrap().to_str().unwrap(),
            "copilot.tencent.com"
        );

        let custom = token_refresh_request(&client, "at", "rt", Some("ent.example.com")).unwrap();
        assert_eq!(
            custom.headers().get("X-Domain").unwrap().to_str().unwrap(),
            "ent.example.com"
        );
        let blank = token_refresh_request(&client, "at", "rt", Some("  ")).unwrap();
        assert_eq!(
            blank.headers().get("X-Domain").unwrap().to_str().unwrap(),
            "copilot.tencent.com"
        );
    }

    #[test]
    fn select_token_account_prefers_last_login_then_first_and_rejects_empty() {
        let accounts = vec![
            json!({"uid": "a"}),
            json!({"uid": "b", "lastLogin": true}),
            json!({"uid": "c"}),
        ];
        assert_eq!(select_token_account(Some(&accounts)).unwrap()["uid"], "b");
        let no_flag = vec![json!({"uid": "x"}), json!({"uid": "y"})];
        assert_eq!(select_token_account(Some(&no_flag)).unwrap()["uid"], "x");
        assert_eq!(select_token_account(Some(&vec![])), None);
        assert!(select_token_account(None).is_none());
    }
}
