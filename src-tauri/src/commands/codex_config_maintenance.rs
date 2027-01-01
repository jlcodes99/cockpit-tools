use super::resolve_codex_instance_start_target;
use crate::modules::codex_config_format::{finish_client_initialization, DELETED_CONFIG};
use crate::modules::atomic_write::replace_private_string_if_matches;
use serde::{Deserialize, Serialize};
use std::{fs, io::ErrorKind, path::Path, time::UNIX_EPOCH};
use toml_edit::{value, Document, Item, Table, TableLike};

const BACKUP: &str = ".cockpit-config-reset.toml";
const HTTP: &str = "cockpit_chatgpt_http";
const EXPLICIT_HTTP: &str = "cockpit_openai_http";
const CHANGED: &str = "CODEX_CONFIG_CHANGED";
const INVALID: &str = "CODEX_CONFIG_INVALID";

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Maintenance {
    Delete,
    Undo,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    name: String,
    exists: bool,
    provider: Option<String>,
    websocket: Option<bool>,
    backup_time: Option<u64>,
}

fn read(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

fn replace(path: &Path, old: Option<&str>, new: Option<&str>) -> Result<(), String> {
    if !replace_private_string_if_matches(path, old, new)? {
        return Err(CHANGED.into());
    }
    Ok(())
}

fn parse(s: &str) -> Result<Document, String> {
    s.trim_start_matches('\u{feff}')
        .parse()
        .map_err(|_| INVALID.into())
}

fn selection(doc: &Document) -> Result<(&str, bool), String> {
    let scope = match doc.get("profile") {
        Some(key) => doc
            .get("profiles")
            .and_then(|p| p.get(key.as_str()?))
            .ok_or(INVALID)?
            .as_table_like()
            .ok_or(INVALID)?,
        None => doc.as_table() as &dyn TableLike,
    };
    let provider = match scope
        .get("model_provider")
        .or_else(|| doc.get("model_provider"))
    {
        None => "openai",
        Some(p) => p.as_str().ok_or(INVALID)?,
    };
    if provider == "openai" {
        return Ok((provider, true));
    }
    let table = doc
        .get("model_providers")
        .and_then(|p| p.get(provider))
        .and_then(Item::as_table_like)
        .ok_or(INVALID)?;
    let enabled = match table.get("supports_websockets") {
        Some(flag) => flag.as_bool().ok_or(INVALID)?,
        None => false,
    };
    Ok((provider, enabled))
}

fn edit(s: &str, provider: &str, enabled: bool, chatgpt: bool) -> Result<String, String> {
    let mut doc = parse(s)?;
    let (current, before) = selection(&doc)?;
    if current != provider {
        return Err(CHANGED.into());
    }
    if before == enabled {
        return Ok(s.into());
    }
    let profile = doc.get("profile").and_then(Item::as_str).map(str::to_owned);
    let scoped = profile
        .as_deref()
        .filter(|key| doc["profiles"][key].get("model_provider").is_some());
    let returning = matches!(provider, HTTP | EXPLICIT_HTTP)
        && doc["model_providers"][provider]
            .get("name")
            .and_then(Item::as_str)
            == Some("Cockpit OpenAI HTTP");
    if provider == "openai" || returning {
        let scope = match scoped {
            Some(key) => doc["profiles"][key].as_table_like_mut().ok_or(INVALID)?,
            None => doc.as_table_mut() as &mut dyn TableLike,
        };
        if returning {
            if provider == HTTP {
                scope.remove("model_provider");
            } else {
                scope.insert("model_provider", value("openai"));
            }
            let providers = doc["model_providers"].as_table_like_mut().ok_or(INVALID)?;
            providers.remove(provider);
            if providers.is_empty() {
                doc.remove("model_providers");
            }
        } else {
            let id = if scope.contains_key("model_provider") {
                EXPLICIT_HTTP
            } else {
                HTTP
            };
            scope.insert("model_provider", value(id));
            let base = doc
                .get("openai_base_url")
                .and_then(Item::as_str)
                .unwrap_or(if chatgpt {
                    "https://chatgpt.com/backend-api/codex"
                } else {
                    "https://api.openai.com/v1"
                })
                .to_owned();
            if doc.get("model_providers").is_none() {
                doc["model_providers"] = Item::Table(Table::new());
            }
            let providers = doc["model_providers"].as_table_like_mut().ok_or(INVALID)?;
            if providers.contains_key(id) {
                return Err("CODEX_HTTP_CONFLICT".into());
            }
            let mut table = Table::new();
            table["name"] = value("Cockpit OpenAI HTTP");
            table["base_url"] = value(base);
            table["requires_openai_auth"] = value(true);
            table["wire_api"] = value("responses");
            table["supports_websockets"] = value(false);
            providers.insert(id, Item::Table(table));
        }
    } else {
        let table = &mut doc["model_providers"][provider];
        // Inline tables cannot contain trailing comments.
        let flag = if table.is_table() {
            crate::modules::codex_config_format::websocket_choice(enabled)
        } else {
            value(enabled)
        };
        table
            .as_table_like_mut()
            .ok_or(INVALID)?
            .insert("supports_websockets", flag);
    }
    let out = doc.to_string();
    if selection(&parse(&out)?)?.1 != enabled {
        return Err(INVALID.into());
    }
    Ok(out)
}

#[tauri::command]
pub async fn codex_open_instance_config_dir(instance_id: String) -> Result<(), String> {
    let dir = tauri::async_runtime::spawn_blocking(move || {
        super::resolve_instance_base_dir(&instance_id)
    })
    .await
    .map_err(|e| e.to_string())??;
    crate::commands::system::open_local_path(dir.to_string_lossy().into_owned()).await
}

#[tauri::command]
pub async fn codex_config_maintenance_status(instance_id: String) -> Result<Status, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let target = resolve_codex_instance_start_target(&instance_id)?;
        let dir = target.user_data_dir;
        let content = read(&dir.join("config.toml"))?;
        let (provider, websocket) = parse(content.as_deref().unwrap_or_default())
            .ok()
            .and_then(|doc| {
                selection(&doc)
                    .ok()
                    .map(|(id, flag)| (Some(id.to_owned()), Some(flag)))
            })
            .unwrap_or_default();
        let backup_time = match fs::metadata(dir.join(BACKUP)) {
            Ok(meta) => Some(
                meta.modified()
                    .map_err(|e| e.to_string())?
                    .duration_since(UNIX_EPOCH)
                    .map_err(|e| e.to_string())?
                    .as_secs(),
            ),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        };
        Ok(Status {
            name: target.instance_name,
            exists: content.is_some(),
            provider,
            websocket,
            backup_time,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn codex_save_websocket_transport(
    instance_id: String,
    provider: String,
    enabled: bool,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let target = resolve_codex_instance_start_target(&instance_id)?;
        save_websocket(&target.user_data_dir, &provider, enabled)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn save_websocket(dir: &Path, provider: &str, enabled: bool) -> Result<(), String> {
    let _lease = crate::modules::codex_account::try_acquire_profile_mutation_lease(
        dir,
        "websocket-transport",
    )?;
    let path = dir.join("config.toml");
    let content = read(&path)?;
    let chatgpt = provider == "openai"
        && !enabled
        && crate::modules::codex_account::read_official_oauth_identity(dir).is_some();
    let updated = edit(
        content.as_deref().unwrap_or_default(),
        provider,
        enabled,
        chatgpt,
    )?;
    replace(&path, content.as_deref(), Some(&updated))
}

#[tauri::command]
pub async fn codex_apply_config_maintenance(
    instance_id: String,
    action: Maintenance,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let target = resolve_codex_instance_start_target(&instance_id)?;
        apply(&target.user_data_dir, action)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn apply(dir: &Path, action: Maintenance) -> Result<(), String> {
    let _lease = crate::modules::codex_account::try_acquire_profile_mutation_lease(
        dir,
        "config-maintenance",
    )?;
    let path = dir.join("config.toml");
    let backup = dir.join(BACKUP);
    let content = read(&path)?;
    match action {
        Maintenance::Delete => {
            let text = content.as_deref().ok_or(CHANGED)?;
            let previous = read(&backup)?;
            replace(&backup, previous.as_deref(), Some(text))?;
            let marker = dir.join(DELETED_CONFIG);
            if let Err(error) = crate::modules::atomic_write::write_string_atomic(&marker, "1") {
                replace(&backup, Some(text), previous.as_deref())?;
                return Err(error);
            }
            if let Err(error) = replace(&path, Some(text), None) {
                finish_client_initialization(dir);
                replace(&backup, Some(text), previous.as_deref())?;
                return Err(error);
            }
        }
        Maintenance::Undo => {
            let original = read(&backup)?.ok_or(CHANGED)?;
            replace(&path, content.as_deref(), Some(&original))?;
            if let Err(error) = replace(&backup, Some(&original), None) {
                replace(&path, Some(&original), content.as_deref())?;
                return Err(error);
            }
            finish_client_initialization(dir);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_deletion_defers_config_until_successful_launch_or_undo() {
        use crate::modules::codex_config_format::client_initializes_config;
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let config = home.join("config.toml");
        assert!(!client_initializes_config(home));
        fs::write(&config, "model='before'").unwrap();
        apply(home, Maintenance::Delete).unwrap();
        assert!(client_initializes_config(home));
        assert!(!config.exists());
        assert!(client_initializes_config(home));
        finish_client_initialization(home);
        assert!(!client_initializes_config(home));
        assert!(!config.exists());
        apply(home, Maintenance::Undo).unwrap();
        assert_eq!(fs::read_to_string(&config).unwrap(), "model='before'");
        apply(home, Maintenance::Delete).unwrap();
        fs::write(&config, "model='manual'").unwrap();
        assert!(!client_initializes_config(home));
        apply(home, Maintenance::Undo).unwrap();
        assert!(!home.join(DELETED_CONFIG).exists());
    }

    #[test]
    fn launch_defaults_respect_only_explicit_choices_for_the_same_endpoint() {
        use crate::modules::codex_config_format::project_websocket_default;
        let original = "model_provider='test'\n[model_providers.test]\nbase_url='https://a'\nsupports_websockets=true";
        let mut doc = parse(original).unwrap();
        let table = doc["model_providers"]["test"].as_table_mut().unwrap();
        project_websocket_default(table, "https://a", false);
        assert_eq!(table["supports_websockets"].as_bool(), Some(false));
        let mut doc = parse(&edit(original, "test", false, false).unwrap()).unwrap();
        let table = doc["model_providers"]["test"].as_table_mut().unwrap();
        project_websocket_default(table, "https://a", true);
        assert_eq!(table["supports_websockets"].as_bool(), Some(false));
        project_websocket_default(table, "https://b", true);
        assert_eq!(table["supports_websockets"].as_bool(), Some(true));
    }

    #[test]
    fn save_transport_isolated_from_launch_and_reset() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let path = dir.join("config.toml");
        let original = "model_provider='test'\n[model_providers.test]\nsupports_websockets=true";
        fs::write(&path, original).unwrap();
        let lease = crate::modules::codex_account::try_acquire_profile_mutation_lease(
            dir,
            "instance-start",
        )
        .unwrap();
        assert!(save_websocket(dir, "test", false).is_err());
        drop(lease);
        assert_eq!(save_websocket(dir, "other", false).unwrap_err(), CHANGED);
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        for enabled in [false, true] {
            save_websocket(dir, "test", enabled).unwrap();
            let doc = parse(&fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(selection(&doc).unwrap(), ("test", enabled));
        }
        assert!(!dir.join(BACKUP).exists());
        assert!(!dir.join("auth.json").exists());
    }

    #[test]
    fn official_round_trip_preserves_settings_and_explicit_selection() {
        for original in [
            "model = 'gpt-5'\n",
            "model_provider = 'openai'\nmodel = 'gpt-5'\n",
        ] {
            let off = edit(original, "openai", false, true).unwrap();
            let doc = parse(&off).unwrap();
            let (id, enabled) = selection(&doc).unwrap();
            assert!(!enabled);
            let p = &doc["model_providers"][id];
            assert_eq!(
                p["base_url"].as_str(),
                Some("https://chatgpt.com/backend-api/codex")
            );
            assert_eq!(p["requires_openai_auth"].as_bool(), Some(true));
            let on = parse(&edit(&off, id, true, true).unwrap()).unwrap();
            assert_eq!(selection(&on).unwrap(), ("openai", true));
            assert_eq!(
                on.contains_key("model_provider"),
                original.starts_with("model_provider")
            );
            assert_eq!(on["model"].as_str(), Some("gpt-5"));
            assert!(!on.contains_key("model_providers"));
        }
    }
    #[test]
    fn only_active_provider_changes() {
        let s="profile='p'\nmodel_provider='a'\n[profiles.p]\nmodel_provider='b'\n[model_providers.a]\nsupports_websockets=true\n[model_providers.b]\nbase_url='http://localhost:8888'\n";
        let on = edit(s, "b", true, false).unwrap();
        let doc = parse(&edit(&on, "b", false, false).unwrap()).unwrap();
        assert_eq!(selection(&doc).unwrap(), ("b", false));
        assert_eq!(
            doc["model_providers"]["a"]["supports_websockets"].as_bool(),
            Some(true)
        );
        assert_eq!(
            doc["model_providers"]["b"]["base_url"].as_str(),
            Some("http://localhost:8888")
        );
        assert!(edit(s, "a", false, false).is_err());
        assert!(edit(
            "[model_providers.cockpit_chatgpt_http]\nname='mine'",
            "openai",
            false,
            true
        )
        .is_err());
    }
    #[test]
    fn reset_broken_config_and_undo_are_isolated() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        fs::write(home.join("auth.json"), "untouched").unwrap();
        let file = home.join("config.toml");
        fs::write(home.join("history.jsonl"), "conversation").unwrap();
        assert_eq!(apply(home, Maintenance::Undo).unwrap_err(), CHANGED);
        for original in ["[broken", "model='new'\n[mcp_servers.demo]\ncommand='demo'"] {
            fs::write(&file, original).unwrap();
            apply(home, Maintenance::Delete).unwrap();
            assert!(!file.exists());
            assert_eq!(apply(home, Maintenance::Delete).unwrap_err(), CHANGED);
            assert_eq!(fs::read_to_string(home.join(BACKUP)).unwrap(), original);
            if original.starts_with("model") {
                fs::write(&file, "model='later'").unwrap();
            }
            apply(home, Maintenance::Undo).unwrap();
            assert_eq!(fs::read_to_string(&file).unwrap(), original);
            assert!(!home.join(BACKUP).exists());
        }
        assert_eq!(
            fs::read_to_string(home.join("auth.json")).unwrap(),
            "untouched"
        );
        assert_eq!(
            fs::read_to_string(home.join("history.jsonl")).unwrap(),
            "conversation"
        );
    }

    #[test]
    fn reset_requires_successful_backup_and_keeps_only_the_latest() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let file = home.join("config.toml");
        fs::write(&file, "old").unwrap();
        fs::create_dir(home.join(BACKUP)).unwrap();
        assert!(apply(home, Maintenance::Delete).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "old");
        fs::remove_dir(home.join(BACKUP)).unwrap();
        apply(home, Maintenance::Delete).unwrap();
        fs::write(&file, "new").unwrap();
        let lease = crate::modules::codex_account::try_acquire_profile_mutation_lease(
            home,
            "instance-start",
        )
        .unwrap();
        assert!(apply(home, Maintenance::Delete).is_err());
        assert!(apply(home, Maintenance::Undo).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "new");
        assert_eq!(fs::read_to_string(home.join(BACKUP)).unwrap(), "old");
        drop(lease);
        apply(home, Maintenance::Delete).unwrap();
        apply(home, Maintenance::Undo).unwrap();
        assert_eq!(fs::read_to_string(file).unwrap(), "new");
    }
}
