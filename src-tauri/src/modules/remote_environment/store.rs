use crate::models::remote_environment::{
    RemoteAgentKind, RemoteAgentPaths, RemoteAgentState, RemoteEnvironment, RemoteEnvironmentDraft,
    RemoteEnvironmentStore, RemoteSshAuth, RemoteSshConnection,
};
use crate::modules::{account, atomic_write};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const REMOTE_ENVIRONMENTS_FILE: &str = "remote_environments.json";

fn now_timestamp() -> i64 {
    chrono::Utc::now().timestamp()
}

pub(crate) fn store_path() -> Result<PathBuf, String> {
    Ok(account::get_data_dir()?.join(REMOTE_ENVIRONMENTS_FILE))
}

fn contains_control_separator(value: &str) -> bool {
    value.contains('\n') || value.contains('\r') || value.contains('\0')
}

fn normalize_text(value: &str) -> String {
    value.trim().to_string()
}

fn validate_non_empty(label: &str, value: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("Remote SSH {} is required", label));
    }
    if contains_control_separator(value) {
        return Err(format!(
            "Remote SSH {} contains unsupported control characters",
            label
        ));
    }
    Ok(())
}

pub(crate) fn validate_environment(env: &RemoteEnvironment) -> Result<(), String> {
    validate_non_empty("name", &env.name)?;
    match &env.connection {
        RemoteSshConnection::SshConfigHost {
            host_alias,
            config_file,
        } => {
            validate_non_empty("host_alias", host_alias)?;
            if host_alias.starts_with('-') {
                return Err("Remote SSH host_alias cannot start with '-'".to_string());
            }
            if let Some(path) = config_file {
                if contains_control_separator(path) {
                    return Err(
                        "Remote SSH config_file contains unsupported characters".to_string()
                    );
                }
            }
        }
        RemoteSshConnection::Direct {
            host,
            port,
            username,
            auth,
        } => {
            validate_non_empty("host", host)?;
            if host.starts_with('-') {
                return Err("Remote SSH host cannot start with '-'".to_string());
            }
            validate_non_empty("username", username)?;
            if username.starts_with('-') {
                return Err("Remote SSH username cannot start with '-'".to_string());
            }
            if *port == 0 {
                return Err("Remote SSH port must be between 1 and 65535".to_string());
            }
            if let RemoteSshAuth::PrivateKeyFile { path } = auth {
                validate_non_empty("private_key_path", path)?;
            }
        }
    }
    validate_non_empty("codex_home", &env.agent_paths.codex_home)?;
    validate_non_empty("claude_home", &env.agent_paths.claude_home)?;
    validate_non_empty("antigravity_home", &env.agent_paths.antigravity_home)?;
    Ok(())
}

fn normalize_paths(mut paths: RemoteAgentPaths) -> RemoteAgentPaths {
    let defaults = RemoteAgentPaths::default();
    paths.codex_home = normalize_text(&paths.codex_home);
    if paths.codex_home.is_empty() {
        paths.codex_home = defaults.codex_home;
    }
    paths.claude_home = normalize_text(&paths.claude_home);
    if paths.claude_home.is_empty() {
        paths.claude_home = defaults.claude_home;
    }
    paths.antigravity_home = normalize_text(&paths.antigravity_home);
    if paths.antigravity_home.is_empty() {
        paths.antigravity_home = defaults.antigravity_home;
    }
    paths
}

fn normalize_connection(connection: RemoteSshConnection) -> RemoteSshConnection {
    match connection {
        RemoteSshConnection::SshConfigHost {
            host_alias,
            config_file,
        } => RemoteSshConnection::SshConfigHost {
            host_alias: normalize_text(&host_alias),
            config_file: config_file
                .map(|p| normalize_text(&p))
                .filter(|p| !p.is_empty()),
        },
        RemoteSshConnection::Direct {
            host,
            port,
            username,
            auth,
        } => RemoteSshConnection::Direct {
            host: normalize_text(&host),
            port: if port == 0 { 22 } else { port },
            username: normalize_text(&username),
            auth: match auth {
                RemoteSshAuth::Agent => RemoteSshAuth::Agent,
                RemoteSshAuth::PrivateKeyFile { path } => RemoteSshAuth::PrivateKeyFile {
                    path: normalize_text(&path),
                },
            },
        },
    }
}

fn normalize_store(store: &mut RemoteEnvironmentStore) {
    store.version = "1".to_string();
    for env in &mut store.environments {
        for ids in env.bound_accounts.values_mut() {
            let mut seen = BTreeSet::new();
            ids.retain(|id| !id.trim().is_empty() && seen.insert(id.clone()));
        }
    }
}

pub(crate) fn load_at(path: &Path) -> Result<RemoteEnvironmentStore, String> {
    let content = match std::fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(RemoteEnvironmentStore::default());
        }
        Err(error) => return Err(format!("Failed to read remote environments store: {error}")),
    };
    let mut store: RemoteEnvironmentStore =
        atomic_write::parse_json_with_auto_restore(path, &content)
            .map_err(|e| format!("Failed to parse remote environments store: {e}"))?;
    normalize_store(&mut store);
    Ok(store)
}

pub(crate) fn update_at(
    path: &Path,
    mutate: impl FnOnce(&mut RemoteEnvironmentStore) -> Result<(), String>,
) -> Result<Vec<RemoteEnvironment>, String> {
    load_at(path)?;
    let mut result = None;
    atomic_write::update_string_atomic(path, |raw| {
        let mut store: RemoteEnvironmentStore = raw
            .map(serde_json::from_str)
            .transpose()
            .map_err(|e| format!("Failed to parse remote environments store: {e}"))?
            .unwrap_or_default();
        mutate(&mut store)?;
        normalize_store(&mut store);
        let content = serde_json::to_string_pretty(&store).map_err(|e| e.to_string())?;
        result = Some(store.environments);
        Ok(content)
    })?;
    result.ok_or_else(|| "Remote environment store update did not run".to_string())
}

pub(crate) fn list_environments() -> Result<Vec<RemoteEnvironment>, String> {
    Ok(load_at(&store_path()?)?.environments)
}

pub(crate) fn get_environment(env_id: &str) -> Result<RemoteEnvironment, String> {
    let env_id = env_id.trim();
    load_at(&store_path()?)?
        .environments
        .into_iter()
        .find(|env| env.id == env_id)
        .ok_or_else(|| format!("Remote environment not found: {env_id}"))
}

pub(crate) fn upsert_environment_at(
    path: &Path,
    draft: RemoteEnvironmentDraft,
) -> Result<Vec<RemoteEnvironment>, String> {
    let now = now_timestamp();
    update_at(path, |store| {
        let existing_index = draft
            .id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(|id| {
                store
                    .environments
                    .iter()
                    .position(|item| item.id == id)
                    .ok_or_else(|| format!("Remote environment not found: {id}"))
            })
            .transpose()?;

        let existing = existing_index.and_then(|idx| store.environments.get(idx));
        let connection = normalize_connection(draft.connection);
        let agent_paths = normalize_paths(draft.agent_paths);
        let target_changed = existing.is_some_and(|saved| {
            saved.connection != connection || saved.agent_paths != agent_paths
        });

        let env = RemoteEnvironment {
            id: existing
                .map(|item| item.id.clone())
                .unwrap_or_else(|| Uuid::new_v4().to_string()),
            name: normalize_text(&draft.name),
            connection,
            agent_paths,
            agent_states: if target_changed {
                Default::default()
            } else {
                existing
                    .map(|item| item.agent_states.clone())
                    .unwrap_or_default()
            },
            bound_accounts: existing
                .map(|item| item.bound_accounts.clone())
                .unwrap_or_default(),
            created_at: existing.map(|item| item.created_at).unwrap_or(now),
            updated_at: now,
        };
        validate_environment(&env)?;

        if let Some(idx) = existing_index {
            store.environments[idx] = env;
        } else {
            store.environments.push(env);
        }
        Ok(())
    })
}

pub(crate) fn upsert_environment(
    draft: RemoteEnvironmentDraft,
) -> Result<Vec<RemoteEnvironment>, String> {
    upsert_environment_at(&store_path()?, draft)
}

pub(crate) fn delete_environment_at(
    path: &Path,
    env_id: &str,
) -> Result<Vec<RemoteEnvironment>, String> {
    let env_id = env_id.trim();
    update_at(path, |store| {
        store.environments.retain(|env| env.id != env_id);
        Ok(())
    })
}

pub(crate) fn delete_environment(env_id: &str) -> Result<Vec<RemoteEnvironment>, String> {
    delete_environment_at(&store_path()?, env_id)
}

pub(crate) fn set_account_binding_at(
    path: &Path,
    env_id: &str,
    agent: RemoteAgentKind,
    account_id: &str,
    bound: bool,
) -> Result<Vec<RemoteEnvironment>, String> {
    let env_id = env_id.trim();
    let account_id = account_id.trim().to_string();
    if account_id.is_empty() {
        return Err("Account id cannot be empty".to_string());
    }
    update_at(path, |store| {
        let env = store
            .environments
            .iter_mut()
            .find(|item| item.id == env_id)
            .ok_or_else(|| format!("Remote environment not found: {env_id}"))?;
        let entry = env.bound_accounts.entry(agent).or_default();
        entry.retain(|id| id != &account_id);
        if bound {
            entry.push(account_id);
        }
        env.updated_at = now_timestamp();
        Ok(())
    })
}

pub(crate) fn set_account_binding(
    env_id: &str,
    agent: RemoteAgentKind,
    account_id: &str,
    bound: bool,
) -> Result<Vec<RemoteEnvironment>, String> {
    set_account_binding_at(&store_path()?, env_id, agent, account_id, bound)
}

pub(crate) fn persist_agent_state_at(
    path: &Path,
    source: &RemoteEnvironment,
    agent: RemoteAgentKind,
    state: RemoteAgentState,
    observation: bool,
) -> Result<RemoteEnvironment, String> {
    let env_id = &source.id;
    let list = update_at(path, |store| {
        let env = store
            .environments
            .iter_mut()
            .find(|item| &item.id == env_id)
            .ok_or_else(|| format!("Remote environment not found: {env_id}"))?;
        // The server id survives a host or home-directory edit. Results from
        // the former target must not bring its account back to the new one.
        if env.connection != source.connection || env.agent_paths != source.agent_paths {
            return Err("remote_environment_target_changed".to_string());
        }
        // A probe or failed operation must not undo a later successful switch.
        if observation && env.agent_states.get(&agent) != source.agent_states.get(&agent) {
            return Ok(());
        }
        env.agent_states.insert(agent, state);
        env.updated_at = now_timestamp();
        Ok(())
    })?;
    list.into_iter()
        .find(|item| &item.id == env_id)
        .ok_or_else(|| format!("Remote environment not found: {env_id}"))
}

pub(crate) async fn persist_agent_state(
    source: &RemoteEnvironment,
    agent: RemoteAgentKind,
    state: RemoteAgentState,
    observation: bool,
) -> Result<RemoteAgentState, String> {
    let source = source.clone();
    super::run_store_task(move || {
        let mut saved = persist_agent_state_at(&store_path()?, &source, agent, state, observation)?;
        saved
            .agent_states
            .remove(&agent)
            .ok_or_else(|| "remote_environment_target_changed".to_string())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upsert_bind_and_persist_state_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("remote_environments.json");

        let list = upsert_environment_at(
            &path,
            RemoteEnvironmentDraft {
                id: None,
                name: "GPU Box".into(),
                connection: RemoteSshConnection::SshConfigHost {
                    host_alias: "gpu-dev".into(),
                    config_file: None,
                },
                agent_paths: RemoteAgentPaths::default(),
            },
        )
        .unwrap();
        assert_eq!(list.len(), 1);
        let env_id = list[0].id.clone();

        let list =
            set_account_binding_at(&path, &env_id, RemoteAgentKind::Codex, "acc-1", true).unwrap();
        assert_eq!(
            list[0].bound_accounts.get(&RemoteAgentKind::Codex),
            Some(&vec!["acc-1".to_string()])
        );

        let updated = persist_agent_state_at(
            &path,
            &list[0],
            RemoteAgentKind::Codex,
            RemoteAgentState {
                active_account_id: Some("acc-1".into()),
                observed_email: Some("dev@example.com".into()),
                installed: true,
                ..Default::default()
            },
            false,
        )
        .unwrap();
        assert_eq!(
            updated
                .agent_states
                .get(&RemoteAgentKind::Codex)
                .and_then(|s| s.active_account_id.as_deref()),
            Some("acc-1")
        );

        let late = persist_agent_state_at(
            &path,
            &list[0],
            RemoteAgentKind::Codex,
            RemoteAgentState::default(),
            true,
        )
        .unwrap();
        assert_eq!(late.agent_states, updated.agent_states);

        // Editing name preserves state; changing connection clears cached state.
        let list = upsert_environment_at(
            &path,
            RemoteEnvironmentDraft {
                id: Some(env_id.clone()),
                name: "GPU Box Renamed".into(),
                connection: RemoteSshConnection::SshConfigHost {
                    host_alias: "gpu-dev".into(),
                    config_file: None,
                },
                agent_paths: RemoteAgentPaths::default(),
            },
        )
        .unwrap();
        assert!(list[0].agent_states.contains_key(&RemoteAgentKind::Codex));

        let list = upsert_environment_at(
            &path,
            RemoteEnvironmentDraft {
                id: Some(env_id.clone()),
                name: "GPU Box New Host".into(),
                connection: RemoteSshConnection::SshConfigHost {
                    host_alias: "gpu-dev-2".into(),
                    config_file: None,
                },
                agent_paths: RemoteAgentPaths::default(),
            },
        )
        .unwrap();
        assert!(list[0].agent_states.is_empty());
        assert_eq!(
            persist_agent_state_at(
                &path,
                &updated,
                RemoteAgentKind::Codex,
                RemoteAgentState::default(),
                false,
            )
            .unwrap_err(),
            "remote_environment_target_changed"
        );
        assert!(load_at(&path).unwrap().environments[0]
            .agent_states
            .is_empty());

        let list = delete_environment_at(&path, &env_id).unwrap();
        assert!(list.is_empty());
        let edit = RemoteEnvironmentDraft {
            id: Some(env_id),
            name: updated.name,
            connection: updated.connection,
            agent_paths: updated.agent_paths,
        };
        assert!(upsert_environment_at(&path, edit).is_err());
        assert!(load_at(&path).unwrap().environments.is_empty());
    }
}
