use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, Instant},
};

use serde_json::{json, Value};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader, Lines},
    process::Command,
    sync::{watch, Semaphore},
};

use super::{await_with_cancel, WakeupResponse};
use crate::modules::{
    account, antigravity_proxy, oauth, t3code_account, t3code_instance,
    t3code_provider_bindings::{
        antigravity_identity::{observed_identity, FORCE_PROFILE_TOKEN},
        launch_paths::managed_antigravity_runtime,
        write_antigravity_acp_profile,
    },
};

const CLI_UNAVAILABLE: &str = "WAKEUP_ACP_CLI_UNAVAILABLE";
const AUTH_REQUIRED: &str = "WAKEUP_ACP_AUTH_REQUIRED";
const TIMEOUT: &str = "WAKEUP_ACP_TIMEOUT";
const INVALID_REPLY: &str = "WAKEUP_ACP_NO_REPLY";
const INTERACTIVE: &str = "WAKEUP_ACP_INTERACTIVE";
const PROCESS_FAILED: &str = "WAKEUP_ACP_PROCESS_FAILED";
const MAX_REPLY_BYTES: usize = 128 * 1024;
static RUN_SLOTS: Semaphore = Semaphore::const_new(3);

fn command(binary: &Path) -> Command {
    let mut command = Command::new(binary);
    command
        .arg("acp")
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "1");
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    command
}

async fn supports_acp(binary: &Path) -> bool {
    let probe = command(binary)
        .arg("--help")
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .output();
    let Ok(Ok(output)) = tokio::time::timeout(Duration::from_secs(3), probe).await else {
        return false;
    };
    // agy can print help to stderr when its output is piped.
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    output.status.success()
        && [
            "--gemini-dir",
            "--app-data-dir",
            "--include-default-customizations",
            "--sandbox",
        ]
        .iter()
        .all(|flag| stdout.contains(flag) || stderr.contains(flag))
}

pub(super) async fn resolve_binary() -> Result<PathBuf, String> {
    let (installed, managed) = tokio::task::spawn_blocking(|| {
        let installed = crate::commands::account::cli_launch::find_cli();
        let managed = t3code_account::default_state_dir()
            .ok()
            .as_deref()
            .and_then(managed_antigravity_runtime)
            .or_else(|| {
                t3code_instance::load_instance_store()
                    .ok()?
                    .instances
                    .into_iter()
                    .find_map(|profile| {
                        let state = t3code_account::state_dir_for_instance_root(Path::new(
                            &profile.user_data_dir,
                        ));
                        managed_antigravity_runtime(&state)
                    })
            });
        (installed, managed)
    })
    .await
    .map_err(|error| error.to_string())?;

    let managed = managed.filter(|path| Some(path) != installed.as_ref());
    for binary in installed.into_iter().chain(managed) {
        if supports_acp(&binary).await {
            return Ok(binary);
        }
    }
    Err(CLI_UNAVAILABLE.into())
}

pub(super) async fn wake(
    account_id: &str,
    model: &str,
    prompt: &str,
    cancel: Option<&watch::Receiver<bool>>,
) -> Result<WakeupResponse, String> {
    let _slot = await_with_cancel(cancel, RUN_SLOTS.acquire())
        .await?
        .map_err(|_| PROCESS_FAILED.to_string())?;
    let start = Instant::now();
    let binary = await_with_cancel(cancel, resolve_binary()).await??;
    let account_id = account_id.to_owned();
    let proxy = await_with_cancel(
        cancel,
        tokio::time::timeout(
            Duration::from_secs(15),
            antigravity_proxy::launch_url(&account_id),
        ),
    )
    .await?
    .map_err(|_| TIMEOUT.to_string())??;
    let (temp, email) = await_with_cancel(
        cancel,
        tokio::task::spawn_blocking(move || {
            let account = account::load_account(&account_id)?;
            if account.pending_oauth || account.token.refresh_token.trim().is_empty() {
                return Err(AUTH_REQUIRED.into());
            }
            let temp = tempfile::Builder::new()
                .prefix("cockpit-wakeup-acp-")
                .tempdir()
                .map_err(|error| error.to_string())?;
            std::fs::create_dir(temp.path().join("workspace"))
                .map_err(|error| error.to_string())?;
            let (client_id, client_secret, _) =
                oauth::oauth_client_config(account.token.oauth_client_key.as_deref())?;
            write_antigravity_acp_profile(
                &temp.path().join("profile"),
                &account,
                client_id,
                client_secret,
            )?;
            Ok::<_, String>((temp, account.email))
        }),
    )
    .await?
    .map_err(|error| error.to_string())??;
    let profile = temp.path().join("profile");
    let cwd = temp.path().join("workspace");
    let tmp = profile.join("antigravity-acp/tmp");
    let mut command = command(&binary);
    command
        .arg("--gemini-dir")
        .arg(&profile)
        .args([
            "--app-data-dir",
            "antigravity-acp",
            "--include-default-customizations=false",
            "--sandbox",
        ])
        .current_dir(&cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .env("GEMINI_HOME", &profile)
        .env("SSH_CONNECTION", "127.0.0.1 0 127.0.0.1 0")
        .env(FORCE_PROFILE_TOKEN, "1")
        .env("AGY_ACP_FORCE_FILE_STORAGE", "1")
        .env("TMPDIR", &tmp);
    for key in [
        "GEMINI_API_KEY",
        "GOOGLE_API_KEY",
        "GOOGLE_APPLICATION_CREDENTIALS",
        "GOOGLE_CLOUD_PROJECT",
        "GOOGLE_CLOUD_LOCATION",
        "GOOGLE_CLOUD_QUOTA_PROJECT",
        "GOOGLE_GENAI_USE_VERTEXAI",
        "GCLOUD_PROJECT",
        "CLOUDSDK_CORE_PROJECT",
        "AGY_ACP_CCPA_PROJECT",
        "AGY_ACP_ENABLE_OAUTH",
        "BROWSER",
        "NODE_OPTIONS",
    ] {
        command.env_remove(key);
    }
    #[cfg(windows)]
    command.env("TEMP", &tmp).env("TMP", &tmp);
    if let Some(pairs) =
        crate::commands::account::cli_launch::antigravity_cli_proxy_pairs(proxy.as_deref())
    {
        command.envs(pairs);
    }

    let mut child = command.spawn().map_err(|_| PROCESS_FAILED.to_string())?;
    let pid = child.id().ok_or(PROCESS_FAILED)?;
    let mut input = child.stdin.take().ok_or(PROCESS_FAILED)?;
    let mut output = BufReader::new(child.stdout.take().ok_or(PROCESS_FAILED)?).lines();
    let conversation = async {
        request(&mut input, &mut output, 1, "initialize", json!({
            "protocolVersion": 1,
            "clientCapabilities": { "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false },
            "clientInfo": { "name": "cockpit-tools", "title": "Cockpit Tools", "version": env!("CARGO_PKG_VERSION") }
        }), None).await?;
        request(
            &mut input,
            &mut output,
            2,
            "authenticate",
            json!({
                "methodId": "oauth-personal"
            }),
            None,
        )
        .await?;
        let session = request(
            &mut input,
            &mut output,
            3,
            "session/new",
            json!({
                "cwd": &cwd, "mcpServers": []
            }),
            None,
        )
        .await?;
        let verified_profile = profile.clone();
        let identity = tokio::task::spawn_blocking(move || {
            observed_identity(&verified_profile, None, Some(pid))
        })
        .await
        .map_err(|_| AUTH_REQUIRED.to_string())?;
        if !identity.is_some_and(|identity| {
            !identity.uses_keyring && identity.email.eq_ignore_ascii_case(email.trim())
        }) {
            return Err(AUTH_REQUIRED.into());
        }

        let session_id = session
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or(PROCESS_FAILED)?;
        let (method, params) = model_selection(&session, session_id, model)?;
        request(&mut input, &mut output, 4, method, params, None).await?;
        let mut reply = String::new();
        let result = request(
            &mut input,
            &mut output,
            5,
            "session/prompt",
            json!({
                "sessionId": session_id,
                "prompt": [{ "type": "text", "text": prompt }]
            }),
            Some((session_id, &mut reply)),
        )
        .await?;
        if !matches!(
            result.get("stopReason").and_then(Value::as_str),
            Some("end_turn" | "max_tokens")
        ) || reply.trim().is_empty()
        {
            return Err(INVALID_REPLY.into());
        }
        Ok(WakeupResponse {
            reply,
            prompt_tokens: None,
            completion_tokens: None,
            total_tokens: None,
            trace_id: None,
            response_id: None,
            duration_ms: start.elapsed().as_millis() as u64,
        })
    };
    let result = await_with_cancel(
        cancel,
        tokio::time::timeout(Duration::from_secs(90), conversation),
    )
    .await;
    drop(input);
    let _ = child.kill().await;
    let _ = child.wait().await;
    let _ = tokio::task::spawn_blocking(move || temp.close()).await;
    result?.map_err(|_| TIMEOUT.to_string())?
}

fn model_selection(
    session: &Value,
    session_id: &str,
    model: &str,
) -> Result<(&'static str, Value), String> {
    if let Some(config) = session
        .get("configOptions")
        .and_then(Value::as_array)
        .and_then(|options| {
            options
                .iter()
                .find(|option| option["id"] == "model" && option["type"] == "select")
        })
    {
        let family = model
            .rsplit_once('-')
            .filter(|(_, level)| {
                matches!(
                    *level,
                    "none" | "minimal" | "low" | "medium" | "high" | "max"
                )
            })
            .map(|(family, _)| family);
        let matches = |option: &Value| {
            option["value"]
                .as_str()
                .is_some_and(|value| value == model || Some(value) == family)
        };
        if config["options"].as_array().is_some_and(|options| {
            options.iter().any(|option| {
                matches(option)
                    || option["options"]
                        .as_array()
                        .is_some_and(|group| group.iter().any(matches))
            })
        }) {
            return Ok((
                "session/set_config_option",
                json!({
                    "sessionId": session_id, "configId": "model", "value": model
                }),
            ));
        }
    } else if session
        .pointer("/models/availableModels")
        .and_then(Value::as_array)
        .is_some_and(|models| models.iter().any(|candidate| candidate["modelId"] == model))
    {
        return Ok((
            "session/set_model",
            json!({ "sessionId": session_id, "modelId": model }),
        ));
    }
    Err(format!("WAKEUP_ACP_MODEL_UNAVAILABLE:{model}"))
}

async fn request(
    input: &mut (impl AsyncWrite + Unpin),
    output: &mut Lines<impl AsyncBufRead + Unpin>,
    id: u64,
    method: &str,
    params: Value,
    mut reply: Option<(&str, &mut String)>,
) -> Result<Value, String> {
    let payload = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
    input
        .write_all(format!("{payload}\n").as_bytes())
        .await
        .map_err(|_| PROCESS_FAILED)?;
    while let Some(line) = output.next_line().await.map_err(|_| PROCESS_FAILED)? {
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(callback) = message.get("method").and_then(Value::as_str) {
            if message.get("id").is_some() {
                return Err(INTERACTIVE.into());
            }
            if callback == "session/update" {
                let update = &message["params"]["update"];
                match update["sessionUpdate"].as_str() {
                    Some("tool_call" | "tool_call_update") => return Err(INTERACTIVE.into()),
                    Some("agent_message_chunk") => {
                        if let Some((session, reply)) = reply.as_mut() {
                            if message["params"]["sessionId"] == *session {
                                if let Some(text) =
                                    update.pointer("/content/text").and_then(Value::as_str)
                                {
                                    if reply.len() + text.len() > MAX_REPLY_BYTES {
                                        return Err(INVALID_REPLY.into());
                                    }
                                    reply.push_str(text);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            continue;
        }
        if message["id"].as_u64() != Some(id) {
            continue;
        }
        if let Some(result) = message.get("result") {
            return Ok(result.clone());
        }
        let error = match method {
            "authenticate" | "session/new"
                if message.pointer("/error/code").and_then(Value::as_i64) == Some(-32000) =>
            {
                AUTH_REQUIRED
            }
            _ => PROCESS_FAILED,
        };
        return Err(error.into());
    }
    Err(PROCESS_FAILED.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[tokio::test]
    async fn detects_cli_that_prints_help_to_stderr() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("agy");
        std::fs::write(
            &binary,
            "#!/bin/sh\n[ \"$1\" = acp ] && [ \"$2\" = --help ] || exit 1\n\
             echo '--gemini-dir --app-data-dir --include-default-customizations --sandbox' >&2\n",
        )
        .unwrap();
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(supports_acp(&binary).await);
    }

    async fn prompt_result(messages: &str) -> (Result<Value, String>, String) {
        let (request_reader, mut input) = tokio::io::duplex(512);
        let _request_reader = request_reader;
        let mut output = BufReader::new(messages.as_bytes()).lines();
        let mut reply = String::new();
        let result = request(
            &mut input,
            &mut output,
            5,
            "session/prompt",
            json!({"sessionId": "current"}),
            Some(("current", &mut reply)),
        )
        .await;
        (result, reply)
    }

    #[tokio::test]
    async fn collects_only_the_selected_sessions_reply() {
        let (result, reply) = prompt_result(concat!(
            "{\"method\":\"session/update\",\"params\":{\"sessionId\":\"other\",\"update\":{\"sessionUpdate\":\"agent_message_chunk\",\"content\":{\"text\":\"other reply\"}}}}\n",
            "{\"method\":\"session/update\",\"params\":{\"sessionId\":\"current\",\"update\":{\"sessionUpdate\":\"agent_message_chunk\",\"content\":{\"text\":\"hello\"}}}}\n",
            "{\"id\":5,\"result\":{\"stopReason\":\"end_turn\"}}\n",
        )).await;
        assert_eq!(reply, "hello");
        assert_eq!(result.unwrap()["stopReason"], "end_turn");
    }

    #[tokio::test]
    async fn refuses_interactive_requests() {
        let (result, reply) =
            prompt_result("{\"id\":42,\"method\":\"session/request_permission\",\"params\":{}}\n")
                .await;
        assert_eq!(result.unwrap_err(), INTERACTIVE);
        assert!(reply.is_empty());
    }

    #[test]
    fn selects_requested_model_and_never_uses_the_unrelated_default() {
        let session = json!({
            "configOptions": [{
                "id": "model", "type": "select", "currentValue": "gemini-4-neon",
                "options": [{ "options": [{ "value": "gemini-4-neon" }, { "value": "claude-sonnet-5-5" }] }]
            }]
        });
        let (method, params) =
            model_selection(&session, "session", "claude-sonnet-5-5-high").unwrap();
        assert_eq!(method, "session/set_config_option");
        assert_eq!(params["value"], "claude-sonnet-5-5-high");
        assert!(model_selection(&session, "session", "claude-opus-5").is_err());
    }
}
