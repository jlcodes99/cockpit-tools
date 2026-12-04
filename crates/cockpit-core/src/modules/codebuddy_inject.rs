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

/// 注入前的登录态探活结果。**只用于日志，不参与「是否注入」的决策。**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeVerdict {
    /// 探活通过。
    Alive,
    /// 服务端明确不认这个 token。
    TokenRejected,
    /// 凭证有效，但探活用的计费接口拒绝了这次请求（常见于上游风控封禁）。
    ResourceForbidden,
    /// 问不出结论：限流、超时、5xx、接口变更。
    Inconclusive,
}

/// 注入前的登录态探活。
///
/// 只做记录，**不影响注入是否执行**。注入的本质是把本地保存的登录态写进编辑器
/// 的插件存储；这个账号此刻能不能调通上游，是另一回事，跟本机写盘无关。
///
/// 曾经在这里用探活结果阻断注入，后果是：被上游风控封禁、计费接口返回 403、
/// 但补全仍然正常的账号被挡在门外，用户看到「注入失败」，与事实不符。
///
/// 所以探活降级为日志线索：出现「注入后插件很快要求重新登录」时，对照这里的结果。
pub async fn probe_account_liveness(
    account_id: &str,
    client: reqwest::ClientBuilder,
) -> Option<ProbeVerdict> {
    let account = match load_account(account_id) {
        Ok(account) => account,
        Err(error) => {
            tracing_log_warn(&format!(
                "[CodeBuddy Inject] 探活跳过，读取账号失败: account_id={account_id}, {error}"
            ));
            return None;
        }
    };
    let status = probe_account_status(&account, client).await;
    let verdict = classify_probe_status(status);
    let detail = match verdict {
        ProbeVerdict::Alive => "探活通过",
        ProbeVerdict::TokenRejected => "服务端拒绝该 token（401），注入后编辑器可能要求重新登录",
        ProbeVerdict::ResourceForbidden => {
            "计费接口拒绝（403，常见于上游风控封禁），token 仍可用于补全"
        }
        ProbeVerdict::Inconclusive => "探活无结论（限流/超时/5xx），不代表登录态失效",
    };
    if verdict == ProbeVerdict::Alive {
        tracing_log_info(&format!(
            "[CodeBuddy Inject] 探活结果: account_id={}, {detail}",
            account.id
        ));
    } else {
        tracing_log_warn(&format!(
            "[CodeBuddy Inject] 探活结果: account_id={}, {detail}",
            account.id
        ));
    }
    Some(verdict)
}

/// 把探活的状态码翻译成判定。
///
/// 401 只表示「这个 token 被服务端拒绝」，同样不阻止注入，仅作日志线索。
fn classify_probe_status(status: Option<u16>) -> ProbeVerdict {
    match status {
        Some(code) if (200..300).contains(&code) => ProbeVerdict::Alive,
        Some(401) => ProbeVerdict::TokenRejected,
        Some(403) => ProbeVerdict::ResourceForbidden,
        _ => ProbeVerdict::Inconclusive,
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
    fn probe_only_classifies_and_never_blocks() {
        // 探活不再有阻断语义：注入是往本机编辑器写文件，与账号当前是否可用无关。
        assert_eq!(classify_probe_status(Some(200)), ProbeVerdict::Alive);
        assert_eq!(classify_probe_status(Some(401)), ProbeVerdict::TokenRejected);
        assert_eq!(
            classify_probe_status(Some(403)),
            ProbeVerdict::ResourceForbidden
        );
        for status in [Some(404), Some(429), Some(500), None] {
            assert_eq!(classify_probe_status(status), ProbeVerdict::Inconclusive);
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
