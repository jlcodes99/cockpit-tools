//! 离线配置同步模块
//!
//! 用于在 WebSocket 离线时，通过共享文件同步配置
//!
//! 设计说明:
//! - 在线时: 通过 WebSocket 实时同步，不写入共享文件
//! - 离线时: 写入共享文件，等对方启动时读取合并
//! - 启动时: 读取共享文件，与本地配置比较时间戳后合并
//!
//! 可扩展性:
//! - 目前支持 language 配置
//! - 可扩展支持 theme、accounts 等其他配置

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use super::config::get_shared_dir;

/// 同步配置文件名
const SYNC_SETTINGS_FILE: &str = "sync_settings.json";

/// 配置来源
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ConfigSource {
    Plugin,
    Desktop,
}

/// 单个配置项结构
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncSettingValue {
    pub value: String,
    pub updated_at: i64,
    pub updated_by: ConfigSource,
}

/// 同步配置文件结构
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<SyncSettingValue>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<SyncSettingValue>,
    // 可扩展其他配置项...
}

/// 获取同步配置文件路径
fn get_sync_settings_path() -> PathBuf {
    get_shared_dir().join(SYNC_SETTINGS_FILE)
}

/// 读取同步配置文件
/// 如果文件不存在或损坏，返回空配置
pub fn read_sync_settings() -> SyncSettings {
    let path = get_sync_settings_path();

    if !path.exists() {
        return SyncSettings::default();
    }

    match fs::read_to_string(&path) {
        Ok(content) => match serde_json::from_str(&content) {
            Ok(settings) => settings,
            Err(error) => {
                match crate::modules::atomic_write::quarantine_file(&path, "invalid-json") {
                    Ok(Some(backup_path)) => crate::modules::logger::log_warn(&format!(
                        "[SyncSettings] 配置解析失败，已隔离并返回空配置: path={}, backup={}, error={}",
                        path.display(),
                        backup_path.display(),
                        error
                    )),
                    Ok(None) => crate::modules::logger::log_warn(&format!(
                        "[SyncSettings] 配置解析失败，文件已不存在，返回空配置: path={}, error={}",
                        path.display(),
                        error
                    )),
                    Err(backup_error) => crate::modules::logger::log_warn(&format!(
                        "[SyncSettings] 配置解析失败，隔离失败，返回空配置: path={}, parse_error={}, backup_error={}",
                        path.display(),
                        error,
                        backup_error
                    )),
                }
                SyncSettings::default()
            }
        },
        Err(e) => {
            crate::modules::logger::log_warn(&format!(
                "[SyncSettings] 读取配置失败, 返回空配置: {}",
                e
            ));
            SyncSettings::default()
        }
    }
}

/// 保存同步配置文件
fn save_sync_settings(settings: &SyncSettings) -> Result<(), String> {
    let path = get_sync_settings_path();

    // 确保目录存在
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {}", e))?;
    }

    let content =
        serde_json::to_string_pretty(settings).map_err(|e| format!("序列化失败: {}", e))?;

    crate::modules::atomic_write::write_string_atomic(&path, &content)
        .map_err(|e| format!("写入文件失败: {}", e))?;

    Ok(())
}

/// 写入单个同步配置项
/// 用于离线时保存配置，等对方启动时读取
pub fn write_sync_setting(key: &str, value: &str) {
    let mut settings = read_sync_settings();

    let setting_value = SyncSettingValue {
        value: value.to_string(),
        updated_at: chrono::Utc::now().timestamp_millis(),
        updated_by: ConfigSource::Desktop,
    };

    match key {
        "language" => settings.language = Some(setting_value),
        "theme" => settings.theme = Some(setting_value),
        _ => {
            crate::modules::logger::log_warn(&format!("[SyncSettings] 未知配置项: {}", key));
            return;
        }
    }

    if let Err(e) = save_sync_settings(&settings) {
        crate::modules::logger::log_error(&format!("[SyncSettings] 写入配置失败: {}", e));
    } else {
        crate::modules::logger::log_info(&format!(
            "[SyncSettings] 写入离线配置: {} = {}",
            key, value
        ));
    }
}

// A desktop write is an outgoing message for the plugin. Replaying it on
// desktop restart can overwrite the language selected since that write.
pub(crate) fn sync_startup_language() {
    let local = super::config::get_user_config().language;
    let result = apply_plugin_language(&get_sync_settings_path(), &local, |language| {
        let saved = super::config::patch_user_config(|config| {
            if config.language == local {
                config.language = language.to_owned();
            }
            Ok(())
        })?;
        if saved.language == language {
            super::websocket::broadcast_language_changed(&saved.language, "plugin");
        }
        Ok(())
    });
    if let Err(error) = result {
        super::logger::log_warn(&format!("[SyncSettings] Language sync failed: {error}"));
    }
}

fn apply_plugin_language(
    path: &std::path::Path,
    local: &str,
    save: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    let raw = match fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.to_string()),
    };
    let mut pending: serde_json::Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let Some(value) = pending.get("language").filter(|v| !v.is_null()) else {
        return Ok(());
    };
    let request: SyncSettingValue =
        serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
    if request.updated_by != ConfigSource::Plugin || request.value.trim().is_empty() {
        return Ok(());
    }
    if request.value != local {
        save(&request.value)?;
    }
    // A matching plugin notification is acknowledged only after a successful
    // save. Leave any newer notification and unrelated fields untouched.
    if let Some(fields) = pending.as_object_mut() {
        fields.remove("language");
    }
    let new = serde_json::to_string_pretty(&pending).map_err(|e| e.to_string())?;
    super::atomic_write::replace_string_if_matches(path, Some(&raw), Some(&new))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const FROM_PLUGIN: &str =
        r#"{"language":{"value":"fr","updated_at":10,"updated_by":"plugin"},"other":true}"#;

    #[test]
    fn startup_does_not_import_its_own_language_or_clear_a_later_change() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sync.json");
        let desktop = FROM_PLUGIN
            .replace("plugin", "desktop")
            .replace("fr", "zh-cn");
        fs::write(&path, &desktop).unwrap();
        apply_plugin_language(&path, "en", |_| panic!("desktop echo")).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), desktop);

        fs::write(&path, FROM_PLUGIN).unwrap();
        apply_plugin_language(&path, "en", |lang| {
            assert_eq!(lang, "fr");
            fs::write(&path, &desktop).unwrap();
            Ok(())
        })
        .unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), desktop);
    }

    #[test]
    fn failed_save_keeps_the_pending_plugin_language_for_next_start() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sync.json");
        fs::write(&path, FROM_PLUGIN).unwrap();
        assert!(apply_plugin_language(&path, "en", |_| Err("locked".into())).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), FROM_PLUGIN);
        apply_plugin_language(&path, "en", |v| {
            assert_eq!(v, "fr");
            Ok(())
        })
        .unwrap();
        let result: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(result, serde_json::json!({"other":true}));
    }
}
