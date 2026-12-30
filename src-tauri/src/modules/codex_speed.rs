use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use toml_edit::{value, Document};

use crate::models::codex::{CodexAppSpeed, CodexAppSpeedConfig};

mod desktop;
pub(crate) use desktop::sync_launch_speed;

pub(crate) const CLIENT_SERVICE_TIER_HEADER: &str = "x-cockpit-service-tier";
pub(crate) const CLIENT_SERVICE_TIER_VALUE: &str = "client";

const APP_SPEED_PREFERENCE_FILE: &str = "codex_api_service_speed.json";
const CONFIG_FILE: &str = "config.toml";
const GLOBAL_STATE_FILE: &str = ".codex-global-state.json";
const DESKTOP_SECTION_KEY: &str = "desktop";
const DESKTOP_DEFAULT_SERVICE_TIER_KEY: &str = "default-service-tier";
const ELECTRON_PERSISTED_ATOM_STATE_KEY: &str = "electron-persisted-atom-state";
const HAS_USER_CHANGED_SERVICE_TIER_KEY: &str = "has-user-changed-service-tier";
const FAST_SERVICE_TIER: &str = "fast";
const PRIORITY_SERVICE_TIER: &str = "priority";
const ULTRAFAST_SERVICE_TIER: &str = "ultrafast";
/// 官方“标准”档位在 config.toml 顶层 `service_tier` 里显式写 `default`。
const DEFAULT_SERVICE_TIER: &str = "default";
/// 官方桌面端当前写入档位的顶层键（`config/batchWrite` → `service_tier`）。
const TOP_LEVEL_SERVICE_TIER_KEY: &str = "service_tier";

#[derive(serde::Deserialize, serde::Serialize)]
struct AppSpeedPreference {
    speed: CodexAppSpeed,
}

fn get_preference_path() -> Result<PathBuf, String> {
    Ok(crate::modules::config::get_data_dir()?.join(APP_SPEED_PREFERENCE_FILE))
}

fn get_config_toml_path() -> PathBuf {
    crate::modules::codex_account::get_codex_home().join(CONFIG_FILE)
}

fn get_config_toml_path_for_dir(base_dir: &Path) -> PathBuf {
    base_dir.join(CONFIG_FILE)
}

fn get_global_state_path_for_dir(base_dir: &Path) -> PathBuf {
    base_dir.join(GLOBAL_STATE_FILE)
}

fn normalize_service_tier_speed(value: Option<&str>) -> CodexAppSpeed {
    match value.map(str::trim) {
        Some(FAST_SERVICE_TIER) | Some(PRIORITY_SERVICE_TIER) => CodexAppSpeed::Fast,
        Some(ULTRAFAST_SERVICE_TIER) => CodexAppSpeed::Ultrafast,
        _ => CodexAppSpeed::Standard,
    }
}

fn build_config_with_config_path(path: &Path, speed: CodexAppSpeed) -> CodexAppSpeedConfig {
    CodexAppSpeedConfig {
        speed,
        global_state_path: path.to_string_lossy().to_string(),
    }
}

fn read_desktop_service_tier_from_doc(doc: &Document) -> Option<&str> {
    doc.get(DESKTOP_SECTION_KEY)
        .and_then(|item| item.as_table())
        .and_then(|desktop| desktop.get(DESKTOP_DEFAULT_SERVICE_TIER_KEY))
        .and_then(|item| item.as_str())
}

/// Profile overrides the root tier; older desktop clients use the desktop key.
fn read_effective_service_tier_from_doc(doc: &Document) -> Option<&str> {
    doc.get("profile")
        .and_then(|item| item.as_str())
        .and_then(|profile| {
            doc.get("profiles")?
                .get(profile)?
                .get(TOP_LEVEL_SERVICE_TIER_KEY)
        })
        .and_then(|item| item.as_str())
        .or_else(|| {
            doc.get(TOP_LEVEL_SERVICE_TIER_KEY)
                .and_then(|item| item.as_str())
                .or_else(|| read_desktop_service_tier_from_doc(doc))
        })
}

fn read_config_toml(path: &Path) -> Result<Document, String> {
    crate::modules::codex_config_format::load_codex_config_doc(path)
}

// None means existing state cannot be safely updated. Never replace it or its
// recovery backup with an empty object just to sync a legacy speed preference.
fn read_global_state_json(path: &Path) -> Result<Option<Map<String, Value>>, String> {
    let content = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            let backup_path = PathBuf::from(format!("{}.bak", path.to_string_lossy()));
            if backup_path
                .try_exists()
                .map_err(|err| format!("读取 Codex 全局状态失败: {}", err))?
            {
                crate::modules::logger::log_warn(&format!(
                    "Codex 全局状态缺失但备份仍在，保留备份并跳过旧版速度同步: path={}",
                    path.display()
                ));
                return Ok(None);
            }
            return Ok(Some(Map::new()));
        }
        Err(err) => return Err(format!("读取 Codex 全局状态失败: {}", err)),
    };
    match serde_json::from_str::<Value>(&content) {
        Ok(Value::Object(state)) => Ok(Some(state)),
        Ok(_) => {
            crate::modules::logger::log_warn(&format!(
                "Codex 全局状态顶层不是对象，保留原文件和备份并跳过旧版速度同步: path={}",
                path.display()
            ));
            Ok(None)
        }
        Err(error) => {
            crate::modules::logger::log_warn(&format!(
                "Codex 全局状态不是有效 JSON 对象，保留原文件和备份并跳过旧版速度同步: path={}, error={}",
                path.display(),
                error
            ));
            Ok(None)
        }
    }
}

fn write_global_state_json(
    path: &Path,
    state: &Map<String, Value>,
    defer_replace_denial: bool,
) -> Result<bool, String> {
    let content = serde_json::to_string(state)
        .map_err(|err| format!("序列化 Codex 全局状态失败: {}", err))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| format!("创建 Codex 配置目录失败: {}", err))?;
    }
    let written = if defer_replace_denial && cfg!(target_os = "windows") {
        crate::modules::atomic_write::write_string_atomic_defer_windows_replace_denial(path, &content)
    } else {
        crate::modules::atomic_write::write_string_atomic(path, &content).map(|_| true)
    }
    .map_err(|err| format!("写入 Codex 全局状态失败: {}", err))?;
    if !written {
        return Ok(false);
    }
    if let Err(error) = crate::modules::atomic_write::write_string_atomic(
        &PathBuf::from(format!("{}.bak", path.to_string_lossy())),
        &content,
    ) {
        crate::modules::logger::log_warn(&format!(
            "写入 Codex 全局状态备份失败，主状态已保存: path={}, error={}",
            path.display(),
            error
        ));
    }
    Ok(true)
}

fn legacy_service_tier_value(speed: &CodexAppSpeed) -> Value {
    speed
        .service_tier()
        .map(|tier| Value::String(tier.to_string()))
        .unwrap_or(Value::Null)
}

fn sync_legacy_service_tier_state(
    base_dir: &Path,
    speed: &CodexAppSpeed,
    defer_replace_denial: bool,
) -> Result<bool, String> {
    let path = get_global_state_path_for_dir(base_dir);
    let Some(mut state) = read_global_state_json(&path)? else {
        return Ok(false);
    };
    let atoms = state
        .entry(ELECTRON_PERSISTED_ATOM_STATE_KEY.to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    if !atoms.is_object() {
        crate::modules::logger::log_warn(&format!(
            "Codex persisted atom 状态不是对象，保留原文件和备份并跳过旧版速度同步: path={}",
            path.display()
        ));
        return Ok(false);
    }
    let atoms = atoms
        .as_object_mut()
        .ok_or("Codex persisted atom 状态不是合法对象")?;
    let legacy_tier = legacy_service_tier_value(speed);
    if atoms.get(DESKTOP_DEFAULT_SERVICE_TIER_KEY) == Some(&legacy_tier)
        && atoms.get(HAS_USER_CHANGED_SERVICE_TIER_KEY) == Some(&Value::Bool(true))
    {
        return Ok(true);
    }
    atoms.insert(
        DESKTOP_DEFAULT_SERVICE_TIER_KEY.to_string(),
        legacy_tier,
    );
    atoms.insert(
        HAS_USER_CHANGED_SERVICE_TIER_KEY.to_string(),
        Value::Bool(true),
    );
    write_global_state_json(&path, &state, defer_replace_denial)
}

fn read_official_app_speed_config_from_config_toml(
    path: &Path,
) -> Result<CodexAppSpeedConfig, String> {
    let doc = read_config_toml(path)?;
    let fast_disabled = doc
        .get("features")
        .and_then(|item| item.get("fast_mode"))
        .and_then(|item| item.as_bool())
        == Some(false);
    Ok(build_config_with_config_path(
        path,
        if fast_disabled {
            CodexAppSpeed::Standard
        } else {
            normalize_service_tier_speed(read_effective_service_tier_from_doc(&doc))
        },
    ))
}

fn read_official_app_speed_config() -> Result<CodexAppSpeedConfig, String> {
    read_official_app_speed_config_from_config_toml(&get_config_toml_path())
}

fn read_preferred_speed() -> Result<Option<CodexAppSpeed>, String> {
    let path = get_preference_path()?;
    read_preferred_speed_from_path(&path)
}

fn read_preferred_speed_from_path(path: &Path) -> Result<Option<CodexAppSpeed>, String> {
    let content = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(format!("读取 Codex 速度启动配置失败: {}", err)),
    };
    if content.trim().is_empty() {
        return Ok(None);
    }
    let preference = match serde_json::from_str::<AppSpeedPreference>(&content) {
        Ok(preference) => preference,
        Err(error) => {
            match crate::modules::atomic_write::quarantine_file(&path, "invalid-json") {
                Ok(Some(backup_path)) => crate::modules::logger::log_warn(&format!(
                    "Codex 速度启动配置解析失败，已隔离并回落默认速度: path={}, backup={}, error={}",
                    path.display(),
                    backup_path.display(),
                    error
                )),
                Ok(None) => crate::modules::logger::log_warn(&format!(
                    "Codex 速度启动配置解析失败，文件已不存在，回落默认速度: path={}, error={}",
                    path.display(),
                    error
                )),
                Err(backup_error) => crate::modules::logger::log_warn(&format!(
                    "Codex 速度启动配置解析失败，隔离失败，回落默认速度: path={}, parse_error={}, backup_error={}",
                    path.display(),
                    error,
                    backup_error
                )),
            }
            return Ok(None);
        }
    };
    Ok(Some(preference.speed))
}

fn write_preferred_speed(speed: &CodexAppSpeed) -> Result<(), String> {
    let path = get_preference_path()?;
    write_preferred_speed_to_path(&path, speed)
}

fn write_preferred_speed_to_path(path: &Path, speed: &CodexAppSpeed) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| format!("创建配置目录失败: {}", err))?;
    }
    let content = serde_json::to_string_pretty(&AppSpeedPreference {
        speed: speed.clone(),
    })
    .map_err(|err| format!("序列化 Codex 速度启动配置失败: {}", err))?;
    crate::modules::atomic_write::write_string_atomic(&path, &content)
        .map_err(|err| format!("写入 Codex 速度启动配置失败: {}", err))
}

fn build_config_with_speed(path: &Path, speed: CodexAppSpeed) -> CodexAppSpeedConfig {
    CodexAppSpeedConfig {
        speed,
        global_state_path: path.to_string_lossy().to_string(),
    }
}

pub fn get_app_speed_config() -> Result<CodexAppSpeedConfig, String> {
    read_official_app_speed_config()
}

pub fn get_app_speed_config_for_dir(base_dir: &Path) -> Result<CodexAppSpeedConfig, String> {
    read_official_app_speed_config_from_config_toml(&get_config_toml_path_for_dir(base_dir))
}

fn write_app_speed_for_config_toml_path(
    path: PathBuf,
    speed: CodexAppSpeed,
) -> Result<CodexAppSpeedConfig, String> {
    let mut doc = read_config_toml(&path)?;

    match desktop_service_tier_value(&speed) {
        Some(tier) => {
            if doc.get(DESKTOP_SECTION_KEY).is_none() {
                doc[DESKTOP_SECTION_KEY] = toml_edit::table();
            }
            let desktop = doc[DESKTOP_SECTION_KEY]
                .as_table_mut()
                .ok_or("config.toml 中 desktop 不是合法表结构")?;
            desktop[DESKTOP_DEFAULT_SERVICE_TIER_KEY] = value(tier);
        }
        None => {
            if let Some(desktop) = doc
                .get_mut(DESKTOP_SECTION_KEY)
                .and_then(|item| item.as_table_mut())
            {
                let _ = desktop.remove(DESKTOP_DEFAULT_SERVICE_TIER_KEY);
            }
        }
    }
    // 官方桌面端通过 `config/batchWrite` 写顶层 `service_tier`（无 profile 时），
    // 标准档写 `default`；这里与官方落盘规则保持一致。
    doc[TOP_LEVEL_SERVICE_TIER_KEY] = value(top_level_service_tier_value(&speed));
    // Official batchWrite targets the selected profile. A profile tier takes
    // precedence over the root tier when the client/CLI loads configuration.
    if let Some(profile) = doc
        .get("profile")
        .and_then(|item| item.as_str())
        .map(str::to_owned)
    {
        if doc.get("profiles").is_none() {
            doc["profiles"] = toml_edit::table();
        }
        let profiles = doc["profiles"]
            .as_table_like_mut()
            .ok_or("config.toml 中 profiles 不是合法表结构")?;
        if profiles.get(&profile).is_none() {
            profiles.insert(&profile, toml_edit::table());
        }
        let selected = profiles
            .get_mut(&profile)
            .and_then(|item| item.as_table_like_mut())
            .ok_or("config.toml 中当前 profile 不是合法表结构")?;
        selected.insert(
            TOP_LEVEL_SERVICE_TIER_KEY,
            value(top_level_service_tier_value(&speed)),
        );
    }
    if speed != CodexAppSpeed::Standard {
        // An explicit accelerated tier must work even after fast_mode was disabled.
        // Standard changes only the tier, leaving the official picker available.
        if doc.get("features").is_none() {
            doc["features"] = toml_edit::table();
        }
        let features = doc["features"]
            .as_table_like_mut()
            .ok_or("config.toml 中 features 不是合法表结构")?;
        features.insert("fast_mode", value(true));
    }

    let content = crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| format!("创建 Codex 配置目录失败: {}", err))?;
    }
    crate::modules::codex_config_format::write_codex_config_toml_atomic(&path, &content)
        .map_err(|err| format!("写入 Codex config.toml 失败: {}", err))?;

    Ok(build_config_with_config_path(&path, speed))
}

/// 旧客户端读取的 `[desktop] default-service-tier` 取值；标准档删除该键。
fn desktop_service_tier_value(speed: &CodexAppSpeed) -> Option<&'static str> {
    speed.service_tier()
}

/// 官方桌面端顶层 `service_tier` 取值：标准档显式写 `default`。
fn top_level_service_tier_value(speed: &CodexAppSpeed) -> &'static str {
    desktop_service_tier_value(speed).unwrap_or(DEFAULT_SERVICE_TIER)
}

fn write_app_speed_for_base_dir(
    base_dir: &Path,
    speed: CodexAppSpeed,
    defer_legacy_replace_denial: bool,
) -> Result<CodexAppSpeedConfig, String> {
    let config = write_app_speed_for_config_toml_path(
        get_config_toml_path_for_dir(base_dir),
        speed.clone(),
    )?;
    if let Err(error) = sync_legacy_service_tier_state(base_dir, &speed, defer_legacy_replace_denial) {
        crate::modules::logger::log_warn(&format!(
            "[Codex Speed] config.toml 已写入，旧版桌面速度同步失败: path={}, error={error}",
            base_dir.display()
        ));
    }
    Ok(config)
}

pub fn write_official_app_speed(speed: CodexAppSpeed) -> Result<CodexAppSpeedConfig, String> {
    write_app_speed_for_base_dir(&crate::modules::codex_account::get_codex_home(), speed, false)
}

pub fn write_app_speed_for_dir(
    base_dir: &Path,
    speed: CodexAppSpeed,
) -> Result<CodexAppSpeedConfig, String> {
    write_app_speed_for_base_dir(base_dir, speed, false)
}

pub(crate) fn write_app_speed_for_launch(
    base_dir: &Path,
    speed: CodexAppSpeed,
    desktop: bool,
) -> Result<CodexAppSpeedConfig, String> {
    if !desktop {
        return write_app_speed_for_config_toml_path(get_config_toml_path_for_dir(base_dir), speed);
    }
    write_app_speed_for_base_dir(base_dir, speed, true)
}

#[cfg(test)]
mod launch_speed_tests {
    use super::*;

    #[test]
    fn cli_does_not_touch_legacy_desktop_state() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        write_app_speed_for_launch(home, CodexAppSpeed::Fast, false).unwrap();
        assert_eq!(get_app_speed_config_for_dir(home).unwrap().speed, CodexAppSpeed::Fast);
        assert!(!home.join(GLOBAL_STATE_FILE).exists());
    }

    #[test]
    fn legacy_sync_error_keeps_primary_speed_but_primary_failure_propagates() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let state = home.join(GLOBAL_STATE_FILE);
        fs::write(&state, [0xff]).unwrap();
        write_app_speed_for_launch(home, CodexAppSpeed::Fast, true).unwrap();
        assert_eq!(get_app_speed_config_for_dir(home).unwrap().speed, CodexAppSpeed::Fast);
        write_app_speed_for_dir(home, CodexAppSpeed::Standard).unwrap();
        assert_eq!(get_app_speed_config_for_dir(home).unwrap().speed, CodexAppSpeed::Standard);
        assert_eq!(fs::read(state).unwrap(), [0xff]);
        fs::remove_file(home.join(CONFIG_FILE)).unwrap();
        fs::create_dir(home.join(CONFIG_FILE)).unwrap();
        assert!(write_app_speed_for_launch(home, CodexAppSpeed::Fast, true).is_err());
    }
}

pub fn get_api_service_app_speed_config() -> Result<CodexAppSpeedConfig, String> {
    Ok(build_config_with_speed(
        &get_preference_path()?,
        read_preferred_speed()?.unwrap_or_default(),
    ))
}

pub(crate) fn resolve_app_speed_for_launch(
    profile_dir: &Path,
    instance_speed: CodexAppSpeed,
) -> Result<CodexAppSpeed, String> {
    resolve_app_speed_for_launch_with(profile_dir, instance_speed, read_preferred_speed)
}

fn resolve_app_speed_for_launch_with(
    profile_dir: &Path,
    instance_speed: CodexAppSpeed,
    read_service_speed: impl FnOnce() -> Result<Option<CodexAppSpeed>, String>,
) -> Result<CodexAppSpeed, String> {
    use crate::modules::codex_local_access::is_cockpit_managed_local_access_config;

    let config = profile_dir.join("config.toml");
    match fs::read_to_string(&config) {
        Ok(text) if is_cockpit_managed_local_access_config(&text) => {
            Ok(read_service_speed()?.unwrap_or_default())
        }
        Ok(_) => Ok(instance_speed),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(instance_speed),
        Err(error) => Err(format!("读取 Codex 配置失败: {}: {error}", config.display())),
    }
}

pub fn save_api_service_app_speed(speed: CodexAppSpeed) -> Result<CodexAppSpeedConfig, String> {
    write_preferred_speed(&speed)?;
    Ok(build_config_with_speed(&get_preference_path()?, speed))
}

pub fn apply_api_service_speed_to_official_state() -> Result<CodexAppSpeedConfig, String> {
    let speed = read_preferred_speed()?.unwrap_or_default();
    write_official_app_speed(speed)
}
