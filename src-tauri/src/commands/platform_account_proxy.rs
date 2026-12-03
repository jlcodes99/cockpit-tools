use crate::modules::{
    codex_proxy_catalog as catalog,
    platform_account_proxy::{self as proxies, View},
};
use std::collections::BTreeMap;

#[tauri::command]
pub(crate) async fn platform_account_proxy_list(platform: String) -> Result<Vec<View>, String> {
    proxies::list(platform).await
}

#[tauri::command]
pub(crate) async fn platform_account_proxy_get(
    platform: String,
    account_id: String,
) -> Result<View, String> {
    proxies::get(platform, account_id).await
}

#[tauri::command]
pub(crate) async fn platform_account_proxy_bind(
    platform: String,
    account_id: String,
    source_id: String,
    item_id: String,
    selections: BTreeMap<String, String>,
    group_id: Option<String>,
) -> Result<View, String> {
    let _guard = catalog::SourceGuard::new(source_id.clone())?;
    let snapshot = catalog::snapshot_with_group(source_id, item_id, selections, group_id).await?;
    proxies::save(platform, account_id, Some(snapshot)).await
}

#[tauri::command]
pub(crate) async fn platform_account_proxy_clear(
    platform: String,
    account_id: String,
) -> Result<View, String> {
    proxies::save(platform, account_id, None).await
}
