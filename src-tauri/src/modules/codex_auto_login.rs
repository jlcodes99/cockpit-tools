//! Codex 账号批量自动登录。
//!
//! 输入为逐行的 `邮箱----密码----2FA密钥`（可选第 4 列邮件查询地址）。
//! 本模块只负责：解析行、生成 TOTP、驱动无痕 WebView 自动填表、等待回调并复用
//! 既有 OAuth 生命周期完成登录、保存账号、刷新额度、逐行回报进度。
//!
//! 设计边界：
//! - OpenAI 官方没有密码授权（ROPC）接口，因此登录只能走浏览器 OAuth；
//!   自动化通过 Tauri 的 `WebviewWindow::eval` 向无痕窗口注入填表脚本。
//! - 风控 / 验证码 / 页面结构变化会导致个别账号失败；逐账号独立处理，失败不影响队列。
//! - 所有敏感字段（密码、TOTP、token）只存活于内存，绝不写入日志或进度事件。
//! - 会话串行：OAuth 状态是全局单例，必须等上一账号完成后才开始下一个。

use crate::modules::{codex_account, codex_oauth, codex_quota, logger};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

/// 自动登录进度事件名。
pub const AUTO_LOGIN_PROGRESS_EVENT: &str = "codex-auto-login-progress";

/// 每个账号的最大自动填表等待时间。超时后该账号判失败并进入下一个。
const PER_ACCOUNT_TIMEOUT: Duration = Duration::from_secs(75);
/// 每轮填表脚本之间的间隔。
const FILL_TICK: Duration = Duration::from_millis(1200);
/// 队列整体最长运行时间保护（避免异常卡死）。
const BATCH_HARD_TIMEOUT: Duration = Duration::from_secs(60 * 60);

/// 一行输入的解析结果。敏感字段（密码 / 2FA / 邮件地址）只在后端内存流转，
/// 不参与序列化，也不会进入前端缓存。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoLoginCredential {
    pub line: usize,
    pub email: String,
    pub password: String,
    pub two_factor_secret: String,
    pub mail_url: Option<String>,
}

/// 预览条目：只包含可安全展示到界面的字段。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoLoginPreviewEntry {
    pub line: usize,
    pub email: String,
}

/// 解析预览：有效行 + 无效行号 + 重复行号。
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoLoginPreview {
    pub entries: Vec<AutoLoginPreviewEntry>,
    pub invalid_lines: Vec<usize>,
    pub repeated_lines: Vec<usize>,
}

/// 单个账号的处理结果（不含任何敏感字段）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoLoginItemResult {
    pub line: usize,
    pub email: String,
    pub ok: bool,
    /// 稳定的错误码或简短原因；不含页面 HTML / token / 密码。
    pub error: Option<String>,
}

/// 进度事件载荷。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoLoginProgress {
    pub session_id: String,
    pub status: String,
    pub done: usize,
    pub total: usize,
    pub current_email: String,
    pub results: Vec<AutoLoginItemResult>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoLoginFinish {
    pub session_id: String,
    pub status: String,
    pub results: Vec<AutoLoginItemResult>,
}

struct AutoLoginSession {
    status: String,
    cancel: Arc<AtomicBool>,
}

lazy_static::lazy_static! {
    static ref SESSION: Mutex<Option<AutoLoginSession>> = Mutex::new(None);
    static ref SESSION_SEQ: AtomicU64 = AtomicU64::new(0);
}

fn next_session_id() -> String {
    let seq = SESSION_SEQ.fetch_add(1, Ordering::SeqCst);
    format!(
        "codex-auto-login-{}-{}",
        chrono::Utc::now().timestamp_millis(),
        seq
    )
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// 基础邮箱形态校验，与前端 `codexPendingOAuthBatch.ts` 保持一致。
fn is_valid_email(email: &str) -> bool {
    if email.len() > 254 {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    if local.is_empty() || local.len() > 64 {
        return false;
    }
    if !local
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+/=?^_`{|}~.-".contains(&b))
    {
        return false;
    }
    if local.starts_with('.') || local.ends_with('.') || local.contains("..") {
        return false;
    }
    if domain.is_empty() || !domain.contains('.') {
        return false;
    }
    domain.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

/// 解析批量文本为完整凭据（含敏感字段），仅供后端登录流程使用。
fn parse_credentials(text: &str) -> (Vec<AutoLoginCredential>, Vec<usize>, Vec<usize>) {
    let mut entries = Vec::new();
    let mut invalid = Vec::new();
    let mut repeated = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    for (index, row) in text.split(|c| c == '\n' || c == '\r').enumerate() {
        let row = row.trim();
        if row.is_empty() {
            continue;
        }
        let line = index + 1;
        let trimmed_start = row.trim_start();
        if trimmed_start.starts_with('{') || trimmed_start.starts_with('[') {
            invalid.push(line);
            continue;
        }

        let parts: Vec<&str> = row.splitn(4, "----").map(str::trim).collect();
        if parts.len() < 3 || parts.len() > 4 {
            invalid.push(line);
            continue;
        }
        let email = parts[0];
        if !is_valid_email(email) {
            invalid.push(line);
            continue;
        }
        let password = parts[1];
        let secret = parts[2];
        if password.is_empty() || normalize_base32(secret).is_none() {
            invalid.push(line);
            continue;
        }
        let key = email.to_ascii_lowercase();
        if !seen.insert(key) {
            repeated.push(line);
            continue;
        }
        entries.push(AutoLoginCredential {
            line,
            email: email.to_string(),
            password: password.to_string(),
            two_factor_secret: secret.to_string(),
            mail_url: parts.get(3).filter(|value| !value.is_empty()).map(|v| v.to_string()),
        });
    }

    (entries, invalid, repeated)
}

/// 解析预览：只返回可安全展示的字段，不泄露密码与 2FA 密钥。
pub fn parse_auto_login_lines(text: &str) -> AutoLoginPreview {
    let (entries, invalid_lines, repeated_lines) = parse_credentials(text);
    AutoLoginPreview {
        entries: entries
            .into_iter()
            .map(|credential| AutoLoginPreviewEntry {
                line: credential.line,
                email: credential.email,
            })
            .collect(),
        invalid_lines,
        repeated_lines,
    }
}

/// 归一化 Base32：去空格与连字符、转大写、去尾部 `=`。
fn normalize_base32(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'-')
        .map(|b| b.to_ascii_uppercase() as char)
        .collect();
    let cleaned = cleaned.trim_end_matches('=');
    if cleaned.len() < 16 {
        return None;
    }
    if !cleaned
        .bytes()
        .all(|b| (b'A'..=b'Z').contains(&b) || (b'2'..=b'7').contains(&b))
    {
        return None;
    }
    Some(cleaned.to_string())
}

fn base32_decode(input: &str) -> Option<Vec<u8>> {
    let normalized = normalize_base32(input)?;
    let mut buffer: u32 = 0;
    let mut bits = 0u32;
    let mut output = Vec::new();
    for ch in normalized.bytes() {
        let value = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'2'..=b'7' => ch - b'2' + 26,
            _ => return None,
        } as u32;
        buffer = (buffer << 5) | value;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            output.push((buffer >> bits) as u8);
            buffer &= (1u32 << bits) - 1;
        }
    }
    if output.is_empty() {
        None
    } else {
        Some(output)
    }
}

/// HMAC-SHA1（RFC 2104）。块大小 64 字节。
fn hmac_sha1(key: &[u8], message: &[u8]) -> [u8; 20] {
    use sha1::{Digest, Sha1};

    let mut key_block = [0u8; 64];
    if key.len() > 64 {
        let digest = Sha1::digest(key);
        key_block[..20].copy_from_slice(&digest);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }

    let mut inner_pad = [0x36u8; 64];
    let mut outer_pad = [0x5cu8; 64];
    for (i, byte) in key_block.iter().enumerate() {
        inner_pad[i] ^= byte;
        outer_pad[i] ^= byte;
    }

    let mut inner = Sha1::new();
    inner.update(inner_pad);
    inner.update(message);
    let inner_digest = inner.finalize();

    let mut outer = Sha1::new();
    outer.update(outer_pad);
    outer.update(inner_digest);
    let digest = outer.finalize();

    let mut result = [0u8; 20];
    result.copy_from_slice(&digest);
    result
}

/// 生成当前 30 秒周期的 6 位 TOTP（RFC 6238，SHA1）。
pub fn generate_totp(secret: &str) -> Result<String, String> {
    let key = base32_decode(secret).ok_or_else(|| "2FA 密钥不是有效的 Base32".to_string())?;
    let counter = (chrono::Utc::now().timestamp() / 30) as u64;
    let message = counter.to_be_bytes();
    let digest = hmac_sha1(&key, &message);
    let offset = (digest[19] & 0x0f) as usize;
    let binary = ((digest[offset] as u32 & 0x7f) << 24)
        | ((digest[offset + 1] as u32) << 16)
        | ((digest[offset + 2] as u32) << 8)
        | (digest[offset + 3] as u32);
    Ok(format!("{:06}", binary % 1_000_000))
}

/// 生成注入无痕 WebView 的填表脚本。
/// 脚本只读取当前 DOM 并派发标准事件，不读取任何页面数据回传。
fn build_fill_script(email: &str, password: &str, otp: &str) -> String {
    // 用 serde_json 转义，避免输入中的引号破坏脚本。
    let email = serde_json::to_string(email).unwrap_or_else(|_| "\"\"".to_string());
    let password = serde_json::to_string(password).unwrap_or_else(|_| "\"\"".to_string());
    let otp = serde_json::to_string(otp).unwrap_or_else(|_| "\"\"".to_string());

    format!(
        r#"(function () {{
  var email = {email};
  var password = {password};
  var otp = {otp};
  function setNative(el, value) {{
    var proto = el.tagName === 'TEXTAREA'
      ? window.HTMLTextAreaElement.prototype
      : window.HTMLInputElement.prototype;
    var setter = Object.getOwnPropertyDescriptor(proto, 'value');
    if (setter && setter.set) {{ setter.set.call(el, value); }} else {{ el.value = value; }}
    el.dispatchEvent(new Event('input', {{ bubbles: true }}));
    el.dispatchEvent(new Event('change', {{ bubbles: true }}));
  }}
  function findInput(names) {{
    var inputs = Array.prototype.slice.call(document.querySelectorAll('input'));
    for (var n = 0; n < names.length; n++) {{
      for (var i = 0; i < inputs.length; i++) {{
        var el = inputs[i];
        if (el.type === 'hidden') continue;
        var label = ((el.name || '') + ' ' + (el.id || '') + ' ' +
          (el.getAttribute('autocomplete') || '')).toLowerCase();
        if (label.indexOf(names[n]) >= 0) return el;
      }}
    }}
    return null;
  }}
  function clickPrimary() {{
    var buttons = Array.prototype.slice.call(
      document.querySelectorAll('button, input[type=submit], a[role=button]')
    );
    var words = ['continue', 'next', 'log in', 'sign in', 'submit', 'allow', 'trust', '继续', '下一步', '登录', '允许', '信任'];
    for (var i = 0; i < buttons.length; i++) {{
      var el = buttons[i];
      if (el.disabled) continue;
      var text = ((el.innerText || el.value || '') + ' ' + (el.getAttribute('aria-label') || '')).toLowerCase();
      for (var w = 0; w < words.length; w++) {{
        if (text.indexOf(words[w]) >= 0) {{ el.click(); return true; }}
      }}
    }}
    return false;
  }}
  try {{
    var otpInput = findInput(['one-time-code', 'otp', 'totp', 'code', 'verification', '验证码']);
    var pwdInput = findInput(['current-password', 'new-password', 'password', '密码']);
    var emailInput = findInput(['email', 'identifier', 'username', 'login', '邮箱']);
    if (otpInput && document.querySelectorAll('input[autocomplete=one-time-code], input[inputmode=numeric]').length) {{
      if (otpInput.value !== otp) setNative(otpInput, otp);
      clickPrimary();
    }} else if (pwdInput) {{
      if (pwdInput.value !== password) setNative(pwdInput, password);
      clickPrimary();
    }} else if (emailInput) {{
      if (emailInput.value !== email) setNative(emailInput, email);
      clickPrimary();
    }} else {{
      clickPrimary();
    }}
  }} catch (e) {{}}
}})();"#,
        email = email,
        password = password,
        otp = otp,
    )
}

fn emit_progress(app: &AppHandle, payload: &AutoLoginProgress) {
    if let Err(err) = app.emit(AUTO_LOGIN_PROGRESS_EVENT, payload) {
        logger::log_warn(&format!(
            "Codex 批量自动登录进度事件发送失败: {}",
            err
        ));
    }
}

fn result_stable_error(message: &str) -> String {
    let code = message
        .split("error_code=")
        .nth(1)
        .and_then(|rest| rest.split([',', ' ', ']']).next())
        .unwrap_or("");
    if !code.is_empty() {
        return code.to_string();
    }
    let known = [
        "PROXY_OAUTH_SESSION_ACTIVE",
        "CODEX_OAUTH_START_BUSY",
        "NO_BROWSER_WINDOW",
        "TIMEOUT",
        "CANCELLED",
        "TOKEN_EXCHANGE_FAILED",
        "RATE_LIMITED",
        "CAPTCHA_OR_REVIEW",
    ];
    for item in known {
        if message.contains(item) {
            return item.to_string();
        }
    }
    "LOGIN_FAILED".to_string()
}

/// 处理单个账号：创建待授权卡片 → 启动 OAuth → 打开无痕窗口 → 自动填表 → 交换 token → 刷新额度。
async fn process_one(
    app: &AppHandle,
    entry: &AutoLoginCredential,
    cancel: &Arc<AtomicBool>,
) -> Result<(), String> {
    if cancel.load(Ordering::SeqCst) {
        return Err("CANCELLED".to_string());
    }

    // 清理可能残留的旧会话，保证串行启动。
    let _ = codex_oauth::cancel_oauth_flow_for(None);
    let _ = codex_oauth::close_oauth_window(app);

    let note_update = codex_account::CodexAccountNoteUpdate {
        note: None,
        two_factor_secret: Some(entry.two_factor_secret.clone()),
        account_password: Some(entry.password.clone()),
        phone_number: None,
        mail_url: entry.mail_url.clone(),
    };
    let pending = codex_account::create_pending_oauth_account(entry.email.clone(), note_update)
        .map_err(|_| "PENDING_ACCOUNT_FAILED".to_string())?;

    let started = codex_oauth::start_oauth_login(app.clone(), None, Some(pending.id.clone())).await
        .map_err(|err| result_stable_error(&err))?;
    if cancel.load(Ordering::SeqCst) {
        let _ = codex_oauth::cancel_oauth_flow_for(Some(&started.login_id));
        return Err("CANCELLED".to_string());
    }

    codex_oauth::open_incognito_oauth_window(app, &started.auth_url)
        .map_err(|err| result_stable_error(&err))?;

    let deadline = std::time::Instant::now() + PER_ACCOUNT_TIMEOUT;
    let mut completion = None;
    while std::time::Instant::now() < deadline {
        if cancel.load(Ordering::SeqCst) {
            let _ = codex_oauth::cancel_oauth_flow_for(Some(&started.login_id));
            let _ = codex_oauth::close_oauth_window(app);
            return Err("CANCELLED".to_string());
        }

        // 回调已拿到 code 时直接完成，避免继续往已跳转页面注入脚本。
        if codex_oauth::oauth_login_code_ready(&started.login_id) {
            match codex_oauth::complete_oauth_login(&started.login_id).await {
                Ok(done) => {
                    completion = Some(done);
                    break;
                }
                Err(err) => {
                    let stable = result_stable_error(&err);
                    if stable == "TOKEN_EXCHANGE_FAILED" {
                        return Err(stable);
                    }
                    // 其它情况（如竞态）下一轮重试。
                }
            }
        }

        let otp = generate_totp(&entry.two_factor_secret).map_err(|_| "INVALID_TOTP".to_string())?;
        let script = build_fill_script(&entry.email, &entry.password, &otp);
        if let Some(window) = app.get_webview_window(codex_oauth::OAUTH_WINDOW_LABEL) {
            let _ = window.eval(script);
        } else {
            return Err("NO_BROWSER_WINDOW".to_string());
        }

        tokio::time::sleep(FILL_TICK).await;
    }

    let completion = completion.ok_or_else(|| {
        let _ = codex_oauth::cancel_oauth_flow_for(Some(&started.login_id));
        "TIMEOUT".to_string()
    })?;
    let _ = codex_oauth::close_oauth_window(app);

    // 重新授权写入既有卡片，保留密码与 2FA 元数据。
    let account = codex_account::upsert_account_for_reauth(completion.tokens, &pending.id)
        .map_err(|err| result_stable_error(&err))?;

    // 自动获取额度；失败不影响账号已登录的状态。
    if let Err(err) = codex_quota::refresh_account_quota(&account.id).await {
        logger::log_warn(&format!(
            "Codex 批量自动登录后刷新额度失败: email={}, error={}",
            entry.email, err
        ));
    }

    Ok(())
}

/// 启动批量自动登录。返回会话 ID；实际工作在后台任务中执行。
pub fn start_auto_login(app: AppHandle, text: &str) -> Result<String, String> {
    let (entries, _, _) = parse_credentials(text);
    if entries.is_empty() {
        return Err("EMPTY_BATCH".to_string());
    }
    {
        let mut guard = SESSION
            .lock()
            .map_err(|_| "SESSION_LOCK_FAILED".to_string())?;
        if guard
            .as_ref()
            .is_some_and(|session| session.status == "running")
        {
            return Err("BATCH_ALREADY_RUNNING".to_string());
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *guard = Some(AutoLoginSession {
            status: "running".to_string(),
            cancel: cancel.clone(),
        });
    }

    let session_id = next_session_id();
    let total = entries.len();
    let worker_session_id = session_id.clone();

    tauri::async_runtime::spawn(async move {
        let cancel = {
            let guard = SESSION.lock().unwrap();
            guard
                .as_ref()
                .map(|session| session.cancel.clone())
                .unwrap_or_else(|| Arc::new(AtomicBool::new(false)))
        };
        let started_ms = now_ms();
        let mut results: Vec<AutoLoginItemResult> = Vec::with_capacity(total);

        for entry in entries.iter() {
            if cancel.load(Ordering::SeqCst) || now_ms() - started_ms > BATCH_HARD_TIMEOUT.as_millis() as i64 {
                break;
            }
            let outcome = process_one(&app, entry, &cancel).await;
            let ok = outcome.is_ok();
            let error = outcome.as_ref().err().cloned();
            results.push(AutoLoginItemResult {
                line: entry.line,
                email: entry.email.clone(),
                ok,
                error,
            });
            let progress = AutoLoginProgress {
                session_id: worker_session_id.clone(),
                status: "running".to_string(),
                done: results.len(),
                total,
                current_email: entry.email.clone(),
                results: results.clone(),
            };
            emit_progress(&app, &progress);
        }

        let status = if cancel.load(Ordering::SeqCst) {
            "stopped"
        } else {
            "done"
        };
        if let Ok(mut guard) = SESSION.lock() {
            if let Some(session) = guard.as_mut() {
                session.status = status.to_string();
            }
        }
        let finish = AutoLoginFinish {
            session_id: worker_session_id.clone(),
            status: status.to_string(),
            results: results.clone(),
        };
        let _ = app.emit("codex-auto-login-finish", finish);
    });

    Ok(session_id)
}

/// 取消当前批量任务；仅阻止后续账号，正在交换 token 的账号会按实际结果落盘。
pub fn cancel_auto_login() -> Result<bool, String> {
    let mut guard = SESSION.lock().map_err(|_| "SESSION_LOCK_FAILED".to_string())?;
    let Some(session) = guard.as_mut() else {
        return Ok(false);
    };
    if session.status != "running" {
        return Ok(false);
    }
    session.cancel.store(true, Ordering::SeqCst);
    Ok(true)
}

/// 查询当前批量任务状态。
pub fn auto_login_status() -> Result<serde_json::Value, String> {
    let guard = SESSION.lock().map_err(|_| "SESSION_LOCK_FAILED".to_string())?;
    Ok(serde_json::json!({
        "status": guard.as_ref().map(|s| s.status.clone()).unwrap_or_else(|| "idle".to_string()),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_three_and_four_column_lines() {
        let text = "a@example.com----pass123----JBSWY3DPEHPK3PXP\n\
                    b@example.com----pass456----JBSWY3DPEHPK3PXP----https://mail.example/inbox\n\
                    bad-line\n\
                    a@example.com----dup----JBSWY3DPEHPK3PXP";
        let preview = parse_auto_login_lines(text);
        assert_eq!(preview.entries.len(), 2);
        assert_eq!(preview.invalid_lines, vec![3]);
        assert_eq!(preview.repeated_lines, vec![4]);
        assert_eq!(preview.entries[0].email, "a@example.com");

        // 完整凭据只存在于后端解析结果中。
        let (full, _, _) = parse_credentials(text);
        assert_eq!(full[0].password, "pass123");
        assert_eq!(full[1].mail_url.as_deref(), Some("https://mail.example/inbox"));
    }

    #[test]
    fn rejects_invalid_secret_and_password() {
        let text = "a@example.com----pass----short\n\
                    b@example.com--------JBSWY3DPEHPK3PXP\n\
                    c@example.com----pass----!!!!JBSWY3DPEHPK3PXP";
        let preview = parse_auto_login_lines(text);
        assert!(preview.entries.is_empty());
        assert_eq!(preview.invalid_lines.len(), 3);
    }

    #[test]
    fn totp_is_six_digits_and_stable() {
        let secret = "JBSWY3DPEHPK3PXP";
        let first = generate_totp(secret).unwrap();
        let second = generate_totp(secret).unwrap();
        assert_eq!(first.len(), 6);
        assert!(first.bytes().all(|b| b.is_ascii_digit()));
        assert_eq!(first, second);
    }

    #[test]
    fn base32_decode_known_value() {
        assert_eq!(base32_decode("JBSWY3DPEHPK3PXP"), Some(b"Hello!\xde\xad\xbe\xef".to_vec()));
    }

    #[test]
    fn fill_script_escapes_credentials() {
        let script = build_fill_script("a@example.com", "p\"ass", "123456");
        assert!(script.contains("\\\"p\\\"ass\\\""));
        assert!(script.contains("123456"));
    }

    #[test]
    fn stable_error_maps_known_codes() {
        assert_eq!(result_stable_error("oops error_code=invalid_grant, body"), "invalid_grant");
        assert_eq!(result_stable_error("something CANCELLED here"), "CANCELLED");
        assert_eq!(result_stable_error("random failure"), "LOGIN_FAILED");
    }
}
