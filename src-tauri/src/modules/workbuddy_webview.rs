use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use url::Url;

use crate::modules::logger;
use crate::modules::workbuddy_account;

/// 成长中心为纯 cookie 鉴权，且登录态 cookie 为 httpOnly，不能直接注入。
/// 与官方桌面端一致：先凭账号 token 申请一次性浏览器登录码，再打开
/// `/console/client-login?code=<deviceCode>&target=<path>`，由站点换取
/// httpOnly cookie 并跳转到成长中心；申请失败时回退到直链（用户可在窗口内手动登录）。
#[derive(Clone, Copy)]
enum BuddyWebPlatform {
    Workbuddy,
    CodebuddyCn,
}

impl BuddyWebPlatform {
    fn key(self) -> &'static str {
        match self {
            BuddyWebPlatform::Workbuddy => "workbuddy",
            BuddyWebPlatform::CodebuddyCn => "codebuddy_cn",
        }
    }

    fn api_endpoint(self) -> &'static str {
        "https://copilot.tencent.com"
    }

    fn website_origin(self) -> &'static str {
        match self {
            BuddyWebPlatform::Workbuddy => "https://www.workbuddy.cn",
            BuddyWebPlatform::CodebuddyCn => "https://www.codebuddy.cn",
        }
    }

    fn website_host(self) -> &'static str {
        match self {
            BuddyWebPlatform::Workbuddy => "www.workbuddy.cn",
            BuddyWebPlatform::CodebuddyCn => "www.codebuddy.cn",
        }
    }

    fn growth_center_target(self) -> &'static str {
        match self {
            BuddyWebPlatform::Workbuddy => "/profile/growth-center?platform=workbuddy",
            BuddyWebPlatform::CodebuddyCn => "/profile/growth-center",
        }
    }

    fn growth_center_url(self) -> String {
        format!("{}{}", self.website_origin(), self.growth_center_target())
    }

    fn window_title(self, email: &str) -> String {
        match self {
            BuddyWebPlatform::Workbuddy => format!("WorkBuddy 成长中心 - {}", email),
            BuddyWebPlatform::CodebuddyCn => format!("WorkBuddy Code CN 成长中心 - {}", email),
        }
    }
}

/// 会话管理全局状态。
/// 每个打开的网页会话以 platform + account_id 为主键（同一账号只能有一个活跃网页会话）。
pub struct WorkviewSession {
    pub id: String,
    pub account_id: String,
    pub email: String,
    pub webview_label: String,
    pub console_url: String,
    pub started_at: i64,
}

static SESSIONS: Mutex<Option<HashMap<String, WorkviewSession>>> = Mutex::new(None);

fn sessions() -> MutexGuard {
    let mut g = SESSIONS.lock().unwrap();
    if g.is_none() {
        *g = Some(HashMap::new());
    }
    g
}

type MutexGuard = std::sync::MutexGuard<'static, Option<HashMap<String, WorkviewSession>>>;

/// 返回给前端的会话摘要。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkviewSessionInfo {
    pub id: String,
    pub account_id: String,
    pub email: String,
    pub webview_label: String,
    pub console_url: String,
    pub started_at: i64,
}

struct BuddyWebAccount {
    email: String,
    access_token: String,
    refresh_token: Option<String>,
    domain: Option<String>,
}

fn load_buddy_web_account(platform: BuddyWebPlatform, account_id: &str) -> Result<BuddyWebAccount, String> {
    match platform {
        BuddyWebPlatform::Workbuddy => {
            let account = workbuddy_account::load_account(account_id)
                .ok_or_else(|| format!("账号不存在：{}", account_id))?;
            if let Some(false) = account.web_session_enabled {
                return Err("该账号已禁用网页会话".to_string());
            }
            Ok(BuddyWebAccount {
                email: account.email,
                access_token: account.access_token,
                refresh_token: account.refresh_token,
                domain: account.domain,
            })
        }
        BuddyWebPlatform::CodebuddyCn => {
            let account = crate::modules::codebuddy_cn_account::load_account(account_id)
                .ok_or_else(|| format!("账号不存在：{}", account_id))?;
            Ok(BuddyWebAccount {
                email: account.email,
                access_token: account.access_token,
                refresh_token: account.refresh_token,
                domain: account.domain,
            })
        }
    }
}

/// 凭账号当前 token 申请一次性浏览器登录码，构造免登录打开成长中心的 URL。
async fn create_browser_login_url(
    platform: BuddyWebPlatform,
    account: &BuddyWebAccount,
) -> Option<String> {
    if account.access_token.trim().is_empty() {
        return None;
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .ok()?;
    let mut request = client
        .post(format!("{}/v2/plugin/device/auth/code", platform.api_endpoint()))
        .header("Authorization", format!("Bearer {}", account.access_token))
        .header(
            "X-Domain",
            account
                .domain
                .as_deref()
                .filter(|d| !d.trim().is_empty())
                .unwrap_or(platform.website_host()),
        );
    if let Some(refresh_token) = account.refresh_token.as_deref().filter(|t| !t.trim().is_empty()) {
        request = request.header("X-Refresh-Token", refresh_token);
    }
    let response = request.json(&serde_json::json!({})).send().await.ok()?;
    if !response.status().is_success() {
        logger::log_warn(&format!(
            "[Buddy WebView] 申请浏览器一次性登录码失败: platform={}, status={}",
            platform.key(),
            response.status()
        ));
        return None;
    }
    let body: serde_json::Value = response.json().await.ok()?;
    let data = body.get("data").unwrap_or(&body);
    let code = data
        .get("deviceCode")
        .or_else(|| data.get("device_code"))
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|c| !c.is_empty())?;
    client_login_url(platform, code)
}

fn client_login_url(platform: BuddyWebPlatform, device_code: &str) -> Option<String> {
    let mut url = Url::parse(&format!("{}/console/client-login", platform.website_origin())).ok()?;
    url.query_pairs_mut()
        .append_pair("code", device_code)
        .append_pair("target", platform.growth_center_target());
    Some(url.to_string())
}

/// 网页会话是否受支持（本客户端使用系统 WebView，始终支持）。
#[tauri::command]
pub fn is_workbuddy_webview_supported() -> bool {
    true
}

#[tauri::command]
pub fn is_codebuddy_cn_webview_supported() -> bool {
    true
}

/// 打开某个账号的网页会话（成长中心，自动登录）。
///
/// 方案：为每个账号分配独立的 WebView `data_directory`（类 Chrome 多 profile），
/// 先用官方同一套「设备授权码 -> /console/client-login」换取 httpOnly cookie 并跳转，
/// cookie 由系统 WebView 持久化到该目录，天然绕开 httpOnly 限制与 Windows 同步死锁。
///
/// 注意：Windows 上 WebView2 窗口必须在主线程创建，否则会出现白屏且无法关闭。
/// 因此窗口的 `build()` 通过 `run_on_main_thread` 调度到主线程执行。
async fn open_buddy_webview(
    app: AppHandle,
    platform: BuddyWebPlatform,
    account_id: String,
) -> Result<WorkviewSessionInfo, String> {
    let account = load_buddy_web_account(platform, &account_id)?;
    let email = account.email.clone();
    let session_key = format!("{}:{}", platform.key(), account_id);
    let webview_label = format!("{}-webview-{}", platform.key(), account_id);

    // 同一账号只允许一个活跃会话
    {
        let mut s = sessions();
        if let Some(map) = s.as_mut() {
            if let Some(existing) = map.get(&session_key) {
                if app.get_webview_window(&existing.webview_label).is_some() {
                    return Ok(session_to_info(existing));
                }
            }
        }
    }

    // 每账号独立的 cookie 数据目录（物理隔离，避免串号）
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("获取应用数据目录失败：{}", e))?
        .join("webviews")
        .join(platform.key())
        .join(&account_id);
    std::fs::create_dir_all(&data_dir).map_err(|e| format!("创建 webview 数据目录失败：{}", e))?;

    let console_url = platform.growth_center_url();
    let url = create_browser_login_url(platform, &account)
        .await
        .unwrap_or_else(|| console_url.clone());
    let webview_label_for_window = webview_label.clone();
    let title_for_window = platform.window_title(&email);
    let data_dir_for_window = data_dir;

    // WebView2 窗口创建必须在主线程进行（见本函数注释）。
    // `&app` 用于调用 run_on_main_thread，`app_for_thread`（clone）移入闭包供窗口构建使用，
    // 避免 `app` 同时被借用又被 move 的 E0505 冲突。
    let app_for_thread = app.clone();
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<tauri::WebviewWindow, tauri::Error>>();
    app.run_on_main_thread(move || {
        let builder = WebviewWindowBuilder::new(
            &app_for_thread,
            &webview_label_for_window,
            WebviewUrl::External(url.parse().unwrap()),
        )
        .title(title_for_window)
        .data_directory(data_dir_for_window)
        .inner_size(1280.0, 800.0)
        .min_inner_size(800.0, 600.0)
        .center()
        .focused(true);

        let _ = tx.send(builder.build());
    })
    .map_err(|e| format!("调度主线程创建窗口失败：{}", e))?;

    let _window = rx
        .await
        .map_err(|_| "创建窗口任务已取消".to_string())?
        .map_err(|e| format!("创建网页窗口失败：{}", e))?;

    let session = WorkviewSession {
        id: account_id.clone(),
        account_id: account_id.clone(),
        email,
        webview_label: webview_label.clone(),
        console_url,
        started_at: now_ms(),
    };

    {
        let mut s = sessions();
        if let Some(map) = s.as_mut() {
            map.insert(session_key.clone(), session);
        }
    }

    logger::log_info(&format!(
        "[Buddy WebView] 已打开账号 {} 的成长中心网页会话: platform={}",
        account_id,
        platform.key()
    ));

    let info = {
        let s = sessions();
        s.as_ref()
            .and_then(|m| m.get(&session_key))
            .map(session_to_info)
            .unwrap()
    };
    Ok(info)
}

#[tauri::command]
pub async fn open_workbuddy_webview(
    app: AppHandle,
    account_id: String,
) -> Result<WorkviewSessionInfo, String> {
    open_buddy_webview(app, BuddyWebPlatform::Workbuddy, account_id).await
}

#[tauri::command]
pub async fn open_codebuddy_cn_webview(
    app: AppHandle,
    account_id: String,
) -> Result<WorkviewSessionInfo, String> {
    open_buddy_webview(app, BuddyWebPlatform::CodebuddyCn, account_id).await
}

/// 关闭某个账号的网页会话。
/// 关闭窗口同样调度到主线程，避免在 Windows 上出现卡死。
async fn close_buddy_webview(
    app: AppHandle,
    platform: BuddyWebPlatform,
    account_id: String,
) -> Result<(), String> {
    let session_key = format!("{}:{}", platform.key(), account_id);
    let label = {
        let s = sessions();
        s.as_ref()
            .and_then(|m| m.get(&session_key))
            .map(|sess| sess.webview_label.clone())
    };

    if let Some(label) = label {
        let app_for_window = app.clone();
        let (tx, rx) = tokio::sync::oneshot::channel::<Result<(), tauri::Error>>();
        app.run_on_main_thread(move || {
            let result = if let Some(window) = app_for_window.get_webview_window(&label) {
                window.close()
            } else {
                Ok(())
            };
            let _ = tx.send(result);
        })
        .map_err(|e| format!("调度主线程关闭窗口失败：{}", e))?;
        rx.await
            .map_err(|_| "关闭窗口任务已取消".to_string())?
            .map_err(|e| format!("关闭网页窗口失败：{}", e))?;

        let mut s = sessions();
        if let Some(map) = s.as_mut() {
            map.remove(&session_key);
        }
        logger::log_info(&format!(
            "[Buddy WebView] 已关闭账号 {} 的网页会话: platform={}",
            account_id,
            platform.key()
        ));
    }
    Ok(())
}

#[tauri::command]
pub async fn close_workbuddy_webview(app: AppHandle, account_id: String) -> Result<(), String> {
    close_buddy_webview(app, BuddyWebPlatform::Workbuddy, account_id).await
}

#[tauri::command]
pub async fn close_codebuddy_cn_webview(app: AppHandle, account_id: String) -> Result<(), String> {
    close_buddy_webview(app, BuddyWebPlatform::CodebuddyCn, account_id).await
}

/// 列出当前所有活跃的网页会话。
fn list_buddy_webview_sessions(
    app: AppHandle,
    platform: BuddyWebPlatform,
) -> Result<Vec<WorkviewSessionInfo>, String> {
    let prefix = format!("{}:", platform.key());
    let mut s = sessions();
    let map = match s.as_mut() {
        Some(m) => m,
        None => return Ok(Vec::new()),
    };

    // 清理已关闭的窗口
    let mut to_remove = Vec::new();
    for (key, sess) in map.iter() {
        if !key.starts_with(&prefix) {
            continue;
        }
        if app.get_webview_window(&sess.webview_label).is_none() {
            to_remove.push(key.clone());
        }
    }
    for id in to_remove {
        map.remove(&id);
    }

    let infos: Vec<WorkviewSessionInfo> = map
        .iter()
        .filter(|(key, _)| key.starts_with(&prefix))
        .map(|(_, sess)| session_to_info(sess))
        .collect();
    Ok(infos)
}

#[tauri::command]
pub fn list_workbuddy_webview_sessions(app: AppHandle) -> Result<Vec<WorkviewSessionInfo>, String> {
    list_buddy_webview_sessions(app, BuddyWebPlatform::Workbuddy)
}

#[tauri::command]
pub fn list_codebuddy_cn_webview_sessions(
    app: AppHandle,
) -> Result<Vec<WorkviewSessionInfo>, String> {
    list_buddy_webview_sessions(app, BuddyWebPlatform::CodebuddyCn)
}

fn session_to_info(s: &WorkviewSession) -> WorkviewSessionInfo {
    WorkviewSessionInfo {
        id: s.id.clone(),
        account_id: s.account_id.clone(),
        email: s.email.clone(),
        webview_label: s.webview_label.clone(),
        console_url: s.console_url.clone(),
        started_at: s.started_at,
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_login_url_uses_per_platform_origin_and_encoded_target() {
        let wb = client_login_url(BuddyWebPlatform::Workbuddy, "code-123").unwrap();
        let parsed = Url::parse(&wb).unwrap();
        assert_eq!(parsed.origin().ascii_serialization(), "https://www.workbuddy.cn");
        assert_eq!(parsed.path(), "/console/client-login");
        let pairs: HashMap<_, _> = parsed.query_pairs().into_owned().collect();
        assert_eq!(pairs.get("code").map(String::as_str), Some("code-123"));
        assert_eq!(
            pairs.get("target").map(String::as_str),
            Some("/profile/growth-center?platform=workbuddy")
        );

        let cn = client_login_url(BuddyWebPlatform::CodebuddyCn, "code-456").unwrap();
        let parsed = Url::parse(&cn).unwrap();
        assert_eq!(parsed.origin().ascii_serialization(), "https://www.codebuddy.cn");
        let pairs: HashMap<_, _> = parsed.query_pairs().into_owned().collect();
        assert_eq!(pairs.get("code").map(String::as_str), Some("code-456"));
        assert_eq!(pairs.get("target").map(String::as_str), Some("/profile/growth-center"));
    }
}
