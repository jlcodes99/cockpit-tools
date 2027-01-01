use crate::models::remote_environment::{
    RemoteAgentImportResult, RemoteAgentKind, RemoteAgentProbeResult, RemoteAgentSwitchResult,
    RemoteConnectionTestResult, RemoteEnvironment, RemoteEnvironmentDraft, SshConfigHostEntry,
};
use crate::modules::remote_environment::{self, run_store_task};

#[tauri::command]
pub async fn list_remote_environments() -> Result<Vec<RemoteEnvironment>, String> {
    run_store_task(remote_environment::list_environments).await
}

#[tauri::command]
pub async fn upsert_remote_environment(
    draft: RemoteEnvironmentDraft,
) -> Result<Vec<RemoteEnvironment>, String> {
    run_store_task(move || remote_environment::upsert_environment(draft)).await
}

#[tauri::command]
pub async fn delete_remote_environment(env_id: String) -> Result<Vec<RemoteEnvironment>, String> {
    run_store_task(move || remote_environment::delete_environment(&env_id)).await
}

#[tauri::command]
pub async fn list_remote_ssh_config_hosts(
    custom_path: Option<String>,
) -> Result<Vec<SshConfigHostEntry>, String> {
    run_store_task(move || remote_environment::list_ssh_config_hosts(custom_path.as_deref())).await
}

#[tauri::command]
pub async fn test_remote_environment_connection(
    env_id: String,
) -> Result<RemoteConnectionTestResult, String> {
    remote_environment::test_connection(&env_id).await
}

#[tauri::command]
pub async fn probe_remote_agent(
    env_id: String,
    agent: RemoteAgentKind,
) -> Result<RemoteAgentProbeResult, String> {
    remote_environment::probe_agent(&env_id, agent).await
}

#[tauri::command]
pub async fn switch_remote_agent_account(
    env_id: String,
    agent: RemoteAgentKind,
    account_id: String,
) -> Result<RemoteAgentSwitchResult, String> {
    remote_environment::switch_agent_account(&env_id, agent, &account_id).await
}

#[tauri::command]
pub async fn import_remote_agent_account(
    env_id: String,
    agent: RemoteAgentKind,
) -> Result<RemoteAgentImportResult, String> {
    remote_environment::import_remote_account(&env_id, agent).await
}

#[tauri::command]
pub async fn set_remote_account_binding(
    env_id: String,
    agent: RemoteAgentKind,
    account_id: String,
    bound: bool,
) -> Result<Vec<RemoteEnvironment>, String> {
    run_store_task(move || {
        remote_environment::set_account_binding(&env_id, agent, &account_id, bound)
    })
    .await
}
