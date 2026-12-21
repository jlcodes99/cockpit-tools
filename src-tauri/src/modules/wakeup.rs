use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Mutex, OnceLock};
use tokio::sync::watch;

use crate::modules;

#[path = "antigravity_wakeup_acp.rs"]
mod acp;
const WAKEUP_CANCELLED_MESSAGE: &str = "唤醒测试已取消";
static WAKEUP_CANCEL_SCOPES: OnceLock<Mutex<HashMap<String, watch::Sender<bool>>>> =
    OnceLock::new();

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WakeupResponse {
    pub reply: String,
    pub prompt_tokens: Option<u32>,
    pub completion_tokens: Option<u32>,
    pub total_tokens: Option<u32>,
    pub trace_id: Option<String>,
    pub response_id: Option<String>,
    pub duration_ms: u64,
}
fn wakeup_cancel_scopes() -> &'static Mutex<HashMap<String, watch::Sender<bool>>> {
    WAKEUP_CANCEL_SCOPES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn get_wakeup_cancel_receiver(
    cancel_scope_id: Option<&str>,
) -> Result<Option<watch::Receiver<bool>>, String> {
    let Some(cancel_scope_id) = cancel_scope_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return Ok(None);
    };

    let mut scopes = wakeup_cancel_scopes()
        .lock()
        .map_err(|_| "唤醒取消状态锁已损坏".to_string())?;

    let sender = scopes
        .entry(cancel_scope_id.to_string())
        .or_insert_with(|| {
            let (sender, _) = watch::channel(false);
            sender
        })
        .clone();

    Ok(Some(sender.subscribe()))
}

fn wakeup_cancelled_error() -> String {
    WAKEUP_CANCELLED_MESSAGE.to_string()
}

async fn await_with_cancel<T, F>(
    cancel_rx: Option<&watch::Receiver<bool>>,
    future: F,
) -> Result<T, String>
where
    F: Future<Output = T>,
{
    if let Some(cancel_rx) = cancel_rx {
        if *cancel_rx.borrow() {
            return Err(wakeup_cancelled_error());
        }

        let mut cancel_rx = cancel_rx.clone();
        tokio::select! {
            result = future => Ok(result),
            changed = cancel_rx.changed() => {
                match changed {
                    Ok(_) if *cancel_rx.borrow() => Err(wakeup_cancelled_error()),
                    Ok(_) => Err(wakeup_cancelled_error()),
                    Err(_) => Err(wakeup_cancelled_error()),
                }
            }
        }
    } else {
        Ok(future.await)
    }
}

pub fn cancel_wakeup_scope(cancel_scope_id: &str) -> Result<(), String> {
    let cancel_scope_id = cancel_scope_id.trim();
    if cancel_scope_id.is_empty() {
        return Ok(());
    }

    let sender = {
        let mut scopes = wakeup_cancel_scopes()
            .lock()
            .map_err(|_| "唤醒取消状态锁已损坏".to_string())?;
        scopes.remove(cancel_scope_id)
    };

    if let Some(sender) = sender {
        let _ = sender.send(true);
    }

    Ok(())
}

pub fn release_wakeup_scope(cancel_scope_id: &str) -> Result<(), String> {
    let cancel_scope_id = cancel_scope_id.trim();
    if cancel_scope_id.is_empty() {
        return Ok(());
    }

    let mut scopes = wakeup_cancel_scopes()
        .lock()
        .map_err(|_| "唤醒取消状态锁已损坏".to_string())?;
    scopes.remove(cancel_scope_id);
    Ok(())
}

// Old task documents deserialize in place; the scheduler and manual runs share ACP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WakeupTransportMode {
    #[serde(alias = "clientless", alias = "language_server")]
    Acp,
}

pub(crate) fn resolve_wakeup_transport_mode(
    _mode: Option<WakeupTransportMode>,
) -> WakeupTransportMode {
    WakeupTransportMode::Acp
}

pub async fn ensure_wakeup_runtime_ready(
    _mode: Option<WakeupTransportMode>,
) -> Result<Option<String>, String> {
    acp::resolve_binary()
        .await
        .map(|path| Some(path.display().to_string()))
}

pub async fn trigger_wakeup(
    account_id: &str,
    model: &str,
    prompt: &str,
    _max_output_tokens: u32,
    cancel_scope_id: Option<&str>,
    _transport_mode: Option<WakeupTransportMode>,
) -> Result<WakeupResponse, String> {
    let cancel_rx = get_wakeup_cancel_receiver(cancel_scope_id)?;
    acp::wake(account_id, model, prompt, cancel_rx.as_ref()).await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableModel {
    pub id: String,
    pub display_name: String,
    pub model_constant: Option<String>,
    pub recommended: Option<bool>,
}

fn parse_models(output: &[u8]) -> Result<Vec<AvailableModel>, String> {
    let mut seen = std::collections::HashSet::new();
    let mut result = Vec::new();
    for line in String::from_utf8_lossy(output).lines() {
        let Some((id, label)) = line.split_once('\t') else {
            continue;
        };
        let id = id.trim();
        if id.is_empty() || id.contains(char::is_whitespace) || !seen.insert(id.to_owned()) {
            continue;
        }
        let label = label.trim();
        result.push(AvailableModel {
            id: id.to_owned(),
            display_name: if label.is_empty() { id } else { label }.to_owned(),
            model_constant: None,
            recommended: None,
        });
    }
    if result.is_empty() {
        return Err("WAKEUP_ACP_NO_REPLY".into());
    }
    Ok(result)
}

pub async fn fetch_available_models() -> Result<Vec<AvailableModel>, String> {
    let account = tokio::task::spawn_blocking(|| {
        if let Some(current) = modules::account::get_current_account()? {
            if current.require_saved_login().is_ok() && !current.disabled {
                return Ok(current);
            }
        }
        modules::list_accounts()?
            .into_iter()
            .find(|a| !a.disabled && a.require_saved_login().is_ok())
            .ok_or_else(|| "WAKEUP_ACP_AUTH_REQUIRED".to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    parse_models(&modules::antigravity_cli_quota::list_models(account).await?)
}

#[cfg(test)]
mod antigravity_cli_tests {
    use super::*;
    #[test]
    fn migrates_legacy_tasks_to_acp() {
        for mode in ["clientless", "language_server", "acp"] {
            let decoded: WakeupTransportMode = serde_json::from_value(mode.into()).unwrap();
            assert_eq!(serde_json::to_value(decoded).unwrap(), "acp");
        }
        assert_eq!(
            resolve_wakeup_transport_mode(None),
            WakeupTransportMode::Acp
        );
    }

    #[test]
    fn models_use_tab_separated_ids_and_labels() {
        let models =
            parse_models(b"note\r\ngemini-fast\tFast (High)\r\ngemini-fast\tDuplicate\n").unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "gemini-fast");
        assert_eq!(models[0].display_name, "Fast (High)");
        assert!(parse_models(b"error message").is_err());
    }
}
