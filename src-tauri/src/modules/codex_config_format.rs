use std::fs;
use std::path::Path;

use toml_edit::Document;

const CODEX_FEATURES_KEY: &str = "features";
const CODEX_MODEL_KEY: &str = "model";
const CODEX_MODEL_PROVIDER_KEY: &str = "model_provider";
const CODEX_MODEL_CATALOG_JSON_KEY: &str = "model_catalog_json";
const CODEX_PROJECTS_TABLE_PREFIX: &str = "[projects.";
const UTF8_BOM: char = '\u{feff}';

#[cfg(target_os = "windows")]
fn clear_windows_config_file_attributes(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }

    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{
        GetFileAttributesW, SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_READONLY,
        FILE_ATTRIBUTE_SYSTEM, FILE_FLAGS_AND_ATTRIBUTES, INVALID_FILE_ATTRIBUTES,
    };

    let wide_path = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let attributes = unsafe { GetFileAttributesW(PCWSTR(wide_path.as_ptr())) };
    if attributes == INVALID_FILE_ATTRIBUTES {
        return Err(format!(
            "读取 Codex config.toml 文件属性失败: {}",
            path.display()
        ));
    }

    let protected_attributes =
        FILE_ATTRIBUTE_READONLY.0 | FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0;
    let next_attributes = attributes & !protected_attributes;
    if next_attributes == attributes {
        return Ok(());
    }

    unsafe {
        SetFileAttributesW(
            PCWSTR(wide_path.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(next_attributes),
        )
    }
    .map_err(|error| {
        format!(
            "清理 Codex config.toml 文件属性失败: path={}, error={}",
            path.display(),
            error
        )
    })?;
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn clear_windows_config_file_attributes(_path: &Path) -> Result<(), String> {
    Ok(())
}

pub fn prepare_codex_config_file_for_write(path: &Path) -> Result<(), String> {
    clear_windows_config_file_attributes(path)
}

pub fn normalize_config_toml_spacing(content: &str) -> String {
    let mut normalized = String::with_capacity(content.len());
    let mut blank_line_count = 0usize;

    for line in content.lines() {
        if line.trim().is_empty() {
            blank_line_count += 1;
            if blank_line_count <= 1 {
                normalized.push('\n');
            }
            continue;
        }

        blank_line_count = 0;
        normalized.push_str(line);
        normalized.push('\n');
    }

    normalized
}

pub fn codex_config_doc_to_string(doc: &mut Document) -> String {
    normalize_config_toml_spacing(&doc.to_string())
}

pub fn write_codex_config_toml_atomic(path: &Path, content: &str) -> Result<(), String> {
    prepare_codex_config_file_for_write(path)?;
    crate::modules::atomic_write::write_string_atomic(path, content)
}

fn sibling_config_backup_path(path: &Path) -> Option<std::path::PathBuf> {
    let name = path.file_name()?.to_str()?;
    if name.ends_with(".bak") {
        return None;
    }
    Some(path.with_file_name(format!("{}.bak", name)))
}

fn decode_utf16_units(bytes: &[u8], little_endian: bool) -> Option<String> {
    if bytes.len() % 2 != 0 {
        return None;
    }
    let units = bytes
        .chunks_exact(2)
        .map(|chunk| {
            if little_endian {
                u16::from_le_bytes([chunk[0], chunk[1]])
            } else {
                u16::from_be_bytes([chunk[0], chunk[1]])
            }
        })
        .collect::<Vec<_>>();
    String::from_utf16(&units).ok()
}

fn decode_codex_config_bytes(bytes: &[u8]) -> Result<(String, bool), String> {
    if bytes.is_empty() {
        return Ok((String::new(), false));
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return decode_utf16_units(&bytes[2..], true)
            .map(|text| (text, true))
            .ok_or_else(|| "UTF-16 LE 配置无法解码".to_string());
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return decode_utf16_units(&bytes[2..], false)
            .map(|text| (text, true))
            .ok_or_else(|| "UTF-16 BE 配置无法解码".to_string());
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => Ok((text.to_string(), false)),
        Err(_) => decode_utf16_units(bytes, true)
            .map(|text| (text, true))
            .ok_or_else(|| "配置既不是 UTF-8 也不是 UTF-16".to_string()),
    }
}

pub(crate) fn read_codex_config_file_text(path: &Path) -> Result<Option<(String, bool)>, String> {
    match fs::read(path) {
        Ok(bytes) => decode_codex_config_bytes(&bytes).map(Some),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!(
            "读取 Codex config.toml 失败 ({}): {}",
            path.display(),
            error
        )),
    }
}

fn write_repaired_codex_config(path: &Path, doc: &Document) -> Result<(), String> {
    write_codex_config_toml_atomic(path, &doc.to_string())
}

fn recover_invalid_codex_config(
    path: &Path,
    parse_error: &str,
) -> Result<(Document, bool), String> {
    if let Some(backup_path) = sibling_config_backup_path(path) {
        if let Ok(Some((backup_text, _))) = read_codex_config_file_text(&backup_path) {
            if !backup_text.trim().is_empty() {
                if let Ok((doc, _)) = parse_codex_config_doc(&backup_text) {
                    let quarantined = crate::modules::atomic_write::quarantine_file(
                        path,
                        "invalid-toml",
                    )?;
                    write_repaired_codex_config(path, &doc)?;
                    crate::modules::logger::log_warn(&format!(
                        "[Codex Config] 已从备份恢复损坏的 config.toml: path={}, backup={}, quarantined={:?}, error={}",
                        path.display(),
                        backup_path.display(),
                        quarantined,
                        parse_error
                    ));
                    return Ok((doc, true));
                }
            }
        }
    }

    let quarantined =
        crate::modules::atomic_write::quarantine_file(path, "invalid-toml")?;
    crate::modules::logger::log_warn(&format!(
        "[Codex Config] 已隔离无法解析的 config.toml 并继续使用空配置: path={}, quarantined={:?}, error={}",
        path.display(),
        quarantined,
        parse_error
    ));
    Ok((Document::new(), true))
}

pub fn load_codex_config_doc(path: &Path) -> Result<Document, String> {
    Ok(repair_codex_config_toml_file(path)?.0)
}

pub fn repair_codex_config_toml_file(path: &Path) -> Result<(Document, bool), String> {
    let Some((text, reencoded)) = read_codex_config_file_text(path)? else {
        return Ok((Document::new(), false));
    };
    if text.trim().is_empty() {
        return Ok((Document::new(), false));
    }

    match parse_codex_config_doc(&text) {
        Ok((doc, changed)) => {
            if reencoded || changed {
                write_repaired_codex_config(path, &doc)?;
                crate::modules::logger::log_info(&format!(
                    "[Codex Config] 已规范化 config.toml: path={}, reencoded={}, sanitized={}",
                    path.display(),
                    reencoded,
                    changed
                ));
                return Ok((doc, true));
            }
            Ok((doc, false))
        }
        Err(error) => recover_invalid_codex_config(path, &error),
    }
}

fn strip_utf8_bom(content: &str) -> (&str, bool) {
    match content.strip_prefix(UTF8_BOM) {
        Some(stripped) => (stripped, true),
        None => (content, false),
    }
}

fn table_header_offsets(content: &str) -> Vec<usize> {
    let mut offset = 0;
    let mut headers = Vec::new();
    for line in content.split_inclusive('\n') {
        if line.trim_start().starts_with('[') {
            headers.push(offset);
        }
        offset += line.len();
    }
    headers
}

fn parse_and_repair_project_sections(
    content: &str,
) -> Result<(Document, Option<String>), toml_edit::TomlError> {
    let mut original_error = match content.parse::<Document>() {
        Ok(doc) => return Ok((doc, None)),
        Err(error) => error,
    };
    let mut repaired = content.to_owned();
    loop {
        let Some(offset) = original_error.span().map(|span| span.start) else {
            return Err(original_error);
        };
        let headers = table_header_offsets(&repaired);
        // When a value is incomplete, the error can point inside the next
        // header or at EOF. A parseable prefix identifies the start of the
        // offending table and also rules out apparent headers inside values.
        let Some((index, &start)) = headers.iter().enumerate().rev().find(|(_, start)| {
            **start <= offset && repaired[..**start].parse::<Document>().is_ok()
        }) else {
            return Err(original_error);
        };
        let end = headers.get(index + 1).copied().unwrap_or(repaired.len());
        if !repaired[start..end].trim_start().starts_with(CODEX_PROJECTS_TABLE_PREFIX) {
            return Err(original_error);
        }
        repaired.replace_range(start..end, "");
        match repaired.parse::<Document>() {
            Ok(doc) => return Ok((doc, Some(repaired))),
            Err(error) => original_error = error,
        }
    }
}

pub fn normalize_codex_config_input(content: &str) -> (String, bool) {
    let (content, removed_bom) = strip_utf8_bom(content);
    match parse_and_repair_project_sections(content) {
        Ok((_, Some(repaired))) => (repaired, true),
        _ => (content.to_owned(), removed_bom),
    }
}

pub fn parse_codex_config_doc(content: &str) -> Result<(Document, bool), String> {
    let (content, removed_bom) = strip_utf8_bom(content);
    parse_and_repair_project_sections(content)
        .map(|(doc, repaired)| (doc, removed_bom || repaired.is_some()))
        .map_err(|error| error.to_string())
}

pub fn read_codex_config_doc_from_str(content: &str) -> Result<Document, String> {
    parse_codex_config_doc(content).map(|(doc, _)| doc)
}

pub fn sanitize_codex_config_toml_file(path: &Path) -> Result<bool, String> {
    log_codex_config_audit(path, "before-sanitize");
    let (doc, changed) = repair_codex_config_toml_file(path)?;
    let mut catalog_restored = false;
    if let (Some(base_dir), Some(reference)) = (
        path.parent(),
        doc.get(CODEX_MODEL_CATALOG_JSON_KEY).and_then(|item| item.as_str()),
    ) {
        catalog_restored =
            crate::modules::codex_account::restore_missing_managed_catalog_backup(base_dir, reference)?;
    }
    let backup_path = path.with_file_name(format!(
        "{}.bak",
        path.file_name()
            .and_then(|item| item.to_str())
            .unwrap_or("config.toml")
    ));
    let backup_changed = sanitize_codex_config_toml_file_once(&backup_path)?;
    let changed_any = changed || backup_changed || catalog_restored;
    log_codex_config_audit(path, "after-sanitize");
    Ok(changed_any)
}

pub fn log_codex_config_audit(path: &Path, context: &str) {
    log_codex_config_file_audit(path, context);
    let backup_path = path.with_file_name(format!(
        "{}.bak",
        path.file_name()
            .and_then(|item| item.to_str())
            .unwrap_or("config.toml")
    ));
    log_codex_config_file_audit(&backup_path, context);
}

fn log_codex_config_file_audit(path: &Path, context: &str) {
    match inspect_codex_config_file(path) {
        Ok(summary) => crate::modules::logger::log_info(&format!(
            "[Codex Config Audit] context={}, path={}, {}",
            context,
            path.display(),
            summary
        )),
        Err(error) => crate::modules::logger::log_warn(&format!(
            "[Codex Config Audit] context={}, path={}, error={}",
            context,
            path.display(),
            error
        )),
    }
}

fn inspect_codex_config_file(path: &Path) -> Result<String, String> {
    let content = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok("exists=false".to_string())
        }
        Err(error) => return Err(format!("read_failed={}", error)),
    };
    if content.trim().is_empty() {
        return Ok(format!("exists=true bytes={} empty=true", content.len()));
    }

    let (doc, sanitized) =
        parse_codex_config_doc(&content).map_err(|error| format!("parse_failed={}", error))?;
    let features = match doc.get(CODEX_FEATURES_KEY) {
        Some(item) if item.as_table().is_some() => "table".to_string(),
        Some(item) if item.as_value().and_then(|value| value.as_bool()).is_some() => format!(
            "bool:{}",
            item.as_value()
                .and_then(|value| value.as_bool())
                .unwrap_or(false)
        ),
        Some(item) if item.as_value().and_then(|value| value.as_str()).is_some() => {
            "string".to_string()
        }
        Some(_) => "other".to_string(),
        None => "absent".to_string(),
    };
    let model = doc
        .get(CODEX_MODEL_KEY)
        .and_then(|item| item.as_value())
        .and_then(|value| value.as_str())
        .unwrap_or("<absent>");
    let provider = doc
        .get(CODEX_MODEL_PROVIDER_KEY)
        .and_then(|item| item.as_value())
        .and_then(|value| value.as_str())
        .unwrap_or("<absent>");
    let catalog = doc
        .get(CODEX_MODEL_CATALOG_JSON_KEY)
        .and_then(|item| item.as_value())
        .and_then(|value| value.as_str())
        .unwrap_or("<absent>");
    Ok(format!(
        "exists=true bytes={} sanitized={} features={} model={} model_provider={} model_catalog_json={}",
        content.len(),
        sanitized,
        features,
        model,
        provider,
        catalog
    ))
}

fn sanitize_codex_config_toml_file_once(path: &Path) -> Result<bool, String> {
    Ok(repair_codex_config_toml_file(path)?.1)
}

#[cfg(test)]
mod tests {
    use super::{
        codex_config_doc_to_string, load_codex_config_doc, normalize_codex_config_input,
        normalize_config_toml_spacing, parse_codex_config_doc, sanitize_codex_config_toml_file,
    };
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};
    use toml_edit::Document;

    fn unique_temp_dir() -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time should be after unix epoch")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "cockpit-codex-config-format-{}-{}",
            std::process::id(),
            unique
        ))
    }

    #[test]
    fn startup_restores_only_a_missing_managed_catalog_with_a_valid_backup() {
        let profile = tempfile::tempdir().unwrap();
        let config_path = profile.path().join("config.toml");
        let legacy_catalog = profile.path().join("cockpit-local-access-model-catalog.json");
        let custom_catalog = profile.path().join("user-models.json");
        let config = "model_provider = 'codex_local_access'\nmodel_catalog_json = 'cockpit-local-access-model-catalog.json'\n";
        let catalog = r#"{"models":[{"slug":"provider-model"}]}"#;
        fs::write(&config_path, config).unwrap();
        fs::write(legacy_catalog.with_extension("json.bak"), r#"{"models":null}"#).unwrap();
        assert!(!sanitize_codex_config_toml_file(&config_path).unwrap());
        assert!(!legacy_catalog.exists());

        fs::write(legacy_catalog.with_extension("json.bak"), catalog).unwrap();
        assert!(sanitize_codex_config_toml_file(&config_path).unwrap());
        assert_eq!(fs::read_to_string(&legacy_catalog).unwrap(), catalog);
        assert_eq!(fs::read_to_string(&config_path).unwrap(), config);

        fs::write(&legacy_catalog, r#"{"models":[]}"#).unwrap();
        assert!(!sanitize_codex_config_toml_file(&config_path).unwrap());
        assert_eq!(fs::read_to_string(&legacy_catalog).unwrap(), r#"{"models":[]}"#);

        fs::write(custom_catalog.with_extension("json.bak"), catalog).unwrap();
        fs::write(&config_path, "model_catalog_json = 'user-models.json'\n").unwrap();
        assert!(!sanitize_codex_config_toml_file(&config_path).unwrap());
        assert!(!custom_catalog.exists());
    }

    #[test]
    fn collapses_repeated_blank_lines() {
        let input = "model = \"gpt-5\"\n\n\n\nsandbox_mode = \"danger-full-access\"\n\n[desktop]\n";
        let output = normalize_config_toml_spacing(input);

        assert_eq!(
            output,
            "model = \"gpt-5\"\n\nsandbox_mode = \"danger-full-access\"\n\n[desktop]\n"
        );
    }

    #[test]
    fn keeps_official_features_table() {
        let dir = unique_temp_dir();
        fs::create_dir_all(&dir).expect("create temp dir");
        let config_path = dir.join("config.toml");
        let input = r#"
model = "deepseek-v4-pro"

[features]
memories = true
multi_agent = true
js_repl = false

[desktop]
default-service-tier = "priority"
"#;
        fs::write(&config_path, input).expect("write config");

        assert!(!sanitize_codex_config_toml_file(&config_path).expect("sanitize config"));

        let output = fs::read_to_string(&config_path).expect("read config");
        assert!(output.contains("[features]"));
        assert!(output.contains("memories = true"));
        assert!(output.contains("multi_agent = true"));
        assert!(output.contains("js_repl = false"));
        assert!(output.contains("model = \"deepseek-v4-pro\""));
        assert!(output.contains("[desktop]"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn keeps_boolean_features_value() {
        let mut doc = r#"
model = "gpt-5"
features = true
"#
        .parse::<Document>()
        .expect("parse config");

        let output = codex_config_doc_to_string(&mut doc);
        assert!(output.contains("features = true"));
    }

    #[test]
    fn parse_removes_utf8_bom() {
        let (doc, changed) =
            parse_codex_config_doc("\u{feff}model = \"gpt-5\"\n").expect("parse config");

        assert!(changed);
        assert_eq!(
            doc.get("model").and_then(|item| item.as_str()),
            Some("gpt-5")
        );
    }

    #[test]
    fn parse_keeps_non_ascii_project_sections() {
        let input = "model = \"gpt-5\"\n\n[projects.'E:\\中文项目\\店铺管理']\ntrust_level = \"trusted\"\n\n[mcp_servers.demo]\ncommand = \"node\"\n";
        let (doc, changed) = parse_codex_config_doc(input).expect("parse config");
        let output = doc.to_string();

        assert!(!changed);
        assert!(output.contains("model = \"gpt-5\""));
        assert!(output.contains("[mcp_servers.demo]"));
        assert!(output.contains("[projects."));
        assert!(output.contains("trust_level = \"trusted\""));
    }

    #[test]
    fn parse_keeps_unicode_escape_project_sections() {
        let input = "model = \"gpt-5\"\n\n[projects.\"C:\\\\Users\\\\demo\\\\GitHub\\u8d5a\\u94b1\"]\ntrust_level = \"trusted\"\n";
        let (doc, changed) = parse_codex_config_doc(input).expect("parse config");
        let output = doc.to_string();

        assert!(!changed);
        assert!(output.contains("model = \"gpt-5\""));
        assert!(output.contains("[projects."));
        assert!(output.contains("trust_level = \"trusted\""));
    }

    #[test]
    fn parse_removes_project_sections_with_unescaped_backslash_header() {
        let input = "model = \"gpt-5\"\n\n[projects.\"C:\\Users\\demo\\repo\"]\ntrust_level = \"trusted\"\n";
        let (doc, changed) = parse_codex_config_doc(input).expect("parse config");
        let output = doc.to_string();

        assert!(changed);
        assert!(output.contains("model = \"gpt-5\""));
        assert!(!output.contains("[projects."));
    }

    #[test]
    fn parse_keeps_ascii_project_sections() {
        let input = "model = \"gpt-5\"\n\n[projects.\"C:\\\\Users\\\\demo\\\\repo\"]\ntrust_level = \"trusted\"\n";
        let (doc, changed) = parse_codex_config_doc(input).expect("parse config");
        let output = doc.to_string();

        assert!(!changed);
        assert!(output.contains("[projects.\"C:\\\\Users\\\\demo\\\\repo\"]"));
        assert!(output.contains("trust_level = \"trusted\""));
    }

    #[test]
    fn parse_removes_only_invalid_project_sections() {
        let input = r#"model = "gpt-5"

[projects."/good-before"]
trust_level = "trusted"

[projects."/bad-body"]
trust_level = "trusted

[projects."C:\invalid-header"]
trust_level = "trusted"

[projects."/good-after"]
trust_level = "untrusted"

[mcp_servers.demo]
command = "node"
"#;
        let (doc, changed) = parse_codex_config_doc(input).expect("parse config");
        assert!(changed);
        let projects = doc["projects"].as_table().unwrap();
        assert_eq!(projects.len(), 2);
        assert_eq!(projects["/good-before"]["trust_level"].as_str(), Some("trusted"));
        assert_eq!(projects["/good-after"]["trust_level"].as_str(), Some("untrusted"));
        assert_eq!(doc["mcp_servers"]["demo"]["command"].as_str(), Some("node"));
    }

    #[test]
    fn parse_keeps_projects_after_unclosed_values_and_duplicate_headers() {
        let input = r#"[projects."/good"]
trust_level = "trusted"
[projects."/good"]
trust_level = "untrusted"
[projects."/bad"]
value = [1,
[projects."/last"]
trust_level = "untrusted"
"#;
        let (doc, changed) = parse_codex_config_doc(input).unwrap();
        assert!(changed);
        let projects = doc["projects"].as_table().unwrap();
        assert_eq!(projects.len(), 2);
        assert_eq!(projects["/good"]["trust_level"].as_str(), Some("trusted"));
        assert_eq!(projects["/last"]["trust_level"].as_str(), Some("untrusted"));
    }

    #[test]
    fn repair_on_disk_preserves_multiline_values_in_valid_projects() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let good = r#"[projects."/good"]
note = """
first


last
"""
"#;
        let bad = r#"[projects."/bad"]
trust_level = "unclosed
"#;
        fs::write(&path, format!("{bad}{good}")).unwrap();

        let doc = load_codex_config_doc(&path).unwrap();
        assert_eq!(doc["projects"]["/good"]["note"].as_str(), Some("first\n\n\nlast\n"));
        assert_eq!(fs::read_to_string(&path).unwrap(), good);
    }

    #[test]
    fn parse_does_not_repair_errors_outside_projects() {
        let input = r#"[projects."/good"]
trust_level = "trusted"
[mcp_servers.demo]
command = "unterminated
"#;
        assert!(parse_codex_config_doc(input).is_err());
        assert_eq!(normalize_codex_config_input(input), (input.to_owned(), false));
    }

    #[test]
    fn sanitizes_backup_file_next_to_config() {
        let dir = unique_temp_dir();
        fs::create_dir_all(&dir).expect("create temp dir");
        let config_path = dir.join("config.toml");
        let backup_path = dir.join("config.toml.bak");

        fs::write(&config_path, "model = \"gpt-5\"\n").expect("write config");
        fs::write(
            &backup_path,
            "\u{feff}model = \"gpt-5\"\n\n[features]\nmemories = true\njs_repl = false\n",
        )
        .expect("write backup");

        assert!(sanitize_codex_config_toml_file(&config_path).expect("sanitize config"));

        let backup = fs::read_to_string(&backup_path).expect("read backup");
        assert!(!backup.starts_with('\u{feff}'));
        assert!(backup.contains("[features]"));
        assert!(backup.contains("memories = true"));
        assert!(backup.contains("model = \"gpt-5\""));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitize_keeps_non_ascii_project_trust_entries_on_disk() {
        let dir = unique_temp_dir();
        fs::create_dir_all(&dir).expect("create temp dir");
        let config_path = dir.join("config.toml");
        let backup_path = dir.join("config.toml.bak");
        let input =
            "model = \"gpt-5\"\n\n[projects.'E:\\中文项目\\店铺管理']\ntrust_level = \"trusted\"\n";
        fs::write(&config_path, input).expect("write config");
        fs::write(&backup_path, input).expect("write backup");

        assert!(!sanitize_codex_config_toml_file(&config_path).expect("sanitize config"));

        assert_eq!(fs::read_to_string(&config_path).expect("read config"), input);
        assert_eq!(fs::read_to_string(&backup_path).expect("read backup"), input);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_restores_invalid_config_from_backup() {
        let dir = unique_temp_dir();
        fs::create_dir_all(&dir).expect("create temp dir");
        let config_path = dir.join("config.toml");
        fs::write(&config_path, "{\"model\":\"gpt-5\"}\n").expect("write invalid config");
        fs::write(dir.join("config.toml.bak"), "model = \"gpt-5.5\"\n").expect("write backup");

        let doc = load_codex_config_doc(&config_path).expect("load recovered config");
        assert_eq!(
            doc.get("model").and_then(|item| item.as_str()),
            Some("gpt-5.5")
        );
        let restored = fs::read_to_string(&config_path).expect("read restored config");
        assert!(restored.contains("model = \"gpt-5.5\""));
        let quarantined = fs::read_dir(&dir)
            .expect("read dir")
            .flatten()
            .any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .contains("config.toml.invalid-toml.")
            });
        assert!(quarantined, "invalid config should be quarantined");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_quarantines_invalid_config_without_backup() {
        let dir = unique_temp_dir();
        fs::create_dir_all(&dir).expect("create temp dir");
        let config_path = dir.join("config.toml");
        fs::write(&config_path, "{not toml").expect("write invalid config");

        let doc = load_codex_config_doc(&config_path).expect("load empty recovered config");
        assert!(doc.as_table().is_empty() || doc.get("model").is_none());
        assert!(!config_path.exists());
        let quarantined = fs::read_dir(&dir)
            .expect("read dir")
            .flatten()
            .any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .contains("config.toml.invalid-toml.")
            });
        assert!(quarantined);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_rewrites_utf16_config_as_utf8() {
        let dir = unique_temp_dir();
        fs::create_dir_all(&dir).expect("create temp dir");
        let config_path = dir.join("config.toml");
        let text = "model = \"gpt-5\"\n";
        let mut encoded = vec![0xFF, 0xFE];
        encoded.extend(text.encode_utf16().flat_map(|unit| unit.to_le_bytes()));
        fs::write(&config_path, encoded).expect("write utf16 config");

        let doc = load_codex_config_doc(&config_path).expect("load utf16 config");
        assert_eq!(
            doc.get("model").and_then(|item| item.as_str()),
            Some("gpt-5")
        );
        let restored = fs::read_to_string(&config_path).expect("read rewritten utf8 config");
        assert!(restored.contains("model = \"gpt-5\""));
        let _ = fs::remove_dir_all(&dir);
    }
}
