use crate::models::TokenData;
use crate::modules::{atomic_write, oauth};
use serde_json::{json, Value};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

const TOKEN_FILE: &str = "acp_token.json";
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
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(refresh_token: &str, scope: &str) -> TokenData {
        serde_json::from_value(json!({
            "access_token": "test-access",
            "refresh_token": refresh_token,
            "expires_in": 3600,
            "expiry_timestamp": 0,
            "token_type": "Bearer",
            "granted_scopes": scope,
        }))
        .unwrap()
    }

    #[test]
    fn resolves_default_and_configured_home() {
        let home = Path::new("test-home");
        assert_eq!(
            credentials_dir(home, None),
            home.join(".gemini/antigravity-acp")
        );
        assert_eq!(
            credentials_dir(home, Some("~\\custom")),
            home.join("custom/antigravity-acp")
        );
        assert_eq!(
            credentials_dir(home, Some("/custom")),
            Path::new("/custom/antigravity-acp")
        );
    }

    #[test]
    fn changes_account_and_preserves_unrelated_settings() {
        let profile = tempfile::tempdir().unwrap();
        let dir = profile.path();
        fs::write(
            dir.join(TOKEN_FILE),
            r#"{"refresh_token":"account-a","project_id":"project-a"}"#,
        )
        .unwrap();
        fs::write(
            dir.join(SETTINGS_FILE),
            r#"{"auth":{"type":"other","gcp":true},"ide":"test"}"#,
        )
        .unwrap();
        write_credentials(dir, &token("account-b", oauth::AICODE_SCOPE)).unwrap();
        let updated: Value =
            serde_json::from_str(&fs::read_to_string(dir.join(TOKEN_FILE)).unwrap()).unwrap();
        assert_eq!(updated["refresh_token"], "account-b");
        assert_eq!(updated["project_id"], "");
        assert!(updated.get("access_token").is_none());
        let settings: Value =
            serde_json::from_str(&fs::read_to_string(dir.join(SETTINGS_FILE)).unwrap()).unwrap();
        assert_eq!(
            settings,
            json!({"auth":{"type":"oauth-personal","gcp":true},"ide":"test"})
        );
    }

    #[test]
    fn missing_scope_does_not_modify_existing_login() {
        let profile = tempfile::tempdir().unwrap();
        let existing = r#"{"refresh_token":"account-a"}"#;
        let path = profile.path().join(TOKEN_FILE);
        fs::write(&path, existing).unwrap();
        let error = write_credentials(profile.path(), &token("account-b", "openid")).unwrap_err();
        assert_eq!(error, "ANTIGRAVITY_ACP_REAUTHORIZE");
        assert_eq!(fs::read_to_string(path).unwrap(), existing);
        assert!(!profile.path().join(SETTINGS_FILE).exists());
    }
}
