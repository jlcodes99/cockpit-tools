//! MCP JSON/JSONC dialects. Keep opt-out lists and non-portable client fields local.
use super::{
    apply_spec_to_json_object, json_spec_from_value, ExtensionClientTarget, McpServerSpec,
};
use crate::modules::client_extensions::{config_file::JsonFile, library};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Clone, Copy)]
pub(super) enum Edit<'a> {
    Write(&'a McpServerSpec),
    Set(bool),
    Remove,
}

pub(super) struct Config<'a> {
    key: &'a str,
    file: JsonFile,
    // Some clients only have a per-project toggle, or no portable off flag.
    // Save the exact native entry before taking it out of the global file.
    paused: Option<JsonFile>,
    copilot_settings: Option<JsonFile>,
}

fn group(key: &str) -> &'static [&'static str] {
    match key {
        "zcode" => &["mcp", "servers"],
        "vscode" => &["servers"],
        "zed" => &["context_servers"],
        _ => &["mcpServers"],
    }
}

fn descend<'a>(
    mut value: &'a mut Value,
    keys: &[&str],
) -> Result<&'a mut Map<String, Value>, String> {
    for k in keys {
        value = value
            .as_object_mut()
            .ok_or("JSON object expected")?
            .entry(*k)
            .or_insert_with(|| json!({}));
    }
    value
        .as_object_mut()
        .ok_or_else(|| format!("{}: JSON object expected", keys.join(".")))
}

fn is_connector(v: &Value) -> bool {
    v.get("managedBy").and_then(Value::as_str) == Some("connector")
}

pub(super) fn needs_local_copy(key: &str) -> bool {
    matches!(
        key,
        "claude_code"
            | "claude_desktop"
            | "cursor"
            | "vscode"
            | "trae"
            | "trae_cn"
            | "trae_solo"
            | "trae_solo_cn"
            | "zed"
    )
}

impl<'a> Config<'a> {
    pub fn load(target: &'a ExtensionClientTarget) -> Result<Self, String> {
        let key = target.platform_key.as_str();
        let path = Path::new(target.mcp_config_path.as_deref().ok_or("MCP path")?);
        let paused = if needs_local_copy(key) {
            let hash = Sha256::digest(path.to_string_lossy().as_bytes());
            Some(JsonFile::load(
                &library::root()?
                    .join("disabled")
                    .join(format!("{hash:x}.json")),
                false,
            )?)
        } else {
            None
        };
        let copilot_settings = if key == "copilot_cli" {
            Some(JsonFile::load(&path.with_file_name("settings.json"), true)?)
        } else {
            None
        };
        let file = JsonFile::load(
            path,
            matches!(
                key,
                "vscode"
                    | "zed"
                    | "cursor"
                    | "qoder"
                    | "qoder_cn"
                    | "copilot_cli"
                    | "codebuddy"
                    | "trae"
                    | "trae_cn"
                    | "trae_solo"
                    | "trae_solo_cn"
            ),
        )?;
        Ok(Self {
            key,
            file,
            paused,
            copilot_settings,
        })
    }

    fn disabled_list(&self) -> Result<&[Value], String> {
        let list = match self.key {
            "gemini_cli" => self.file.value.pointer("/mcp/excluded"),
            "codebuddy" => self.file.value.get("disabledMcpServers"),
            "copilot_cli" => self
                .copilot_settings
                .as_ref()
                .and_then(|s| s.value.get("disabledMcpServers")),
            _ => None,
        };
        match list {
            None => Ok(&[]),
            Some(Value::Array(a)) => Ok(a),
            _ => Err("MCP: invalid disabled list".into()),
        }
    }

    fn update_list(&mut self, id: &str, disabled: bool) -> Result<(), String> {
        let list = self.disabled_list()?;
        if list.iter().any(|v| v.as_str() == Some(id)) == disabled {
            return Ok(());
        }
        let mut new = list.to_vec();
        if disabled {
            new.push(json!(id))
        } else {
            new.retain(|v| v.as_str() != Some(id))
        }
        let names = Value::Array(new);
        match self.key {
            "gemini_cli" => {
                descend(&mut self.file.value, &["mcp"])?.insert("excluded".into(), names);
            }
            "codebuddy" => self.file.value["disabledMcpServers"] = names,
            "copilot_cli" => {
                self.copilot_settings.as_mut().ok_or("settings.json")?.value["disabledMcpServers"] =
                    names
            }
            _ => {}
        }
        Ok(())
    }

    fn servers(&self) -> Result<Option<&Map<String, Value>>, String> {
        let mut root = &self.file.value;
        for k in group(self.key) {
            let Some(next) = root.get(k) else {
                return Ok(None);
            };
            if !next.is_object() {
                return Err(format!(
                    "{}: JSON object expected",
                    group(self.key).join(".")
                ));
            }
            root = next;
        }
        Ok(root.as_object())
    }

    pub fn read(&self) -> Result<Vec<(String, McpServerSpec)>, String> {
        let mut out = Vec::new();
        let list = self.disabled_list()?;
        let active = self.servers()?;
        for (map, paused) in [
            (active, false),
            (self.paused.as_ref().and_then(|f| f.value.as_object()), true),
        ] {
            for (id, server) in map.into_iter().flatten() {
                if is_connector(server) || (paused && active.is_some_and(|a| a.contains_key(id))) {
                    continue;
                }
                let mut spec = json_spec_from_value(server);
                if self.key == "gemini_cli"
                    && server.get("url").is_some()
                    && server.get("httpUrl").is_none()
                {
                    spec.transport = "sse".into();
                }
                spec.disabled |= paused || list.iter().any(|x| x.as_str() == Some(id));
                out.push((id.clone(), spec));
            }
        }
        Ok(out)
    }

    pub fn edit(mut self, id: &str, edit: Edit<'_>) -> Result<(), String> {
        let key = self.key;
        let live = self.servers()?.and_then(|m| m.get(id));
        let saved = self.paused.as_ref().and_then(|p| p.value.get(id));
        let existed = live.is_some();
        let old = live.or(saved);
        if old.is_some_and(is_connector) {
            return Err(format!("{id}: managedBy connector"));
        }
        if !matches!(edit, Edit::Write(_)) && old.is_none() {
            return Err(format!("{id}: MCP entry missing"));
        }
        if matches!(edit, Edit::Remove) {
            if existed {
                descend(&mut self.file.value, group(key))?.remove(id);
            }
            self.update_list(id, false)?;
            self.file.save()?;
        } else {
            let mut next = old.cloned().unwrap_or_else(|| json!({}));
            let fields = next
                .as_object_mut()
                .ok_or_else(|| format!("{id}: JSON object expected"))?;
            let disabled = match edit {
                Edit::Write(spec) => {
                    write_transport(key, id, fields, spec)?;
                    spec.disabled
                }
                Edit::Set(on) => !on,
                Edit::Remove => unreachable!(),
            };
            if disabled && self.paused.is_some() {
                let paused = self.paused.as_mut().unwrap();
                paused.value[id] = next;
                paused.save()?;
                if existed {
                    descend(&mut self.file.value, group(key))?.remove(id);
                }
                return self.file.save();
            }
            match key {
                "t3code" | "zcode" | "minimaxcode" => {
                    fields.insert("enabled".into(), json!(!disabled));
                    fields.remove("disabled");
                }
                "codebuddy" | "gemini_cli" | "copilot_cli" => {
                    self.update_list(id, disabled)?;
                    fields.remove("disabled");
                    if fields.get("enabled") == Some(&Value::Bool(false)) {
                        fields.remove("enabled");
                    }
                }
                _ => super::apply_json_disabled(fields, disabled),
            }
            descend(&mut self.file.value, group(key))?.insert(id.to_owned(), next);
            self.file.save()?;
        }
        if let Some(p) = &mut self.paused {
            if let Some(map) = p.value.as_object_mut() {
                map.remove(id);
            }
            p.save()?;
        }
        if let Some(config) = self.copilot_settings {
            config.save()?;
        }
        Ok(())
    }
}

fn write_transport(
    key: &str,
    id: &str,
    obj: &mut Map<String, Value>,
    spec: &McpServerSpec,
) -> Result<(), String> {
    if key == "t3code"
        && (id.len() > 48
            || !id.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
            || !id
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_')
            || matches!(id, "t3-code" | "t3-code-direct"))
    {
        return Err("T3 Code: [a-z][a-z0-9_-]{0,47}, reserved: t3-code, t3-code-direct".into());
    }
    let transport = spec.transport.as_str();
    apply_spec_to_json_object(obj, spec);
    if let Some(url) = &spec.url {
        let url_key = match key {
            "gemini_cli" if transport == "http" => "httpUrl",
            "antigravity" | "ag_legacy_config" | "windsurf" => "serverUrl",
            "gemini_cli" => "url",
            _ if obj.contains_key("serverUrl") => "serverUrl",
            _ if obj.contains_key("httpUrl") => "httpUrl",
            _ => "url",
        };
        for existing in ["url", "serverUrl", "httpUrl"] {
            obj.remove(existing);
        }
        obj.insert(url_key.to_owned(), json!(url));
    }
    let ty = match (key, transport) {
        ("copilot_cli", "stdio") => "local",
        ("qoder" | "qoder_cn", "http") => "streamable-http",
        _ => transport,
    };
    if key == "copilot_cli" {
        obj.entry("tools").or_insert_with(|| json!(["*"]));
    }
    if obj.contains_key("transport") {
        obj.insert("transport".into(), json!(ty));
    }
    if obj.contains_key("type")
        || matches!(
            key,
            "claude_code"
                | "vscode"
                | "workbuddy"
                | "workbuddy_ai"
                | "codebuddy"
                | "qoder"
                | "qoder_cn"
                | "zcode"
                | "copilot_cli"
        )
        || (transport == "sse" && key != "gemini_cli")
    {
        obj.insert("type".into(), json!(ty));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disabling_without_native_flag_moves_only_one_server_and_retains_full_raw_config() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("mcp.json");
        let store = tmp.path().join("private/paused.json");
        let original = json!({"servers":{"docs":{"command":"test","inputs":[1],"tools":["only"]},"other":{"command":"keep"}},"inputs":["x"]});
        std::fs::write(&file, original.to_string()).unwrap();
        let open = || Config {
            key: "vscode",
            file: JsonFile::load(&file, true).unwrap(),
            paused: Some(JsonFile::load(&store, false).unwrap()),
            copilot_settings: None,
        };
        open().edit("docs", Edit::Set(false)).unwrap();
        let paused = open();
        assert_eq!(
            paused.file.value["servers"]["other"],
            original["servers"]["other"]
        );
        assert!(paused.file.value["servers"].get("docs").is_none());
        assert!(paused
            .read()
            .unwrap()
            .iter()
            .any(|(k, v)| k == "docs" && v.disabled));
        paused.edit("docs", Edit::Set(true)).unwrap();
        assert_eq!(open().file.value, original);
        assert!(open().paused.unwrap().value.get("docs").is_none());
        open().edit("docs", Edit::Set(false)).unwrap();
        open().edit("docs", Edit::Remove).unwrap();
        assert!(open().read().unwrap().iter().all(|(k, _)| k != "docs"));
    }
}
