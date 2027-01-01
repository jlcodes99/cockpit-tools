pub(crate) mod adapters;
pub(crate) mod ssh_config;
pub(crate) mod store;
pub(crate) mod transport;

use crate::models::remote_environment::{
    RemoteAgentImportResult, RemoteAgentKind, RemoteAgentProbeResult, RemoteAgentSwitchResult,
    RemoteConnectionTestResult, RemoteEnvironment, RemoteEnvironmentDraft, SshConfigHostEntry,
};
use std::path::Path;

// Config files, atomic writes and local account directories can be on slow
// volumes. Keep this work off the WebView and async executor threads.
pub(crate) async fn run_store_task<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(task)
        .await
        .map_err(|err| format!("Remote environment storage task failed: {err}"))?
}

async fn get_environment(env_id: &str) -> Result<RemoteEnvironment, String> {
    let id = env_id.to_owned();
    run_store_task(move || store::get_environment(&id)).await
}

pub fn list_environments() -> Result<Vec<RemoteEnvironment>, String> {
    store::list_environments()
}

pub fn upsert_environment(draft: RemoteEnvironmentDraft) -> Result<Vec<RemoteEnvironment>, String> {
    store::upsert_environment(draft)
}

pub fn delete_environment(env_id: &str) -> Result<Vec<RemoteEnvironment>, String> {
    store::delete_environment(env_id)
}

pub fn list_ssh_config_hosts(custom_path: Option<&str>) -> Result<Vec<SshConfigHostEntry>, String> {
    let path = custom_path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(Path::new);
    ssh_config::list_ssh_config_hosts(path)
}

pub async fn test_connection(env_id: &str) -> Result<RemoteConnectionTestResult, String> {
    let env = get_environment(env_id).await?;
    transport::test_connection(&env).await
}

pub async fn probe_agent(
    env_id: &str,
    agent: RemoteAgentKind,
) -> Result<RemoteAgentProbeResult, String> {
    let env = get_environment(env_id).await?;
    adapters::probe_agent(&env, agent).await
}

pub async fn switch_agent_account(
    env_id: &str,
    agent: RemoteAgentKind,
    account_id: &str,
) -> Result<RemoteAgentSwitchResult, String> {
    let env = get_environment(env_id).await?;
    adapters::switch_agent_account(&env, agent, account_id).await
}

pub async fn import_remote_account(
    env_id: &str,
    agent: RemoteAgentKind,
) -> Result<RemoteAgentImportResult, String> {
    let env = get_environment(env_id).await?;
    adapters::import_remote_account(&env, agent).await
}

pub fn set_account_binding(
    env_id: &str,
    agent: RemoteAgentKind,
    account_id: &str,
    bound: bool,
) -> Result<Vec<RemoteEnvironment>, String> {
    store::set_account_binding(env_id, agent, account_id, bound)
}
