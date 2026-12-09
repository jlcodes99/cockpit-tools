//! One-shot SSH reconnect over the default profile's existing loopback channel.
//! No new-document hooks: reconnect happens only after a verified auth write.
use super::*;
use crate::models::codex::CodexAuthFile;
use crate::models::ssh_server::SshServer;
use crate::modules::codex_account::CodexAccountProjectionBundle;
use crate::modules::ssh_server_desktop_state as desktop_state;
use crate::modules::ssh_server_identity as identity;

#[path = "codex_app_ssh_transport.rs"]
mod transport;

const SCRIPT: &str = include_str!("codex_app_ssh_reconnect.js");
const REFRESH_TIMEOUT: Duration = Duration::from_secs(40);

fn current(account: &CodexAccount) -> bool {
    crate::modules::ssh_server::is_current_sync_account(account)
}

async fn resolve_endpoint(
    host: &str,
    explicit: Option<&SshServer>,
) -> Result<identity::Endpoint, String> {
    let mut command = tokio::process::Command::new("ssh");
    command.args(["-G", "-o", "CanonicalizeHostname=no"]);
    if let Some(server) = explicit {
        command.args(["-l", &server.username, "-p", &server.port.to_string()]);
    }
    command.args(["--", host]);
    #[cfg(target_os = "windows")]
    command.creation_flags(0x0800_0000);
    let output =
        crate::modules::ssh_server::command_output(command, Duration::from_secs(3), None).await?;
    if !output.status.success() {
        return Err("ssh_config_unavailable".into());
    }
    identity::endpoint(&String::from_utf8_lossy(&output.stdout))
        .ok_or_else(|| "ssh_config_invalid".into())
}

async fn matching_host(state: &Value, server: &SshServer) -> Result<Option<String>, String> {
    let aliases = identity::aliases(state);
    if aliases.is_empty() {
        return Ok(None);
    }
    let target = resolve_endpoint(&server.host, Some(server)).await?;
    let mut matches = Vec::new();
    for (host, alias) in aliases {
        if resolve_endpoint(&alias, None)
            .await
            .as_ref()
            .is_ok_and(|endpoint| *endpoint == target)
        {
            matches.push(host);
        }
    }
    match matches.len() {
        0 => Ok(None),
        1 => Ok(matches.pop()),
        _ => Err("ssh_connection_ambiguous".into()),
    }
}

enum DesktopAvailability {
    Absent,
    Starting,
    Ready(u16),
}

fn profile_binding_matches(binding: Option<&str>, expected: &str) -> bool {
    if crate::modules::codex_instance::is_api_service_bind_account_id(expected) {
        return binding.map(str::trim) == Some(expected);
    }
    bind_account_id_value(binding).as_deref() == Some(expected)
}

fn ensure_current_target(account: &CodexAccount) -> Result<(), String> {
    if !current(account) {
        return Err("ssh_sync_superseded".into());
    }
    let settings = crate::modules::codex_instance::load_default_settings()?;
    if !profile_binding_matches(
        settings.bind_account_id.as_deref(),
        crate::modules::ssh_server::sync_binding_id(account),
    ) {
        return Err("profile_binding_changed".into());
    }
    Ok(())
}

async fn desktop_availability(
    account: &CodexAccount,
    wait: bool,
) -> Result<DesktopAvailability, String> {
    let settings = crate::modules::codex_instance::load_default_settings()?;
    if settings.launch_mode != crate::models::InstanceLaunchMode::App {
        return Ok(DesktopAvailability::Absent);
    }
    let (pid, port) = tokio::task::spawn_blocking(move || {
        let entries = crate::modules::process::collect_codex_process_entries();
        let pid = crate::modules::process::resolve_codex_pid_from_entries(
            settings.last_pid,
            None,
            &entries,
        );
        (pid, pid.and_then(remote_debugging_port_for_pid))
    })
    .await
    .map_err(|_| "process_snapshot_unavailable")?;
    if pid.is_none() && !wait {
        return Ok(DesktopAvailability::Absent);
    }
    if pid.is_some() {
        ensure_current_target(account)?;
    }
    Ok(port
        .map(DesktopAvailability::Ready)
        .unwrap_or(DesktopAvailability::Starting))
}

struct ReconnectRequest {
    id: String,
    identity: ReconnectIdentity,
}

struct ReconnectIdentity {
    auth_kind: Option<&'static str>,
    email: Option<String>,
    account_id: Option<String>,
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

fn reconnect_request(
    account: &CodexAccount,
    bundle: &CodexAccountProjectionBundle,
    id: String,
) -> Result<ReconnectRequest, String> {
    if account.is_api_key_auth() && account.bound_oauth_account_id.is_some() {
        // The routing account and the uploaded login can belong to different accounts.
        if let Some(identity) = projected_chatgpt_identity(bundle)? {
            return Ok(ReconnectRequest { id, identity });
        }
    }
    let oauth = !account.is_api_key_auth()
        && !account.is_agent_identity_auth()
        && !account.is_web_session_auth();
    if oauth {
        if let Ok(Some(projected)) = projected_chatgpt_identity(bundle) {
            return Ok(ReconnectRequest {
                id,
                identity: ReconnectIdentity {
                    auth_kind: Some("chatgpt"),
                    email: projected.email.or_else(|| Some(account.email.clone())),
                    account_id: projected.account_id.or_else(|| account.account_id.clone()),
                },
            });
        }
    }
    let auth_kind = if account.is_api_key_auth() {
        Some("apiKey")
    } else if oauth {
        Some("chatgpt")
    } else {
        None
    };
    Ok(ReconnectRequest {
        id,
        identity: ReconnectIdentity {
            auth_kind,
            email: oauth.then(|| account.email.clone()),
            account_id: account.account_id.clone(),
        },
    })
}

fn request_script(host: &str, request: &ReconnectRequest) -> String {
    let request = json!({
        "hostId": host,
        "requestId": request.id,
        "email": request.identity.email,
        "authKind": request.identity.auth_kind,
        "accountId": request.identity.account_id,
        "timeoutMs": 30000,
    });
    SCRIPT.replace("__COCKPIT_SSH_RECONNECT__", &request.to_string())
}

enum RefreshAttempt {
    Confirmed,
    NoEnabledConnection,
    Waiting(&'static str),
}

fn pending_preferences(state: &Value, expected_owner: Option<&str>) -> Option<&'static str> {
    match identity::renderer_owner(state) {
        Some(owner) if expected_owner.is_some_and(|expected| owner != expected) => {
            Some("desktop_account")
        }
        // Older clients can clear the legacy switches while restoring account state.
        None if identity::auto_connect(state).is_null()
            && state[identity::CONNECTIONS]
                .as_array()
                .is_some_and(|hosts| !hosts.is_empty()) =>
        {
            Some("native_ssh_preferences")
        }
        _ => None,
    }
}

fn native_refresh_result(value: Value) -> Result<bool, String> {
    if value["ok"] == true {
        return Ok(true);
    }
    let reason = value["reason"]
        .as_str()
        .unwrap_or("bridge_invalid_response");
    if matches!(reason, "bridge_unavailable" | "not_ready") {
        return Ok(false);
    }
    if let Some(error) = value.get("readError") {
        crate::modules::logger::log_warn(&format!(
            "[Codex SSH] 原生账号核验失败: code={}, message={}",
            error["code"], error["message"]
        ));
    }
    Err(reason.to_string())
}

async fn refresh_page(url: &str, script: &str, account: &CodexAccount) -> Result<bool, String> {
    ensure_current_target(account)?;
    let cancelled = async {
        while ensure_current_target(account).is_ok() {
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    };
    match transport::evaluate(url, script, cancelled).await {
        Ok(value) => native_refresh_result(value),
        // Startup overlays can close while the main renderer is being replaced.
        Err(reason) if transport::retryable(&reason) => Ok(false),
        Err(reason) => Err(reason),
    }
}

async fn try_refresh(
    client: &Client,
    port: u16,
    profile: &Path,
    server: &SshServer,
    account: &CodexAccount,
    request: &ReconnectRequest,
    expected_owner: Option<&str>,
) -> Result<RefreshAttempt, String> {
    let pages: Vec<_> = query_targets(client, port)
        .await
        .into_iter()
        .filter(is_codex_app_target)
        .filter_map(|target| target.websocket_url)
        .collect();
    if pages.is_empty() {
        return Ok(RefreshAttempt::Waiting("desktop_page"));
    }
    let profile = profile.to_path_buf();
    let state = match tokio::task::spawn_blocking(move || desktop_state::load(&profile))
        .await
        .map_err(|_| "profile_state_unavailable")?
    {
        Ok(state) => state,
        Err(desktop_state::BUSY) => return Ok(RefreshAttempt::Waiting(desktop_state::BUSY)),
        Err(error) => return Err(error.into()),
    };
    if let Some(stage) = pending_preferences(&state, expected_owner) {
        return Ok(RefreshAttempt::Waiting(stage));
    }
    let Some(host) = matching_host(&state, server).await? else {
        return Ok(RefreshAttempt::NoEnabledConnection);
    };
    let script = request_script(&host, request);
    for url in pages {
        if refresh_page(&url, &script, account).await? {
            return Ok(RefreshAttempt::Confirmed);
        }
    }
    Ok(RefreshAttempt::Waiting("native_ssh_connection"))
}

async fn projected_owner(profile: &Path) -> Option<String> {
    let profile = profile.to_path_buf();
    tokio::task::spawn_blocking(move || codex_account::desktop_renderer_project_owner(&profile))
        .await
        .ok()
        .and_then(Result::ok)
        .flatten()
        .map(|owner| owner.unwrap_or_else(|| identity::SIGNED_OUT_OWNER.to_string()))
}

pub(super) async fn refresh(
    server: &SshServer,
    account: &CodexAccount,
    bundle: &CodexAccountProjectionBundle,
    wait_for_desktop: bool,
) -> Result<bool, String> {
    let mut waiting_on = "desktop_startup";
    let result = timeout(REFRESH_TIMEOUT, async {
        let profile = crate::modules::codex_instance::get_default_codex_home()?;
        let expected_owner = projected_owner(&profile).await;
        let client = Client::builder()
            .no_proxy()
            .build()
            .map_err(|_| "bridge_unavailable")?;
        let request = reconnect_request(account, bundle, uuid::Uuid::new_v4().to_string())?;
        loop {
            if !current(account) {
                return Err("ssh_sync_superseded".into());
            }
            match desktop_availability(account, wait_for_desktop).await? {
                DesktopAvailability::Absent => return Ok(false),
                DesktopAvailability::Starting => waiting_on = "desktop_startup",
                DesktopAvailability::Ready(port) => {
                    waiting_on = "native_ssh_refresh";
                    match try_refresh(
                        &client,
                        port,
                        &profile,
                        server,
                        account,
                        &request,
                        expected_owner.as_deref(),
                    )
                    .await?
                    {
                        RefreshAttempt::Confirmed => return Ok(true),
                        RefreshAttempt::NoEnabledConnection => return Ok(false),
                        RefreshAttempt::Waiting(stage) => waiting_on = stage,
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    })
    .await;
    result.map_err(|_| format!("{waiting_on}_timeout"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::codex::{CodexAuthMode, CodexTokens};
    use crate::modules::codex_account::CodexProjectionFile;
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};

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
    fn reconnect_uses_the_projected_oauth_identity_for_a_bound_api_key() {
        let account = api_key_account();
        let bundle = projection(
            &account,
            oauth_auth_file(json!({"email": "oauth@example.invalid"})),
            "model_provider = 'relay'\n[model_providers.relay]\nrequires_openai_auth = true\n",
        );

        let request = reconnect_request(&account, &bundle, "request".into()).unwrap();
        assert_eq!(request.identity.auth_kind, Some("chatgpt"));
        assert_eq!(
            request.identity.email.as_deref(),
            Some("oauth@example.invalid")
        );
        assert_eq!(
            request.identity.account_id.as_deref(),
            Some("oauth-workspace")
        );
    }

    #[test]
    fn reconnect_accepts_an_oauth_projection_with_no_email_claim() {
        let account = api_key_account();
        let bundle = projection(&account, oauth_auth_file(json!({})), "");

        let request = reconnect_request(&account, &bundle, "request".into()).unwrap();
        assert_eq!(request.identity.auth_kind, Some("chatgpt"));
        assert_eq!(request.identity.email, None);
        assert_eq!(
            request.identity.account_id.as_deref(),
            Some("oauth-workspace")
        );
    }

    #[test]
    fn reconnect_expects_api_key_when_the_projection_falls_back_to_api_key_auth() {
        let account = api_key_account();
        let bundle = projection(
            &account,
            json!({"auth_mode": "apikey", "OPENAI_API_KEY": "fixture-key"}),
            "",
        );

        let request = reconnect_request(&account, &bundle, "request".into()).unwrap();
        assert_eq!(request.identity.auth_kind, Some("apiKey"));
        assert_eq!(request.identity.email, None);
    }

    #[test]
    fn reconnect_allows_the_existing_account_check_for_providers_without_openai_auth() {
        let account = api_key_account();
        let bundle = projection(
            &account,
            oauth_auth_file(json!({"email": "oauth@example.invalid"})),
            "model_provider = 'relay'\n[model_providers.relay]\nrequires_openai_auth = false\n",
        );

        let request = reconnect_request(&account, &bundle, "request".into()).unwrap();
        assert_eq!(request.identity.auth_kind, Some("apiKey"));
        assert_eq!(request.identity.email, None);
    }
}
