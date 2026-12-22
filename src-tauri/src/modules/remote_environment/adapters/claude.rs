use super::join_remote_path;
use crate::models::claude::{ClaudeAccount, ClaudeAuthMode};
use crate::models::remote_environment::{RemoteAgentState, RemoteEnvironment};
use crate::modules::claude_account;
use crate::modules::remote_environment::transport::{self, RemoteFileUpload};
use serde_json::{json, Value};

const CLAUDE_MANAGED_ENV_KEYS: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "ANTHROPIC_MODEL",
    "ANTHROPIC_DEFAULT_HAIKU_MODEL",
    "ANTHROPIC_DEFAULT_SONNET_MODEL",
    "ANTHROPIC_DEFAULT_OPUS_MODEL",
    "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC",
    "CLAUDE_CODE_ATTRIBUTION_HEADER",
];

fn remote_global_config_path(claude_home: &str) -> String {
    let normalized = claude_home.trim().trim_end_matches('/');
    if normalized == "~/.claude" || normalized.is_empty() {
        "~/.claude.json".to_string()
    } else {
        join_remote_path(normalized, ".claude.json")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ObservedClaudeIdentity {
    pub email: Option<String>,
    pub account_uuid: Option<String>,
    pub organization_uuid: Option<String>,
    pub api_key: Option<String>,
    pub api_base_url: Option<String>,
    pub label: Option<String>,
    pub key: Option<String>,
}

pub(crate) fn parse_claude_remote_identity(
    credentials_raw: Option<&str>,
    global_config_raw: Option<&str>,
    settings_raw: Option<&str>,
) -> ObservedClaudeIdentity {
    let settings_val: Option<Value> = settings_raw.and_then(|s| serde_json::from_str(s).ok());
    if let Some(env_obj) = settings_val
        .as_ref()
        .and_then(|v| v.get("env"))
        .and_then(Value::as_object)
    {
        let api_key = env_obj
            .get("ANTHROPIC_API_KEY")
            .or_else(|| env_obj.get("ANTHROPIC_AUTH_TOKEN"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        if let Some(api_key) = api_key {
            let api_base_url = env_obj
                .get("ANTHROPIC_BASE_URL")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let fp = transport::sha256_hex(api_key.as_bytes());
            let short_fp = &fp[..12.min(fp.len())];
            return ObservedClaudeIdentity {
                email: None,
                account_uuid: None,
                organization_uuid: None,
                api_key: Some(api_key),
                api_base_url: api_base_url.clone(),
                label: Some(
                    api_base_url
                        .as_deref()
                        .map(|url| format!("API Key · {url}"))
                        .unwrap_or_else(|| format!("API Key ({short_fp})")),
                ),
                key: Some(format!("claude-apikey:{fp}")),
            };
        }
    }

    let config_val: Option<Value> = global_config_raw.and_then(|s| serde_json::from_str(s).ok());
    let creds_val: Option<Value> = credentials_raw.and_then(|s| serde_json::from_str(s).ok());
    let has_oauth_creds = creds_val
        .as_ref()
        .and_then(|v| v.get("claudeAiOauth"))
        .and_then(|v| v.get("accessToken"))
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty());

    if let Some(oauth_account) = config_val
        .as_ref()
        .and_then(|v| v.get("oauthAccount"))
        .and_then(Value::as_object)
    {
        let email = oauth_account
            .get("emailAddress")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let account_uuid = oauth_account
            .get("accountUuid")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let organization_uuid = oauth_account
            .get("organizationUuid")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let label = email.clone().or_else(|| account_uuid.clone());
        let key = if has_oauth_creds || email.is_some() || account_uuid.is_some() {
            Some(format!(
                "claude-oauth:{}:{}",
                email.as_deref().unwrap_or("").to_ascii_lowercase(),
                organization_uuid.as_deref().unwrap_or("")
            ))
        } else {
            None
        };
        return ObservedClaudeIdentity {
            email,
            account_uuid,
            organization_uuid,
            api_key: None,
            api_base_url: None,
            label,
            key,
        };
    }

    ObservedClaudeIdentity {
        email: None,
        account_uuid: None,
        organization_uuid: None,
        api_key: None,
        api_base_url: None,
        label: None,
        key: None,
    }
}

pub(crate) fn match_claude_account<'a>(
    accounts: &'a [ClaudeAccount],
    observed: &ObservedClaudeIdentity,
) -> Option<&'a ClaudeAccount> {
    if let Some(api_key) = observed.api_key.as_deref() {
        return accounts.iter().find(|account| {
            account.auth_mode == ClaudeAuthMode::ApiKey
                && account
                    .api_key
                    .as_deref()
                    .map(str::trim)
                    .is_some_and(|k| k == api_key)
                && match (&observed.api_base_url, &account.api_base_url) {
                    (Some(obs), Some(acc)) => obs.trim_end_matches('/') == acc.trim_end_matches('/'),
                    (None, None) => true,
                    _ => true,
                }
        });
    }

    if let Some(account_uuid) = observed.account_uuid.as_deref() {
        if let Some(found) = accounts.iter().find(|account| {
            matches!(
                account.auth_mode,
                ClaudeAuthMode::OAuth | ClaudeAuthMode::SetupToken
            ) && account
                .account_uuid
                .as_deref()
                .map(str::trim)
                .is_some_and(|u| u == account_uuid)
                && match (&observed.organization_uuid, &account.organization_uuid) {
                    (Some(obs), Some(acc)) => obs == acc,
                    _ => true,
                }
        }) {
            return Some(found);
        }
    }

    if let Some(email) = observed.email.as_deref() {
        return accounts.iter().find(|account| {
            matches!(
                account.auth_mode,
                ClaudeAuthMode::OAuth | ClaudeAuthMode::SetupToken
            ) && account.email.trim().eq_ignore_ascii_case(email)
        });
    }

    None
}

pub(crate) async fn probe(env: &RemoteEnvironment) -> Result<RemoteAgentState, String> {
    let creds_path = join_remote_path(&env.agent_paths.claude_home, ".credentials.json");
    let global_cfg_path = remote_global_config_path(&env.agent_paths.claude_home);
    let settings_path = join_remote_path(&env.agent_paths.claude_home, "settings.json");

    let files = transport::read_remote_files(
        env,
        &[
            ("creds", creds_path.as_str()),
            ("config", global_cfg_path.as_str()),
            ("settings", settings_path.as_str()),
        ],
    )
    .await?;

    let creds_raw = files.get("creds").and_then(|v| v.as_deref());
    let config_raw = files.get("config").and_then(|v| v.as_deref());
    let settings_raw = files.get("settings").and_then(|v| v.as_deref());
    let installed = creds_raw.is_some() || config_raw.is_some() || settings_raw.is_some();

    let observed = parse_claude_remote_identity(creds_raw, config_raw, settings_raw);
    let accounts = claude_account::list_accounts();
    let matched = match_claude_account(&accounts, &observed);

    Ok(RemoteAgentState {
        active_account_id: matched.map(|a| a.id.clone()),
        observed_email: observed
            .email
            .or_else(|| matched.map(|a| a.email.clone())),
        observed_label: matched
            .map(|a| a.email.clone())
            .or(observed.label),
        observed_account_key: observed.key.clone(),
        unmanaged_detected: observed.key.is_some() && matched.is_none(),
        installed,
        ..Default::default()
    })
}

fn build_updated_settings(existing_settings_raw: Option<&str>, env_entries: Option<&std::collections::BTreeMap<String, String>>) -> Result<String, String> {
    let mut settings: Value = existing_settings_raw
        .and_then(|raw| serde_json::from_str(raw).ok())
        .filter(|v: &Value| v.is_object())
        .unwrap_or_else(|| json!({}));

    let object = settings
        .as_object_mut()
        .ok_or_else(|| "Remote Claude settings.json must be an object".to_string())?;

    if let Some(env_map) = env_entries {
        let env_value = object.entry("env".to_string()).or_insert_with(|| json!({}));
        let env_obj = env_value
            .as_object_mut()
            .ok_or_else(|| "Remote Claude settings.json env must be an object".to_string())?;
        for key in CLAUDE_MANAGED_ENV_KEYS {
            env_obj.remove(*key);
        }
        for (key, value) in env_map {
            env_obj.insert(key.clone(), Value::String(value.clone()));
        }
    } else if let Some(env_obj) = object.get_mut("env").and_then(Value::as_object_mut) {
        for key in CLAUDE_MANAGED_ENV_KEYS {
            env_obj.remove(*key);
        }
        if env_obj.is_empty() {
            object.remove("env");
        }
    }

    serde_json::to_string_pretty(&settings)
        .map_err(|e| format!("Failed to serialize remote Claude settings.json: {e}"))
}

pub(crate) async fn switch_account(
    env: &RemoteEnvironment,
    account_id: &str,
) -> Result<(String, RemoteAgentState, String), String> {
    let account = claude_account::load_account(account_id)
        .ok_or_else(|| format!("Claude account not found: {account_id}"))?;

    if matches!(
        account.auth_mode,
        ClaudeAuthMode::DesktopOAuth | ClaudeAuthMode::DesktopGateway
    ) {
        return Err(
            "Claude Desktop 专属账号仅适用于本机桌面端，远端 SSH 请使用 Claude Code OAuth 或 API Key 账号。"
                .to_string(),
        );
    }

    let creds_path = join_remote_path(&env.agent_paths.claude_home, ".credentials.json");
    let global_cfg_path = remote_global_config_path(&env.agent_paths.claude_home);
    let settings_path = join_remote_path(&env.agent_paths.claude_home, "settings.json");

    let existing = transport::read_remote_files(
        env,
        &[
            ("creds", creds_path.as_str()),
            ("config", global_cfg_path.as_str()),
            ("settings", settings_path.as_str()),
        ],
    )
    .await?;

    let mut uploads = Vec::new();

    match account.auth_mode {
        ClaudeAuthMode::OAuth | ClaudeAuthMode::SetupToken => {
            let credentials_snapshot = account
                .claude_credentials_raw
                .as_ref()
                .ok_or_else(|| "Claude OAuth 账号缺少 credentials 快照".to_string())?;
            let oauth_credentials = credentials_snapshot
                .get("claudeAiOauth")
                .cloned()
                .ok_or_else(|| "Claude OAuth 账号 credentials 缺少 claudeAiOauth".to_string())?;
            let config_snapshot = account
                .claude_config_raw
                .as_ref()
                .ok_or_else(|| "Claude OAuth 账号缺少 config 快照".to_string())?;
            let oauth_account = config_snapshot
                .get("oauthAccount")
                .cloned()
                .ok_or_else(|| "Claude OAuth 账号 config 缺少 oauthAccount".to_string())?;

            let mut creds: Value = existing
                .get("creds")
                .and_then(|v| v.as_deref())
                .and_then(|s| serde_json::from_str(s).ok())
                .filter(|v: &Value| v.is_object())
                .unwrap_or_else(|| json!({}));
            if let Some(obj) = creds.as_object_mut() {
                obj.insert("claudeAiOauth".to_string(), oauth_credentials);
            }
            let creds_content = serde_json::to_string_pretty(&creds)
                .map_err(|e| format!("Failed to serialize remote .credentials.json: {e}"))?;

            let mut global_cfg: Value = existing
                .get("config")
                .and_then(|v| v.as_deref())
                .and_then(|s| serde_json::from_str(s).ok())
                .filter(|v: &Value| v.is_object())
                .unwrap_or_else(|| json!({}));
            if let Some(obj) = global_cfg.as_object_mut() {
                obj.insert("oauthAccount".to_string(), oauth_account);
                obj.insert("hasCompletedOnboarding".to_string(), Value::Bool(true));
            }
            let global_cfg_content = serde_json::to_string_pretty(&global_cfg)
                .map_err(|e| format!("Failed to serialize remote .claude.json: {e}"))?;

            uploads.push(RemoteFileUpload {
                path: creds_path,
                content: creds_content,
                mode: 0o600,
            });
            uploads.push(RemoteFileUpload {
                path: global_cfg_path,
                content: global_cfg_content,
                mode: 0o600,
            });

            if let Some(existing_settings) = existing.get("settings").and_then(|v| v.as_deref()) {
                let cleaned = build_updated_settings(Some(existing_settings), None)?;
                uploads.push(RemoteFileUpload {
                    path: settings_path,
                    content: cleaned,
                    mode: 0o600,
                });
            }
        }
        ClaudeAuthMode::ApiKey => {
            let env_map = claude_account::build_api_key_cli_env_map(&account)?;
            let existing_settings = existing.get("settings").and_then(|v| v.as_deref());
            let updated_settings = build_updated_settings(existing_settings, Some(&env_map))?;
            uploads.push(RemoteFileUpload {
                path: settings_path,
                content: updated_settings,
                mode: 0o600,
            });
        }
        ClaudeAuthMode::DesktopOAuth | ClaudeAuthMode::DesktopGateway => unreachable!(),
    }

    transport::write_remote_files_atomic(env, &uploads).await?;

    let label = account.email.clone();
    let state = RemoteAgentState {
        active_account_id: Some(account.id.clone()),
        observed_email: Some(account.email.clone()),
        observed_label: Some(label.clone()),
        observed_account_key: account.account_uuid.clone(),
        unmanaged_detected: false,
        installed: true,
        ..Default::default()
    };

    Ok((
        label.clone(),
        state,
        format!("Switched remote Claude Code on {} to {}", env.name, label),
    ))
}

pub(crate) async fn import_remote_account(
    env: &RemoteEnvironment,
) -> Result<(String, String, RemoteAgentState), String> {
    let creds_path = join_remote_path(&env.agent_paths.claude_home, ".credentials.json");
    let global_cfg_path = remote_global_config_path(&env.agent_paths.claude_home);
    let settings_path = join_remote_path(&env.agent_paths.claude_home, "settings.json");

    let files = transport::read_remote_files(
        env,
        &[
            ("creds", creds_path.as_str()),
            ("config", global_cfg_path.as_str()),
            ("settings", settings_path.as_str()),
        ],
    )
    .await?;

    let creds_raw = files.get("creds").and_then(|v| v.as_deref());
    let config_raw = files.get("config").and_then(|v| v.as_deref());
    let settings_raw = files.get("settings").and_then(|v| v.as_deref());

    let observed = parse_claude_remote_identity(creds_raw, config_raw, settings_raw);

    if let Some(api_key) = observed.api_key {
        let imported = claude_account::import_api_key(
            &api_key,
            None,
            claude_account::ClaudeApiKeyProviderConfig {
                api_base_url: observed.api_base_url,
                ..Default::default()
            },
        )?;
        let state = RemoteAgentState {
            active_account_id: Some(imported.id.clone()),
            observed_email: Some(imported.email.clone()),
            observed_label: Some(imported.email.clone()),
            unmanaged_detected: false,
            installed: true,
            ..Default::default()
        };
        return Ok((imported.id, imported.email, state));
    }

    let creds_val: Value = creds_raw
        .ok_or_else(|| "Remote Claude .credentials.json not found".to_string())
        .and_then(|s| serde_json::from_str(s).map_err(|e| format!("Invalid .credentials.json: {e}")))?;
    let config_val: Value = config_raw
        .ok_or_else(|| "Remote Claude .claude.json not found".to_string())
        .and_then(|s| serde_json::from_str(s).map_err(|e| format!("Invalid .claude.json: {e}")))?;

    let imported = claude_account::upsert_account_from_snapshots(creds_val, config_val)?;
    let state = RemoteAgentState {
        active_account_id: Some(imported.id.clone()),
        observed_email: Some(imported.email.clone()),
        observed_label: Some(imported.email.clone()),
        observed_account_key: imported.account_uuid.clone(),
        unmanaged_detected: false,
        installed: true,
        ..Default::default()
    };
    Ok((imported.id, imported.email, state))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_claude_oauth_and_apikey_remote_identities() {
        let creds = json!({
            "claudeAiOauth": { "accessToken": "at", "refreshToken": "rt" }
        })
        .to_string();
        let cfg = json!({
            "oauthAccount": {
                "emailAddress": "bob@example.com",
                "accountUuid": "acc-uuid-1",
                "organizationUuid": "org-uuid-1"
            }
        })
        .to_string();

        let obs = parse_claude_remote_identity(Some(&creds), Some(&cfg), None);
        assert_eq!(obs.email.as_deref(), Some("bob@example.com"));
        assert_eq!(obs.account_uuid.as_deref(), Some("acc-uuid-1"));
        assert!(obs.key.is_some());

        let settings = json!({
            "env": {
                "ANTHROPIC_API_KEY": "sk-ant-test",
                "ANTHROPIC_BASE_URL": "https://relay.example.com"
            }
        })
        .to_string();
        let obs_api = parse_claude_remote_identity(None, None, Some(&settings));
        assert_eq!(obs_api.api_key.as_deref(), Some("sk-ant-test"));
        assert_eq!(obs_api.api_base_url.as_deref(), Some("https://relay.example.com"));
    }

    #[test]
    fn cleans_managed_env_keys_when_switching_to_oauth() {
        let existing = json!({
            "theme": "dark",
            "env": {
                "ANTHROPIC_API_KEY": "sk-old",
                "CUSTOM_KEEP": "yes"
            }
        })
        .to_string();
        let updated = build_updated_settings(Some(&existing), None).unwrap();
        let parsed: Value = serde_json::from_str(&updated).unwrap();
        assert_eq!(parsed["theme"], "dark");
        assert_eq!(parsed["env"]["CUSTOM_KEEP"], "yes");
        assert!(parsed["env"].get("ANTHROPIC_API_KEY").is_none());
    }
}
