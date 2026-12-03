use base64::Engine;
use serde_json::{json, Value};

use crate::models::windsurf::{WindsurfAccount, WindsurfOAuthCompletePayload};
use crate::modules::client_version::WindsurfVersionMetadata;
use crate::modules::logger;

const WINDSURF_REGISTER_API_BASE_URL: &str = "https://register.windsurf.com";
const WINDSURF_DEFAULT_API_SERVER_URL: &str = "https://server.codeium.com";
const APP_USER_AGENT: &str = "antigravity-cockpit-tools";
const FIREBASE_API_KEY: &str = "AIzaSyDsOl-1XpT5err0Tcnx8FFod1H8gVGIycY";
const FIREBASE_SIGN_IN_URL: &str =
    "https://identitytoolkit.googleapis.com/v1/accounts:signInWithPassword";

#[derive(Debug, Clone)]
struct RegisterResult {
    api_key: String,
    api_server_url: String,
    name: Option<String>,
}

fn now_timestamp() -> i64 {
    chrono::Utc::now().timestamp()
}

fn pick_string_from_object(obj: Option<&Value>, keys: &[&str]) -> Option<String> {
    let Some(obj) = obj.and_then(Value::as_object) else {
        return None;
    };

    for key in keys {
        if let Some(value) = obj.get(*key) {
            match value {
                Value::String(text) if !text.trim().is_empty() => {
                    return Some(text.trim().to_string())
                }
                Value::Number(num) => return Some(num.to_string()),
                _ => {}
            }
        }
    }
    None
}

fn pick_i64_from_object(obj: Option<&Value>, keys: &[&str]) -> Option<i64> {
    let Some(obj) = obj.and_then(Value::as_object) else {
        return None;
    };

    for key in keys {
        if let Some(value) = obj.get(*key) {
            if let Some(v) = value.as_i64() {
                return Some(v);
            }
            if let Some(v) = value.as_u64() {
                if v <= i64::MAX as u64 {
                    return Some(v as i64);
                }
            }
            if let Some(v) = value.as_str().and_then(|s| s.parse::<i64>().ok()) {
                return Some(v);
            }
        }
    }
    None
}

fn normalize_non_empty(input: Option<String>) -> Option<String> {
    input.and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

fn resolve_api_server_url(
    auth_status_raw: Option<&Value>,
    api_server_url_hint: Option<&str>,
) -> String {
    normalize_non_empty(api_server_url_hint.map(|value| value.to_string()))
        .or_else(|| pick_string_from_object(auth_status_raw, &["apiServerUrl", "api_server_url"]))
        .unwrap_or_else(|| WINDSURF_DEFAULT_API_SERVER_URL.to_string())
}

fn parse_proto_timestamp_seconds(value: Option<&Value>) -> Option<i64> {
    let Some(value) = value else {
        return None;
    };
    if let Some(seconds) = value.as_i64() {
        return Some(seconds);
    }
    if let Some(seconds) = value.as_u64() {
        if seconds <= i64::MAX as u64 {
            return Some(seconds as i64);
        }
    }
    let obj = value.as_object()?;
    if let Some(seconds) = obj.get("seconds") {
        if let Some(v) = seconds.as_i64() {
            return Some(v);
        }
        if let Some(v) = seconds.as_u64() {
            if v <= i64::MAX as u64 {
                return Some(v as i64);
            }
        }
        if let Some(v) = seconds.as_str().and_then(|s| s.parse::<i64>().ok()) {
            return Some(v);
        }
    }
    None
}

fn sanitize_login(raw: &str) -> String {
    let mut text = raw.trim().to_lowercase();
    if text.is_empty() {
        return "windsurf_user".to_string();
    }
    text = text
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    text.trim_matches('_').to_string()
}

fn hash_to_u64(value: &str) -> u64 {
    let digest = md5::compute(value);
    let bytes = digest.0;
    let mut out: u64 = 0;
    for byte in bytes.iter().take(8) {
        out = (out << 8) | (*byte as u64);
    }
    out
}

fn build_synthetic_copilot_token(
    total_prompt: Option<i64>,
    total_flow: Option<i64>,
    reset_at: Option<i64>,
    plan_name: Option<&str>,
) -> String {
    let total_prompt = total_prompt.unwrap_or(0).max(0);
    let total_flow = total_flow.unwrap_or(0).max(0);
    let reset_at = reset_at.unwrap_or(0).max(0);
    let sku = plan_name
        .unwrap_or("windsurf")
        .trim()
        .to_lowercase()
        .replace(' ', "_");

    format!(
        "cq={};tq={};rd={}:0;sku={};source=windsurf",
        total_prompt, total_flow, reset_at, sku
    )
}

async fn post_seat_management_json(
    base_url: &str,
    method: &str,
    body: Value,
) -> Result<Value, String> {
    let base = base_url.trim().trim_end_matches('/');
    let url = format!(
        "{}/exa.seat_management_pb.SeatManagementService/{}",
        base, method
    );
    let client = reqwest::Client::new();

    let response = client
        .post(url.clone())
        .header("User-Agent", APP_USER_AGENT)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("请求 Windsurf {} 失败: {}", method, e))?;

    let status = response.status();
    let text = response
        .text()
        .await
        .unwrap_or_else(|_| "<no-body>".to_string());

    if !status.is_success() {
        return Err(format!(
            "请求 Windsurf {} 失败: status={}, body_len={}",
            method,
            status,
            text.len()
        ));
    }

    serde_json::from_str::<Value>(&text).map_err(|e| {
        format!(
            "解析 Windsurf {} 响应失败: {} (body_len={})",
            method,
            e,
            text.len()
        )
    })
}

async fn register_user(firebase_id_token: &str) -> Result<RegisterResult, String> {
    let payload = json!({
        "firebase_id_token": firebase_id_token
    });
    let value =
        post_seat_management_json(WINDSURF_REGISTER_API_BASE_URL, "RegisterUser", payload).await?;

    let api_key = pick_string_from_object(Some(&value), &["apiKey", "api_key"])
        .ok_or_else(|| "RegisterUser 响应缺少 apiKey".to_string())?;
    let api_server_url = pick_string_from_object(Some(&value), &["apiServerUrl", "api_server_url"])
        .unwrap_or_else(|| WINDSURF_DEFAULT_API_SERVER_URL.to_string());
    let name = pick_string_from_object(Some(&value), &["name"]);

    Ok(RegisterResult {
        api_key,
        api_server_url,
        name,
    })
}

async fn get_one_time_auth_token(
    api_server_url: &str,
    firebase_id_token: &str,
) -> Result<String, String> {
    let payload = json!({
        "firebaseIdToken": firebase_id_token
    });
    let value = post_seat_management_json(api_server_url, "GetOneTimeAuthToken", payload).await?;
    pick_string_from_object(Some(&value), &["authToken", "auth_token"])
        .ok_or_else(|| "GetOneTimeAuthToken 响应缺少 authToken".to_string())
}

async fn get_current_user(api_server_url: &str, auth_token: &str) -> Result<Value, String> {
    let payload = json!({
        "authToken": auth_token,
        "includeSubscription": true
    });
    post_seat_management_json(api_server_url, "GetCurrentUser", payload).await
}

async fn get_plan_status(api_server_url: &str, auth_token: &str) -> Result<Value, String> {
    let payload = json!({
        "authToken": auth_token,
        "includeTopUpStatus": true
    });
    post_seat_management_json(api_server_url, "GetPlanStatus", payload).await
}

fn build_user_status_metadata(api_key: &str, versions: &WindsurfVersionMetadata) -> Value {
    let normalized_os = match std::env::consts::OS {
        "macos" => "darwin",
        other => other,
    };

    json!({
        "apiKey": api_key,
        "ideName": "Windsurf",
        // 服务端会校验这些字段；官方 Devin/Windsurf 扩展使用产品版本和
        // language server 版本，而不是固定的占位版本。
        "ideVersion": versions.ide_version.as_deref().unwrap_or("1.0.0"),
        "extensionName": "codeium.windsurf",
        "extensionVersion": versions.extension_version.as_deref().unwrap_or("1.0.0"),
        "locale": "zh-CN",
        "os": normalized_os,
        "disableTelemetry": false,
        "sessionId": format!("agtools-{}", now_timestamp()),
        "requestId": now_timestamp().to_string()
    })
}

async fn get_user_status_by_api_key(api_server_url: &str, api_key: &str) -> Result<Value, String> {
    let versions = tokio::task::spawn_blocking(|| {
        crate::modules::client_version::detect_windsurf_version_metadata("Windsurf", None)
    })
    .await
    .unwrap_or_default();
    let payload = json!({
        "metadata": build_user_status_metadata(api_key, &versions)
    });
    post_seat_management_json(api_server_url, "GetUserStatus", payload).await
}

fn merge_plan_snapshot(
    current_user: Option<&Value>,
    user_status_resp: Option<&Value>,
    plan_status_resp: Option<&Value>,
) -> (Option<Value>, Option<Value>, Option<Value>) {
    let user_status = user_status_resp
        .and_then(|value| value.get("userStatus"))
        .cloned();
    let plan_status_from_status = user_status
        .as_ref()
        .and_then(|value| value.get("planStatus"))
        .cloned();
    let plan_status = plan_status_resp
        .and_then(|value| value.get("planStatus"))
        .cloned()
        .or(plan_status_from_status);

    (user_status, plan_status, current_user.cloned())
}

fn build_payload_from_remote(
    source_token: String,
    token_type: Option<String>,
    api_key: String,
    api_server_url: String,
    auth_token: Option<String>,
    register_name: Option<String>,
    current_user_resp: Option<Value>,
    user_status_resp: Option<Value>,
    plan_status_resp: Option<Value>,
    auth_status_raw: Option<Value>,
) -> WindsurfOAuthCompletePayload {
    let current_user = current_user_resp
        .as_ref()
        .and_then(|value| value.get("user"));
    let (user_status, plan_status, current_user_snapshot) = merge_plan_snapshot(
        current_user_resp.as_ref(),
        user_status_resp.as_ref(),
        plan_status_resp.as_ref(),
    );

    let plan_info = plan_status
        .as_ref()
        .and_then(|value| value.get("planInfo"))
        .cloned()
        .or_else(|| {
            user_status_resp
                .as_ref()
                .and_then(|value| value.get("planInfo"))
                .cloned()
        });

    let name = pick_string_from_object(current_user, &["name"])
        .or_else(|| pick_string_from_object(user_status.as_ref(), &["name"]))
        .or(register_name);
    let email = pick_string_from_object(current_user, &["email"])
        .or_else(|| pick_string_from_object(user_status.as_ref(), &["email"]));
    let username = pick_string_from_object(current_user, &["username"])
        .or_else(|| pick_string_from_object(user_status.as_ref(), &["username"]));
    let user_id = pick_string_from_object(current_user, &["id"])
        .or_else(|| pick_string_from_object(user_status.as_ref(), &["id"]));

    let login_seed = username
        .clone()
        .or_else(|| {
            email
                .clone()
                .map(|value| value.split('@').next().unwrap_or("").to_string())
        })
        .or_else(|| name.clone())
        .unwrap_or_else(|| "windsurf_user".to_string());
    let github_login = sanitize_login(&login_seed);
    let github_id = hash_to_u64(
        user_id
            .as_deref()
            .or(email.as_deref())
            .unwrap_or_else(|| github_login.as_str()),
    );

    let available_prompt = pick_i64_from_object(
        plan_status.as_ref(),
        &["availablePromptCredits", "available_prompt_credits"],
    );
    let used_prompt = pick_i64_from_object(
        plan_status.as_ref(),
        &["usedPromptCredits", "used_prompt_credits"],
    );
    let available_flow = pick_i64_from_object(
        plan_status.as_ref(),
        &["availableFlowCredits", "available_flow_credits"],
    );
    let used_flow = pick_i64_from_object(
        plan_status.as_ref(),
        &["usedFlowCredits", "used_flow_credits"],
    );

    let total_prompt = match (available_prompt, used_prompt) {
        (Some(a), Some(u)) => Some((a + u).max(0)),
        (Some(a), None) => Some(a.max(0)),
        _ => None,
    };
    let total_flow = match (available_flow, used_flow) {
        (Some(a), Some(u)) => Some((a + u).max(0)),
        (Some(a), None) => Some(a.max(0)),
        _ => None,
    };

    let reset_at = plan_status
        .as_ref()
        .and_then(|value| value.get("planEnd"))
        .and_then(|value| parse_proto_timestamp_seconds(Some(value)));

    let plan_name = pick_string_from_object(plan_info.as_ref(), &["planName", "plan_name"])
        .or_else(|| pick_string_from_object(plan_info.as_ref(), &["teamsTier", "teams_tier"]));

    let copilot_token =
        build_synthetic_copilot_token(total_prompt, total_flow, reset_at, plan_name.as_deref());
    let copilot_limited_user_quotas = if available_prompt.is_some() || available_flow.is_some() {
        Some(json!({
            "completions": available_prompt.unwrap_or(0).max(0),
            "chat": available_flow.unwrap_or(0).max(0)
        }))
    } else {
        None
    };
    let copilot_quota_reset_date = reset_at
        .and_then(|seconds| chrono::DateTime::from_timestamp(seconds, 0))
        .map(|dt| dt.to_rfc3339());
    let copilot_quota_snapshots = Some(json!({
        "windsurfPlanStatus": plan_status,
        "windsurfPlanInfo": plan_info,
        "windsurfUserStatus": user_status,
        "windsurfCurrentUser": current_user_snapshot
    }));

    let windsurf_auth_status_raw = {
        let mut merged = auth_status_raw.unwrap_or_else(|| json!({}));
        if !merged.is_object() {
            merged = json!({});
        }
        if let Some(obj) = merged.as_object_mut() {
            obj.insert("apiKey".to_string(), Value::String(api_key.clone()));
            obj.insert(
                "apiServerUrl".to_string(),
                Value::String(api_server_url.clone()),
            );
            if let Some(value) = name.as_ref().map(|v| v.trim()).filter(|v| !v.is_empty()) {
                obj.insert("name".to_string(), Value::String(value.to_string()));
            }
            if let Some(value) = email.as_ref().map(|v| v.trim()).filter(|v| !v.is_empty()) {
                obj.insert("email".to_string(), Value::String(value.to_string()));
            }
        }
        Some(merged)
    };

    WindsurfOAuthCompletePayload {
        github_login,
        github_id,
        github_name: name,
        github_email: email,
        github_access_token: source_token,
        github_token_type: token_type,
        github_scope: None,
        copilot_token,
        copilot_plan: plan_name,
        copilot_chat_enabled: Some(true),
        copilot_expires_at: None,
        copilot_refresh_in: None,
        copilot_quota_snapshots,
        copilot_quota_reset_date,
        copilot_limited_user_quotas,
        copilot_limited_user_reset_date: reset_at,
        windsurf_api_key: Some(api_key),
        windsurf_api_server_url: Some(api_server_url),
        windsurf_auth_token: auth_token,
        windsurf_user_status: user_status_resp,
        windsurf_plan_status: plan_status_resp,
        windsurf_auth_status_raw,
        ..Default::default()
    }
}

async fn build_payload_from_firebase_token(
    firebase_id_token: &str,
    auth_status_raw: Option<Value>,
) -> Result<WindsurfOAuthCompletePayload, String> {
    let register = register_user(firebase_id_token).await?;
    let auth_token =
        match get_one_time_auth_token(&register.api_server_url, firebase_id_token).await {
            Ok(token) => Some(token),
            Err(err) => {
                logger::log_warn(&format!(
                    "[Windsurf OAuth] GetOneTimeAuthToken 失败（将继续尝试用 apiKey 拉用户态）: {}",
                    err
                ));
                None
            }
        };
    let current_user = if let Some(auth_token) = auth_token.as_deref() {
        match get_current_user(&register.api_server_url, auth_token).await {
            Ok(value) => Some(value),
            Err(err) => {
                logger::log_warn(&format!(
                    "[Windsurf OAuth] GetCurrentUser 失败（已忽略）: {}",
                    err
                ));
                None
            }
        }
    } else {
        None
    };
    let plan_status = if let Some(auth_token) = auth_token.as_deref() {
        match get_plan_status(&register.api_server_url, auth_token).await {
            Ok(value) => Some(value),
            Err(err) => {
                logger::log_warn(&format!(
                    "[Windsurf OAuth] GetPlanStatus 失败（已忽略）: {}",
                    err
                ));
                None
            }
        }
    } else {
        None
    };
    let user_status =
        match get_user_status_by_api_key(&register.api_server_url, &register.api_key).await {
            Ok(value) => Some(value),
            Err(err) => {
                logger::log_warn(&format!(
                    "[Windsurf OAuth] GetUserStatus 失败（将导致邮箱/配额缺失）: {}",
                    err
                ));
                None
            }
        };

    Ok(build_payload_from_remote(
        firebase_id_token.to_string(),
        Some("Bearer".to_string()),
        register.api_key,
        register.api_server_url,
        auth_token,
        register.name,
        current_user,
        user_status,
        plan_status,
        auth_status_raw,
    ))
}

async fn build_payload_from_api_key(
    api_key: &str,
    auth_status_raw: Option<Value>,
    api_server_url_hint: Option<&str>,
) -> Result<WindsurfOAuthCompletePayload, String> {
    let api_server_url = resolve_api_server_url(auth_status_raw.as_ref(), api_server_url_hint);
    let user_status = match get_user_status_by_api_key(&api_server_url, api_key).await {
        Ok(value) => Some(value),
        Err(err) => {
            logger::log_warn(&format!(
                "[Windsurf OAuth] API Key 模式 GetUserStatus 失败（将导致邮箱/配额缺失）: {}",
                err
            ));
            None
        }
    };

    Ok(build_payload_from_remote(
        api_key.to_string(),
        Some("ApiKey".to_string()),
        api_key.to_string(),
        api_server_url,
        None,
        None,
        None,
        user_status,
        None,
        auth_status_raw,
    ))
}

pub async fn build_payload_from_token(token: &str) -> Result<WindsurfOAuthCompletePayload, String> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err("Token 不能为空".to_string());
    }

    if trimmed.starts_with("sk-ws-") {
        return build_payload_from_api_key(trimmed, None, None).await;
    }

    if trimmed.starts_with("eyJ") {
        return build_payload_from_firebase_token(trimmed, None).await;
    }

    Err("Token 格式不支持：请使用 Windsurf API Key 或 Firebase JWT".to_string())
}

pub async fn build_payload_from_password(
    email: &str,
    password: &str,
) -> Result<WindsurfOAuthCompletePayload, String> {
    let email = email.trim();
    if email.is_empty() || password.is_empty() {
        return Err("邮箱和密码不能为空".to_string());
    }

    logger::log_info("[Windsurf PasswordLogin] 开始 Firebase 邮箱密码登录");

    let url = format!("{}?key={}", FIREBASE_SIGN_IN_URL, FIREBASE_API_KEY);
    let body = json!({
        "email": email,
        "password": password,
        "returnSecureToken": true,
        "clientType": "CLIENT_TYPE_WEB"
    });

    let client = reqwest::Client::new();
    let response = client
        .post(&url)
        .header("Content-Type", "application/json")
        .header("Accept", "*/*")
        .header("Accept-Language", "zh-CN,zh;q=0.9")
        .header("Cache-Control", "no-cache")
        .header("Pragma", "no-cache")
        .header(
            "Sec-Ch-Ua",
            r#""Chromium";v="142", "Google Chrome";v="142", "Not_A Brand";v="99""#,
        )
        .header("Sec-Ch-Ua-Mobile", "?0")
        .header("Sec-Ch-Ua-Platform", r#""Windows""#)
        .header("Sec-Fetch-Dest", "empty")
        .header("Sec-Fetch-Mode", "cors")
        .header("Sec-Fetch-Site", "cross-site")
        .header("X-Client-Version", "Chrome/JsCore/11.0.0/FirebaseCore-web")
        .header("Referer", "https://windsurf.com/")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Firebase 登录请求失败: {}", e))?;

    let status = response.status();
    let text = response
        .text()
        .await
        .unwrap_or_else(|_| "<no-body>".to_string());

    if !status.is_success() {
        let error_msg = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|value| {
                value
                    .get("error")
                    .and_then(|error| error.get("message"))
                    .and_then(Value::as_str)
                    .map(|message| message.to_string())
            })
            .unwrap_or_else(|| text.clone());

        let friendly = match error_msg.as_str() {
            "EMAIL_NOT_FOUND" => "邮箱不存在".to_string(),
            "INVALID_PASSWORD" | "INVALID_LOGIN_CREDENTIALS" => "邮箱或密码错误".to_string(),
            "USER_DISABLED" => "账号已被禁用".to_string(),
            "TOO_MANY_ATTEMPTS_TRY_LATER" => "尝试次数过多，请稍后再试".to_string(),
            _ => format!("Firebase 登录失败: {}", error_msg),
        };
        return Err(friendly);
    }

    let firebase_resp: Value =
        serde_json::from_str(&text).map_err(|e| format!("解析 Firebase 响应失败: {}", e))?;

    let id_token = firebase_resp
        .get("idToken")
        .and_then(Value::as_str)
        .ok_or_else(|| "Firebase 响应缺少 idToken".to_string())?;

    logger::log_info("[Windsurf PasswordLogin] Firebase 登录成功，开始获取账号信息");

    build_payload_from_firebase_token(id_token, None).await
}

pub async fn build_payload_from_local_auth_status(
    auth_status: Value,
) -> Result<WindsurfOAuthCompletePayload, String> {
    let api_key = pick_string_from_object(Some(&auth_status), &["apiKey", "api_key"])
        .ok_or_else(|| "本地 Windsurf 登录信息缺少 apiKey".to_string())?;

    let payload = if auth_status
        .get("firebaseIdToken")
        .and_then(Value::as_str)
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
    {
        let firebase_token = auth_status
            .get("firebaseIdToken")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        build_payload_from_firebase_token(&firebase_token, Some(auth_status.clone())).await?
    } else {
        build_payload_from_api_key(&api_key, Some(auth_status.clone()), None).await?
    };

    Ok(payload)
}

pub async fn refresh_payload_for_account(
    account: &WindsurfAccount,
) -> Result<WindsurfOAuthCompletePayload, String> {
    let mut auth_status_hint = account
        .windsurf_auth_status_raw
        .clone()
        .unwrap_or_else(|| json!({}));
    if !auth_status_hint.is_object() {
        auth_status_hint = json!({});
    }
    if let Some(obj) = auth_status_hint.as_object_mut() {
        if let Some(api_key) = account
            .windsurf_api_key
            .as_ref()
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
        {
            obj.insert("apiKey".to_string(), Value::String(api_key.to_string()));
        }
        if let Some(api_server_url) = account
            .windsurf_api_server_url
            .as_ref()
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
        {
            obj.insert(
                "apiServerUrl".to_string(),
                Value::String(api_server_url.to_string()),
            );
        }
        if let Some(name) = account
            .github_name
            .as_ref()
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
        {
            obj.insert("name".to_string(), Value::String(name.to_string()));
        }
        if let Some(email) = account
            .github_email
            .as_ref()
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
        {
            obj.insert("email".to_string(), Value::String(email.to_string()));
        }
    }

    if let Some(api_key) = account
        .windsurf_api_key
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        return build_payload_from_api_key(
            api_key,
            Some(auth_status_hint.clone()),
            account.windsurf_api_server_url.as_deref(),
        )
        .await;
    }

    if account
        .github_token_type
        .as_deref()
        .map(|value| value.eq_ignore_ascii_case("bearer"))
        .unwrap_or(false)
        && !account.github_access_token.trim().starts_with("sk-ws-")
    {
        return build_payload_from_firebase_token(
            &account.github_access_token,
            Some(auth_status_hint.clone()),
        )
        .await;
    }

    build_payload_from_token(&account.github_access_token).await
}
