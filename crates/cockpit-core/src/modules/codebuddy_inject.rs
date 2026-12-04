//! CodeBuddy CN 账号注入的统一编排层。
//!
//! 目标：把「解析目标路径 → 构造载荷 → 写盘 → 给出结构化结果」从命令层收进 core，
//! 让命令层只剩确认校验、令牌校验与日志。新增编辑器接入时只需在此增加一个入口，
//! 不必再抄一份命令层编排。

use crate::models::codebuddy::CodebuddyAccount;
use serde::Serialize;
use serde_json::json;

/// 注入目标编辑器。
///
/// 序列化结果就是前端的稳定机器可读标识（vscode_ext / jetbrains），
/// 前端按它分支渲染文案，不解析任何展示文本。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum EditorTarget {
    /// VS Code 内 CodeBuddy 扩展（写 state.vscdb 的 secret 项）。
    #[serde(rename = "vscode_ext")]
    VscodeExt,
    /// JetBrains IDE 内 CodeBuddy 插件（写 secret-storage.xml）。
    #[serde(rename = "jetbrains")]
    Jetbrains,
    /// CodeBuddy CLI（cbc）：写 `<CodeBuddyExtension>/Data/Public/auth/*.info`。
    #[serde(rename = "cli")]
    Cli,
}

/// 用户需要执行什么才能让新账号生效（稳定代码，文案由前端 i18n 渲染）。
///
/// 用枚举收敛取值集合：新增注入目标时必须显式决定提示，任意字符串进不了 UI。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ReloadHintCode {
    /// VS Code：扩展把登录态缓存在内存里，写盘不会被运行中的窗口读取，
    /// 必须完全退出再启动（实测 Developer: Reload Window 两次都无效）。
    /// 时间窗来自扩展的刷新节律：lastRefreshTime + 24h 会触发 token 刷新，
    /// 那次刷新用内存里的原账号写盘，会把本次注入覆盖掉。
    #[serde(rename = "restart_vscode_24h")]
    RestartVscode24h,
    /// JetBrains：插件启动时读盘，没有刷新节律，重启即生效。
    #[serde(rename = "restart_ide")]
    RestartIde,
    /// CLI：新进程启动时读盘，所以新开的 cbc 立即生效；但正在运行的 cbc 持有内存里的
    /// 登录态，刷新 token 时会把原账号写回磁盘，覆盖本次注入。
    #[serde(rename = "restart_cli")]
    RestartCli,
}

impl EditorTarget {
    /// 该目标生效所需的用户动作。
    pub fn reload_hint_code(self) -> ReloadHintCode {
        match self {
            EditorTarget::VscodeExt => ReloadHintCode::RestartVscode24h,
            EditorTarget::Jetbrains => ReloadHintCode::RestartIde,
            EditorTarget::Cli => ReloadHintCode::RestartCli,
        }
    }
}

/// 一次注入的统一结果。
///
/// 只回结构化字段：用户可见文案由前端按 target / reloadHintCode 用 i18n 渲染
/// （与 codex.builtinPolicy.*、pelican.error.* 同一范式）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InjectOutcome {
    pub ok: bool,
    pub target: EditorTarget,
    /// 写入的目标数量（VS Code 恒为 1；JetBrains 为命中的 IDE 数）。
    pub count: usize,
    /// 实际写入位置（数据库路径或 IDE 配置目录）。
    pub written: Vec<String>,
    /// 账号展示名，由编排层填好，命令层无需再查账号。
    pub account_label: String,
    /// 生效条件代码（前端按它渲染「重启 VS Code，24 小时内完成」这类文案）。
    pub reload_hint_code: ReloadHintCode,
}

/// 账号展示名：优先 email，其次 nickname，最后 id（导入账号 email 常为空）。
pub fn account_label(account: &CodebuddyAccount) -> String {
    if !account.email.is_empty() {
        return account.email.clone();
    }
    account
        .nickname
        .clone()
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| account.id.clone())
}

fn load_account(account_id: &str) -> Result<CodebuddyAccount, String> {
    crate::modules::codebuddy_cn_account::load_account(account_id)
        .ok_or_else(|| format!("CodeBuddy CN account not found: {account_id}"))
}

/// 注入到 VS Code 内 CodeBuddy 扩展。
///
/// 路径校验先于任何写操作；载荷 merge 既有 secret 以保留扩展私有字段。
pub fn inject_vscode_ext(
    account_id: &str,
    user_data_dir: Option<&str>,
) -> Result<InjectOutcome, String> {
    let account = load_account(account_id)?;

    // 这个 user_data_dir 直接来自 IPC（前端可能传 null），走严格入口：
    // 必须落在已知 VS Code 数据根候选集内，不接受任意路径。
    let data_root =
        crate::modules::vscode_paths::resolve_installed_vscode_data_root(user_data_dir)?;
    let db_path = crate::modules::vscode_paths::vscode_state_db_path(&data_root);

    let existing = crate::modules::vscode_inject::read_vscode_ext_secret_storage_value(
        crate::modules::codebuddy_ext_session::EXT_SECRET_EXTENSION_ID,
        crate::modules::codebuddy_ext_session::EXT_SECRET_KEY,
        Some(data_root.to_string_lossy().as_ref()),
    )?;
    let payload = crate::modules::codebuddy_ext_session::build_ext_session_json(
        &account,
        existing.as_deref(),
    );

    let db_key = crate::modules::codebuddy_ext_session::ext_secret_storage_item_key();
    crate::modules::vscode_inject::inject_secret_to_state_db_for_vscode_ext(
        &db_path, &db_key, &payload,
    )?;

    let db_display = db_path.to_string_lossy().to_string();
    tracing_log_info(&format!(
        "[CodeBuddy Inject] VS Code Ext 完成: account_id={}, db={}",
        account.id, db_display
    ));

    Ok(InjectOutcome {
        ok: true,
        target: EditorTarget::VscodeExt,
        count: 1,
        written: vec![db_display],
        account_label: account_label(&account),
        reload_hint_code: EditorTarget::VscodeExt.reload_hint_code(),
    })
}

/// 注入到所有装了 CodeBuddy 插件的 JetBrains IDE。
pub fn inject_jetbrains(account_id: &str) -> Result<InjectOutcome, String> {
    let account = load_account(account_id)?;
    let (count, written) = crate::modules::jetbrains_inject::inject_to_all_installed(account_id)?;

    tracing_log_info(&format!(
        "[CodeBuddy Inject] JetBrains 完成: account_id={}, count={}",
        account.id, count
    ));

    Ok(InjectOutcome {
        ok: true,
        target: EditorTarget::Jetbrains,
        count,
        written,
        account_label: account_label(&account),
        reload_hint_code: EditorTarget::Jetbrains.reload_hint_code(),
    })
}

/// 注入到 CodeBuddy CLI（cbc）。
///
/// 写的是全局登录态文件：官方路径硬编码，不吃 `CODEBUDDY_CONFIG_DIR`，所以本机所有
/// cbc 进程都会用到它。这与「以指定账号启动 CLI」的环境变量隔离方案是两回事。
pub fn inject_cli(account_id: &str) -> Result<InjectOutcome, String> {
    let account = load_account(account_id)?;
    let auth_file =
        crate::modules::codebuddy_cli_auth::write_account_to_cli_auth_file(&account)?;

    let written = auth_file.to_string_lossy().to_string();
    tracing_log_info(&format!(
        "[CodeBuddy Inject] CLI 完成: account_id={}, auth_file={}",
        account.id, written
    ));

    Ok(InjectOutcome {
        ok: true,
        target: EditorTarget::Cli,
        count: 1,
        written: vec![written],
        account_label: account_label(&account),
        reload_hint_code: EditorTarget::Cli.reload_hint_code(),
    })
}

/// 注入前的登录态探活。
///
/// 背景：磁盘上的 access_token 可能已被服务端吊销（网关返回 401），此时注入会
/// 「写盘成功」但插件一调 API 就被登出，用户看到的是「会话已过期」，很难归因。
/// 这里在写盘前先问一次服务端。
///
/// 拦截 401（token 失效）与 403（权限回收或封禁）：两者都意味着凭据事实上不可用，
/// 放行只会让用户在编辑器里撞到「一调 API 就登出」。
/// 429（限流）、5xx、拿不到响应（None）属于「未完成校验」，不阻断，但会记一条告警，
/// 不能据此声称登录态已验证。
pub async fn ensure_account_live(
    account_id: &str,
    client: reqwest::ClientBuilder,
) -> Result<(), String> {
    let account = load_account(account_id)?;
    let status = probe_account_status(&account, client).await;
    classify_probe_status(status).map_err(|message| {
        tracing_log_warn(&format!(
            "[CodeBuddy Inject] 账号登录态探活失败: account_id={}, {message}",
            account.id
        ));
        message
    })
}

/// 把探活的状态码翻译成「是否允许继续注入」。
///
/// 401/403 是明确的凭据失效信号，必须拦。
/// None（网络/超时）、429、5xx 表示没问出结论：放行但不算验证通过。
fn classify_probe_status(status: Option<u16>) -> Result<(), String> {
    match status {
        Some(401) => Err(
            "该账号登录态已失效（服务端返回 401），请先在 CodeBuddy 中重新登录该账号后再注入"
                .to_string(),
        ),
        Some(403) => Err(
            "该账号无权访问（服务端返回 403），可能已被封禁或权限被回收，换个账号或重新登录后再试"
                .to_string(),
        ),
        _ => Ok(()),
    }
}

/// 问一次 CodeBuddy 接口，返回 HTTP 状态码（拿不到响应时为 None）。
async fn probe_account_status(
    account: &CodebuddyAccount,
    client: reqwest::ClientBuilder,
) -> Option<u16> {
    const ENDPOINT: &str = "https://www.codebuddy.cn";
    const PATH: &str = "/v2/billing/meter/get-user-resource";

    let client = client
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .ok()?;
    let mut request = client
        .post(format!("{ENDPOINT}{PATH}"))
        .header("Authorization", format!("Bearer {}", account.access_token))
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/plain, */*");
    if let Some(uid) = account.uid.as_deref().filter(|value| !value.is_empty()) {
        request = request.header("X-User-Id", uid);
    }
    let response = request
        .json(&json!({ "AccountIds": [], "AccountId": 0 }))
        .send()
        .await
        .ok()?;
    Some(response.status().as_u16())
}

fn tracing_log_warn(message: &str) {
    crate::modules::logger::log_warn(message);
}
fn tracing_log_info(message: &str) {
    crate::modules::logger::log_info(message);
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definite_auth_failures_block_injection() {
        // 401 = token 已被吊销；403 = 封禁/权限回收。
        // 两者都意味着凭据事实上不可用，放行只会让用户在编辑器里撞到「一调 API 就登出」。
        assert!(classify_probe_status(Some(401)).is_err());
        assert!(classify_probe_status(Some(403)).is_err());
    }

    #[test]
    fn inconclusive_probe_does_not_block() {
        // 429 限流、5xx、404（接口变更）、None（网络不可用）都问不出结论。
        // 不能因为探活没验证成功就把正常注入堵掉，但也算不上「已验证」。
        for status in [Some(200), Some(404), Some(429), Some(500), None] {
            assert!(
                classify_probe_status(status).is_ok(),
                "status {status:?} 不应阻断注入"
            );
        }
    }

    #[test]
    fn account_label_prefers_email_then_nickname_then_id() {
        let mut account = sample_account();
        account.email = "user@example.com".to_string();
        account.nickname = Some("nick".to_string());
        assert_eq!(account_label(&account), "user@example.com");

        account.email = String::new();
        assert_eq!(account_label(&account), "nick");

        account.nickname = None;
        assert_eq!(account_label(&account), account.id);
    }

    fn sample_account() -> CodebuddyAccount {
        serde_json::from_value(json!({
            "id": "codebuddy_cn_test",
            "email": String::new(),
            "uid": "u-1",
            "access_token": "tok",
            "refresh_token": "rt",
            "token_type": "Bearer",
            "expires_at": 1_798_514_539_000_i64,
            "domain": "www.codebuddy.cn",
            "checkin_streak": 0,
            "created_at": 0,
            "last_used": 0,
        }))
        .expect("valid test account")
    }
    #[test]
    fn payload_carries_the_injected_account_and_the_24h_restart_requirement() {
        let outcome = InjectOutcome {
            ok: true,
            target: EditorTarget::VscodeExt,
            count: 1,
            written: vec!["C:/x/state.vscdb".to_string()],
            account_label: "test-account".to_string(),
            reload_hint_code: EditorTarget::VscodeExt.reload_hint_code(),
        };
        let payload = serde_json::to_value(&outcome).expect("InjectOutcome 必须可序列化");

        // 必须说明是哪个账号（否则用户重启后不知道会变成谁）
        assert_eq!(payload["accountLabel"], "test-account");
        assert_eq!(payload["target"], "vscode_ext");
        // 必须表达「要重启」+「24 小时时间窗」：超时的注入会被扩展的刷新节律覆盖
        assert_eq!(payload["reloadHintCode"], "restart_vscode_24h");

        // 人话已搬到前端 i18n：契约里不能再有散文与旧字段
        assert!(
            payload.get("message").is_none(),
            "载荷不应再有 message 字段"
        );
        assert!(
            payload.get("reloadHint").is_none(),
            "载荷不应再有 reloadHint 字段"
        );

        // 载荷不得残留 CJK：所有用户可见文案都由前端 t() 渲染
        let text = payload.to_string();
        let has_cjk = text.chars().any(|ch| {
            let code = ch as u32;
            (0x2E80..=0x9FFF).contains(&code) || (0xFF00..=0xFFEF).contains(&code)
        });
        assert!(!has_cjk, "载荷里不应出现中文文案: {text}");
    }

    /// JetBrains 插件启动时读盘、没有刷新节律，提示代码应为普通重启。
    #[test]
    fn jetbrains_payload_asks_for_a_plain_restart() {
        let outcome = InjectOutcome {
            ok: true,
            target: EditorTarget::Jetbrains,
            count: 2,
            written: vec!["/home/u/.config/JetBrains/IntelliJIdea2024.1".to_string()],
            account_label: "test-account".to_string(),
            reload_hint_code: EditorTarget::Jetbrains.reload_hint_code(),
        };
        let payload = serde_json::to_value(&outcome).expect("InjectOutcome 必须可序列化");
        assert_eq!(payload["target"], "jetbrains");
        assert_eq!(payload["reloadHintCode"], "restart_ide");
    }

    /// CLI：新开的 cbc 立刻读到新账号，正在运行的必须退出重启，否则刷新 token 会覆盖注入。
    #[test]
    fn cli_payload_asks_to_restart_a_running_cli() {
        let outcome = InjectOutcome {
            ok: true,
            target: EditorTarget::Cli,
            count: 1,
            written: vec!["C:/x/Tencent-Cloud.coding-copilot.info".to_string()],
            account_label: "test-account".to_string(),
            reload_hint_code: EditorTarget::Cli.reload_hint_code(),
        };
        let payload = serde_json::to_value(&outcome).expect("InjectOutcome 必须可序列化");

        assert_eq!(payload["target"], "cli");
        assert_eq!(payload["reloadHintCode"], "restart_cli");
        assert_eq!(payload["count"], 1);
    }
}
