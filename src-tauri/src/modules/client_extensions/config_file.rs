//! Update the native file in place, retaining JSONC comments, unrelated fields and
//! the user's symlink. Recheck the original bytes under Cockpit’s shared file lock.
use crate::modules::atomic_write;
use jsonc_parser::{
    cst::{CstInputValue, CstObject, CstRootNode},
    ParseOptions,
};
use serde_json::{Map, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(super) struct Source {
    path: PathBuf,
    original: Option<String>,
}

impl Source {
    pub fn load(path: &Path) -> Result<Self, String> {
        let path = match fs::symlink_metadata(path) {
            Ok(m) if m.is_symlink() => {
                fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?
            }
            _ => path.to_owned(),
        };
        let original = match fs::read_to_string(&path) {
            Ok(s) => Some(s),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        Ok(Self { path, original })
    }

    pub fn text(&self) -> &str {
        self.original.as_deref().unwrap_or_default()
    }

    pub fn commit(&self, next: &str) -> Result<(), String> {
        if !atomic_write::replace_private_string_if_matches(
            &self.path,
            self.original.as_deref(),
            Some(next),
        )? {
            return Err(format!("{}: file changed", self.path.display()));
        }
        Ok(())
    }
}

fn options() -> ParseOptions {
    ParseOptions {
        allow_comments: true,
        allow_trailing_commas: true,
        allow_loose_object_property_names: false,
        allow_missing_commas: false,
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    }
}

fn parse(text: &str, jsonc: bool) -> Result<Value, String> {
    if text.trim().is_empty() {
        return Ok(Value::Object(Map::new()));
    }
    let value: Value = if jsonc {
        jsonc_parser::parse_to_serde_value(text, &options()).map_err(|e| e.to_string())?
    } else {
        serde_json::from_str(text).map_err(|e| e.to_string())?
    };
    if !value.is_object() {
        return Err("JSON object expected".into());
    }
    Ok(value)
}

pub(super) struct JsonFile {
    source: Source,
    initial: Value,
    jsonc: bool,
    pub value: Value,
}

impl JsonFile {
    pub fn load(path: &Path, jsonc: bool) -> Result<Self, String> {
        let source = Source::load(path)?;
        let value = parse(source.text(), jsonc).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self {
            source,
            initial: value.clone(),
            jsonc,
            value,
        })
    }

    pub fn save(&self) -> Result<(), String> {
        if self.initial == self.value {
            return Ok(());
        }
        let rendered = if !self.jsonc || self.source.text().trim().is_empty() {
            serde_json::to_string_pretty(&self.value).map_err(|e| e.to_string())? + "\n"
        } else {
            let tree =
                CstRootNode::parse(self.source.text(), &options()).map_err(|e| e.to_string())?;
            let root = tree.object_value().ok_or("JSON object expected")?;
            update_object(
                &root,
                self.initial.as_object().unwrap(),
                self.value.as_object().ok_or("JSON object expected")?,
            );
            tree.to_string()
        };
        // A duplicate JSONC key or ambiguous edit must never report success.
        if parse(&rendered, self.jsonc)? != self.value {
            return Err(format!("{}: JSON mismatch", self.source.path.display()));
        }
        self.source.commit(&rendered)
    }
}

fn input(v: &Value) -> CstInputValue {
    match v {
        Value::Null => CstInputValue::Null,
        Value::Bool(b) => CstInputValue::Bool(*b),
        Value::Number(n) => CstInputValue::Number(n.to_string()),
        Value::String(s) => CstInputValue::String(s.clone()),
        Value::Array(a) => CstInputValue::Array(a.iter().map(input).collect()),
        Value::Object(o) => {
            CstInputValue::Object(o.iter().map(|(k, v)| (k.clone(), input(v))).collect())
        }
    }
}

fn update_object(node: &CstObject, old: &Map<String, Value>, new: &Map<String, Value>) {
    for key in old.keys().filter(|k| !new.contains_key(*k)) {
        if let Some(prop) = node.get(key) {
            prop.remove();
        }
    }
    for (key, value) in new {
        if old.get(key) == Some(value) {
            continue;
        }
        if let Some(prop) = node.get(key) {
            if let (Some(child), Some(from), Some(to)) = (
                prop.object_value(),
                old.get(key).and_then(Value::as_object),
                value.as_object(),
            ) {
                update_object(&child, from, to);
            } else {
                prop.set_value(input(value));
            }
        } else {
            node.append(key, input(value));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_native_edits_never_overwrite_newer_data() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.json");
        let mut config = JsonFile::load(&path, true).unwrap();
        config.value["mcpServers"] = serde_json::json!({});
        fs::write(&path, "{\"theme\": 1}").unwrap();
        assert!(config.save().is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"theme\": 1}");
    }
    #[cfg(unix)]
    #[test]
    fn comments_and_config_symlink_are_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real.json");
        let path = dir.path().join("settings.json");
        fs::write(&real,"{\n// theme\n\"color\":1,\n\"servers\":{\"a\":{\"args\":[],/* local */\"enabled\":true,},},\n}").unwrap();
        std::os::unix::fs::symlink(&real, &path).unwrap();
        let mut file = JsonFile::load(&path, true).unwrap();
        file.value["servers"]["a"]["enabled"] = Value::Bool(false);
        file.value["servers"]["new"] = serde_json::json!({"command":"x"});
        file.save().unwrap();
        assert!(path.is_symlink());
        let s = fs::read_to_string(real).unwrap();
        assert!(s.contains("// theme") && s.contains("/* local */"));
        assert_eq!(
            JsonFile::load(&path, true).unwrap().value["servers"]["a"]["enabled"],
            false
        );
    }
}
