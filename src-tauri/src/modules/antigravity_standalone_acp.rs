use crate::models::TokenData;
use crate::modules::{atomic_write, oauth};
use serde_json::{json, Value};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

const TOKEN_FILE: &str = "acp_token.json";
const LEGACY_CLI_TOKEN_FILE: &str = "antigravity-oauth-token";
const UNIFIED_TOKEN_FILE: &str = "antigravity-oauth-token-unified";
const UNIFIED_SESSION_FILE: &str = "antigravity-oauth-token-unified-session";
const SETTINGS_FILE: &str = "settings.json";

fn credentials_dir(home: &Path, gemini_home: Option<&str>) -> PathBuf {
    let root = match gemini_home.map(str::trim).filter(|path| !path.is_empty()) {
        Some("~") => home.to_owned(),
        Some(path) => path
            .strip_prefix("~/")
            .or_else(|| path.strip_prefix("~\\"))
            .map_or_else(|| PathBuf::from(path), |relative| home.join(relative)),
        None => home.join(".gemini"),
    };
    root.join("antigravity-acp")
}

#[cfg(windows)]
pub(crate) fn sync(account_id: &str) -> Result<(), String> {
    use crate::modules::account;
    let _permit = account::try_begin_antigravity_switch(&account::ANTIGRAVITY_SWITCH_GATE)?;
    if account::get_current_account_id()?.as_deref() != Some(account_id) {
        return Err("ANTIGRAVITY_ACP_ACCOUNT_CHANGED".into());
    }
    let account = account::load_account(account_id)?;
    let home = dirs::home_dir().ok_or("无法定位用户目录")?;
    let gemini_home = std::env::var("GEMINI_HOME").ok();
    let dir = credentials_dir(&home, gemini_home.as_deref());
    if !dir.is_absolute() {
        return Err("ANTIGRAVITY_ACP_RELATIVE_HOME".into());
    }
    write_credentials(&dir, &account.token)
}

fn read_document(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(contents) => Ok(Some(contents)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

fn object_document(path: &Path, contents: Option<&str>) -> Result<Value, String> {
    match contents {
        None => Ok(json!({})),
        Some(raw) => serde_json::from_str::<Value>(raw)
            .ok()
            .filter(Value::is_object)
            .ok_or_else(|| format!("{}: invalid JSON object", path.display())),
    }
}

fn write_credentials(dir: &Path, token: &TokenData) -> Result<(), String> {
    if token.refresh_token.trim().is_empty() || token.lacks_aicode_scope() {
        return Err("ANTIGRAVITY_ACP_REAUTHORIZE".into());
    }
    let settings_path = dir.join(SETTINGS_FILE);
    let original_settings = read_document(&settings_path)?;
    let mut settings = object_document(&settings_path, original_settings.as_deref())?;
    if settings.get("auth").is_none_or(Value::is_null) {
        settings["auth"] = json!({});
    }
    let auth = settings["auth"]
        .as_object_mut()
        .ok_or("settings.json: invalid auth object")?;
    auth.insert("type".into(), json!("oauth-personal"));
    fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let updated_settings = settings.to_string();
    let changed = original_settings.as_deref() != Some(&updated_settings);

    if token.is_unified_oauth() {
        let expiry = chrono::DateTime::from_timestamp(token.expiry_timestamp, 0)
            .unwrap_or_else(chrono::Utc::now)
            .to_rfc3339_opts(chrono::SecondsFormat::Micros, true);
        let mut unified = json!({
            "token": {
                "access_token": token.access_token,
                "token_type": "Bearer",
                "refresh_token": token.refresh_token,
                "expiry": expiry,
            },
            "auth_method": "consumer",
            "unified": true,
            "id_token_email": token.email.as_deref().unwrap_or("").trim(),
        });
        if let Some(id_token) = token.id_token.as_deref().filter(|v| !v.is_empty()) {
            unified["id_token"] = json!(id_token);
        }
        let unified_path = dir.join(UNIFIED_TOKEN_FILE);
        let marker_path = dir.join(UNIFIED_SESSION_FILE);
        let legacy_acp = dir.join(TOKEN_FILE);
        let legacy_cli = dir.join(LEGACY_CLI_TOKEN_FILE);
        let tracked = [
            (settings_path.clone(), original_settings.clone(), Some(updated_settings.clone())),
            (unified_path.clone(), read_document(&unified_path)?, Some(unified.to_string())),
            (marker_path.clone(), read_document(&marker_path)?, Some(String::new())),
            (legacy_acp.clone(), read_document(&legacy_acp)?, None),
            (legacy_cli.clone(), read_document(&legacy_cli)?, None),
        ];
        let mut applied = 0usize;
        let result = (|| {
            for (path, before, after) in &tracked {
                if before.as_deref() == after.as_deref() {
                    applied += 1;
                    continue;
                }
                if !atomic_write::replace_secret_string_if_matches(
                    path,
                    before.as_deref(),
                    after.as_deref(),
                )? {
                    return Err(format!("{} changed during ACP sync", path.display()));
                }
                applied += 1;
            }
            Ok::<(), String>(())
        })();
        if let Err(mut error) = result {
            for (path, before, after) in tracked.iter().take(applied).rev() {
                if before.as_deref() == after.as_deref() {
                    continue;
                }
                if let Err(rollback) = atomic_write::replace_secret_string_if_matches(
                    path,
                    after.as_deref(),
                    before.as_deref(),
                ) {
                    error.push_str(&format!("; {} rollback: {rollback}", path.display()));
                }
            }
            return Err(error);
        }
        return Ok(());
    }

    let (client_id, client_secret, _) =
        oauth::oauth_client_config(token.oauth_client_key.as_deref())?;
    let token_path = dir.join(TOKEN_FILE);
    let original_token = read_document(&token_path)?;
    let old_token = object_document(&token_path, original_token.as_deref())?;
    let project_id = token
        .project_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .or_else(|| {
            (old_token["refresh_token"].as_str() == Some(token.refresh_token.as_str()))
                .then(|| old_token["project_id"].as_str())
                .flatten()
        })
        .unwrap_or_default();
    let credentials = json!({
        "client_id": client_id,
        "client_secret": client_secret,
        "refresh_token": token.refresh_token,
        "token_uri": oauth::TOKEN_URL,
        "scopes": [
            "https://www.googleapis.com/auth/cloud-platform",
            "https://www.googleapis.com/auth/userinfo.email",
            oauth::AICODE_SCOPE
        ],
        "project_id": project_id,
    });

    if changed
        && !atomic_write::replace_secret_string_if_matches(
            &settings_path,
            original_settings.as_deref(),
            Some(&updated_settings),
        )?
    {
        return Err("settings.json changed during ACP sync".into());
    }
    let write = atomic_write::replace_secret_string_if_matches(
        &token_path,
        original_token.as_deref(),
        Some(&credentials.to_string()),
    )
    .and_then(|written| {
        written
            .then_some(())
            .ok_or("acp_token.json changed during ACP sync".into())
    });
    if let Err(error) = write {
        if changed {
            atomic_write::replace_secret_string_if_matches(
                &settings_path,
                Some(&updated_settings),
                original_settings.as_deref(),
            )
            .map_err(|rollback| format!("{error}; settings rollback: {rollback}"))?;
        }
        return Err(error);
    }
    for stale in [UNIFIED_TOKEN_FILE, UNIFIED_SESSION_FILE] {
        match fs::remove_file(dir.join(stale)) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(format!("{stale}: {error}")),
        }
    }
    Ok(())
}
