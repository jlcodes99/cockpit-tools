//! Use the local default desktop's own app-server. Listing returns no turn contents,
//! credentials or project paths, and sending never navigates the foreground window.
use super::{activity, is_codex_app_target, query_targets};
use crate::commands::codex_instance::{codex_instance_start_in_progress, DEFAULT_INSTANCE_ID};
use crate::models::InstanceLaunchMode;
use crate::modules::{codex_account, codex_instance, process};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use tokio::time::timeout;
use uuid::Uuid;

const SCRIPT: &str = include_str!("codex_app_enhancements/session_resume.js");
const OFFLINE: &str = "codex.desktopResume.clientNotReady";
const WRONG: &str = "sessionWakeup.wrongAccount";
static SENDING: LazyLock<Mutex<HashSet<Uuid>>> = LazyLock::new(Default::default);

#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Owner {
    #[serde(skip)]
    local_id: String,
    #[serde(skip)]
    pid: u32,
    #[serde(skip)]
    port: u16,
    api_key: bool,
    expected_user_id: Option<String>,
    expected_account_id: Option<String>,
}

fn owner() -> Result<Owner, &'static str> {
    let settings = codex_instance::load_default_settings().map_err(|_| OFFLINE)?;
    let home = codex_instance::get_default_codex_home().map_err(|_| OFFLINE)?;
    if settings.launch_mode != InstanceLaunchMode::App
        || codex_instance_start_in_progress(DEFAULT_INSTANCE_ID)
        || codex_account::profile_mutation_in_progress(&home)
    {
        return Err(OFFLINE);
    }
    let pids = process::default_codex_desktop_pids().map_err(|_| OFFLINE)?;
    let [pid] = pids.as_slice() else {
        return Err(OFFLINE);
    };
    let port = super::remote_debugging_port_for_pid(*pid).ok_or(OFFLINE)?;
    let local_id = if settings.follow_local_account {
        codex_account::load_account_index()
            .current_account_id
            .ok_or(WRONG)?
    } else {
        let bound = settings.bind_account_id.ok_or(WRONG)?;
        codex_instance::parse_provider_gateway_bind_account_id(&bound).unwrap_or(bound)
    };
    let account = codex_account::load_account(&local_id).ok_or(WRONG)?;
    let api_key = account.is_api_key_auth();
    let oauth = if api_key {
        // Includes the profile-specific provider gateway, without starting or changing one.
        if !codex_account::imported_account_owns_default_profile(&home, &account)
            .map_err(|_| WRONG)?
        {
            return Err(WRONG);
        }
        account
            .bound_oauth_account_id
            .as_deref()
            .and_then(codex_account::load_account)
    } else {
        Some(account)
    };
    let identity = oauth.as_ref().and_then(|account| {
        let observed = codex_account::read_official_oauth_identity(&home)?;
        (codex_account::compare_official_oauth_identity(&observed, account)
            == codex_account::CodexOfficialOAuthIdentityMatch::Matched
            && observed.user_id == account.user_id
            && observed.account_id == account.account_id)
            .then_some(observed)
    });
    let expected_user_id = identity.as_ref().and_then(|item| item.user_id.clone());
    let expected_account_id = identity.and_then(|item| item.account_id);
    if !api_key && (expected_user_id.is_none() || expected_account_id.is_none()) {
        return Err(WRONG);
    }
    Ok(Owner {
        local_id,
        pid: *pid,
        port,
        api_key,
        expected_user_id,
        expected_account_id,
    })
}

async fn read_owner() -> Result<Owner, &'static str> {
    // Retain a permit until the blocking operation itself ends, including on a slow keychain.
    static IO: LazyLock<std::sync::Arc<tokio::sync::Semaphore>> =
        LazyLock::new(|| std::sync::Arc::new(tokio::sync::Semaphore::new(2)));
    let permit = IO.clone().acquire_owned().await.map_err(|_| OFFLINE)?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        owner()
    })
    .await
    .map_err(|_| OFFLINE)?
}

fn result_key(status: &str) -> &'static str {
    match status {
        "wrongAccount" => WRONG,
        "active" | "native" | "busy" => "codex.desktopResume.busy",
        "approval" => "codex.desktopResume.approval",
        "changed" => "codex.desktopResume.changed",
        "turnNotReady" => "codex.desktopResume.turnNotReady",
        "missingThread" => "codex.desktopResume.missingThread",
        "unavailableThread" => "codex.desktopResume.unavailableThread",
        "rejected" => "codex.desktopResume.rejected",
        "submitted" => "codex.desktopResume.submitted",
        "uncertain" => "codex.desktopResume.uncertain",
        "cancelled" => "common.cancelled",
        "pending" => OFFLINE,
        _ => "codex.desktopResume.notReady",
    }
}

async fn prepare(
    owner: &Owner,
    thread: Option<Uuid>,
    cursor: Option<String>,
    search: Option<String>,
) -> Result<(String, Value), &'static str> {
    let client = activity::local_desktop_client().ok_or(OFFLINE)?;
    let mode = if thread.is_some() { "prepare" } else { "list" };
    let settings = json!({"wakeup": owner, "cursor": cursor, "search": search});
    let script = format!(
        "({SCRIPT})({},{settings},{},{})",
        json!(mode),
        json!(thread),
        activity::SESSION_RPC
    );
    for target in query_targets(&client, owner.port)
        .await
        .into_iter()
        .filter(is_codex_app_target)
    {
        let Some(url) = target.websocket_url else {
            continue;
        };
        let Some(result) = activity::evaluate_owned_target(&url, &script).await else {
            continue;
        };
        match result["status"].as_str() {
            Some("listed") if thread.is_none() => return Ok((url, result)),
            Some("ready") if thread.is_some() && result["threadId"] == json!(thread) => {
                return Ok((url, result))
            }
            Some("pending") if result["stage"] == "window" => continue,
            Some(status) => return Err(result_key(status)),
            None => return Err(OFFLINE),
        }
    }
    Err(OFFLINE)
}

#[tauri::command]
pub(crate) async fn codex_wakeup_sessions(
    cursor: Option<String>,
    search: Option<String>,
) -> Result<Value, String> {
    timeout(Duration::from_secs(18), async {
        let desktop = read_owner().await?;
        let (_, page) = prepare(&desktop, None, cursor, search).await?;
        if read_owner().await? != desktop {
            return Err(WRONG);
        }
        Ok(
            json!({"accountId":desktop.local_id,"apiKey":desktop.api_key,
            "threads":page["threads"], "nextCursor":page["nextCursor"]}),
        )
    })
    .await
    .unwrap_or(Err(OFFLINE))
    .map_err(str::to_owned)
}

struct Reservation(Uuid);
impl Drop for Reservation {
    fn drop(&mut self) {
        SENDING
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.0);
    }
}

pub(crate) async fn send(
    account_id: &str,
    thread: Uuid,
    prompt: &str,
    model: Option<&str>,
    effort: Option<&str>,
    still_authorized: impl std::future::Future<Output = bool>,
) -> Result<(), &'static str> {
    if !SENDING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(thread)
    {
        return Err("codex.desktopResume.busy");
    }
    let _reservation = Reservation(thread);
    let (desktop, url, prepared) = timeout(Duration::from_secs(18), async {
        let desktop = read_owner().await?;
        if desktop.local_id != account_id {
            return Err(WRONG);
        }
        let (url, prepared) = prepare(&desktop, Some(thread), None, None).await?;
        Ok((desktop, url, prepared))
    })
    .await
    .unwrap_or(Err(OFFLINE))?;
    let settings = json!({"wakeup":desktop,"prompt":prompt,"expectedTurn":prepared["turn"],
        "model":model,"effort":effort,"clientUserMessageId":Uuid::new_v4()});
    let script = format!(
        r#"({SCRIPT})("send",{settings},{},{},"cdp")"#,
        json!(thread),
        activity::SESSION_RPC
    );
    let mut approved = false;
    let mut owner_changed = false;
    let permit = async {
        owner_changed = read_owner().await.as_ref().ok() != Some(&desktop);
        approved = !owner_changed && still_authorized.await;
        approved
    };
    // Never submit again after the permit has crossed the socket, even if the receipt is lost.
    let response = timeout(
        Duration::from_secs(33),
        activity::evaluate_target(&url, &script, Some(permit)),
    )
    .await
    .ok()
    .flatten();
    if owner_changed {
        return Err(WRONG);
    }
    match response.as_ref().and_then(|reply| reply["status"].as_str()) {
        Some("started") if approved => Ok(()),
        Some(status) => Err(result_key(status)),
        None if approved => Err("codex.desktopResume.uncertain"),
        None => Err(OFFLINE),
    }
}
