pub(crate) mod antigravity;
pub(crate) mod claude;
pub(crate) mod codex;

use crate::models::remote_environment::{
    RemoteAgentImportResult, RemoteAgentKind, RemoteAgentProbeResult, RemoteAgentState,
    RemoteAgentSwitchResult, RemoteEnvironment,
};
use crate::modules::remote_environment::{store, transport};

pub(crate) fn join_remote_path(base: &str, relative: &str) -> String {
    let base = base.trim().trim_end_matches('/');
    let rel = relative.trim().trim_start_matches('/');
    if base.is_empty() {
        rel.to_string()
    } else if rel.is_empty() {
        base.to_string()
    } else {
        format!("{base}/{rel}")
    }
}

pub(crate) async fn probe_agent(
    env: &RemoteEnvironment,
    agent: RemoteAgentKind,
) -> Result<RemoteAgentProbeResult, String> {
    let outcome = match agent {
        RemoteAgentKind::Codex => codex::probe(env).await,
        RemoteAgentKind::Claude => claude::probe(env).await,
        RemoteAgentKind::Antigravity => antigravity::probe(env).await,
    };

    let now = chrono::Utc::now().timestamp();
    let state = match outcome {
        Ok(mut probed) => {
            probed.last_probed_at = Some(now);
            probed.last_error = None;
            probed
        }
        Err(err) => {
            let mut fallback = env.agent_states.get(&agent).cloned().unwrap_or_default();
            fallback.last_probed_at = Some(now);
            fallback.last_error = Some(transport::sanitize_error(err));
            fallback
        }
    };

    let state = store::persist_agent_state(env, agent, state, true).await?;
    Ok(RemoteAgentProbeResult {
        environment_id: env.id.clone(),
        agent,
        state,
    })
}

// The switch or import has committed by this point. Returning an operation
// error would make a retry repeat that action instead of refreshing status.
async fn record_completed_operation(
    env: &RemoteEnvironment,
    agent: RemoteAgentKind,
    state: &RemoteAgentState,
) -> Option<String> {
    match store::persist_agent_state(env, agent, state.clone(), false).await {
        Ok(_) => None,
        Err(error) => {
            tracing::warn!("Remote operation completed but status persistence failed: {error}");
            Some(error)
        }
    }
}

pub(crate) async fn switch_agent_account(
    env: &RemoteEnvironment,
    agent: RemoteAgentKind,
    account_id: &str,
) -> Result<RemoteAgentSwitchResult, String> {
    let result = match agent {
        RemoteAgentKind::Codex => codex::switch_account(env, account_id).await,
        RemoteAgentKind::Claude => claude::switch_account(env, account_id).await,
        RemoteAgentKind::Antigravity => antigravity::switch_account(env, account_id).await,
    };

    let now = chrono::Utc::now().timestamp();
    match result {
        Ok((account_label, mut state, message)) => {
            state.active_account_id = Some(account_id.to_string());
            state.unmanaged_detected = false;
            state.installed = true;
            state.last_switched_at = Some(now);
            state.last_probed_at = Some(now);
            state.last_error = None;
            let status_save_error = record_completed_operation(env, agent, &state).await;
            Ok(RemoteAgentSwitchResult {
                environment_id: env.id.clone(),
                environment_name: env.name.clone(),
                agent,
                account_id: account_id.to_string(),
                account_label,
                status_save_error,
                state,
                message,
            })
        }
        Err(err) => {
            let sanitized = transport::sanitize_error(err);
            let mut failed = env.agent_states.get(&agent).cloned().unwrap_or_default();
            failed.last_error = Some(sanitized.clone());
            if let Err(err) = store::persist_agent_state(env, agent, failed, true).await {
                tracing::warn!("Could not save remote switch failure: {err}");
            }
            Err(sanitized)
        }
    }
}

pub(crate) async fn import_remote_account(
    env: &RemoteEnvironment,
    agent: RemoteAgentKind,
) -> Result<RemoteAgentImportResult, String> {
    let (account_id, account_label, mut state) = match agent {
        RemoteAgentKind::Codex => codex::import_remote_account(env).await?,
        RemoteAgentKind::Claude => claude::import_remote_account(env).await?,
        RemoteAgentKind::Antigravity => antigravity::import_remote_account(env).await?,
    };

    let now = chrono::Utc::now().timestamp();
    state.active_account_id = Some(account_id.clone());
    state.unmanaged_detected = false;
    state.installed = true;
    state.last_probed_at = Some(now);
    state.last_error = None;
    let status_save_error = record_completed_operation(env, agent, &state).await;

    Ok(RemoteAgentImportResult {
        environment_id: env.id.clone(),
        agent,
        account_id,
        account_label,
        status_save_error,
        state,
    })
}
