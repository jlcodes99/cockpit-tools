use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::models::orca::OrcaLocalImportResult;
use crate::modules::{claude_account, codex_account};

use super::paths_and_process::{default_user_data_dir, ORCA_DATA_FILE};

fn collect_orca_codex_homes(user_data_dir: &Path) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut homes = Vec::new();

    let codex_root = user_data_dir.join("codex-accounts");
    if let Ok(entries) = fs::read_dir(&codex_root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && path.join("auth.json").is_file() && seen.insert(path.clone()) {
                homes.push(path);
            }
        }
    }

    let data_file = user_data_dir.join(ORCA_DATA_FILE);
    if let Ok(raw) = fs::read_to_string(&data_file) {
        if let Ok(doc) = serde_json::from_str::<Value>(&raw) {
            if let Some(items) = doc
                .get("settings")
                .and_then(|s| s.get("codexManagedAccounts"))
                .and_then(Value::as_array)
            {
                for item in items {
                    if let Some(home_str) = item.get("managedHomePath").and_then(Value::as_str) {
                        let p = PathBuf::from(home_str.trim());
                        if p.is_dir() && p.join("auth.json").is_file() && seen.insert(p.clone()) {
                            homes.push(p);
                        }
                    }
                }
            }
        }
    }

    homes
}

fn collect_orca_claude_homes(user_data_dir: &Path) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut homes = Vec::new();

    let claude_root = user_data_dir.join("claude-profiles");
    if let Ok(entries) = fs::read_dir(&claude_root) {
        for entry in entries.flatten() {
            let dir = entry.path();
            let candidate = if dir.join("home").is_dir() {
                dir.join("home")
            } else {
                dir
            };
            if candidate.is_dir() && seen.insert(candidate.clone()) {
                homes.push(candidate);
            }
        }
    }

    homes
}

pub fn import_accounts_from_local_orca() -> Result<OrcaLocalImportResult, String> {
    let user_data_dir = default_user_data_dir()?;
    import_accounts_from_orca_dir(&user_data_dir)
}

pub fn import_accounts_from_orca_dir(user_data_dir: &Path) -> Result<OrcaLocalImportResult, String> {
    let mut result = OrcaLocalImportResult::default();
    if !user_data_dir.exists() {
        return Ok(result);
    }

    let existing_codex_ids: HashSet<String> = codex_account::list_accounts()
        .into_iter()
        .map(|acc| acc.id)
        .collect();

    for home in collect_orca_codex_homes(user_data_dir) {
        match codex_account::import_from_local_at(&home) {
            Ok(imported) => {
                if existing_codex_ids.contains(&imported.id) {
                    result.skipped_codex_count += 1;
                } else {
                    result.imported_codex_count += 1;
                }
            }
            Err(err) => {
                result
                    .errors
                    .push(format!("Codex ({}): {err}", home.display()));
            }
        }
    }

    let existing_claude_ids: HashSet<String> = claude_account::list_accounts()
        .into_iter()
        .map(|acc| acc.id)
        .collect();

    for home in collect_orca_claude_homes(user_data_dir) {
        match claude_account::import_cli_from_config_dir(&home) {
            Ok(imported) => {
                if existing_claude_ids.contains(&imported.id) {
                    result.skipped_claude_count += 1;
                } else {
                    result.imported_claude_count += 1;
                }
            }
            Err(_) => {
                // Fallback: inspect settings.json for API Key / third-party provider credentials
                let settings_path = home.join("settings.json");
                if let Ok(raw) = fs::read_to_string(&settings_path) {
                    if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                        let env_obj = val.get("env").and_then(Value::as_object);
                        let token = env_obj
                            .and_then(|e| {
                                e.get("ANTHROPIC_AUTH_TOKEN")
                                    .or_else(|| e.get("ANTHROPIC_API_KEY"))
                            })
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty());
                        let base_url = env_obj
                            .and_then(|e| e.get("ANTHROPIC_BASE_URL"))
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string);
                        if let Some(api_key) = token {
                            let provider_cfg = claude_account::ClaudeApiKeyProviderConfig {
                                api_base_url: base_url,
                                api_provider_id: None,
                                api_provider_name: Some("Orca Imported".to_string()),
                                api_provider_source_tag: None,
                                api_provider_website: None,
                                api_provider_api_key_url: None,
                                api_key_field: None,
                                api_model_catalog: None,
                                api_extra_env: None,
                            };
                            match claude_account::import_api_key(api_key, None, provider_cfg) {
                                Ok(imported) => {
                                    if existing_claude_ids.contains(&imported.id) {
                                        result.skipped_claude_count += 1;
                                    } else {
                                        result.imported_claude_count += 1;
                                    }
                                }
                                Err(err) => {
                                    result
                                        .errors
                                        .push(format!("Claude ({}): {err}", home.display()));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn collects_and_deduplicates_orca_codex_and_claude_homes() {
        let temp = tempfile::tempdir().expect("tempdir");
        let user_data = temp.path().join("orca-data");
        let managed_codex = user_data.join("codex-accounts/acc-1");
        let external_codex = temp.path().join("external-codex-home");
        let invalid_codex = user_data.join("codex-accounts/empty-dir");
        fs::create_dir_all(&managed_codex).unwrap();
        fs::create_dir_all(&external_codex).unwrap();
        fs::create_dir_all(&invalid_codex).unwrap();
        fs::write(managed_codex.join("auth.json"), "{}").unwrap();
        fs::write(external_codex.join("auth.json"), "{}").unwrap();

        let orca_doc = json!({
            "settings": {
                "codexManagedAccounts": [
                    { "id": "acc-1", "managedHomePath": managed_codex.to_string_lossy() },
                    { "id": "acc-2", "managedHomePath": external_codex.to_string_lossy() }
                ]
            }
        });
        fs::write(
            user_data.join(ORCA_DATA_FILE),
            serde_json::to_string(&orca_doc).unwrap(),
        )
        .unwrap();

        let codex_homes = collect_orca_codex_homes(&user_data);
        assert_eq!(codex_homes.len(), 2);
        assert!(codex_homes.contains(&managed_codex));
        assert!(codex_homes.contains(&external_codex));

        let claude_nested = user_data.join("claude-profiles/prof-a/home");
        let claude_flat = user_data.join("claude-profiles/prof-b");
        fs::create_dir_all(&claude_nested).unwrap();
        fs::create_dir_all(&claude_flat).unwrap();
        fs::write(claude_nested.join("settings.json"), "{}").unwrap();
        fs::write(claude_flat.join("settings.json"), "{}").unwrap();

        let claude_homes = collect_orca_claude_homes(&user_data);
        assert_eq!(claude_homes.len(), 2);
        assert!(claude_homes.contains(&claude_nested));
        assert!(claude_homes.contains(&claude_flat));
    }
}
