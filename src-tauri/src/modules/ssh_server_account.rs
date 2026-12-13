//! Account identity for the uploaded remote profile, not necessarily the routing account.
use super::{codex_account, CodexAccount};
use crate::models::codex::CodexAuthFile;
use crate::modules::codex_account::CodexAccountProjectionBundle;
use serde_json::Value;

pub(super) struct ReconnectIdentity {
    auth_kind: Option<&'static str>,
    email: Option<String>,
    account_id: Option<String>,
}

impl ReconnectIdentity {
    pub(super) fn verify_daemon(&self, value: &Value) -> Result<(), String> {
        let observed = &value["account"];
        let kind = observed["type"].as_str();
        let workspace = observed["accountId"].as_str().or_else(|| {
            value
                .pointer("/workspaceRouting/chatgptAccountId")?
                .as_str()
        });
        let matches = match self.auth_kind {
            Some("apiKey") => {
                kind == Some("apiKey")
                    || (value.get("account") == Some(&Value::Null)
                        && value["requiresOpenaiAuth"] == false)
            }
            Some("chatgpt") => {
                let email = self.email.as_deref().zip(observed["email"].as_str());
                let ids = self.account_id.as_deref().zip(workspace);
                kind == Some("chatgpt")
                    && (email.is_some() || ids.is_some())
                    && (self.email.is_none()
                        || email.is_some_and(|(expected, actual)| {
                            !expected.trim().is_empty()
                                && expected.trim().eq_ignore_ascii_case(actual.trim())
                        }))
                    && (self.account_id.is_none()
                        || ids.is_some_and(|(expected, actual)| {
                            !expected.is_empty() && expected == actual
                        }))
            }
            _ => return Err("account_unavailable".into()),
        };
        if matches {
            Ok(())
        } else {
            Err("account_mismatch".into())
        }
    }
}

fn projected_chatgpt_identity(
    bundle: &CodexAccountProjectionBundle,
) -> Result<Option<ReconnectIdentity>, String> {
    let file_content = |name: &str| {
        bundle
            .files
            .iter()
            .find(|file| file.relative_path == name)
            .map(|file| file.content.as_str())
    };
    let auth = file_content("auth.json").ok_or("projected_auth_unavailable")?;
    let auth: CodexAuthFile = serde_json::from_str(auth).map_err(|_| "projected_auth_invalid")?;
    if auth.auth_mode.as_deref() != Some("chatgpt") {
        return Ok(None);
    }
    // A provider that does not require OpenAI auth omits the account in account/read.
    let config = file_content("config.toml").ok_or("projected_config_unavailable")?;
    let config = crate::modules::codex_config_format::read_codex_config_doc_from_str(config)
        .map_err(|_| "projected_config_invalid")?;
    let provider = config
        .get("model_provider")
        .and_then(toml_edit::Item::as_str)
        .unwrap_or("openai");
    let requires_auth = config
        .get("model_providers")
        .and_then(|providers| providers.get(provider))
        .and_then(|provider| provider.get("requires_openai_auth"))
        .and_then(toml_edit::Item::as_bool)
        .unwrap_or(provider == "openai");
    if !requires_auth {
        return Ok(None);
    }
    let tokens = auth.tokens.ok_or("projected_auth_invalid")?;
    let claims = codex_account::decode_jwt_payload(&tokens.id_token)
        .map_err(|_| "projected_auth_invalid")?;
    let email = claims
        .email
        .or_else(|| claims.profile_data.and_then(|profile| profile.email))
        .filter(|email| !email.trim().is_empty());
    Ok(Some(ReconnectIdentity {
        auth_kind: Some("chatgpt"),
        email,
        account_id: tokens.account_id,
    }))
}

pub(super) fn projected_identity(
    account: &CodexAccount,
    bundle: &CodexAccountProjectionBundle,
) -> Result<ReconnectIdentity, String> {
    if account.is_api_key_auth() {
        // A bound OAuth login can differ from the account that owns routing.
        if account.bound_oauth_account_id.is_some() {
            if let Some(identity) = projected_chatgpt_identity(bundle)? {
                return Ok(identity);
            }
        }
        return Ok(ReconnectIdentity {
            auth_kind: Some("apiKey"),
            email: None,
            account_id: None,
        });
    }
    if account.is_agent_identity_auth() || account.is_web_session_auth() {
        return Err("account_unavailable".into());
    }
    let projected = projected_chatgpt_identity(bundle)?;
    let email = projected
        .as_ref()
        .and_then(|p| p.email.clone())
        .or_else(|| Some(account.email.clone()))
        .filter(|s| !s.trim().is_empty());
    let account_id = projected
        .and_then(|p| p.account_id)
        .or_else(|| account.account_id.clone())
        .filter(|s| !s.trim().is_empty());
    if email.is_none() && account_id.is_none() {
        return Err("account_unavailable".into());
    }
    Ok(ReconnectIdentity {
        auth_kind: Some("chatgpt"),
        email,
        account_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::codex::{CodexAuthMode, CodexTokens};
    use crate::modules::codex_account::CodexProjectionFile;
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    use serde_json::json;

    #[test]
    fn daemon_verification_requires_the_projected_identity_not_just_a_new_pid() {
        let mut expected = ReconnectIdentity {
            auth_kind: Some("chatgpt"),
            email: Some("user@example.invalid".into()),
            account_id: Some("team-a".into()),
        };
        let mut reply = json!({
            "account": {"type": "chatgpt", "email": "User@example.invalid"},
            "workspaceRouting": {"chatgptAccountId": "team-b"}
        });
        assert!(expected.verify_daemon(&reply).is_err());
        reply["workspaceRouting"] = Value::Null;
        assert!(
            expected.verify_daemon(&reply).is_err(),
            "email alone cannot verify the selected workspace"
        );
        reply["workspaceRouting"]["chatgptAccountId"] = json!("team-a");
        assert!(expected.verify_daemon(&reply).is_ok());
        reply["account"]["email"] = json!("stale@example.invalid");
        assert!(expected.verify_daemon(&reply).is_err());
        expected.email = None;
        assert!(expected.verify_daemon(&reply).is_ok());
        reply["workspaceRouting"] = Value::Null;
        assert!(expected.verify_daemon(&reply).is_err());
        expected.auth_kind = Some("apiKey");
        assert!(expected.verify_daemon(&reply).is_err());
        assert!(expected
            .verify_daemon(&json!({"account":{"type":"apiKey"}}))
            .is_ok());
        assert!(expected
            .verify_daemon(&json!({"requiresOpenaiAuth":false}))
            .is_err());
        assert!(expected
            .verify_daemon(&json!({"account":null,"requiresOpenaiAuth":false}))
            .is_ok());
    }

    fn api_key_account() -> CodexAccount {
        let mut account = CodexAccount::new(
            "api-account".into(),
            "relay@example.invalid".into(),
            CodexTokens {
                id_token: String::new(),
                access_token: String::new(),
                refresh_token: None,
            },
        );
        account.auth_mode = CodexAuthMode::Apikey;
        account.bound_oauth_account_id = Some("oauth-account".into());
        account
    }

    fn oauth_auth_file(claims: Value) -> Value {
        let claims = URL_SAFE_NO_PAD.encode(claims.to_string());
        json!({
            "auth_mode": "chatgpt",
            "tokens": {
                "id_token": format!("header.{claims}.signature"),
                "access_token": "synthetic-access-token",
                "refresh_token": "synthetic-refresh-token",
                "account_id": "oauth-workspace",
            }
        })
    }

    fn projection(
        account: &CodexAccount,
        auth: Value,
        config: &str,
    ) -> CodexAccountProjectionBundle {
        CodexAccountProjectionBundle {
            account_id: account.id.clone(),
            account_email: account.email.clone(),
            token_generation: 0,
            bundle_hash: String::new(),
            files: [
                ("auth.json", auth.to_string()),
                ("config.toml", config.into()),
            ]
            .into_iter()
            .map(|(relative_path, content)| CodexProjectionFile {
                relative_path: relative_path.into(),
                content,
                mode: 0o600,
                sha256: String::new(),
            })
            .collect(),
        }
    }

    #[test]
    fn projection_uses_the_projected_oauth_identity_for_a_bound_api_key() {
        let account = api_key_account();
        let bundle = projection(
            &account,
            oauth_auth_file(json!({"email": "oauth@example.invalid"})),
            "model_provider = 'relay'\n[model_providers.relay]\nrequires_openai_auth = true\n",
        );

        let request = projected_identity(&account, &bundle).unwrap();
        assert_eq!(request.auth_kind, Some("chatgpt"));
        assert_eq!(request.email.as_deref(), Some("oauth@example.invalid"));
        assert_eq!(request.account_id.as_deref(), Some("oauth-workspace"));
    }

    #[test]
    fn projection_accepts_an_oauth_projection_with_no_email_claim() {
        let account = api_key_account();
        let bundle = projection(&account, oauth_auth_file(json!({})), "");

        let request = projected_identity(&account, &bundle).unwrap();
        assert_eq!(request.auth_kind, Some("chatgpt"));
        assert_eq!(request.email, None);
        assert_eq!(request.account_id.as_deref(), Some("oauth-workspace"));
    }

    #[test]
    fn projection_expects_api_key_when_the_projection_falls_back_to_api_key_auth() {
        let account = api_key_account();
        let bundle = projection(
            &account,
            json!({"auth_mode": "apikey", "OPENAI_API_KEY": "fixture-key"}),
            "",
        );

        let request = projected_identity(&account, &bundle).unwrap();
        assert_eq!(request.auth_kind, Some("apiKey"));
        assert_eq!(request.email, None);
    }

    #[test]
    fn projection_allows_the_existing_account_check_for_providers_without_openai_auth() {
        let account = api_key_account();
        let bundle = projection(
            &account,
            oauth_auth_file(json!({"email": "oauth@example.invalid"})),
            "model_provider = 'relay'\n[model_providers.relay]\nrequires_openai_auth = false\n",
        );

        let request = projected_identity(&account, &bundle).unwrap();
        assert_eq!(request.auth_kind, Some("apiKey"));
        assert_eq!(request.email, None);
    }
}
