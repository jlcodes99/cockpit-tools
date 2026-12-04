//! 注入操作的一次性确认令牌。
//!
//! **这是交互闸门（UX gate），不是安全边界。**
//!
//! 签发（`issue_inject_confirm_token`）和消费都走同一条 IPC 通道，任何能在 webview 里
//! 执行代码的攻击者可以照抄「先申请、再注入」两步走完，令牌、目标绑定、单次消费、
//! TTL 全都不起作用。它实际挡住的是：忘记传参数、前端状态机错误导致的误触注入。
//!
//! 如果将来需要真正的边界，签发必须移出 IPC：放到原生菜单、原生确认对话框或
//! OS 授权等脚本无法驱动的路径上发放，那一刻的令牌才代表真实用户意图。

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// 令牌有效期：够用户点一次按钮 → 注入完成，过期即失效。
const TOKEN_TTL: Duration = Duration::from_secs(120);

static TOKENS: Mutex<Option<HashMap<String, (Instant, &'static str)>>> = Mutex::new(None);

fn store() -> std::sync::MutexGuard<'static, Option<HashMap<String, (Instant, &'static str)>>> {
    TOKENS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// 生成一个绑定到指定注入目标的令牌。
pub fn issue(target: &str) -> String {
    let token = random_token();
    let mut guard = store();
    let map = guard.get_or_insert_with(HashMap::new);
    // 顺手清理过期项，避免长期驻留。
    let now = Instant::now();
    map.retain(|_, (issued_at, _)| now.duration_since(*issued_at) < TOKEN_TTL);
    // 未知目标不签发令牌：命令层白名单之外的目标不该拿到任何可用令牌。
    let Some(interned) = intern_target(target) else {
        return String::new();
    };
    map.insert(token.clone(), (now, interned));
    token
}

/// 消费令牌：目标必须匹配，且未过期。成功即失效（单次使用）。
pub fn consume(token: &str, expected_target: &str) -> Result<(), String> {
    let token = token.trim();
    if token.is_empty() {
        return Err(format!(
            "注入未确认：缺少一次性令牌。请在界面中点击「注入到 {}」按钮触发",
            expected_target
        ));
    }
    let mut guard = store();
    let Some(map) = guard.as_mut() else {
        return Err("注入未确认：令牌已失效，请重新点击注入按钮".to_string());
    };
    let Some((issued_at, target)) = map.remove(token) else {
        return Err("注入未确认：令牌无效或已被使用，请重新点击注入按钮".to_string());
    };
    if Instant::now().duration_since(issued_at) >= TOKEN_TTL {
        return Err("注入未确认：令牌已过期，请重新点击注入按钮".to_string());
    }
    // 未知目标永远不匹配：白名单外的目标既拿不到令牌，也不该被消费。
    if intern_target(expected_target) != Some(target) {
        return Err(format!(
            "注入未确认：令牌与目标不匹配（期望 {}），请重新点击注入按钮",
            expected_target
        ));
    }
    Ok(())
}

/// 把目标名收敛成静态字符串。只接受已知目标，未知目标一律拒绝。
///
/// 不做「非 vscode_ext 都算 jetbrains」的兜底：新增第三个注入目标时若忘了改这里，
/// 兜底会让两个目标的令牌互相通用，而错误是静默的。
fn intern_target(target: &str) -> Option<&'static str> {
    match target {
        "vscode_ext" => Some("vscode_ext"),
        "jetbrains" => Some("jetbrains"),
        "cli" => Some("cli"),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn random_token() -> String {
    // Windows：用 BCryptGenRandom 生成 16 字节。
    use std::ffi::c_void;
    #[link(name = "bcrypt")]
    extern "system" {
        fn BCryptGenRandom(algorithm: *mut c_void, buffer: *mut u8, len: u32, flags: u32) -> i32;
    }
    let mut bytes = [0u8; 16];
    // flags=2 表示使用系统首选 RNG（BCRYPT_USE_SYSTEM_PREFERRED_RNG）。
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            0x0000_0002,
        )
    };
    if status != 0 {
        return fallback_token();
    }
    hex(&bytes)
}

#[cfg(not(target_os = "windows"))]
fn random_token() -> String {
    fallback_token()
}

/// 兜底：时间 + 进程内计数器 + 地址熵（不用于加密场景，仅防重放/误触）。
fn fallback_token() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let here = &counter as *const u64 as u64;
    let mut buf = [0u8; 16];
    buf[0..8].copy_from_slice(&nanos.to_le_bytes());
    buf[8..16].copy_from_slice(&(counter ^ here ^ nanos.rotate_left(17)).to_le_bytes());
    hex(&buf)
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_is_single_use() {
        let token = issue("vscode_ext");
        assert!(consume(&token, "vscode_ext").is_ok());
        assert!(consume(&token, "vscode_ext").is_err(), "令牌不可重放");
    }

    #[test]
    fn token_is_bound_to_target() {
        let token = issue("jetbrains");
        assert!(consume(&token, "vscode_ext").is_err(), "目标不匹配应拒绝");
        // 失配不消耗令牌？当前实现已 remove，需重新申请，属可接受语义。
        let fresh = issue("vscode_ext");
        assert!(consume(&fresh, "vscode_ext").is_ok());
    }

    #[test]
    fn empty_token_is_rejected() {
        assert!(consume("", "vscode_ext").is_err());
        assert!(consume("   ", "jetbrains").is_err());
    }

    #[test]
    fn unknown_token_is_rejected() {
        assert!(consume("deadbeef", "vscode_ext").is_err());
    }

    #[test]
    fn issued_tokens_differ() {
        assert_ne!(issue("vscode_ext"), issue("vscode_ext"));
    }
    #[test]
    fn unknown_target_gets_no_usable_token() {
        // 白名单外的目标不能签发令牌，也不能用别的目标的令牌顶替。
        // 之前「非 vscode_ext 一律当 jetbrains」的兜底会让新目标与 jetbrains 互通。
        let token = issue("cursor_ext");
        assert!(token.is_empty(), "未知目标不应拿到令牌");
        assert!(consume("", "cursor_ext").is_err());

        // jetbrains 的令牌不能被当成 cursor_ext 消费。
        let real = issue("jetbrains");
        assert!(
            consume(&real, "cursor_ext").is_err(),
            "令牌不应跨未知目标通用"
        );
    }
}
