use super::resolve_codex_instance_start_target;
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
    Reset,
    Undo,
    Websocket { provider: String, enabled: bool },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    name: String,
    exists: bool,
    provider: Option<String>,
    websocket: Option<bool>,
    backup_time: Option<u64>,
    cli: bool,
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
        doc["model_providers"][provider]
            .as_table_like_mut()
            .ok_or(INVALID)?
            .insert("supports_websockets", value(enabled));
    }
    let out = doc.to_string();
    if selection(&parse(&out)?)?.1 != enabled {
        return Err(INVALID.into());
    }
    Ok(out)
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
            cli: target.launch_mode == crate::models::InstanceLaunchMode::Cli,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

// Called under the instance launch lease, after shutdown and before any profile writes.
pub fn begin(dir: &Path, action: Option<&Maintenance>) -> Result<(), String> {
    let Some(action) = action else { return Ok(()) };
    let path = dir.join("config.toml");
    let backup = dir.join(BACKUP);
    let content = read(&path)?;
    match action {
        Maintenance::Reset => {
            let text = content.as_deref().ok_or(CHANGED)?;
            let previous = read(&backup)?;
            replace(&backup, previous.as_deref(), Some(text))?;
            if let Err(error) = replace(&path, Some(text), None) {
                replace(&backup, Some(text), previous.as_deref())?;
                return Err(error);
            }
        }
        Maintenance::Undo => {
            read(&backup)?.ok_or(CHANGED)?;
        }
        Maintenance::Websocket { provider, enabled } => {
            edit(
                content.as_deref().unwrap_or_default(),
                provider,
                *enabled,
                true,
            )?;
        }
    }
    Ok(())
}

// Apply after the launcher's provider projection, before history visibility repair.
pub fn finish(dir: &Path, action: Option<&Maintenance>) -> Result<(), String> {
    let Some(action) = action else { return Ok(()) };
    let path = dir.join("config.toml");
    let content = read(&path)?;
    let text = content.as_deref().unwrap_or_default();
    match action {
        Maintenance::Reset => {
            // A managed gateway needs the freshly generated route. Never restore old settings.
            if selection(&parse(text)?)?.0 == "openai"
                && !parse(text)?.contains_key("openai_base_url")
            {
                replace(&path, content.as_deref(), None)?;
            }
        }
        Maintenance::Undo => {
            let backup = dir.join(BACKUP);
            let original = read(&backup)?.ok_or(CHANGED)?;
            replace(&path, content.as_deref(), Some(&original))?;
            replace(&backup, Some(&original), None)?;
        }
        Maintenance::Websocket { provider, enabled } => {
            let chatgpt =
                crate::modules::codex_account::read_official_oauth_identity(dir).is_some();
            let updated = edit(text, provider, *enabled, chatgpt)?;
            replace(&path, content.as_deref(), Some(&updated))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let reset = Some(&Maintenance::Reset);
        let undo = Some(&Maintenance::Undo);
        assert!(begin(home, undo).is_err());
        for original in ["[broken", "model='new'"] {
            fs::write(&file, original).unwrap();
            begin(home, reset).unwrap();
            assert!(begin(home, reset).is_err());
            fs::write(&file, "model='injected'").unwrap();
            finish(home, reset).unwrap();
            assert!(!file.exists());
            assert_eq!(fs::read_to_string(home.join(BACKUP)).unwrap(), original);
            begin(home, undo).unwrap();
            finish(home, undo).unwrap();
            assert_eq!(fs::read_to_string(&file).unwrap(), original);
            assert!(!home.join(BACKUP).exists());
        }
        assert_eq!(
            fs::read_to_string(home.join("auth.json")).unwrap(),
            "untouched"
        );
    }
    #[test]
    fn reset_preserves_new_gateway_and_failed_backup_keeps_original() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let file = home.join("config.toml");
        fs::write(&file, "old").unwrap();
        fs::create_dir(home.join(BACKUP)).unwrap();
        assert!(begin(home, Some(&Maintenance::Reset)).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "old");
        fs::remove_dir(home.join(BACKUP)).unwrap();
        begin(home, Some(&Maintenance::Reset)).unwrap();
        let managed = "model_provider='local'\n[model_providers.local]\nsupports_websockets=true";
        fs::write(&file, managed).unwrap();
        finish(home, Some(&Maintenance::Reset)).unwrap();
        assert_eq!(fs::read_to_string(file).unwrap(), managed);
    }
}
