use super::{
    apikey_fun_links::resolve, atomic_write, claude_account, claude_instance, codex_instance,
};
use std::path::{Path, PathBuf};

fn update(
    path: &Path,
    edit: impl FnOnce(&str) -> Result<Option<String>, String>,
) -> Result<(), String> {
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(());
    }
    let old = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    if let Some(next) = edit(&old)? {
        if next != old
            && !atomic_write::replace_private_string_if_matches(path, Some(&old), Some(&next))?
        {
            return Err("Client settings changed during migration".into());
        }
    }
    Ok(())
}

fn codex(raw: &str) -> Result<Option<String>, String> {
    if !raw.contains("base_url") {
        return Ok(None);
    }
    let mut doc = raw
        .parse::<toml_edit::Document>()
        .map_err(|_| "Cannot parse Codex config")?;
    let mut changed = false;
    if let Some(providers) = doc
        .get_mut("model_providers")
        .and_then(|p| p.as_table_like_mut())
    {
        for (_, provider) in providers.iter_mut() {
            if let Some(field) = provider.get_mut("base_url") {
                if let Some(next) = field.as_str().and_then(resolve) {
                    if field.as_str() != Some(next.as_str()) {
                        let mut value = toml_edit::Value::from(next);
                        if let Some(old) = field.as_value() {
                            *value.decor_mut() = old.decor().clone();
                        }
                        *field = toml_edit::Item::Value(value);
                        changed = true;
                    }
                }
            }
        }
    }
    Ok(changed.then(|| doc.to_string()))
}

fn claude(raw: &str, pointer: &str) -> Result<Option<String>, String> {
    if !raw.contains(pointer.rsplit('/').next().unwrap_or_default()) {
        return Ok(None);
    }
    let mut doc: serde_json::Value =
        serde_json::from_str(raw).map_err(|_| "Cannot parse Claude settings")?;
    let Some(field) = doc.pointer_mut(pointer) else {
        return Ok(None);
    };
    let Some(next) = field.as_str().and_then(resolve) else {
        return Ok(None);
    };
    if field.as_str() == Some(next.as_str()) {
        return Ok(None);
    }
    *field = next.into();
    Ok(Some(
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?,
    ))
}

fn gemini(raw: &str) -> Result<Option<String>, String> {
    let mut out = String::new();
    for line in raw.split_inclusive('\n') {
        if let Some((key, value)) = line.split_once('=') {
            if key.trim() == "GOOGLE_GEMINI_BASE_URL" {
                let endpoint = value.trim().trim_matches(['"', '\'']);
                if let Some(next) = resolve(endpoint) {
                    out.push_str(&line.replacen(endpoint, &next, 1));
                    continue;
                }
            }
        }
        out.push_str(line);
    }
    Ok((out != raw).then_some(out))
}

pub fn migrate_clients() -> Result<(), String> {
    let mut files = vec![codex_instance::get_default_codex_home()?];
    files.extend(
        codex_instance::load_instance_store()?
            .instances
            .into_iter()
            .map(|i| PathBuf::from(i.user_data_dir))
            .filter(|p| p.is_absolute()),
    );
    let mut failed = None;
    let mut check = |result: Result<(), String>| {
        if let Err(e) = result {
            failed = Some(e)
        }
    };
    for dir in files {
        check(update(&dir.join("config.toml"), codex));
    }
    let mut dirs = vec![claude_account::get_default_claude_code_config_dir()?];
    dirs.extend(
        claude_instance::load_instance_store()?
            .instances
            .into_iter()
            .map(|i| PathBuf::from(i.user_data_dir))
            .filter(|p| p.is_absolute()),
    );
    for dir in dirs {
        check(update(&dir.join("settings.json"), |s| {
            claude(s, "/env/ANTHROPIC_BASE_URL")
        }));
    }
    check(update(
        &super::apikey_fun_gemini_cli::gemini_dir()?.join(".env"),
        gemini,
    ));
    for path in claude_account::relay_gateway_paths()? {
        check(update(&path, |s| claude(s, "/inferenceGatewayBaseUrl")));
    }
    failed.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edits_only_route_fields_and_keeps_credentials() {
        let config="[model_providers.partner]\nbase_url = \"https://slb.apikey.fan/v1\" # selected\n[model_providers.custom]\nbase_url = \"https://example.org/v1\"\n";
        let migrated = codex(config).unwrap().unwrap();
        assert_eq!(migrated, config.replace("slb.apikey.fan", "slb.api.tm"));
        assert!(codex(&migrated).unwrap().is_none());
        let env = "GOOGLE_GEMINI_BASE_URL=\"https://api.apikey.fun\"\r\nGEMINI_API_KEY=keep\r\n";
        assert_eq!(
            gemini(env).unwrap().unwrap(),
            env.replace("api.apikey.fun", "ai.api.tm")
        );
        let data = r#"{"env":{"ANTHROPIC_BASE_URL":"https://api.apikey.fan","ANTHROPIC_API_KEY":"keep"},"inferenceGatewayBaseUrl":"https://slb.apikey.fan"}"#;
        let new = claude(data, "/env/ANTHROPIC_BASE_URL").unwrap().unwrap();
        let new = claude(&new, "/inferenceGatewayBaseUrl").unwrap().unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&new).unwrap();
        assert_eq!(parsed["env"]["ANTHROPIC_API_KEY"], "keep");
        assert_eq!(parsed["env"]["ANTHROPIC_BASE_URL"], "https://ai.api.tm");
        assert_eq!(parsed["inferenceGatewayBaseUrl"], "https://slb.api.tm");
    }
}
