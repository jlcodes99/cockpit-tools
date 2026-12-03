//! JetBrains IDE（IntelliJ IDEA / PyCharm）内 CodeBuddy 插件账号切换命令。

use crate::modules;

/// 列出检测到的 JetBrains 配置目录（含是否装了 CodeBuddy 插件）。
#[tauri::command]
pub fn jetbrains_list_targets() -> Result<Vec<serde_json::Value>, String> {
    let targets = modules::jetbrains_inject::list_targets();
    Ok(targets
        .into_iter()
        .map(|(path, name, plugin_installed)| {
            let logged_in = modules::jetbrains_inject::read_secret_for(&path)
                .ok()
                .flatten()
                .is_some();
            serde_json::json!({
                "name": name,
                "configDir": path.to_string_lossy(),
                "pluginInstalled": plugin_installed,
                "loggedIn": logged_in,
            })
        })
        .collect())
}

/// 向所有装了 CodeBuddy 插件的 JetBrains IDE 注入账号登录态。
///
/// 编排在 core 的 `codebuddy_inject::inject_jetbrains`，本命令只做确认校验与日志。
/// 不关闭 IDE：返回结构化字段（target / reloadHintCode），文案由前端 i18n 渲染。
#[tauri::command]
pub async fn inject_codebuddy_cn_to_jetbrains(
    account_id: String,
    confirm_token: Option<String>,
) -> Result<serde_json::Value, String> {
    // 纵深防御：一次性令牌校验（见 inject_confirm_token）。
    modules::inject_confirm_token::consume(
        confirm_token.as_deref().unwrap_or_default(),
        "jetbrains",
    )?;
    // 写盘前先确认登录态在服务端仍然有效。
    modules::codebuddy_inject::ensure_account_live(&account_id).await?;
    let outcome = modules::codebuddy_inject::inject_jetbrains(&account_id)?;
    modules::logger::log_info(&format!(
        "[CodeBuddy CN JetBrains] 注入完成: account_id={}, count={}",
        account_id, outcome.count
    ));
    serde_json::to_value(&outcome).map_err(|error| format!("序列化注入结果失败: {error}"))
}
