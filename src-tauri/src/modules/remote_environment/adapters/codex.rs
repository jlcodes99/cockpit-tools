use super::join_remote_path;
use crate::models::codex::{CodexAccount, CodexAuthFile};
use crate::models::remote_environment::{RemoteAgentState, RemoteEnvironment};
use crate::modules::codex_account;
use crate::modules::remote_environment::transport::{self, RemoteFileUpload};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ObservedCodexIdentity {
    pub email: Option<String>,
    pub account_id: Option<String>,
    pub api_key: Option<String>,
    pub label: Option<String>,
    pub key: Option<String>,
}

pub(crate) fn parse_codex_auth_identity(auth_raw: &str) -> Result<ObservedCodexIdentity, String> {
    let auth: CodexAuthFile = serde_json::from_str(auth_raw)
        .map_err(|e| format!("Failed to parse remote Codex auth.json: {e}"))?;

    if let Some(tokens) = &auth.tokens {
        let claims = codex_account::decode_jwt_payload(&tokens.id_token).ok();
        let email = claims
            .as_ref()
            .and_then(|c| {
                c.email
                    .clone()
                    .or_else(|| c.profile_data.as_ref().and_then(|p| p.email.clone()))
            })
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let workspace_id = tokens
            .account_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let label = email.clone().or_else(|| workspace_id.clone());
        let key = match (&email, &workspace_id) {
            (Some(e), Some(w)) => Some(format!("chatgpt:{}:{}", e.to_ascii_lowercase(), w)),
            (Some(e), None) => Some(format!("chatgpt:{}", e.to_ascii_lowercase())),
            (None, Some(w)) => Some(format!("chatgpt-workspace:{w}")),
            (None, None) => None,
        };
        return Ok(ObservedCodexIdentity {
            email,
            account_id: workspace_id,
            api_key: None,
            label,
            key,
        });
    }

    if let Some(api_key) = auth
        .openai_api_key
        .as_ref()
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let fingerprint = transport::sha256_hex(api_key.as_bytes());
        let short_fp = &fingerprint[..12.min(fingerprint.len())];
        return Ok(ObservedCodexIdentity {
            email: None,
            account_id: None,
            api_key: Some(api_key.to_string()),
            label: Some(format!("API Key ({short_fp})")),
            key: Some(format!("apikey:{fingerprint}")),
        });
    }

    Ok(ObservedCodexIdentity {
        email: None,
        account_id: None,
        api_key: None,
        label: None,
        key: None,
    })
}

pub(crate) fn match_codex_account<'a>(
    accounts: &'a [CodexAccount],
    observed: &ObservedCodexIdentity,
) -> Option<&'a CodexAccount> {
    if let Some(api_key) = observed.api_key.as_deref() {
        return accounts.iter().find(|account| {
            account
                .openai_api_key
                .as_deref()
                .map(str::trim)
                .is_some_and(|key| key == api_key)
        });
    }

    if let (Some(email), Some(workspace_id)) = (
        observed.email.as_deref(),
        observed.account_id.as_deref(),
    ) {
        if let Some(found) = accounts.iter().find(|account| {
            account.email.trim().eq_ignore_ascii_case(email)
                && account
                    .account_id
                    .as_deref()
                    .map(str::trim)
                    .is_some_and(|id| id == workspace_id)
        }) {
            return Some(found);
        }
    }

    if let Some(workspace_id) = observed.account_id.as_deref() {
        if let Some(found) = accounts.iter().find(|account| {
            account
                .account_id
                .as_deref()
                .map(str::trim)
                .is_some_and(|id| id == workspace_id)
        }) {
            return Some(found);
        }
    }

    if let Some(email) = observed.email.as_deref() {
        return accounts
            .iter()
            .find(|account| account.email.trim().eq_ignore_ascii_case(email));
    }

    None
}

pub(crate) async fn probe(env: &RemoteEnvironment) -> Result<RemoteAgentState, String> {
    let auth_path = join_remote_path(&env.agent_paths.codex_home, "auth.json");
    let config_path = join_remote_path(&env.agent_paths.codex_home, "config.toml");
    let files = transport::read_remote_files(
        env,
        &[("auth", auth_path.as_str()), ("config", config_path.as_str())],
    )
    .await?;

    let auth_raw = files.get("auth").and_then(|v| v.as_deref());
    let has_config = files.get("config").and_then(|v| v.as_ref()).is_some();

    let Some(auth_raw) = auth_raw else {
        return Ok(RemoteAgentState {
            active_account_id: None,
            observed_email: None,
            observed_label: None,
            observed_account_key: None,
            unmanaged_detected: false,
            installed: has_config,
            ..Default::default()
        });
    };

    let observed = parse_codex_auth_identity(auth_raw)?;
    let accounts = codex_account::list_accounts();
    let matched = match_codex_account(&accounts, &observed);
    let has_identity = observed.key.is_some();

    Ok(RemoteAgentState {
        active_account_id: matched.map(|a| a.id.clone()),
        observed_email: observed
            .email
            .or_else(|| matched.map(|a| a.email.clone())),
        observed_label: matched
            .map(|a| a.email.clone())
            .or(observed.label),
        observed_account_key: observed.key,
        unmanaged_detected: has_identity && matched.is_none(),
        installed: true,
        ..Default::default()
    })
}

pub(crate) async fn switch_account(
    env: &RemoteEnvironment,
    account_id: &str,
) -> Result<(String, RemoteAgentState, String), String> {
    let account = codex_account::load_account(account_id)
        .ok_or_else(|| format!("Codex account not found: {account_id}"))?;

    let config_path = join_remote_path(&env.agent_paths.codex_home, "config.toml");
    let existing = transport::read_remote_files(env, &[("config", config_path.as_str())]).await?;
    let existing_config = existing.get("config").and_then(|v| v.as_deref());

    let bundle = codex_account::build_projection_bundle_for_remote(
        &account,
        existing_config,
        None,
        false,
    )
    .map_err(|e| format!("codex_bundle_failed: {}", transport::sanitize_error(e)))?;

    let uploads: Vec<RemoteFileUpload> = bundle
        .files
        .iter()
        .map(|file| RemoteFileUpload {
            path: join_remote_path(&env.agent_paths.codex_home, &file.relative_path),
            content: file.content.clone(),
            mode: file.mode,
        })
        .collect();

    transport::write_remote_files_atomic(env, &uploads).await?;

    let state = RemoteAgentState {
        active_account_id: Some(account.id.clone()),
        observed_email: Some(account.email.clone()),
        observed_label: Some(account.email.clone()),
        observed_account_key: account.account_id.clone(),
        unmanaged_detected: false,
        installed: true,
        ..Default::default()
    };

    Ok((
        account.email.clone(),
        state,
        format!("Switched remote Codex on {} to {}", env.name, account.email),
    ))
}

pub(crate) async fn import_remote_account(
    env: &RemoteEnvironment,
) -> Result<(String, String, RemoteAgentState), String> {
    let auth_path = join_remote_path(&env.agent_paths.codex_home, "auth.json");
    let config_path = join_remote_path(&env.agent_paths.codex_home, "config.toml");
    let files = transport::read_remote_files(
        env,
        &[("auth", auth_path.as_str()), ("config", config_path.as_str())],
    )
    .await?;

    let auth_raw = files
        .get("auth")
        .and_then(|v| v.as_deref())
        .ok_or_else(|| "Remote Codex auth.json not found".to_string())?;
    let config_raw = files.get("config").and_then(|v| v.as_deref());

    // Stage into an isolated temp directory and reuse existing codex_account::import_from_local_at.
    let temp_dir = tempfile::tempdir().map_err(|e| format!("Failed to create temp dir: {e}"))?;
    std::fs::write(temp_dir.path().join("auth.json"), auth_raw)
        .map_err(|e| format!("Failed to stage remote auth.json: {e}"))?;
    if let Some(config_raw) = config_raw {
        std::fs::write(temp_dir.path().join("config.toml"), config_raw)
            .map_err(|e| format!("Failed to stage remote config.toml: {e}"))?;
    }

    let imported = codex_account::import_from_local_at(temp_dir.path())?;
    let state = RemoteAgentState {
        active_account_id: Some(imported.id.clone()),
        observed_email: Some(imported.email.clone()),
        observed_label: Some(imported.email.clone()),
        observed_account_key: imported.account_id.clone(),
        unmanaged_detected: false,
        installed: true,
        ..Default::default()
    };
    Ok((imported.id, imported.email, state))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::codex::CodexTokens;
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    use serde_json::json;

    #[test]
    fn parses_and_matches_codex_chatgpt_and_apikey_auth() {
        let claims = URL_SAFE_NO_PAD.encode(json!({"email": "alice@example.com"}).to_string());
        let auth_json = json!({
            "auth_mode": "chatgpt",
            "tokens": {
                "id_token": format!("h.{claims}.s"),
                "access_token": "tok",
                "refresh_token": "rt",
                "account_id": "ws-1"
            }
        })
        .to_string();

        let observed = parse_codex_auth_identity(&auth_json).unwrap();
        assert_eq!(observed.email.as_deref(), Some("alice@example.com"));
        assert_eq!(observed.account_id.as_deref(), Some("ws-1"));

        let mut account = CodexAccount::new(
            "codex-1".into(),
            "alice@example.com".into(),
            CodexTokens {
                id_token: String::new(),
                access_token: String::new(),
                refresh_token: None,
            },
        );
        account.account_id = Some("ws-1".into());

        let accounts = [account];
        let matched = match_codex_account(&accounts, &observed).unwrap();
        assert_eq!(matched.id, "codex-1");
    }
}
