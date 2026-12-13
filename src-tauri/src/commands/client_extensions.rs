//! 跨客户端与多实例 MCP / Skills 扩展管理的 Tauri 命令。
//!
//! 所有命令都是 `async`，并通过 `spawn_blocking` 把磁盘读写、目录扫描和哈希计算
//! 放到后台线程，避免阻塞异步运行时。具体逻辑位于
//! [`crate::modules::client_extensions`] 下的 `mcp_manager` 与 `skills_manager`。

use crate::modules::client_extensions::mcp_manager::{
    self, McpSnapshot, RemoveMcpTargetsRequest, SyncMcpRequest, ToggleMcpTargetRequest,
};
use crate::modules::client_extensions::skills_manager::{
    self, RemoveSkillTargetsRequest, SkillDetail, SkillsSnapshot, SyncSkillRequest,
};

use crate::modules::client_extensions::reload::{self, ReloadKind, ReloadResult};

#[tauri::command]
pub async fn client_extensions_reload(
    kind: ReloadKind,
    target_ids: std::collections::BTreeSet<String>,
) -> Result<Vec<ReloadResult>, String> {
    reload::reload(kind, target_ids).await
}

#[tauri::command]
pub async fn client_extensions_get_mcp_snapshot() -> Result<McpSnapshot, String> {
    tauri::async_runtime::spawn_blocking(mcp_manager::build_snapshot)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn client_extensions_sync_mcp(
    requests: Vec<SyncMcpRequest>,
) -> Result<McpSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || mcp_manager::sync_mcp(requests))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn client_extensions_toggle_mcp(
    request: ToggleMcpTargetRequest,
) -> Result<McpSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || mcp_manager::toggle_mcp(request))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn client_extensions_remove_mcp(
    request: RemoveMcpTargetsRequest,
) -> Result<McpSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || mcp_manager::remove_mcp(request))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn client_extensions_get_skills_snapshot() -> Result<SkillsSnapshot, String> {
    tauri::async_runtime::spawn_blocking(skills_manager::build_snapshot)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn client_extensions_get_skill_detail(
    skill_id: String,
    source_target_id: Option<String>,
) -> Result<SkillDetail, String> {
    tauri::async_runtime::spawn_blocking(move || {
        skills_manager::skill_detail(skill_id, source_target_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn client_extensions_sync_skill(
    requests: Vec<SyncSkillRequest>,
) -> Result<SkillsSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || skills_manager::sync_skill(requests))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn client_extensions_remove_skill(
    request: RemoveSkillTargetsRequest,
) -> Result<SkillsSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || skills_manager::remove_skill(request))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn client_extensions_save_mcp_library(
    request: mcp_manager::SaveMcpLibraryRequest,
) -> Result<McpSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || mcp_manager::save_mcp_library(request))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn client_extensions_remove_mcp_library(
    server_id: String,
) -> Result<McpSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || mcp_manager::remove_mcp_library(&server_id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn client_extensions_import_skill(
    skill_id: String,
    source_target_id: String,
) -> Result<SkillsSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        skills_manager::import_skill_from_target(skill_id, source_target_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn client_extensions_import_skill_path(
    path: std::path::PathBuf,
) -> Result<SkillsSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if path.is_dir() {
            skills_manager::import_skill_directory(&path)
        } else {
            skills_manager::import_skill_zip(&path)
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn client_extensions_remove_skill_library(
    skill_id: String,
) -> Result<SkillsSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || skills_manager::remove_library_skill(&skill_id))
        .await
        .map_err(|error| error.to_string())?
}

use crate::modules::client_extensions::catalog::{self, RemoteSkill};

#[tauri::command]
pub async fn client_extensions_search_skills(
    query: String,
    repo: bool,
) -> Result<Vec<RemoteSkill>, String> {
    catalog::search(query, repo).await
}

#[tauri::command]
pub async fn client_extensions_install_remote_skill(
    skill: RemoteSkill,
) -> Result<SkillsSnapshot, String> {
    catalog::install(skill).await
}
