pub(crate) mod adapters;
pub(crate) mod ssh_config;
pub(crate) mod store;
pub(crate) mod transport;

use crate::models::remote_environment::{
    RemoteAgentImportResult, RemoteAgentKind, RemoteAgentProbeResult, RemoteAgentSwitchResult,
    RemoteConnectionTestResult, RemoteEnvironment, RemoteEnvironmentDraft, SshConfigHostEntry,
};
use std::path::Path;

pub fn list_environments() -> Result<Vec<RemoteEnvironment>, String> {
    store::list_environments()
}

pub fn upsert_environment(draft: RemoteEnvironmentDraft) -> Result<Vec<RemoteEnvironment>, String> {
    store::upsert_environment(draft)
}

pub fn delete_environment(env_id: &str) -> Result<Vec<RemoteEnvironment>, String> {
    store::delete_environment(env_id)
}

pub fn list_ssh_config_hosts(
    custom_path: Option<&str>,
) -> Result<Vec<SshConfigHostEntry>, String> {
    let path = custom_path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(Path::new);
    ssh_config::list_ssh_config_hosts(path)
}

pub async fn test_connection(env_id: &str) -> Result<RemoteConnectionTestResult, String> {
    let env = store::get_environment(env_id)?;
    transport::test_connection(&env).await
}

pub async fn probe_agent(
    env_id: &str,
    agent: RemoteAgentKind,
) -> Result<RemoteAgentProbeResult, String> {
    let env = store::get_environment(env_id)?;
    adapters::probe_agent(&env, agent).await
}

pub async fn switch_agent_account(
    env_id: &str,
    agent: RemoteAgentKind,
    account_id: &str,
) -> Result<RemoteAgentSwitchResult, String> {
    let env = store::get_environment(env_id)?;
    adapters::switch_agent_account(&env, agent, account_id).await
}

pub async fn import_remote_account(
    env_id: &str,
    agent: RemoteAgentKind,
) -> Result<RemoteAgentImportResult, String> {
    let env = store::get_environment(env_id)?;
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
