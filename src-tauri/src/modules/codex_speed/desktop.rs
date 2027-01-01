//! A saved local model speed takes precedence over the launch default in Desktop.
use super::*;
use crate::models::codex::CodexAccount;
use crate::modules::{codex_account, logger, ssh_server_desktop_state, ssh_server_identity};
use rusqlite::{OpenFlags, OptionalExtension, TransactionBehavior};

const SPEEDS: &str = "composer-speed-by-model-v1";

/// Only called for a stopped Desktop under the launch lease. Use the incoming
/// account and its projected owner, never the last renderer or an email.
pub(crate) fn sync_launch_speed(dir: &Path, account: &CodexAccount, speed: &CodexAppSpeed) {
    if *speed == CodexAppSpeed::Standard
        || account.is_api_key_auth()
        || account.is_agent_identity_auth()
        || account.is_web_session_auth()
    {
        return;
    }
    let (Some(account_id), Some(user_id)) =
        (account.account_id.as_deref(), account.user_id.as_deref())
    else {
        return;
    };
    if account_id.is_empty() || user_id.is_empty() {
        return;
    }
    let Ok(Some(Some(owner))) = codex_account::desktop_renderer_project_owner(dir) else {
        return;
    };
    if let Err(reason) = sync_saved_speed(dir, &owner, account_id, user_id, speed) {
        // The primary TOML write succeeded. A busy or newer preference store
        // must not prevent launching the client.
        logger::log_warn(&format!("[Codex Speed] 跳过桌面模型速度同步: {reason}"));
    }
}

fn model_key(doc: &Document, account: &str, user: &str) -> Option<String> {
    let profile = match doc.get("profile") {
        Some(value) => Some(value.as_str()?),
        None => None,
    };
    let selected = profile.and_then(|name| doc.get("profiles")?.get(name));
    let setting = |key: &str| selected.and_then(|p| p.get(key)).or_else(|| doc.get(key));
    if setting("model_provider").is_some_and(|p| p.as_str() != Some("openai"))
        || setting("openai_base_url").is_some()
    {
        return None;
    }
    let model = setting("model")?.as_str()?.trim();
    if model.is_empty() {
        return None;
    }
    // Desktop uses a JSON-encoded tuple as the property name. Never guess a
    // model or fall back to another workspace, remote host or named profile.
    Some(serde_json::json!([account, user, user, "chatgpt", "local", profile, model]).to_string())
}

fn sync_saved_speed(
    dir: &Path,
    owner: &str,
    account: &str,
    user: &str,
    speed: &CodexAppSpeed,
) -> Result<(), &'static str> {
    // A launch can skip account preparation. Don't combine a stale profile
    // owner with the requested account's model preference.
    if *speed == CodexAppSpeed::Standard
        || codex_account::desktop_renderer_owner_id(user, account) != owner
    {
        return Ok(());
    }
    // This secondary sync is read-only with respect to config.toml. Don't
    // repair a concurrently changed file or act on a superseded launch tier.
    let text = fs::read_to_string(dir.join(CONFIG_FILE)).map_err(|_| "config")?;
    let doc = text.parse::<Document>().map_err(|_| "config")?;
    if read_effective_service_tier_from_doc(&doc) != speed.service_tier() {
        return Ok(());
    }
    let Some(key) = model_key(&doc, account, user) else {
        return Ok(());
    };
    let Some(mut db) =
        ssh_server_desktop_state::open_sqlite(dir, OpenFlags::SQLITE_OPEN_READ_WRITE)?
    else {
        return Ok(());
    };
    let scope = ssh_server_identity::scoped_owner_atoms_key(owner);
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| "locked")?;
    let raw: Option<String> = tx
        .query_row(
            "SELECT value FROM settings WHERE scope=?1 AND key=?2",
            (&scope, SPEEDS),
            |row| row.get(0),
        )
        .optional()
        .map_err(|_| "read")?;
    let Some(raw) = raw else { return Ok(()) };
    let mut saved: Map<String, Value> = serde_json::from_str(&raw).map_err(|_| "format")?;
    // Only release an explicit Standard override. Let Desktop resolve the
    // launch tier from TOML against its own model capabilities. Persisting a
    // new Fast override here would pin it on future Standard launches.
    if saved.get(&key).and_then(Value::as_str) != Some(DEFAULT_SERVICE_TIER) {
        return Ok(());
    }
    saved.remove(&key);
    tx.execute(
        "UPDATE settings SET value=?1 WHERE scope=?2 AND key=?3",
        (Value::Object(saved).to_string(), scope, SPEEDS),
    )
    .map_err(|_| "update")?;
    tx.commit().map_err(|_| "commit")
}

#[cfg(test)]
mod managed_speed_tests;
