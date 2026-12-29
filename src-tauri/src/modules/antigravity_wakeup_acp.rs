use std::{
    path::{Path, PathBuf},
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
    account, antigravity_background, antigravity_proxy, t3code_account, t3code_instance,
    t3code_provider_bindings::{
        antigravity_identity::{observed_identity, FORCE_PROFILE_TOKEN},
        launch_paths::managed_antigravity_runtime,
    },
};

const CLI_UNAVAILABLE: &str = "WAKEUP_ACP_CLI_UNAVAILABLE";
const CLI_PROBE_TIMEOUT: &str = "WAKEUP_ACP_PROBE_TIMEOUT";
const AUTH_REQUIRED: &str = "WAKEUP_ACP_AUTH_REQUIRED";
const TIMEOUT: &str = "WAKEUP_ACP_TIMEOUT";
const INVALID_REPLY: &str = "WAKEUP_ACP_NO_REPLY";
const INTERACTIVE: &str = "WAKEUP_ACP_INTERACTIVE";
const PROCESS_FAILED: &str = "WAKEUP_ACP_PROCESS_FAILED";
const PROBE_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_REPLY_BYTES: usize = 128 * 1024;
static RUN_SLOTS: Semaphore = Semaphore::const_new(3);

fn configure_acp_command(command: &mut Command) {
    command
        .arg("acp")
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true");
}

enum AcpSupport {
    Supported,
    Unavailable,
    TimedOut,
}

async fn probe_acp_support(binary: &Path) -> AcpSupport {
    let Ok(mut command) = antigravity_background::command(binary) else {
        return AcpSupport::Unavailable;
    };
    configure_acp_command(&mut command);
    command.arg("--help");
    let probe = async {
        antigravity_background::spawn(command, antigravity_background::Input::Null)
            .await?
            .wait_with_output()
            .await
    };
    let output = match tokio::time::timeout(PROBE_TIMEOUT, probe).await {
        Ok(Ok(output)) => output,
        Ok(Err(_)) => return AcpSupport::Unavailable,
        Err(_) => return AcpSupport::TimedOut,
    };
    // agy can print help to stderr when its output is piped.
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let supported = output.status.success()
        && [
            "--gemini-dir",
            "--app-data-dir",
            "--include-default-customizations",
            "--sandbox",
        ]
        .iter()
        .all(|flag| stdout.contains(flag) || stderr.contains(flag));
    if supported {
        AcpSupport::Supported
    } else {
        AcpSupport::Unavailable
    }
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
    resolve_candidates(installed.into_iter().chain(managed)).await
}

async fn resolve_candidates(
    candidates: impl IntoIterator<Item = PathBuf>,
) -> Result<PathBuf, String> {
    let mut failure = CLI_UNAVAILABLE;
    for binary in candidates {
        match probe_acp_support(&binary).await {
            AcpSupport::Supported => return Ok(binary),
            AcpSupport::Unavailable => {}
            AcpSupport::TimedOut => {
                crate::modules::logger::log_warn(&format!(
                    "[Wakeup ACP] CLI capability probe (agy acp --help) timed out after {} ms",
                    PROBE_TIMEOUT.as_millis(),
                ));
                failure = CLI_PROBE_TIMEOUT;
            }
        }
    }
    Err(failure.into())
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
    let attempt = || async {
        let mut failed_stage = None;
        let result = wake_once(
            account_id,
            model,
            prompt,
            cancel,
            &binary,
            start,
            &mut failed_stage,
        )
        .await;
        (result, failed_stage)
    };
    with_auth_recovery(cancel, attempt, || {
        account::refresh_account_quota_in_background(account_id.to_owned())
    })
    .await
}

fn needs_login_refresh(error: &str) -> bool {
    let Some(raw) = error.strip_prefix("AG_WAKEUP_ERROR_JSON:") else {
        return false;
    };
    let Ok(detail) = serde_json::from_str::<Value>(raw) else {
        return false;
    };
    let message = detail["message"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    detail["kind"] == "generic"
        && detail["errorCode"].as_i64() == Some(-32603)
        && detail["validationUrl"].is_null()
        && detail["appealUrl"].is_null()
        && message.contains("no browser is available here")
        && message.contains("agy acp --login")
        && ![
            "verification",
            "validation_required",
            "verify your account",
            "appeal",
            "terms of service",
            "blocked",
            "disabled",
            "suspended",
            "banned",
        ]
        .iter()
        .any(|marker| message.contains(marker))
}

async fn with_auth_recovery<T, A, R>(
    cancel: Option<&watch::Receiver<bool>>,
    mut attempt: impl FnMut() -> A,
    refresh: impl FnOnce() -> R,
) -> Result<T, String>
where
    A: std::future::Future<Output = (Result<T, String>, Option<&'static str>)>,
    R: std::future::Future<Output = Result<(), String>>,
{
    let (result, stage) = attempt().await;
    let (Err(error), Some(stage @ ("authenticate" | "session/new"))) = (&result, stage) else {
        return result;
    };
    if !needs_login_refresh(error) {
        return result;
    }
    let refreshed = await_with_cancel(
        cancel,
        tokio::time::timeout(Duration::from_secs(45), refresh()),
    )
    .await?;
    if !matches!(refreshed, Ok(Ok(()))) {
        crate::modules::logger::log_warn(&format!(
            "[AG Wakeup] stage={stage} login refresh failed, timeout={}",
            refreshed.is_err()
        ));
        return result;
    }
    // The first worker and profile have been removed. Reload the account and
    // recheck its identity in a new profile. A submitted prompt is never retried.
    let (retry, _) = attempt().await;
    crate::modules::logger::log_info(&format!(
        "[AG Wakeup] stage={stage} login refreshed, retry_success={}",
        retry.is_ok()
    ));
    retry
}

async fn wake_once(
    account_id: &str,
    model: &str,
    prompt: &str,
    cancel: Option<&watch::Receiver<bool>>,
    binary: &Path,
    start: Instant,
    failed_stage: &mut Option<&'static str>,
) -> Result<WakeupResponse, String> {
    let account_id = account_id.to_owned();
    let proxy = await_with_cancel(
        cancel,
        tokio::time::timeout(
            Duration::from_secs(15),
            antigravity_proxy::launch_proxy(&account_id),
        ),
    )
    .await?
    .map_err(|_| TIMEOUT.to_string())??;
    let (temp, email, mode) = await_with_cancel(
        cancel,
        tokio::task::spawn_blocking(move || {
            let account = account::load_account(&account_id)?;
            if account.require_saved_login().is_err() {
                return Err(AUTH_REQUIRED.into());
            }
            let temp = tempfile::Builder::new()
                .prefix("cockpit-wakeup-acp-")
                .tempdir()
                .map_err(|error| error.to_string())?;
            std::fs::create_dir(temp.path().join("workspace"))
                .map_err(|error| error.to_string())?;
            std::fs::create_dir_all(temp.path().join("profile/antigravity-acp/tmp"))
                .map_err(|error| error.to_string())?;
            let dir = temp.path().join("profile/antigravity-acp");
            crate::modules::antigravity_credential::write_cli_profile_token(&dir, &account)
                .map_err(|error| error.to_string())?;
            std::fs::write(
                dir.join("settings.json"),
                r#"{"auth":{"type":"oauth-personal"}}"#,
            )
            .map_err(|error| error.to_string())?;
            Ok::<_, String>((temp, account.email, crate::modules::antigravity_unified_oauth::LoginMode::for_token(&account.token)))
        }),
    )
    .await?
    .map_err(|error| error.to_string())??;
    let profile = temp.path().join("profile");
    let cwd = temp.path().join("workspace");
    let tmp = profile.join("antigravity-acp/tmp");
    let mut command = antigravity_background::command_with_pid(binary)
        .map_err(|_| PROCESS_FAILED.to_string())?;
    configure_acp_command(&mut command);
    mode.configure(&mut command);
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
    if let Some(pairs) = crate::commands::account::cli_launch::antigravity_cli_proxy_pairs(&proxy) {
        command.envs(pairs);
    }

    let mut child = antigravity_background::spawn(command, antigravity_background::Input::Piped)
        .await
        .map_err(|_| PROCESS_FAILED.to_string())?;
    let mut input = child.stdin.take().ok_or(PROCESS_FAILED)?;
    let mut output = BufReader::new(child.stdout.take().ok_or(PROCESS_FAILED)?).lines();
    let conversation = async {
        let pid = antigravity_background::child_pid(&mut child)
            .await
            .map_err(|_| PROCESS_FAILED.to_string())?;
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
        .await
        .inspect_err(|_| *failed_stage = Some("authenticate"))?;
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
        .await
        .inspect_err(|_| *failed_stage = Some("session/new"))?;
        let verified_profile = profile.clone();
        let identity = tokio::task::spawn_blocking(move || {
            observed_identity(&verified_profile, None, Some(pid))
        })
        .await
        .map_err(|_| PROCESS_FAILED.to_string())?;
        if !identity.is_some_and(|identity| {
            !identity.uses_keyring && identity.email.eq_ignore_ascii_case(email.trim())
        }) {
            return Err(PROCESS_FAILED.into());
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
    let stopped = child.wait().await.is_ok();
    drop(output);
    let removed = tokio::task::spawn_blocking(move || temp.close()).await;
    if !stopped || !matches!(removed, Ok(Ok(()))) {
        *failed_stage = None;
        crate::modules::logger::log_warn("[AG Wakeup] ACP worker or profile cleanup failed");
    }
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
                    "none" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max"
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
            // agy may stream the denial as normal text, even with stopReason=end_turn.
            if let Some((_, text)) = reply.as_ref() {
                if account_disabled_reply(text) {
                    return Err(acp_error_message(text, None, INVALID_REPLY));
                }
            }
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
        return Err(acp_failure(&message, error));
    }
    Err(PROCESS_FAILED.into())
}

fn account_disabled_reply(text: &str) -> bool {
    // agy can decorate a denial. Keep the match anchored to exclude quoted examples.
    let lower = text
        .trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '⚠' | '\u{fe0f}'))
        .to_ascii_lowercase();
    lower.starts_with(
        "this service has been disabled in this account for violation of terms of service",
    ) || lower.starts_with("your account is blocked due to a terms of service violation")
}

fn acp_failure(frame: &Value, fallback: &str) -> String {
    let Some(raw) = frame.pointer("/error/message").and_then(Value::as_str) else {
        return fallback.into();
    };
    acp_error_message(raw, frame.pointer("/error/code"), fallback)
}

fn acp_error_message(raw: &str, code: Option<&Value>, fallback: &str) -> String {
    let detail = crate::modules::antigravity_cli_error::CliError::parse(raw, &[]);
    let kind = if detail.appeal_url.is_some() || account_disabled_reply(raw) {
        "tos_violation"
    } else if detail.validation_url.is_some() {
        "verification_required"
    } else if detail.message.is_empty() {
        return fallback.into();
    } else if fallback == AUTH_REQUIRED {
        "auth_required"
    } else {
        "generic"
    };
    let payload = json!({
        "kind": kind, "message": detail.message, "errorCode": code,
        "validationUrl": detail.validation_url, "appealUrl": detail.appeal_url,
    });
    format!("AG_WAKEUP_ERROR_JSON:{payload}")
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    fn fake_agy_cli(directory: &Path, name: &str, script: &str) -> PathBuf {
        let path = directory.join(name);
        fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    }

    #[tokio::test]
    async fn hanging_acp_probe_reports_timeout_instead_of_missing_cli() {
        let directory = tempfile::tempdir().unwrap();
        let hanging = fake_agy_cli(directory.path(), "agy-hanging", "exec /bin/sleep 30");
        assert_eq!(
            resolve_candidates([hanging]).await.unwrap_err(),
            "WAKEUP_ACP_PROBE_TIMEOUT"
        );
    }

    #[tokio::test]
    async fn hanging_acp_probe_still_allows_a_supported_fallback() {
        let directory = tempfile::tempdir().unwrap();
        let hanging = fake_agy_cli(directory.path(), "agy-hanging", "exec /bin/sleep 30");
        let supported = fake_agy_cli(
            directory.path(),
            "agy-managed",
            "echo '--gemini-dir --app-data-dir --include-default-customizations --sandbox' >&2",
        );
        assert_eq!(
            resolve_candidates([hanging, supported.clone()])
                .await
                .unwrap(),
            supported
        );
    }

    #[tokio::test]
    async fn missing_or_unsupported_acp_keeps_the_cli_unavailable_error() {
        let directory = tempfile::tempdir().unwrap();
        let unsupported =
            fake_agy_cli(directory.path(), "agy-unsupported", "echo 'no ACP options'");
        assert_eq!(resolve_candidates([]).await.unwrap_err(), CLI_UNAVAILABLE);
        assert_eq!(
            resolve_candidates([directory.path().join("agy-missing")])
                .await
                .unwrap_err(),
            CLI_UNAVAILABLE
        );
        assert_eq!(
            resolve_candidates([unsupported]).await.unwrap_err(),
            CLI_UNAVAILABLE
        );
    }
}

#[cfg(test)]
mod protocol_tests {
    use super::*;

    const NO_BROWSER: &str =
        "No browser is available here in a remote (SSH) session. Run agy acp --login";

    #[tokio::test]
    async fn login_recovery_reloads_after_successful_refresh() {
        let refreshed = std::cell::Cell::new(false);
        let result = with_auth_recovery(
            None,
            || async {
                if refreshed.get() {
                    (Ok("reply"), None)
                } else {
                    (
                        Err(acp_error_message(
                            NO_BROWSER,
                            Some(&json!(-32603)),
                            PROCESS_FAILED,
                        )),
                        Some("authenticate"),
                    )
                }
            },
            || async {
                assert!(!refreshed.replace(true));
                Ok(())
            },
        )
        .await;
        assert_eq!(result.unwrap(), "reply");
    }

    #[tokio::test]
    async fn only_retry_login_before_prompt_and_only_once() {
        let error = acp_error_message(NO_BROWSER, Some(&json!(-32603)), PROCESS_FAILED);
        for stage in [
            "authenticate",
            "session/new",
            "initialize",
            "session/prompt",
        ] {
            let mut attempts = 0;
            let mut refreshes = 0;
            let result = with_auth_recovery(
                None,
                || {
                    attempts += 1;
                    std::future::ready((Err::<(), _>(error.clone()), Some(stage)))
                },
                || {
                    refreshes += 1;
                    std::future::ready(Ok(()))
                },
            )
            .await;
            let recoverable = matches!(stage, "authenticate" | "session/new");
            assert_eq!(attempts, if recoverable { 2 } else { 1 });
            assert_eq!(refreshes, if recoverable { 1 } else { 0 });
            assert_eq!(result.unwrap_err(), error);
        }
        for text in [
            "internal error",
            "No browser is available here",
            "Account verification required",
            "Submit Appeal: https://support.google.com/appeal",
            "Account is blocked",
        ] {
            let raw = if text.starts_with("internal") || text.starts_with("No browser") {
                text.to_owned()
            } else {
                format!("{NO_BROWSER}\n{text}")
            };
            assert!(!needs_login_refresh(&acp_error_message(
                &raw,
                Some(&json!(-32603)),
                PROCESS_FAILED
            )));
        }
        assert!(!needs_login_refresh(&acp_error_message(
            NO_BROWSER,
            Some(&json!(-32000)),
            PROCESS_FAILED
        )));
    }

    #[tokio::test]
    async fn failed_login_refresh_keeps_original_error_and_cancellation_stops_retry() {
        let error = acp_error_message(NO_BROWSER, Some(&json!(-32603)), PROCESS_FAILED);
        let mut attempts = 0;
        let mut attempt = || {
            attempts += 1;
            std::future::ready((Err::<(), _>(error.clone()), Some("session/new")))
        };
        let failed = with_auth_recovery(None, &mut attempt, || async {
            Err("refresh failed".into())
        })
        .await;
        assert_eq!(failed.unwrap_err(), error);
        let (tx, rx) = watch::channel(false);
        let cancelled = with_auth_recovery(Some(&rx), &mut attempt, || async {
            tx.send(true).unwrap();
            std::future::pending().await
        })
        .await;
        assert_eq!(
            cancelled.unwrap_err(),
            super::super::wakeup_cancelled_error()
        );
        assert_eq!(attempts, 2);
    }

    #[test]
    fn acp_errors_only_expose_the_official_message_and_labeled_action() {
        let frame = json!({"error": {"code": -32000, "message":
            "Your account is blocked due to a Terms of Service violation.\nSubmit Appeal: https://support.google.com/appeal",
            "data": {"token": "private"}}});
        let raw = acp_failure(&frame, AUTH_REQUIRED);
        let detail: Value =
            serde_json::from_str(raw.strip_prefix("AG_WAKEUP_ERROR_JSON:").unwrap()).unwrap();
        assert_eq!(detail["kind"], "tos_violation");
        assert_eq!(detail["appealUrl"], "https://support.google.com/appeal");
        assert!(!raw.contains("private"));
        assert_eq!(acp_failure(&json!({}), AUTH_REQUIRED), AUTH_REQUIRED);
    }

    #[test]
    fn model_selection_keeps_cli_reasoning_level_without_substituting_models() {
        let session = json!({"configOptions":[{"type":"select","id":"model","options":[
            {"options":[{"value":"gemini-4-neon"}, {"value":"gemini-helium"}]}
        ]}]});
        let (method, params) = model_selection(&session, "s", "gemini-4-neon-high").unwrap();
        assert_eq!(method, "session/set_config_option");
        assert_eq!(params["value"], "gemini-4-neon-high");
        let (_, helium) = model_selection(&session, "s", "gemini-helium-xhigh").unwrap();
        assert_eq!(helium["value"], "gemini-helium-xhigh");
        assert!(model_selection(&session, "s", "missing-model").is_err());
    }

    #[tokio::test]
    async fn regression_disabled_account_reply_is_not_success() {
        let disabled =
            "This service has been disabled in this account for violation of Terms of Service.";
        let blocked = "Your account is blocked due to a Terms of Service violation.";
        let warning = format!(
            "\n⚠ {disabled} Please submit an appeal to continue using this product.\n\n\
             Submit Appeal: https://antigravity.google.com/appeal\n",
        );
        for (text, denied, appeal_url) in [
            (disabled, true, None),
            (blocked, true, None),
            (
                &warning,
                true,
                Some("https://antigravity.google.com/appeal"),
            ),
            (&format!("\n⚠\u{fe0f} {blocked}"), true, None),
            (&format!("\r\n ⚠️\t{blocked}"), true, None),
            (&format!("For example: ⚠️ {blocked}"), false, None),
            ("We discussed a Terms of Service violation.", false, None),
            (&format!("⚠ Example: {blocked}"), false, None),
        ] {
            let split = text.char_indices().nth(6).map_or(text.len(), |(at, _)| at);
            let stream = format!(
                "{}\n{}\n{}\n",
                json!({"method":"session/update","params":{"sessionId":"s","update":{
                    "sessionUpdate":"agent_message_chunk","content":{"text":&text[..split]}}}}),
                json!({"method":"session/update","params":{"sessionId":"s","update":{
                    "sessionUpdate":"agent_message_chunk","content":{"text":&text[split..]}}}}),
                json!({"id":5,"result":{"stopReason":"end_turn"}})
            );
            let mut output = BufReader::new(stream.as_bytes()).lines();
            let mut reply = String::new();
            let result = request(
                &mut Vec::new(),
                &mut output,
                5,
                "session/prompt",
                json!({}),
                Some(("s", &mut reply)),
            )
            .await;
            if denied {
                let raw = result.unwrap_err();
                let detail: Value =
                    serde_json::from_str(raw.strip_prefix("AG_WAKEUP_ERROR_JSON:").unwrap())
                        .unwrap();
                assert_eq!(detail["kind"], "tos_violation");
                assert_eq!(detail["appealUrl"], json!(appeal_url));
            } else {
                assert!(result.is_ok());
            }
        }
    }

    #[tokio::test]
    async fn prompt_uses_only_matching_session_and_rejects_interactive_tools() {
        let mut input = Vec::new();
        let mut reply = String::new();
        let stream = concat!(
            r#"{"method":"session/update","params":{"sessionId":"other","update":{"sessionUpdate":"agent_message_chunk","content":{"text":"ignore"}}}}"#,
            "\n",
            r#"{"method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"agent_message_chunk","content":{"text":"ok"}}}}"#,
            "\n",
            r#"{"id":5,"result":{"stopReason":"end_turn"}}"#,
            "\n",
            r#"{"method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"tool_call"}}}"#,
            "\n",
        );
        let mut output = BufReader::new(stream.as_bytes()).lines();
        let result = request(
            &mut input,
            &mut output,
            5,
            "session/prompt",
            json!({"sessionId":"s"}),
            Some(("s", &mut reply)),
        )
        .await
        .unwrap();
        assert_eq!(reply, "ok");
        assert_eq!(result["stopReason"], "end_turn");
        let sent: Value = serde_json::from_slice(&input).unwrap();
        assert_eq!(sent["method"], "session/prompt");
        assert_eq!(
            request(
                &mut input,
                &mut output,
                6,
                "session/prompt",
                json!({}),
                None
            )
            .await
            .unwrap_err(),
            INTERACTIVE
        );
    }

    #[tokio::test]
    async fn cancelled_wakeup_does_not_start_a_cli() {
        let (_sender, cancel) = watch::channel(true);
        assert_eq!(
            wake("missing", "missing", "hi", Some(&cancel))
                .await
                .unwrap_err(),
            super::super::wakeup_cancelled_error()
        );
    }
}
