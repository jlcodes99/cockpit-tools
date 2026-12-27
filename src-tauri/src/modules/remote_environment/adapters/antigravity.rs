use super::join_remote_path;
use crate::models::remote_environment::{RemoteAgentState, RemoteEnvironment};
use crate::models::Account;
use crate::modules::remote_environment::transport;
use crate::modules::{account, antigravity_credential, codex_ssh, import};
use serde::Deserialize;
use serde_json::Value;

const REMOTE_SWITCH_SCRIPT: &str = include_str!("antigravity_remote.py");
const WIRE_PREFIX: &str = "cockpit-remote-antigravity ";
const TOKEN_FILE_NAME: &str = "jetski-standalone-oauth-token";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ObservedAntigravityIdentity {
    pub grant: Option<crate::modules::antigravity_unified_oauth::LoginMode>,
    pub email: Option<String>,
    pub refresh_token: Option<String>,
    pub label: Option<String>,
    pub key: Option<String>,
}

pub(crate) fn parse_antigravity_token_identity(raw: &str) -> Result<ObservedAntigravityIdentity, String> {
    let parsed: Value = serde_json::from_str(raw)
        .map_err(|e| format!("Failed to parse remote Antigravity token file: {e}"))?;

    let refresh_token = parsed
        .pointer("/token/refresh_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let email = parsed
        .get("id_token_email")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let key = refresh_token
        .as_deref()
        .map(|rt| format!("agy-rt:{}", transport::sha256_hex(rt.as_bytes())))
        .or_else(|| email.as_deref().map(|e| format!("agy-email:{}", e.to_ascii_lowercase())));

    let label = email.clone().or_else(|| {
        refresh_token.as_deref().map(|rt| {
            let fp = transport::sha256_hex(rt.as_bytes());
            format!("Antigravity ({})", &fp[..10.min(fp.len())])
        })
    });

    Ok(ObservedAntigravityIdentity {
        grant: import::import_grant(&parsed),
        email,
        refresh_token,
        label,
        key,
    })
}

pub(crate) fn match_antigravity_account<'a>(
    accounts: &'a [Account],
    observed: &ObservedAntigravityIdentity,
) -> Option<&'a Account> {
    if let Some(rt) = observed.refresh_token.as_deref() {
        if let Some(found) = accounts
            .iter()
            .find(|acc| acc.token.refresh_token.trim() == rt)
        {
            return Some(found);
        }
    }
    if let Some(email) = observed.email.as_deref() {
        return accounts
            .iter()
            .find(|acc| acc.email.trim().eq_ignore_ascii_case(email));
    }
    None
}

pub(crate) async fn probe(env: &RemoteEnvironment) -> Result<RemoteAgentState, String> {
    let token_path = join_remote_path(&env.agent_paths.antigravity_home, TOKEN_FILE_NAME);
    let files = transport::read_remote_files(env, &[("token", token_path.as_str())]).await?;
    let Some(raw) = files.get("token").and_then(|v| v.as_deref()) else {
        return Ok(RemoteAgentState {
            active_account_id: None,
            observed_email: None,
            observed_label: None,
            observed_account_key: None,
            unmanaged_detected: false,
            installed: false,
            ..Default::default()
        });
    };

    let observed = parse_antigravity_token_identity(raw)?;
    let accounts = account::list_accounts().unwrap_or_default();
    let matched = match_antigravity_account(&accounts, &observed);

    Ok(RemoteAgentState {
        active_account_id: matched.map(|a| a.id.clone()),
        observed_email: observed
            .email
            .or_else(|| matched.map(|a| a.email.clone())),
        observed_label: matched
            .map(|a| a.email.clone())
            .or(observed.label),
        observed_account_key: observed.key.clone(),
        unmanaged_detected: observed.refresh_token.is_some() && matched.is_none(),
        installed: true,
        ..Default::default()
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteSwitchReply {
    state: String,
    #[serde(default)]
    daemon_stopped: bool,
    #[serde(default)]
    detail: Option<String>,
}

pub(crate) async fn switch_account(
    env: &RemoteEnvironment,
    account_id: &str,
) -> Result<(String, RemoteAgentState, String), String> {
    let target_account = account::load_account(account_id)?;
    if target_account.token.lacks_aicode_scope() {
        return Err(
            "该 Antigravity 账号缺少 AI Code 授权范围，无法同步至远端 SSH，请重新授权后再切换。"
                .to_string(),
        );
    }

    let payload = antigravity_credential::build_antigravity_credential_payload(&target_account)?;
    let remote_script = transport::normalize_remote_script_newlines(REMOTE_SWITCH_SCRIPT);
    let cmd = format!(
        "python3 -I -c {} {}",
        codex_ssh::shell_single_quote(&remote_script),
        codex_ssh::shell_single_quote(&env.agent_paths.antigravity_home),
    );
    let output = transport::run_ssh(
        env,
        transport::REMOTE_CMD_TIMEOUT_SECS,
        &[&cmd],
        Some(payload),
    )
    .await?;

    let reply_line = output
        .lines()
        .find_map(|line| line.strip_prefix(WIRE_PREFIX))
        .ok_or_else(|| "Antigravity SSH 远端脚本未返回有效状态".to_string())?;
    let reply: RemoteSwitchReply = serde_json::from_str(reply_line)
        .map_err(|e| format!("Antigravity SSH 远端响应解析失败: {e}"))?;

    match reply.state.as_str() {
        "written" => {
            let state = RemoteAgentState {
                active_account_id: Some(target_account.id.clone()),
                observed_email: Some(target_account.email.clone()),
                observed_label: Some(target_account.email.clone()),
                observed_account_key: Some(format!(
                    "agy-rt:{}",
                    transport::sha256_hex(target_account.token.refresh_token.as_bytes())
                )),
                unmanaged_detected: false,
                installed: true,
                ..Default::default()
            };
            let suffix = if reply.daemon_stopped {
                " (remote daemon stopped for clean reload)"
            } else {
                ""
            };
            Ok((
                target_account.email.clone(),
                state,
                format!(
                    "Switched remote Antigravity on {} to {}{}",
                    env.name, target_account.email, suffix
                ),
            ))
        }
        "busy" => Err(
            "远端 Antigravity 存在活跃会话或终端任务，已跳过切换以防中断，请等待空闲后重试。"
                .to_string(),
        ),
        "permissionDenied" => Err("远端 Antigravity 凭据文件权限或归属异常，拒绝覆盖。".to_string()),
        other => Err(format!(
            "远端 Antigravity 切换失败 ({other}){}",
            reply
                .detail
                .as_deref()
                .map(|d| format!(": {}", transport::sanitize_error(d)))
                .unwrap_or_default()
        )),
    }
}

pub(crate) async fn import_remote_account(
    env: &RemoteEnvironment,
) -> Result<(String, String, RemoteAgentState), String> {
    let token_path = join_remote_path(&env.agent_paths.antigravity_home, TOKEN_FILE_NAME);
    let files = transport::read_remote_files(env, &[("token", token_path.as_str())]).await?;
    let raw = files
        .get("token")
        .and_then(|v| v.as_deref())
        .ok_or_else(|| "Remote Antigravity jetski-standalone-oauth-token not found".to_string())?;
    let observed = parse_antigravity_token_identity(raw)?;
    let refresh_token = observed
        .refresh_token
        .ok_or_else(|| "Remote Antigravity token file is missing refresh_token".to_string())?;

    let (token, email) =
        import::import_synced_token(refresh_token, None, observed.grant).await?;
    let imported = tokio::task::spawn_blocking(move || account::upsert_account(email, None, token))
        .await
        .map_err(|e| e.to_string())??;

    let state = RemoteAgentState {
        active_account_id: Some(imported.id.clone()),
        observed_email: Some(imported.email.clone()),
        observed_label: Some(imported.email.clone()),
        observed_account_key: Some(format!(
            "agy-rt:{}",
            transport::sha256_hex(imported.token.refresh_token.as_bytes())
        )),
        unmanaged_detected: false,
        installed: true,
        ..Default::default()
    };
    Ok((imported.id, imported.email, state))
}

#[test]
fn remote_import_uses_the_credential_marker_not_the_filename() {
    use crate::modules::antigravity_unified_oauth::LoginMode;
    for (marker, expected) in [
        (serde_json::Value::Null, None),
        (serde_json::json!("antigravity_enterprise"), Some(LoginMode::Legacy)),
        (serde_json::json!("antigravity_unified"), Some(LoginMode::Unified)),
    ] {
        let data = serde_json::json!({"token":{"refresh_token":"sample","oauth_client_key":marker}});
        let observed = parse_antigravity_token_identity(&data.to_string()).unwrap();
        assert_eq!(observed.grant, expected);
        assert_eq!(observed.refresh_token.as_deref(), Some("sample"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::TokenData;
    use serde_json::json;

    #[test]
    fn parses_and_matches_antigravity_remote_token() {
        let raw = json!({
            "auth_method": "consumer",
            "id_token_email": "carol@example.com",
            "token": {
                "access_token": "ya29.abc",
                "refresh_token": "1//refresh-xyz",
                "expiry": "2030-01-01T00:00:00Z"
            }
        })
        .to_string();
        let observed = parse_antigravity_token_identity(&raw).unwrap();
        assert_eq!(observed.email.as_deref(), Some("carol@example.com"));
        assert_eq!(observed.refresh_token.as_deref(), Some("1//refresh-xyz"));

        let acc = Account::new(
            "agy-1".into(),
            "carol@example.com".into(),
            TokenData::new(
                "ya29.abc".into(),
                "1//refresh-xyz".into(),
                3600,
                Some("carol@example.com".into()),
                None,
                None,
            ),
        );
        let accounts = [acc];
        let matched = match_antigravity_account(&accounts, &observed).unwrap();
        assert_eq!(matched.id, "agy-1");
    }
}
