use crate::modules::antigravity_proxy::{self, View};
use std::collections::BTreeMap;

#[tauri::command]
pub async fn antigravity_proxy_list() -> Result<Vec<View>, String> {
    antigravity_proxy::list().await
}
#[tauri::command]
pub async fn antigravity_proxy_get(account_id: String) -> Result<View, String> {
    antigravity_proxy::get(account_id).await
}
#[tauri::command]
pub async fn antigravity_proxy_bind(
    account_id: String,
    source_id: String,
    item_id: String,
    selections: BTreeMap<String, String>,
    group_id: Option<String>,
) -> Result<View, String> {
    let _transaction = antigravity_proxy::t3_configuration_guard(&account_id).await?;
    let checkpoint = antigravity_proxy::t3_binding_checkpoint(&account_id).await?;
    let view = antigravity_proxy::bind(account_id, source_id, item_id, selections, group_id).await?;
    crate::modules::t3code_provider_bindings::finish_antigravity_proxy_binding(
        crate::modules::t3code_provider_bindings::sync_antigravity_account_proxy(&view.account_id),
        || antigravity_proxy::restore_t3_binding(&view.account_id, checkpoint),
    ).await?;
    Ok(view)
}
#[tauri::command]
pub async fn antigravity_proxy_bind_direct(
    account_id: String,
    url: String,
    keep_password: Option<bool>,
) -> Result<View, String> {
    let _transaction = antigravity_proxy::t3_configuration_guard(&account_id).await?;
    let checkpoint = antigravity_proxy::t3_binding_checkpoint(&account_id).await?;
    let view = antigravity_proxy::bind_direct(account_id, url, keep_password.unwrap_or(false)).await?;
    crate::modules::t3code_provider_bindings::finish_antigravity_proxy_binding(
        crate::modules::t3code_provider_bindings::sync_antigravity_account_proxy(&view.account_id),
        || antigravity_proxy::restore_t3_binding(&view.account_id, checkpoint),
    ).await?;
    Ok(view)
}
#[tauri::command]
pub async fn antigravity_proxy_set_mode(
    account_id: String,
    disabled: bool,
) -> Result<View, String> {
    let _transaction = antigravity_proxy::t3_configuration_guard(&account_id).await?;
    let checkpoint = antigravity_proxy::t3_binding_checkpoint(&account_id).await?;
    let view = antigravity_proxy::set_mode(account_id, disabled).await?;
    crate::modules::t3code_provider_bindings::finish_antigravity_proxy_binding(
        crate::modules::t3code_provider_bindings::sync_antigravity_account_proxy(&view.account_id),
        || antigravity_proxy::restore_t3_binding(&view.account_id, checkpoint),
    ).await?;
    Ok(view)
}
#[tauri::command]
pub async fn antigravity_proxy_clear(account_id: String) -> Result<View, String> {
    let _transaction = antigravity_proxy::t3_configuration_guard(&account_id).await?;
    let view = antigravity_proxy::clear(account_id).await?;
    crate::modules::t3code_provider_bindings::sync_antigravity_account_proxy(&view.account_id).await
        .map_err(|_| "T3_ANTIGRAVITY_PROXY_SYNC_FAILED: 账号代理已清除，旧 T3 会话需重新绑定；未清理的旧入口会拒绝连接".to_string())?;
    Ok(view)
}
