use crate::modules::logger;
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const DEFAULT_CHECK_INTERVAL_HOURS: u64 = 1;
const LEGACY_DEFAULT_CHECK_INTERVAL_HOURS: u64 = 24;
const LEGACY_PREVIOUS_DEFAULT_CHECK_INTERVAL_HOURS: u64 = 6;
#[path = "update_checker_local.rs"]
mod local;
pub use local::{
    get_bundled_release_notes, get_local_release_history, get_pending_release_notes,
    save_pending_update_notes, ReleaseNotes,
};

static UPDATE_SETTINGS_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn update_settings_lock() -> &'static Mutex<()> {
    UPDATE_SETTINGS_LOCK.get_or_init(|| Mutex::new(()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateSettings {
    pub auto_check: bool,
    pub last_check_time: u64,
    #[serde(default = "default_check_interval")]
    pub check_interval_hours: u64,
    #[serde(default)]
    pub auto_install: bool,
    #[serde(default)]
    pub last_run_version: String,
    #[serde(default = "default_remind_on_update")]
    pub remind_on_update: bool,
    #[serde(default)]
    pub skipped_version: String,
}

fn default_check_interval() -> u64 {
    DEFAULT_CHECK_INTERVAL_HOURS
}

fn default_remind_on_update() -> bool {
    true
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            auto_check: true,
            last_check_time: 0,
            check_interval_hours: DEFAULT_CHECK_INTERVAL_HOURS,
            auto_install: false,
            last_run_version: String::new(),
            remind_on_update: true,
            skipped_version: String::new(),
        }
    }
}

/// Version jump info returned when app was updated since last run
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionJumpInfo {
    pub previous_version: String,
    pub current_version: String,
    pub language: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseHistoryItem {
    pub version: String,
    pub date: String,
    pub markdown: String,
}

/// Compare two semantic versions (e.g., "0.2.0" vs "0.1.0")
fn compare_versions(latest: &str, current: &str) -> bool {
    let parse_version =
        |v: &str| -> Vec<u32> { v.split('.').filter_map(|s| s.parse::<u32>().ok()).collect() };

    let latest_parts = parse_version(latest);
    let current_parts = parse_version(current);

    for i in 0..latest_parts.len().max(current_parts.len()) {
        let latest_part = latest_parts.get(i).unwrap_or(&0);
        let current_part = current_parts.get(i).unwrap_or(&0);

        if latest_part > current_part {
            return true;
        } else if latest_part < current_part {
            return false;
        }
    }

    false
}

/// Check if enough time has passed since last check
pub fn should_check_for_updates(settings: &UpdateSettings) -> bool {
    if !settings.auto_check {
        return false;
    }

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let elapsed_hours = now.saturating_sub(settings.last_check_time) / 3600;
    let interval = if settings.check_interval_hours > 0 {
        settings.check_interval_hours
    } else {
        DEFAULT_CHECK_INTERVAL_HOURS
    };
    elapsed_hours >= interval
}

/// Get data directory for storing update settings
fn get_data_dir() -> Result<std::path::PathBuf, String> {
    dirs::data_local_dir()
        .map(|d| d.join("cockpit-tools"))
        .ok_or_else(|| "Failed to get data directory".to_string())
}

fn ensure_data_dir() -> Result<std::path::PathBuf, String> {
    let data_dir = get_data_dir()?;
    if !data_dir.exists() {
        std::fs::create_dir_all(&data_dir)
            .map_err(|e| format!("Failed to create data dir: {}", e))?;
    }
    Ok(data_dir)
}

fn parse_release_header(line: &str) -> Option<(String, String)> {
    if !line.starts_with("## [") {
        return None;
    }
    let body = line.strip_prefix("## [")?;
    let end_bracket = body.find(']')?;
    let version = body[..end_bracket].trim();
    if version.is_empty() {
        return None;
    }

    let tail = body[(end_bracket + 1)..].trim();
    let date = tail
        .strip_prefix('-')
        .map(|value| value.trim().to_string())
        .unwrap_or_default();

    Some((version.to_string(), date))
}

// Keep the original block structure for both history and post-update notes.
fn release_entries(markdown: &str) -> impl Iterator<Item = ReleaseHistoryItem> + '_ {
    let mut lines = markdown.lines().peekable();
    std::iter::from_fn(move || {
        let (version, date) = lines.find_map(parse_release_header)?;
        let mut body = Vec::new();
        let mut fence: Option<(char, usize)> = None;
        while let Some(&line) = lines.peek() {
            if fence.is_none() && line.starts_with("## [") && parse_release_header(line).is_some() {
                break;
            }
            let trimmed = line.trim();
            if let Some((marker, length)) = fence {
                if trimmed.len() >= length && trimmed.trim_matches(marker).is_empty() {
                    fence = None;
                }
            } else if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                let marker = trimmed.as_bytes()[0] as char;
                fence = Some((
                    marker,
                    trimmed.len() - trimmed.trim_start_matches(marker).len(),
                ));
            }
            body.push(line);
            lines.next();
        }
        Some(ReleaseHistoryItem {
            version,
            date,
            markdown: body.join("\n").trim_matches('\n').to_owned(),
        })
    })
}

#[test]
fn release_entries_preserve_markdown_blocks() {
    let text = "## [2.0] - 2026-12-23\r\n\r\n### Fixed\n- [#1](https://example.org)\n  - nested\n\n> note\n```md\n## [example]\n```\n\n## [1.0]\nPrevious";
    let entries: Vec<_> = release_entries(text).collect();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].date, "2026-12-23");
    assert_eq!(
        entries[0].markdown,
        "### Fixed\n- [#1](https://example.org)\n  - nested\n\n> note\n```md\n## [example]\n```"
    );
    assert_eq!(entries[1].markdown, "Previous");
}

/// Load update settings from config file
fn load_update_settings_unlocked() -> Result<UpdateSettings, String> {
    let data_dir = get_data_dir()?;
    let settings_path = data_dir.join("update_settings.json");

    if !settings_path.exists() {
        return Ok(UpdateSettings::default());
    }

    let content = std::fs::read_to_string(&settings_path)
        .map_err(|e| format!("Failed to read settings file: {}", e))?;
    let mut settings: UpdateSettings = match serde_json::from_str(&content) {
        Ok(settings) => settings,
        Err(error) => {
            match crate::modules::atomic_write::quarantine_file(&settings_path, "invalid-json") {
                Ok(Some(backup_path)) => logger::log_warn(&format!(
                    "[UpdateChecker] 更新设置解析失败，已隔离并使用默认设置: path={}, backup={}, error={}",
                    settings_path.display(),
                    backup_path.display(),
                    error
                )),
                Ok(None) => logger::log_warn(&format!(
                    "[UpdateChecker] 更新设置解析失败，文件已不存在，使用默认设置: path={}, error={}",
                    settings_path.display(),
                    error
                )),
                Err(backup_error) => logger::log_warn(&format!(
                    "[UpdateChecker] 更新设置解析失败，隔离失败，使用默认设置: path={}, parse_error={}, backup_error={}",
                    settings_path.display(),
                    error,
                    backup_error
                )),
            }
            return Ok(UpdateSettings::default());
        }
    };

    let mut should_persist = false;
    if settings.check_interval_hours == 0
        || settings.check_interval_hours == LEGACY_DEFAULT_CHECK_INTERVAL_HOURS
        || settings.check_interval_hours == LEGACY_PREVIOUS_DEFAULT_CHECK_INTERVAL_HOURS
    {
        settings.check_interval_hours = DEFAULT_CHECK_INTERVAL_HOURS;
        should_persist = true;
    }

    if should_persist {
        let _ = save_update_settings_unlocked(&settings);
    }

    Ok(settings)
}

pub fn load_update_settings() -> Result<UpdateSettings, String> {
    let _guard = update_settings_lock()
        .lock()
        .map_err(|_| "Update settings lock poisoned".to_string())?;
    load_update_settings_unlocked()
}

/// Save update settings to config file
fn save_update_settings_unlocked(settings: &UpdateSettings) -> Result<(), String> {
    let data_dir = ensure_data_dir()?;

    let settings_path = data_dir.join("update_settings.json");

    let content = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("Failed to serialize settings: {}", e))?;

    crate::modules::atomic_write::write_string_atomic(&settings_path, &content)
        .map_err(|e| format!("Failed to write settings file: {}", e))
}

pub fn patch_update_settings<F>(patch: F) -> Result<UpdateSettings, String>
where
    F: FnOnce(&mut UpdateSettings),
{
    let _guard = update_settings_lock()
        .lock()
        .map_err(|_| "Update settings lock poisoned".to_string())?;
    let mut settings = load_update_settings_unlocked()?;
    patch(&mut settings);
    save_update_settings_unlocked(&settings)?;
    Ok(settings)
}

/// Update last check time
pub fn update_last_check_time() -> Result<(), String> {
    let last_check_time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    patch_update_settings(|settings| settings.last_check_time = last_check_time)?;
    Ok(())
}

/// Check if a version jump occurred (app was updated since last run)
/// Returns Some(VersionJumpInfo) if the current version is higher than the last recorded version
pub fn check_version_jump() -> Result<Option<VersionJumpInfo>, String> {
    let _guard = update_settings_lock()
        .lock()
        .map_err(|_| "Update settings lock poisoned".to_string())?;
    let mut settings = load_update_settings_unlocked()?;
    let current = CURRENT_VERSION.to_string();

    // First run or same version – just record and return
    if settings.last_run_version.is_empty() || settings.last_run_version == current {
        if settings.last_run_version != current {
            settings.last_run_version = current;
            save_update_settings_unlocked(&settings)?;
        }
        return Ok(None);
    }

    let previous = settings.last_run_version.clone();

    // Only trigger if current > previous (upgrade, not downgrade)
    if !compare_versions(&current, &previous) {
        settings.last_run_version = current;
        save_update_settings_unlocked(&settings)?;
        return Ok(None);
    }

    // Update the stored version
    settings.last_run_version = current.clone();
    save_update_settings_unlocked(&settings)?;
    drop(_guard);

    logger::log_info(&format!("检测到版本跳跃: {} -> {}", previous, current));

    Ok(Some(VersionJumpInfo {
        previous_version: previous,
        current_version: current,
        language: super::config::get_user_config().language,
    }))
}
