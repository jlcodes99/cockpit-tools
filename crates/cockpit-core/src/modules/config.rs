//! 配置服务模块
//! 管理应用配置，包括 WebSocket 端口等

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

#[path = "antigravity_launch_preferences.rs"]
mod antigravity_launch_preferences;
pub use antigravity_launch_preferences::{AntigravityDesktopLayout, AntigravityDesktopPermission};

fn deserialize_enum_or_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    Ok(parse_persisted_enum(String::deserialize(deserializer)?).unwrap_or_default())
}

fn parse_persisted_enum<T: serde::de::DeserializeOwned>(value: String) -> Option<T> {
    let deserializer = serde::de::value::StringDeserializer::<serde::de::value::Error>::new(value);
    match T::deserialize(deserializer) {
        Ok(value) => Some(value),
        Err(_) => {
            crate::modules::logger::log_warn(&format!(
                "持久化数据包含未知枚举值，使用字段默认值: type={}",
                std::any::type_name::<T>()
            ));
            None
        }
    }
}

/// 默认 WebSocket 端口
pub const DEFAULT_WS_PORT: u16 = 19528;
/// 默认网页查询服务端口
pub const DEFAULT_REPORT_PORT: u16 = 18081;

/// 端口尝试范围（从配置端口开始，最多尝试 100 个）
pub const PORT_RANGE: u16 = 100;

/// 服务状态配置文件名（供外部客户端读取）
const SERVER_STATUS_FILE: &str = "server.json";

/// 用户配置文件名
const USER_CONFIG_FILE: &str = "config.json";
const USER_CONFIG_LOCK_FILE: &str = "config.json.lock";

/// 服务状态（写入共享文件供其他客户端读取）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerStatus {
    /// WebSocket 服务端口（实际绑定的端口）
    pub ws_port: u16,
    /// 服务版本
    pub version: String,
    /// 进程 ID（用于检测服务是否存活）
    pub pid: u32,
    /// 启动时间戳
    pub started_at: i64,
}

/// 用户配置（持久化存储）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserConfig {
    /// WebSocket 服务是否启用
    #[serde(default = "default_ws_enabled")]
    pub ws_enabled: bool,
    /// WebSocket 首选端口（用户配置的，实际可能不同）
    #[serde(default = "default_ws_port")]
    pub ws_port: u16,
    /// 网页查询服务是否启用
    #[serde(default = "default_report_enabled")]
    pub report_enabled: bool,
    /// 网页查询服务首选端口
    #[serde(default = "default_report_port")]
    pub report_port: u16,
    /// 网页查询服务访问令牌
    #[serde(default = "default_report_token")]
    pub report_token: String,
    /// 全局代理开关（仅对受管启动链路生效）
    #[serde(default = "default_global_proxy_enabled")]
    pub global_proxy_enabled: bool,
    /// 全局代理地址（如 http://127.0.0.1:7890）
    #[serde(default = "default_global_proxy_url")]
    pub global_proxy_url: String,
    /// NO_PROXY 白名单（逗号分隔）
    #[serde(default = "default_global_proxy_no_proxy")]
    pub global_proxy_no_proxy: String,
    /// 界面语言
    #[serde(default = "default_language")]
    pub language: String,
    /// 默认终端
    #[serde(default = "default_default_terminal")]
    pub default_terminal: String,
    /// 应用主题
    #[serde(default = "default_theme")]
    pub theme: String,
    /// 是否减少界面动画
    #[serde(default = "default_reduced_motion_enabled")]
    pub reduced_motion_enabled: bool,
    /// 界面缩放比例
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f64,
    /// 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_auto_refresh")]
    pub auto_refresh_minutes: i32,
    /// Codex 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_codex_auto_refresh")]
    pub codex_auto_refresh_minutes: i32,
    /// OAuth 套餐范围；旧配置默认全部，显式空数组关闭套餐额度轮询。
    #[serde(default = "default_codex_auto_refresh_plan_types")]
    pub codex_auto_refresh_plan_types: Vec<String>,
    /// Codex 切号时是否同步覆盖 WSL 配置 (Windows Only)
    #[serde(default = "default_codex_sync_wsl")]
    pub codex_sync_wsl: bool,
    /// 是否启用 Codex 客户端中的 API 服务额度显示注入
    #[serde(default = "default_codex_app_ui_injection_enabled")]
    pub codex_app_ui_injection_enabled: bool,
    /// Codex WSL 配置目录 (Windows Only)
    #[serde(default = "default_codex_wsl_config_dir")]
    pub codex_wsl_config_dir: String,
    /// Zed 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_zed_auto_refresh")]
    pub zed_auto_refresh_minutes: i32,
    /// GitHub Copilot 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_ghcp_auto_refresh")]
    pub ghcp_auto_refresh_minutes: i32,
    /// Windsurf 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_windsurf_auto_refresh")]
    pub windsurf_auto_refresh_minutes: i32,
    /// Kiro 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_kiro_auto_refresh")]
    pub kiro_auto_refresh_minutes: i32,
    /// Cursor 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_cursor_auto_refresh")]
    pub cursor_auto_refresh_minutes: i32,
    /// CodeBuddy 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_codebuddy_auto_refresh")]
    pub codebuddy_auto_refresh_minutes: i32,
    /// CodeBuddy CN 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_codebuddy_cn_auto_refresh")]
    pub codebuddy_cn_auto_refresh_minutes: i32,
    /// WorkBuddy 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_workbuddy_auto_refresh")]
    pub workbuddy_auto_refresh_minutes: i32,
    /// Qoder 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_qoder_auto_refresh")]
    pub qoder_auto_refresh_minutes: i32,
    /// Trae 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_trae_auto_refresh")]
    pub trae_auto_refresh_minutes: i32,
    #[serde(default = "default_trae_auto_refresh")]
    pub trae_solo_auto_refresh_minutes: i32,
    #[serde(default = "default_trae_auto_refresh")]
    pub trae_cn_auto_refresh_minutes: i32,
    #[serde(default = "default_trae_auto_refresh")]
    pub trae_solo_cn_auto_refresh_minutes: i32,
    /// 窗口关闭行为
    #[serde(default = "default_close_behavior", deserialize_with = "deserialize_enum_or_default")]
    pub close_behavior: CloseWindowBehavior,
    /// 窗口最小化行为（macOS）
    #[serde(
        default = "default_minimize_behavior",
        deserialize_with = "deserialize_enum_or_default",
    )]
    pub minimize_behavior: MinimizeWindowBehavior,
    /// 是否隐藏 Dock 图标（macOS）
    #[serde(default = "default_hide_dock_icon")]
    pub hide_dock_icon: bool,
    /// 是否在启动后自动显示悬浮卡片
    #[serde(default = "default_floating_card_show_on_startup")]
    pub floating_card_show_on_startup: bool,
    /// 悬浮卡片是否默认置顶
    #[serde(default = "default_floating_card_always_on_top")]
    pub floating_card_always_on_top: bool,
    /// 是否启用应用开机自启动
    #[serde(default = "default_app_auto_launch_enabled")]
    pub app_auto_launch_enabled: bool,
    /// 是否在应用启动后触发 Antigravity IDE 唤醒
    #[serde(default = "default_antigravity_startup_wakeup_enabled")]
    pub antigravity_startup_wakeup_enabled: bool,
    /// Antigravity IDE 启动后唤醒延时（秒），0 表示立即
    #[serde(default = "default_antigravity_startup_wakeup_delay_seconds")]
    pub antigravity_startup_wakeup_delay_seconds: i32,
    /// 是否在应用启动后触发 Codex 唤醒
    #[serde(default = "default_codex_startup_wakeup_enabled")]
    pub codex_startup_wakeup_enabled: bool,
    /// Codex 启动后唤醒延时（秒），0 表示立即
    #[serde(default = "default_codex_startup_wakeup_delay_seconds")]
    pub codex_startup_wakeup_delay_seconds: i32,
    /// 关闭悬浮卡片前是否显示确认弹框
    #[serde(default = "default_floating_card_confirm_on_close")]
    pub floating_card_confirm_on_close: bool,
    /// 是否启用定期自动备份
    #[serde(default = "default_auto_backup_enabled")]
    pub auto_backup_enabled: bool,
    /// 自动备份是否包含账号数据
    #[serde(default = "default_auto_backup_include_accounts")]
    pub auto_backup_include_accounts: bool,
    /// 自动备份是否包含配置数据
    #[serde(default = "default_auto_backup_include_config")]
    pub auto_backup_include_config: bool,
    /// 自动备份保留天数
    #[serde(default = "default_auto_backup_retention_days")]
    pub auto_backup_retention_days: i32,
    /// 最近一次自动备份时间（ISO 8601）
    #[serde(default)]
    pub auto_backup_last_backup_at: Option<String>,
    /// 悬浮卡片保存的横向位置（物理像素）
    #[serde(default)]
    pub floating_card_position_x: Option<i32>,
    /// 悬浮卡片保存的纵向位置（物理像素）
    #[serde(default)]
    pub floating_card_position_y: Option<i32>,
    /// OpenCode 启动路径（为空则使用默认路径）
    #[serde(default = "default_opencode_app_path")]
    pub opencode_app_path: String,
    /// Antigravity IDE 启动路径（为空则使用默认路径）
    #[serde(default = "default_antigravity_app_path")]
    pub antigravity_app_path: String,
    /// Codex 启动路径（为空则使用默认路径）
    #[serde(default = "default_codex_app_path")]
    pub codex_app_path: String,
    /// Zed 启动路径（为空则使用默认路径）
    #[serde(default = "default_zed_app_path")]
    pub zed_app_path: String,
    /// VS Code 启动路径（为空则使用默认路径）
    #[serde(default = "default_vscode_app_path")]
    pub vscode_app_path: String,
    /// Windsurf 启动路径（为空则使用默认路径）
    #[serde(default = "default_windsurf_app_path")]
    pub windsurf_app_path: String,
    /// Kiro 启动路径（为空则使用默认路径）
    #[serde(default = "default_kiro_app_path")]
    pub kiro_app_path: String,
    /// Cursor 启动路径（为空则使用默认路径）
    #[serde(default = "default_cursor_app_path")]
    pub cursor_app_path: String,
    /// CodeBuddy 启动路径（为空则使用默认路径）
    #[serde(default = "default_codebuddy_app_path")]
    pub codebuddy_app_path: String,
    /// 切换 CodeBuddy 账号时是否在本机账号间合并本地会话
    #[serde(default = "default_codebuddy_share_sessions_on_switch")]
    pub codebuddy_share_sessions_on_switch: bool,
    /// CodeBuddy CN 启动路径（为空则使用默认路径）
    #[serde(default = "default_codebuddy_cn_app_path")]
    pub codebuddy_cn_app_path: String,
    /// Qoder 启动路径（为空则使用默认路径）
    #[serde(default = "default_qoder_app_path")]
    pub qoder_app_path: String,
    #[serde(default)]
    pub qoder_desktop_app_path: String,
    /// Qoder CN 启动路径（为空则使用自动探测）
    #[serde(default = "default_qoder_cn_app_path")]
    pub qoder_cn_app_path: String,
    #[serde(default)]
    pub qoder_cn_ide_path: String,
    #[serde(default)]
    pub qoder_cn_cli_path: String,
    #[serde(default)]
    pub qoder_cli_path: String,
    /// Trae 启动路径（为空则使用默认路径）
    #[serde(default = "default_trae_app_path")]
    pub trae_app_path: String,
    #[serde(default = "default_trae_app_path")]
    pub trae_solo_app_path: String,
    #[serde(default = "default_trae_app_path")]
    pub trae_cn_app_path: String,
    #[serde(default = "default_trae_app_path")]
    pub trae_solo_cn_app_path: String,
    /// Trae Windows 应用扫描范围（每行一个目录）
    #[serde(default = "default_trae_app_scan_roots")]
    pub trae_app_scan_roots: String,
    #[serde(default = "default_trae_app_scan_roots")]
    pub trae_solo_app_scan_roots: String,
    #[serde(default = "default_trae_app_scan_roots")]
    pub trae_cn_app_scan_roots: String,
    #[serde(default = "default_trae_app_scan_roots")]
    pub trae_solo_cn_app_scan_roots: String,
    /// WorkBuddy 启动路径（为空则使用默认路径）
    #[serde(default = "default_workbuddy_app_path")]
    pub workbuddy_app_path: String,
    /// 切换 WorkBuddy 账号时是否在本机账号间合并本地会话
    #[serde(default = "default_workbuddy_share_sessions_on_switch")]
    pub workbuddy_share_sessions_on_switch: bool,
    /// 切换 Codex 时是否自动重启 OpenCode
    #[serde(default = "default_opencode_sync_on_switch")]
    pub opencode_sync_on_switch: bool,
    /// 切换 Codex 时是否覆盖 OpenCode 登录信息
    #[serde(default = "default_opencode_auth_overwrite_on_switch")]
    pub opencode_auth_overwrite_on_switch: bool,
    /// 切换 GitHub Copilot 时是否自动重启 OpenCode
    #[serde(default = "default_ghcp_opencode_sync_on_switch")]
    pub ghcp_opencode_sync_on_switch: bool,
    /// 切换 GitHub Copilot 时是否覆盖 OpenCode 登录信息
    #[serde(default = "default_ghcp_opencode_auth_overwrite_on_switch")]
    pub ghcp_opencode_auth_overwrite_on_switch: bool,
    /// 切换 Grok 时是否自动重启 OpenCode
    #[serde(default = "default_grok_opencode_sync_on_switch")]
    pub grok_opencode_sync_on_switch: bool,
    /// 切换 Grok 时是否覆盖 OpenCode 登录信息
    #[serde(default = "default_grok_opencode_auth_overwrite_on_switch")]
    pub grok_opencode_auth_overwrite_on_switch: bool,
    /// 切换 GitHub Copilot 时是否自动启动 GitHub Copilot
    #[serde(default = "default_ghcp_launch_on_switch")]
    pub ghcp_launch_on_switch: bool,
    /// 切换 Codex 时是否覆盖 OpenClaw 登录信息
    #[serde(default = "default_openclaw_auth_overwrite_on_switch")]
    pub openclaw_auth_overwrite_on_switch: bool,
    /// 切换 Codex 时是否自动启动/重启 Codex App
    #[serde(default = "default_codex_launch_on_switch")]
    pub codex_launch_on_switch: bool,
    /// 启动时是否自动恢复 Codex 代理接管状态
    #[serde(default = "default_codex_auto_restore_takeover_on_launch")]
    pub codex_auto_restore_takeover_on_launch: bool,
    /// OAuth 切号时保留经过本地集成记录验证的外部桥接（默认关闭）。
    #[serde(default)]
    pub codex_preserve_verified_external_bridge: bool,
    /// Antigravity 切号是否启用“本地落盘 + 扩展无感”且不重启
    #[serde(default = "default_antigravity_dual_switch_no_restart_enabled")]
    pub antigravity_dual_switch_no_restart_enabled: bool,
    #[serde(default)]
    pub antigravity_desktop_chinese_enabled: bool,
    #[serde(default, deserialize_with = "deserialize_enum_or_default")]
    pub antigravity_desktop_layout: AntigravityDesktopLayout,
    #[serde(default, deserialize_with = "deserialize_enum_or_default")]
    pub antigravity_desktop_permission: AntigravityDesktopPermission,
    /// 是否启用自动切号
    #[serde(default = "default_auto_switch_enabled")]
    pub auto_switch_enabled: bool,
    /// 自动切号阈值（百分比），任意模型配额低于此值触发
    #[serde(default = "default_auto_switch_threshold")]
    pub auto_switch_threshold: i32,
    /// 自动切号触发模式：any_group | selected_groups
    #[serde(default = "default_auto_switch_scope_mode")]
    pub auto_switch_scope_mode: String,
    /// 自动切号指定模型分组（分组 ID）
    #[serde(default = "default_auto_switch_selected_group_ids")]
    pub auto_switch_selected_group_ids: Vec<String>,
    /// 自动切号账号范围模式：all_accounts | selected_accounts
    #[serde(default = "default_auto_switch_account_scope_mode")]
    pub auto_switch_account_scope_mode: String,
    /// 自动切号指定账号（账号 ID）
    #[serde(default = "default_auto_switch_selected_account_ids")]
    pub auto_switch_selected_account_ids: Vec<String>,
    /// 是否启用 Codex 自动切号
    #[serde(default = "default_codex_auto_switch_enabled")]
    pub codex_auto_switch_enabled: bool,
    /// Codex 短周期自动切号阈值；缺少时长时用于 primary_window（百分比）
    #[serde(default = "default_codex_auto_switch_primary_threshold")]
    pub codex_auto_switch_primary_threshold: i32,
    /// Codex 周额度自动切号阈值；缺少时长时用于 secondary_window（百分比）
    #[serde(default = "default_codex_auto_switch_secondary_threshold")]
    pub codex_auto_switch_secondary_threshold: i32,
    /// Codex 自动切号账号范围模式：all_accounts | selected_accounts
    #[serde(default = "default_codex_auto_switch_account_scope_mode")]
    pub codex_auto_switch_account_scope_mode: String,
    /// Codex 自动切号指定账号（账号 ID）
    #[serde(default = "default_codex_auto_switch_selected_account_ids")]
    pub codex_auto_switch_selected_account_ids: Vec<String>,
    /// 是否启用配额预警通知
    #[serde(default = "default_quota_alert_enabled")]
    pub quota_alert_enabled: bool,
    /// 配额预警阈值（百分比），任意模型配额低于此值触发
    #[serde(default = "default_quota_alert_threshold")]
    pub quota_alert_threshold: i32,
    /// 是否启用 Codex 配额预警通知
    #[serde(default = "default_codex_quota_alert_enabled")]
    pub codex_quota_alert_enabled: bool,
    /// Codex 配额预警阈值（百分比）
    #[serde(default = "default_codex_quota_alert_threshold")]
    pub codex_quota_alert_threshold: i32,
    /// 是否启用 Zed 配额预警通知
    #[serde(default = "default_zed_quota_alert_enabled")]
    pub zed_quota_alert_enabled: bool,
    /// Zed 配额预警阈值（百分比）
    #[serde(default = "default_zed_quota_alert_threshold")]
    pub zed_quota_alert_threshold: i32,
    /// Codex 短周期预警阈值；缺少时长时用于 primary_window（百分比）
    #[serde(default = "default_codex_quota_alert_primary_threshold")]
    pub codex_quota_alert_primary_threshold: i32,
    /// Codex 周额度预警阈值；缺少时长时用于 secondary_window（百分比）
    #[serde(default = "default_codex_quota_alert_secondary_threshold")]
    pub codex_quota_alert_secondary_threshold: i32,
    /// 是否启用 GitHub Copilot 配额预警通知
    #[serde(default = "default_ghcp_quota_alert_enabled")]
    pub ghcp_quota_alert_enabled: bool,
    /// GitHub Copilot 配额预警阈值（百分比）
    #[serde(default = "default_ghcp_quota_alert_threshold")]
    pub ghcp_quota_alert_threshold: i32,
    /// 是否启用 Windsurf 配额预警通知
    #[serde(default = "default_windsurf_quota_alert_enabled")]
    pub windsurf_quota_alert_enabled: bool,
    /// Windsurf 配额预警阈值（百分比）
    #[serde(default = "default_windsurf_quota_alert_threshold")]
    pub windsurf_quota_alert_threshold: i32,
    /// 是否启用 Kiro 配额预警通知
    #[serde(default = "default_kiro_quota_alert_enabled")]
    pub kiro_quota_alert_enabled: bool,
    /// Kiro 配额预警阈值（百分比）
    #[serde(default = "default_kiro_quota_alert_threshold")]
    pub kiro_quota_alert_threshold: i32,
    /// 是否启用 Cursor 配额预警通知
    #[serde(default = "default_cursor_quota_alert_enabled")]
    pub cursor_quota_alert_enabled: bool,
    /// Cursor 配额预警阈值（百分比）
    #[serde(default = "default_cursor_quota_alert_threshold")]
    pub cursor_quota_alert_threshold: i32,
    /// 是否启用 CodeBuddy 配额预警通知
    #[serde(default = "default_codebuddy_quota_alert_enabled")]
    pub codebuddy_quota_alert_enabled: bool,
    /// CodeBuddy 配额预警阈值（百分比）
    #[serde(default = "default_codebuddy_quota_alert_threshold")]
    pub codebuddy_quota_alert_threshold: i32,
    /// 是否启用 CodeBuddy CN 配额预警通知
    #[serde(default = "default_codebuddy_cn_quota_alert_enabled")]
    pub codebuddy_cn_quota_alert_enabled: bool,
    /// CodeBuddy CN 配额预警阈值（百分比）
    #[serde(default = "default_codebuddy_cn_quota_alert_threshold")]
    pub codebuddy_cn_quota_alert_threshold: i32,
    /// 是否启用 Qoder 配额预警通知
    #[serde(default = "default_qoder_quota_alert_enabled")]
    pub qoder_quota_alert_enabled: bool,
    /// Qoder 配额预警阈值（百分比）
    #[serde(default = "default_qoder_quota_alert_threshold")]
    pub qoder_quota_alert_threshold: i32,
    /// 是否启用 Trae 配额预警通知
    #[serde(default = "default_trae_quota_alert_enabled")]
    pub trae_quota_alert_enabled: bool,
    /// Trae 配额预警阈值（百分比）
    #[serde(default = "default_trae_quota_alert_threshold")]
    pub trae_quota_alert_threshold: i32,
    #[serde(default = "default_trae_quota_alert_enabled")]
    pub trae_solo_quota_alert_enabled: bool,
    #[serde(default = "default_trae_quota_alert_threshold")]
    pub trae_solo_quota_alert_threshold: i32,
    #[serde(default = "default_trae_quota_alert_enabled")]
    pub trae_cn_quota_alert_enabled: bool,
    #[serde(default = "default_trae_quota_alert_threshold")]
    pub trae_cn_quota_alert_threshold: i32,
    #[serde(default = "default_trae_quota_alert_enabled")]
    pub trae_solo_cn_quota_alert_enabled: bool,
    #[serde(default = "default_trae_quota_alert_threshold")]
    pub trae_solo_cn_quota_alert_threshold: i32,
    /// 是否启用 WorkBuddy 配额预警通知
    #[serde(default = "default_workbuddy_quota_alert_enabled")]
    pub workbuddy_quota_alert_enabled: bool,
    /// WorkBuddy 配额预警阈值（百分比）
    #[serde(default = "default_workbuddy_quota_alert_threshold")]
    pub workbuddy_quota_alert_threshold: i32,
    /// 保留宿主应用新增但 CLI 尚未建模的配置字段。
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// 窗口关闭行为
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum CloseWindowBehavior {
    /// 每次询问
    Ask,
    /// 最小化到托盘
    Minimize,
    /// 退出应用
    Quit,
}

impl Default for CloseWindowBehavior {
    fn default() -> Self {
        CloseWindowBehavior::Ask
    }
}

/// 窗口最小化行为（macOS）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum MinimizeWindowBehavior {
    /// 程序坞 + 菜单栏（系统默认最小化）
    DockAndTray,
    /// 仅菜单栏（最小化时隐藏窗口）
    TrayOnly,
}

impl Default for MinimizeWindowBehavior {
    fn default() -> Self {
        MinimizeWindowBehavior::DockAndTray
    }
}

fn default_ws_enabled() -> bool {
    true
}
fn default_ws_port() -> u16 {
    DEFAULT_WS_PORT
}
fn default_report_enabled() -> bool {
    false
}
fn default_report_port() -> u16 {
    DEFAULT_REPORT_PORT
}
fn default_report_token() -> String {
    "change-this-token".to_string()
}
fn default_global_proxy_enabled() -> bool {
    false
}
fn default_global_proxy_url() -> String {
    String::new()
}
fn default_global_proxy_no_proxy() -> String {
    "127.0.0.1,localhost,::1".to_string()
}
fn default_language() -> String {
    "zh-cn".to_string()
}
fn default_default_terminal() -> String {
    "system".to_string()
}
fn default_theme() -> String {
    "system".to_string()
}
fn default_reduced_motion_enabled() -> bool {
    false
}
fn default_ui_scale() -> f64 {
    1.0
}
fn default_auto_refresh() -> i32 {
    10
} // 默认 10 分钟
fn default_codex_auto_refresh() -> i32 {
    10
} // 默认 10 分钟
fn default_codex_auto_refresh_plan_types() -> Vec<String> {
    ["free", "go", "plus", "pro", "team", "business", "enterprise", "edu_k12", "unknown"]
        .into_iter().map(str::to_string).collect()
}
fn default_codex_sync_wsl() -> bool {
    false
}
fn default_codex_app_ui_injection_enabled() -> bool {
    true
}
fn default_codex_wsl_config_dir() -> String {
    String::new()
}
fn default_zed_auto_refresh() -> i32 {
    10
}
fn default_ghcp_auto_refresh() -> i32 {
    10
} // 默认 10 分钟
fn default_windsurf_auto_refresh() -> i32 {
    10
} // 默认 10 分钟
fn default_kiro_auto_refresh() -> i32 {
    10
} // 默认 10 分钟
fn default_cursor_auto_refresh() -> i32 {
    10
} // 默认 10 分钟
fn default_codebuddy_auto_refresh() -> i32 {
    10
}
fn default_codebuddy_cn_auto_refresh() -> i32 {
    10
}
fn default_workbuddy_auto_refresh() -> i32 {
    10
}
fn default_qoder_auto_refresh() -> i32 {
    10
}
fn default_trae_auto_refresh() -> i32 {
    10
}
fn default_close_behavior() -> CloseWindowBehavior {
    CloseWindowBehavior::Ask
}
fn default_minimize_behavior() -> MinimizeWindowBehavior {
    MinimizeWindowBehavior::DockAndTray
}
fn default_hide_dock_icon() -> bool {
    false
}
fn default_floating_card_show_on_startup() -> bool {
    false
}
fn default_floating_card_always_on_top() -> bool {
    false
}
fn default_app_auto_launch_enabled() -> bool {
    false
}
fn default_antigravity_startup_wakeup_enabled() -> bool {
    false
}
fn default_antigravity_startup_wakeup_delay_seconds() -> i32 {
    0
}
fn default_codex_startup_wakeup_enabled() -> bool {
    false
}
fn default_codex_startup_wakeup_delay_seconds() -> i32 {
    0
}
fn default_floating_card_confirm_on_close() -> bool {
    true
}
pub fn default_auto_backup_enabled() -> bool {
    true
}
pub fn default_auto_backup_include_accounts() -> bool {
    true
}
pub fn default_auto_backup_include_config() -> bool {
    true
}
pub fn default_auto_backup_retention_days() -> i32 {
    3
}
pub fn sanitize_auto_backup_retention_days(raw: i32) -> i32 {
    raw.clamp(1, 365)
}
pub fn normalize_auto_backup_selection(
    include_accounts: bool,
    include_config: bool,
) -> (bool, bool) {
    if !include_accounts && !include_config {
        (
            default_auto_backup_include_accounts(),
            default_auto_backup_include_config(),
        )
    } else {
        (include_accounts, include_config)
    }
}
fn default_opencode_app_path() -> String {
    String::new()
}
fn default_antigravity_app_path() -> String {
    String::new()
}
fn default_codex_app_path() -> String {
    String::new()
}
fn default_zed_app_path() -> String {
    String::new()
}
fn default_vscode_app_path() -> String {
    String::new()
}
fn default_windsurf_app_path() -> String {
    String::new()
}
fn default_kiro_app_path() -> String {
    String::new()
}
fn default_cursor_app_path() -> String {
    String::new()
}
fn default_codebuddy_app_path() -> String {
    String::new()
}
fn default_codebuddy_share_sessions_on_switch() -> bool {
    false
}
fn default_codebuddy_cn_app_path() -> String {
    String::new()
}
fn default_qoder_app_path() -> String {
    String::new()
}
fn default_qoder_cn_app_path() -> String {
    String::new()
}
fn default_trae_app_path() -> String {
    String::new()
}
fn default_trae_app_scan_roots() -> String {
    String::new()
}
fn default_workbuddy_app_path() -> String {
    String::new()
}
fn default_workbuddy_share_sessions_on_switch() -> bool {
    false
}
fn default_opencode_sync_on_switch() -> bool {
    false
}
fn default_opencode_auth_overwrite_on_switch() -> bool {
    false
}
fn default_ghcp_opencode_sync_on_switch() -> bool {
    false
}
fn default_ghcp_opencode_auth_overwrite_on_switch() -> bool {
    false
}
fn default_grok_opencode_sync_on_switch() -> bool {
    false
}
fn default_grok_opencode_auth_overwrite_on_switch() -> bool {
    false
}
fn default_ghcp_launch_on_switch() -> bool {
    true
}
fn default_openclaw_auth_overwrite_on_switch() -> bool {
    false
}
fn default_codex_launch_on_switch() -> bool {
    true
}
fn default_codex_auto_restore_takeover_on_launch() -> bool {
    true
}
fn default_antigravity_dual_switch_no_restart_enabled() -> bool {
    false
}
fn default_auto_switch_enabled() -> bool {
    false
}
fn default_auto_switch_threshold() -> i32 {
    5
}
fn default_auto_switch_scope_mode() -> String {
    "any_group".to_string()
}
fn default_auto_switch_selected_group_ids() -> Vec<String> {
    Vec::new()
}
fn default_auto_switch_account_scope_mode() -> String {
    "all_accounts".to_string()
}
fn default_auto_switch_selected_account_ids() -> Vec<String> {
    Vec::new()
}
fn default_codex_auto_switch_enabled() -> bool {
    false
}
fn default_codex_auto_switch_primary_threshold() -> i32 {
    20
}
fn default_codex_auto_switch_secondary_threshold() -> i32 {
    20
}
fn default_codex_auto_switch_account_scope_mode() -> String {
    "all_accounts".to_string()
}
fn default_codex_auto_switch_selected_account_ids() -> Vec<String> {
    Vec::new()
}
fn default_quota_alert_enabled() -> bool {
    false
}
fn default_quota_alert_threshold() -> i32 {
    20
}
fn default_codex_quota_alert_enabled() -> bool {
    false
}
fn default_codex_quota_alert_threshold() -> i32 {
    20
}
fn default_zed_quota_alert_enabled() -> bool {
    false
}
fn default_zed_quota_alert_threshold() -> i32 {
    20
}
fn default_codex_quota_alert_primary_threshold() -> i32 {
    20
}
fn default_codex_quota_alert_secondary_threshold() -> i32 {
    20
}
fn default_ghcp_quota_alert_enabled() -> bool {
    false
}
fn default_ghcp_quota_alert_threshold() -> i32 {
    20
}
fn default_windsurf_quota_alert_enabled() -> bool {
    false
}
fn default_windsurf_quota_alert_threshold() -> i32 {
    20
}
fn default_kiro_quota_alert_enabled() -> bool {
    false
}
fn default_kiro_quota_alert_threshold() -> i32 {
    20
}
fn default_cursor_quota_alert_enabled() -> bool {
    false
}
fn default_cursor_quota_alert_threshold() -> i32 {
    20
}
fn default_codebuddy_quota_alert_enabled() -> bool {
    false
}
fn default_codebuddy_quota_alert_threshold() -> i32 {
    20
}
fn default_codebuddy_cn_quota_alert_enabled() -> bool {
    false
}
fn default_codebuddy_cn_quota_alert_threshold() -> i32 {
    20
}
fn default_qoder_quota_alert_enabled() -> bool {
    false
}
fn default_qoder_quota_alert_threshold() -> i32 {
    20
}
fn default_trae_quota_alert_enabled() -> bool {
    false
}
fn default_trae_quota_alert_threshold() -> i32 {
    20
}
fn default_workbuddy_quota_alert_enabled() -> bool {
    false
}
fn default_workbuddy_quota_alert_threshold() -> i32 {
    20
}

impl Default for UserConfig {
    fn default() -> Self {
        Self {
            ws_enabled: true,
            ws_port: DEFAULT_WS_PORT,
            report_enabled: default_report_enabled(),
            report_port: default_report_port(),
            report_token: default_report_token(),
            global_proxy_enabled: default_global_proxy_enabled(),
            global_proxy_url: default_global_proxy_url(),
            global_proxy_no_proxy: default_global_proxy_no_proxy(),
            language: default_language(),
            default_terminal: default_default_terminal(),
            theme: default_theme(),
            reduced_motion_enabled: default_reduced_motion_enabled(),
            ui_scale: default_ui_scale(),
            auto_refresh_minutes: default_auto_refresh(),
            codex_auto_refresh_minutes: default_codex_auto_refresh(),
            codex_auto_refresh_plan_types: default_codex_auto_refresh_plan_types(),
            codex_sync_wsl: default_codex_sync_wsl(),
            codex_app_ui_injection_enabled: default_codex_app_ui_injection_enabled(),
            codex_wsl_config_dir: default_codex_wsl_config_dir(),
            zed_auto_refresh_minutes: default_zed_auto_refresh(),
            ghcp_auto_refresh_minutes: default_ghcp_auto_refresh(),
            windsurf_auto_refresh_minutes: default_windsurf_auto_refresh(),
            kiro_auto_refresh_minutes: default_kiro_auto_refresh(),
            cursor_auto_refresh_minutes: default_cursor_auto_refresh(),
            codebuddy_auto_refresh_minutes: default_codebuddy_auto_refresh(),
            codebuddy_cn_auto_refresh_minutes: default_codebuddy_cn_auto_refresh(),
            workbuddy_auto_refresh_minutes: default_workbuddy_auto_refresh(),
            qoder_auto_refresh_minutes: default_qoder_auto_refresh(),
            trae_auto_refresh_minutes: default_trae_auto_refresh(),
            trae_solo_auto_refresh_minutes: default_trae_auto_refresh(),
            trae_cn_auto_refresh_minutes: default_trae_auto_refresh(),
            trae_solo_cn_auto_refresh_minutes: default_trae_auto_refresh(),
            close_behavior: default_close_behavior(),
            minimize_behavior: default_minimize_behavior(),
            hide_dock_icon: default_hide_dock_icon(),
            floating_card_show_on_startup: default_floating_card_show_on_startup(),
            floating_card_always_on_top: default_floating_card_always_on_top(),
            app_auto_launch_enabled: default_app_auto_launch_enabled(),
            antigravity_startup_wakeup_enabled: default_antigravity_startup_wakeup_enabled(),
            antigravity_startup_wakeup_delay_seconds:
                default_antigravity_startup_wakeup_delay_seconds(),
            codex_startup_wakeup_enabled: default_codex_startup_wakeup_enabled(),
            codex_startup_wakeup_delay_seconds: default_codex_startup_wakeup_delay_seconds(),
            floating_card_confirm_on_close: default_floating_card_confirm_on_close(),
            auto_backup_enabled: default_auto_backup_enabled(),
            auto_backup_include_accounts: default_auto_backup_include_accounts(),
            auto_backup_include_config: default_auto_backup_include_config(),
            auto_backup_retention_days: default_auto_backup_retention_days(),
            auto_backup_last_backup_at: None,
            floating_card_position_x: None,
            floating_card_position_y: None,
            opencode_app_path: default_opencode_app_path(),
            antigravity_app_path: default_antigravity_app_path(),
            codex_app_path: default_codex_app_path(),
            zed_app_path: default_zed_app_path(),
            vscode_app_path: default_vscode_app_path(),
            windsurf_app_path: default_windsurf_app_path(),
            kiro_app_path: default_kiro_app_path(),
            cursor_app_path: default_cursor_app_path(),
            codebuddy_app_path: default_codebuddy_app_path(),
            codebuddy_share_sessions_on_switch: default_codebuddy_share_sessions_on_switch(),
            codebuddy_cn_app_path: default_codebuddy_cn_app_path(),
            qoder_app_path: default_qoder_app_path(),
            qoder_desktop_app_path: String::new(),
            qoder_cn_app_path: default_qoder_cn_app_path(),
            qoder_cn_ide_path: String::new(),
            qoder_cn_cli_path: String::new(),
            qoder_cli_path: String::new(),
            trae_app_path: default_trae_app_path(),
            trae_solo_app_path: default_trae_app_path(),
            trae_cn_app_path: default_trae_app_path(),
            trae_solo_cn_app_path: default_trae_app_path(),
            trae_app_scan_roots: default_trae_app_scan_roots(),
            trae_solo_app_scan_roots: default_trae_app_scan_roots(),
            trae_cn_app_scan_roots: default_trae_app_scan_roots(),
            trae_solo_cn_app_scan_roots: default_trae_app_scan_roots(),
            workbuddy_app_path: default_workbuddy_app_path(),
            workbuddy_share_sessions_on_switch: default_workbuddy_share_sessions_on_switch(),
            opencode_sync_on_switch: default_opencode_sync_on_switch(),
            opencode_auth_overwrite_on_switch: default_opencode_auth_overwrite_on_switch(),
            ghcp_opencode_sync_on_switch: default_ghcp_opencode_sync_on_switch(),
            ghcp_opencode_auth_overwrite_on_switch: default_ghcp_opencode_auth_overwrite_on_switch(
            ),
            grok_opencode_sync_on_switch: default_grok_opencode_sync_on_switch(),
            grok_opencode_auth_overwrite_on_switch: default_grok_opencode_auth_overwrite_on_switch(
            ),
            ghcp_launch_on_switch: default_ghcp_launch_on_switch(),
            openclaw_auth_overwrite_on_switch: default_openclaw_auth_overwrite_on_switch(),
            codex_launch_on_switch: default_codex_launch_on_switch(),
            codex_auto_restore_takeover_on_launch:
                default_codex_auto_restore_takeover_on_launch(),
            codex_preserve_verified_external_bridge: false,
            antigravity_dual_switch_no_restart_enabled:
                default_antigravity_dual_switch_no_restart_enabled(),
            antigravity_desktop_chinese_enabled: false,
            antigravity_desktop_layout: AntigravityDesktopLayout::default(),
            antigravity_desktop_permission: AntigravityDesktopPermission::default(),
            auto_switch_enabled: default_auto_switch_enabled(),
            auto_switch_threshold: default_auto_switch_threshold(),
            auto_switch_scope_mode: default_auto_switch_scope_mode(),
            auto_switch_selected_group_ids: default_auto_switch_selected_group_ids(),
            auto_switch_account_scope_mode: default_auto_switch_account_scope_mode(),
            auto_switch_selected_account_ids: default_auto_switch_selected_account_ids(),
            codex_auto_switch_enabled: default_codex_auto_switch_enabled(),
            codex_auto_switch_primary_threshold: default_codex_auto_switch_primary_threshold(),
            codex_auto_switch_secondary_threshold: default_codex_auto_switch_secondary_threshold(),
            codex_auto_switch_account_scope_mode: default_codex_auto_switch_account_scope_mode(),
            codex_auto_switch_selected_account_ids: default_codex_auto_switch_selected_account_ids(
            ),
            quota_alert_enabled: default_quota_alert_enabled(),
            quota_alert_threshold: default_quota_alert_threshold(),
            codex_quota_alert_enabled: default_codex_quota_alert_enabled(),
            codex_quota_alert_threshold: default_codex_quota_alert_threshold(),
            zed_quota_alert_enabled: default_zed_quota_alert_enabled(),
            zed_quota_alert_threshold: default_zed_quota_alert_threshold(),
            codex_quota_alert_primary_threshold: default_codex_quota_alert_primary_threshold(),
            codex_quota_alert_secondary_threshold: default_codex_quota_alert_secondary_threshold(),
            ghcp_quota_alert_enabled: default_ghcp_quota_alert_enabled(),
            ghcp_quota_alert_threshold: default_ghcp_quota_alert_threshold(),
            windsurf_quota_alert_enabled: default_windsurf_quota_alert_enabled(),
            windsurf_quota_alert_threshold: default_windsurf_quota_alert_threshold(),
            kiro_quota_alert_enabled: default_kiro_quota_alert_enabled(),
            kiro_quota_alert_threshold: default_kiro_quota_alert_threshold(),
            cursor_quota_alert_enabled: default_cursor_quota_alert_enabled(),
            cursor_quota_alert_threshold: default_cursor_quota_alert_threshold(),
            codebuddy_quota_alert_enabled: default_codebuddy_quota_alert_enabled(),
            codebuddy_quota_alert_threshold: default_codebuddy_quota_alert_threshold(),
            codebuddy_cn_quota_alert_enabled: default_codebuddy_cn_quota_alert_enabled(),
            codebuddy_cn_quota_alert_threshold: default_codebuddy_cn_quota_alert_threshold(),
            qoder_quota_alert_enabled: default_qoder_quota_alert_enabled(),
            qoder_quota_alert_threshold: default_qoder_quota_alert_threshold(),
            trae_quota_alert_enabled: default_trae_quota_alert_enabled(),
            trae_quota_alert_threshold: default_trae_quota_alert_threshold(),
            trae_solo_quota_alert_enabled: default_trae_quota_alert_enabled(),
            trae_solo_quota_alert_threshold: default_trae_quota_alert_threshold(),
            trae_cn_quota_alert_enabled: default_trae_quota_alert_enabled(),
            trae_cn_quota_alert_threshold: default_trae_quota_alert_threshold(),
            trae_solo_cn_quota_alert_enabled: default_trae_quota_alert_enabled(),
            trae_solo_cn_quota_alert_threshold: default_trae_quota_alert_threshold(),
            workbuddy_quota_alert_enabled: default_workbuddy_quota_alert_enabled(),
            workbuddy_quota_alert_threshold: default_workbuddy_quota_alert_threshold(),
            extra: Map::new(),
        }
    }
}

/// 运行时状态
struct RuntimeState {
    /// 当前实际使用的端口
    actual_port: Option<u16>,
    /// 用户配置
    user_config: UserConfig,
}

/// 全局运行时状态
static RUNTIME_STATE: OnceLock<RwLock<RuntimeState>> = OnceLock::new();
static INHERITED_PROXY_ENV: OnceLock<Vec<(&'static str, Option<String>)>> = OnceLock::new();

fn get_runtime_state() -> &'static RwLock<RuntimeState> {
    RUNTIME_STATE.get_or_init(|| {
        let initial_config = load_user_config().unwrap_or_default();
        // 让应用内 reqwest 客户端与用户全局代理设置保持一致。
        sync_global_proxy_env(&initial_config);
        RwLock::new(RuntimeState {
            actual_port: None,
            user_config: initial_config,
        })
    })
}

const MANAGED_PROXY_SET_KEYS: [&str; 6] = [
    "http_proxy",
    "https_proxy",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "all_proxy",
    "ALL_PROXY",
];

const MANAGED_PROXY_NO_PROXY_KEYS: [&str; 2] = ["no_proxy", "NO_PROXY"];

fn inherited_proxy_env() -> &'static Vec<(&'static str, Option<String>)> {
    INHERITED_PROXY_ENV.get_or_init(|| {
        MANAGED_PROXY_SET_KEYS
            .iter()
            .chain(MANAGED_PROXY_NO_PROXY_KEYS.iter())
            .map(|key| (*key, std::env::var(key).ok()))
            .collect()
    })
}

fn managed_proxy_env_pairs(config: &UserConfig) -> Vec<(&'static str, String)> {
    if !config.global_proxy_enabled {
        return Vec::new();
    }

    let proxy_url = config.global_proxy_url.trim();
    if proxy_url.is_empty() {
        return Vec::new();
    }

    let mut pairs = Vec::with_capacity(8);
    for key in MANAGED_PROXY_SET_KEYS {
        pairs.push((key, proxy_url.to_string()));
    }

    let no_proxy = config.global_proxy_no_proxy.trim();
    if !no_proxy.is_empty() {
        for key in MANAGED_PROXY_NO_PROXY_KEYS {
            pairs.push((key, no_proxy.to_string()));
        }
    }

    pairs
}

fn clear_managed_proxy_env() {
    for key in MANAGED_PROXY_SET_KEYS {
        std::env::remove_var(key);
    }
    for key in MANAGED_PROXY_NO_PROXY_KEYS {
        std::env::remove_var(key);
    }
}

fn restore_inherited_proxy_env() {
    clear_managed_proxy_env();

    let mut restored_keys = Vec::new();
    for (key, value) in inherited_proxy_env() {
        if let Some(value) = value {
            std::env::set_var(key, value);
            restored_keys.push(*key);
        }
    }

    if restored_keys.is_empty() {
        crate::modules::logger::log_info(
            "[Proxy] 应用内未启用全局代理，已恢复启动时继承环境（未携带代理变量）",
        );
        return;
    }

    crate::modules::logger::log_info(&format!(
        "[Proxy] 应用内未启用全局代理，已恢复启动时继承环境 keys={}",
        restored_keys.join(",")
    ));
}

pub fn sync_global_proxy_env(config: &UserConfig) {
    let pairs = managed_proxy_env_pairs(config);
    if pairs.is_empty() {
        restore_inherited_proxy_env();
        return;
    }

    clear_managed_proxy_env();

    let mut applied_keys = Vec::with_capacity(pairs.len());
    for (key, value) in pairs {
        std::env::set_var(key, value);
        applied_keys.push(key);
    }

    crate::modules::logger::log_info(&format!(
        "[Proxy] 应用内全局代理环境已同步 keys={}",
        applied_keys.join(",")
    ));
}

/// 获取数据目录路径
pub fn get_data_dir() -> Result<PathBuf, String> {
    crate::modules::data_paths::resolve_data_dir()
}

/// 获取共享目录路径（供其他模块使用）
pub fn get_shared_dir() -> PathBuf {
    get_data_dir().unwrap_or_else(|_| crate::modules::data_paths::fallback_data_dir())
}

/// 获取服务状态文件路径
pub fn get_server_status_path() -> Result<PathBuf, String> {
    let data_dir = get_data_dir()?;
    Ok(data_dir.join(SERVER_STATUS_FILE))
}

/// 获取用户配置文件路径
pub fn get_user_config_path() -> Result<PathBuf, String> {
    let data_dir = get_data_dir()?;
    Ok(data_dir.join(USER_CONFIG_FILE))
}

/// 加载用户配置
pub fn load_user_config() -> Result<UserConfig, String> {
    let config_path = get_user_config_path()?;

    if !config_path.exists() {
        return Ok(UserConfig::default());
    }

    let content =
        fs::read_to_string(&config_path).map_err(|e| format!("读取配置文件失败: {}", e))?;

    let mut value: serde_json::Value = match serde_json::from_str(&content) {
        Ok(value) => value,
        Err(error) => {
            match crate::modules::atomic_write::quarantine_file(&config_path, "invalid-json") {
                Ok(Some(backup_path)) => crate::modules::logger::log_warn(&format!(
                    "配置文件解析失败，已隔离并使用默认配置: path={}, backup={}, error={}",
                    config_path.display(),
                    backup_path.display(),
                    error
                )),
                Ok(None) => crate::modules::logger::log_warn(&format!(
                    "配置文件解析失败，文件已不存在，使用默认配置: path={}, error={}",
                    config_path.display(),
                    error
                )),
                Err(backup_error) => crate::modules::logger::log_warn(&format!(
                    "配置文件解析失败，隔离失败，使用默认配置: path={}, parse_error={}, backup_error={}",
                    config_path.display(),
                    error,
                    backup_error
                )),
            }
            return Ok(UserConfig::default());
        }
    };

    // 兼容旧配置：平台独立预警字段不存在时，继承历史全局预警配置
    if let Some(obj) = value.as_object_mut() {
        if !obj.contains_key("kiro_auto_refresh_minutes") {
            let inherited_refresh = obj
                .get("windsurf_auto_refresh_minutes")
                .and_then(|v| v.as_i64())
                .map(|v| v as i32)
                .unwrap_or_else(default_kiro_auto_refresh);
            obj.insert(
                "kiro_auto_refresh_minutes".to_string(),
                json!(inherited_refresh),
            );
        }

        if !obj.contains_key("cursor_auto_refresh_minutes") {
            let inherited_refresh = obj
                .get("kiro_auto_refresh_minutes")
                .or_else(|| obj.get("windsurf_auto_refresh_minutes"))
                .and_then(|v| v.as_i64())
                .map(|v| v as i32)
                .unwrap_or_else(default_cursor_auto_refresh);
            obj.insert(
                "cursor_auto_refresh_minutes".to_string(),
                json!(inherited_refresh),
            );
        }

        if !obj.contains_key("codex_sync_wsl") {
            obj.insert(
                "codex_sync_wsl".to_string(),
                json!(default_codex_sync_wsl()),
            );
        }

        if !obj.contains_key("codex_wsl_config_dir") {
            obj.insert(
                "codex_wsl_config_dir".to_string(),
                json!(default_codex_wsl_config_dir()),
            );
        }

        if !obj.contains_key("qoder_auto_refresh_minutes") {
            let inherited_refresh = obj
                .get("cursor_auto_refresh_minutes")
                .or_else(|| obj.get("kiro_auto_refresh_minutes"))
                .and_then(|v| v.as_i64())
                .map(|v| v as i32)
                .unwrap_or_else(default_qoder_auto_refresh);
            obj.insert(
                "qoder_auto_refresh_minutes".to_string(),
                json!(inherited_refresh),
            );
        }

        if !obj.contains_key("codebuddy_cn_auto_refresh_minutes") {
            let inherited_refresh = obj
                .get("codebuddy_auto_refresh_minutes")
                .and_then(|v| v.as_i64())
                .map(|v| v as i32)
                .unwrap_or_else(default_codebuddy_cn_auto_refresh);
            obj.insert(
                "codebuddy_cn_auto_refresh_minutes".to_string(),
                json!(inherited_refresh),
            );
        }

        if !obj.contains_key("workbuddy_auto_refresh_minutes") {
            let inherited_refresh = obj
                .get("codebuddy_cn_auto_refresh_minutes")
                .or_else(|| obj.get("codebuddy_auto_refresh_minutes"))
                .and_then(|v| v.as_i64())
                .map(|v| v as i32)
                .unwrap_or_else(default_workbuddy_auto_refresh);
            obj.insert(
                "workbuddy_auto_refresh_minutes".to_string(),
                json!(inherited_refresh),
            );
        }

        if !obj.contains_key("trae_auto_refresh_minutes") {
            let inherited_refresh = obj
                .get("qoder_auto_refresh_minutes")
                .and_then(|v| v.as_i64())
                .map(|v| v as i32)
                .unwrap_or_else(default_trae_auto_refresh);
            obj.insert(
                "trae_auto_refresh_minutes".to_string(),
                json!(inherited_refresh),
            );
        }
        let inherited_trae_refresh = obj
            .get("trae_auto_refresh_minutes")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32)
            .unwrap_or_else(default_trae_auto_refresh);
        for key in [
            "trae_solo_auto_refresh_minutes",
            "trae_cn_auto_refresh_minutes",
            "trae_solo_cn_auto_refresh_minutes",
        ] {
            if !obj.contains_key(key) {
                obj.insert(key.to_string(), json!(inherited_trae_refresh));
            }
        }

        if !obj.contains_key("floating_card_show_on_startup") {
            obj.insert(
                "floating_card_show_on_startup".to_string(),
                json!(default_floating_card_show_on_startup()),
            );
        }

        if !obj.contains_key("floating_card_always_on_top") {
            obj.insert(
                "floating_card_always_on_top".to_string(),
                json!(default_floating_card_always_on_top()),
            );
        }

        if !obj.contains_key("app_auto_launch_enabled") {
            obj.insert(
                "app_auto_launch_enabled".to_string(),
                json!(default_app_auto_launch_enabled()),
            );
        }

        if !obj.contains_key("antigravity_startup_wakeup_enabled") {
            obj.insert(
                "antigravity_startup_wakeup_enabled".to_string(),
                json!(default_antigravity_startup_wakeup_enabled()),
            );
        }

        if !obj.contains_key("antigravity_startup_wakeup_delay_seconds") {
            obj.insert(
                "antigravity_startup_wakeup_delay_seconds".to_string(),
                json!(default_antigravity_startup_wakeup_delay_seconds()),
            );
        }

        if !obj.contains_key("codex_startup_wakeup_enabled") {
            obj.insert(
                "codex_startup_wakeup_enabled".to_string(),
                json!(default_codex_startup_wakeup_enabled()),
            );
        }

        if !obj.contains_key("codex_startup_wakeup_delay_seconds") {
            obj.insert(
                "codex_startup_wakeup_delay_seconds".to_string(),
                json!(default_codex_startup_wakeup_delay_seconds()),
            );
        }

        if !obj.contains_key("floating_card_confirm_on_close") {
            obj.insert(
                "floating_card_confirm_on_close".to_string(),
                json!(default_floating_card_confirm_on_close()),
            );
        }
        if !obj.contains_key("auto_backup_enabled") {
            obj.insert(
                "auto_backup_enabled".to_string(),
                json!(default_auto_backup_enabled()),
            );
        }
        if !obj.contains_key("auto_backup_include_accounts") {
            obj.insert(
                "auto_backup_include_accounts".to_string(),
                json!(default_auto_backup_include_accounts()),
            );
        }
        if !obj.contains_key("auto_backup_include_config") {
            obj.insert(
                "auto_backup_include_config".to_string(),
                json!(default_auto_backup_include_config()),
            );
        }
        if !obj.contains_key("auto_backup_retention_days") {
            obj.insert(
                "auto_backup_retention_days".to_string(),
                json!(default_auto_backup_retention_days()),
            );
        }
        if !obj.contains_key("auto_backup_last_backup_at") {
            obj.insert(
                "auto_backup_last_backup_at".to_string(),
                serde_json::Value::Null,
            );
        }

        if !obj.contains_key("report_enabled") {
            obj.insert(
                "report_enabled".to_string(),
                json!(default_report_enabled()),
            );
        }
        if !obj.contains_key("report_port") {
            obj.insert("report_port".to_string(), json!(default_report_port()));
        }
        if !obj.contains_key("report_token") {
            obj.insert("report_token".to_string(), json!(default_report_token()));
        }
        if !obj.contains_key("default_terminal") {
            obj.insert(
                "default_terminal".to_string(),
                json!(default_default_terminal()),
            );
        }
        if !obj.contains_key("reduced_motion_enabled") {
            obj.insert(
                "reduced_motion_enabled".to_string(),
                json!(default_reduced_motion_enabled()),
            );
        }
        if !obj.contains_key("global_proxy_enabled") {
            obj.insert(
                "global_proxy_enabled".to_string(),
                json!(default_global_proxy_enabled()),
            );
        }
        if !obj.contains_key("global_proxy_url") {
            obj.insert(
                "global_proxy_url".to_string(),
                json!(default_global_proxy_url()),
            );
        }
        if !obj.contains_key("global_proxy_no_proxy") {
            obj.insert(
                "global_proxy_no_proxy".to_string(),
                json!(default_global_proxy_no_proxy()),
            );
        }

        let legacy_enabled = obj
            .get("quota_alert_enabled")
            .and_then(|v| v.as_bool())
            .unwrap_or_else(default_quota_alert_enabled);
        let legacy_threshold = obj
            .get("quota_alert_threshold")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32)
            .unwrap_or_else(default_quota_alert_threshold);
        let legacy_auto_switch_enabled = obj
            .get("codex_auto_switch_enabled")
            .and_then(|v| v.as_bool())
            .unwrap_or_else(default_codex_auto_switch_enabled);
        let legacy_auto_switch_threshold = obj
            .get("codex_auto_switch_primary_threshold")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32)
            .unwrap_or_else(default_codex_auto_switch_primary_threshold);

        if !obj.contains_key("codex_quota_alert_enabled") {
            obj.insert(
                "codex_quota_alert_enabled".to_string(),
                json!(legacy_enabled),
            );
        }
        if !obj.contains_key("codex_quota_alert_threshold") {
            obj.insert(
                "codex_quota_alert_threshold".to_string(),
                json!(legacy_threshold),
            );
        }
        if !obj.contains_key("zed_quota_alert_enabled") {
            obj.insert("zed_quota_alert_enabled".to_string(), json!(legacy_enabled));
        }
        if !obj.contains_key("zed_quota_alert_threshold") {
            obj.insert(
                "zed_quota_alert_threshold".to_string(),
                json!(legacy_threshold),
            );
        }
        if !obj.contains_key("codex_auto_switch_enabled") {
            obj.insert(
                "codex_auto_switch_enabled".to_string(),
                json!(legacy_auto_switch_enabled),
            );
        }
        if !obj.contains_key("codex_auto_switch_primary_threshold") {
            obj.insert(
                "codex_auto_switch_primary_threshold".to_string(),
                json!(legacy_auto_switch_threshold),
            );
        }
        if !obj.contains_key("codex_auto_switch_secondary_threshold") {
            obj.insert(
                "codex_auto_switch_secondary_threshold".to_string(),
                json!(legacy_auto_switch_threshold),
            );
        }
        if !obj.contains_key("auto_switch_scope_mode") {
            obj.insert(
                "auto_switch_scope_mode".to_string(),
                json!(default_auto_switch_scope_mode()),
            );
        }
        if !obj.contains_key("auto_switch_selected_group_ids") {
            obj.insert(
                "auto_switch_selected_group_ids".to_string(),
                json!(default_auto_switch_selected_group_ids()),
            );
        }
        if !obj.contains_key("auto_switch_account_scope_mode") {
            obj.insert(
                "auto_switch_account_scope_mode".to_string(),
                json!(default_auto_switch_account_scope_mode()),
            );
        }
        if !obj.contains_key("auto_switch_selected_account_ids") {
            obj.insert(
                "auto_switch_selected_account_ids".to_string(),
                json!(default_auto_switch_selected_account_ids()),
            );
        }
        if !obj.contains_key("codex_auto_switch_account_scope_mode") {
            obj.insert(
                "codex_auto_switch_account_scope_mode".to_string(),
                json!(default_codex_auto_switch_account_scope_mode()),
            );
        }
        if !obj.contains_key("codex_auto_switch_selected_account_ids") {
            obj.insert(
                "codex_auto_switch_selected_account_ids".to_string(),
                json!(default_codex_auto_switch_selected_account_ids()),
            );
        }
        if !obj.contains_key("codex_auto_restore_takeover_on_launch") {
            obj.insert(
                "codex_auto_restore_takeover_on_launch".to_string(),
                json!(default_codex_auto_restore_takeover_on_launch()),
            );
        }
        let codex_legacy_threshold = obj
            .get("codex_quota_alert_threshold")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32)
            .unwrap_or(legacy_threshold);
        if !obj.contains_key("codex_quota_alert_primary_threshold") {
            obj.insert(
                "codex_quota_alert_primary_threshold".to_string(),
                json!(codex_legacy_threshold),
            );
        }
        if !obj.contains_key("codex_quota_alert_secondary_threshold") {
            obj.insert(
                "codex_quota_alert_secondary_threshold".to_string(),
                json!(codex_legacy_threshold),
            );
        }
        if !obj.contains_key("ghcp_quota_alert_enabled") {
            obj.insert(
                "ghcp_quota_alert_enabled".to_string(),
                json!(legacy_enabled),
            );
        }
        if !obj.contains_key("ghcp_quota_alert_threshold") {
            obj.insert(
                "ghcp_quota_alert_threshold".to_string(),
                json!(legacy_threshold),
            );
        }
        if !obj.contains_key("windsurf_quota_alert_enabled") {
            obj.insert(
                "windsurf_quota_alert_enabled".to_string(),
                json!(legacy_enabled),
            );
        }
        if !obj.contains_key("windsurf_quota_alert_threshold") {
            obj.insert(
                "windsurf_quota_alert_threshold".to_string(),
                json!(legacy_threshold),
            );
        }
        if !obj.contains_key("kiro_quota_alert_enabled") {
            obj.insert(
                "kiro_quota_alert_enabled".to_string(),
                json!(legacy_enabled),
            );
        }
        if !obj.contains_key("kiro_quota_alert_threshold") {
            obj.insert(
                "kiro_quota_alert_threshold".to_string(),
                json!(legacy_threshold),
            );
        }
        if !obj.contains_key("cursor_quota_alert_enabled") {
            obj.insert(
                "cursor_quota_alert_enabled".to_string(),
                json!(legacy_enabled),
            );
        }
        if !obj.contains_key("cursor_quota_alert_threshold") {
            obj.insert(
                "cursor_quota_alert_threshold".to_string(),
                json!(legacy_threshold),
            );
        }
        if !obj.contains_key("codebuddy_quota_alert_enabled") {
            obj.insert(
                "codebuddy_quota_alert_enabled".to_string(),
                json!(legacy_enabled),
            );
        }
        if !obj.contains_key("codebuddy_quota_alert_threshold") {
            obj.insert(
                "codebuddy_quota_alert_threshold".to_string(),
                json!(legacy_threshold),
            );
        }
        if !obj.contains_key("codebuddy_cn_quota_alert_enabled") {
            obj.insert(
                "codebuddy_cn_quota_alert_enabled".to_string(),
                json!(legacy_enabled),
            );
        }
        if !obj.contains_key("codebuddy_cn_quota_alert_threshold") {
            obj.insert(
                "codebuddy_cn_quota_alert_threshold".to_string(),
                json!(legacy_threshold),
            );
        }
        if !obj.contains_key("qoder_quota_alert_enabled") {
            obj.insert(
                "qoder_quota_alert_enabled".to_string(),
                json!(legacy_enabled),
            );
        }
        if !obj.contains_key("qoder_quota_alert_threshold") {
            obj.insert(
                "qoder_quota_alert_threshold".to_string(),
                json!(legacy_threshold),
            );
        }
        if !obj.contains_key("trae_quota_alert_enabled") {
            obj.insert(
                "trae_quota_alert_enabled".to_string(),
                json!(legacy_enabled),
            );
        }
        if !obj.contains_key("trae_quota_alert_threshold") {
            obj.insert(
                "trae_quota_alert_threshold".to_string(),
                json!(legacy_threshold),
            );
        }
        let inherited_trae_quota_enabled = obj
            .get("trae_quota_alert_enabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(legacy_enabled);
        let inherited_trae_quota_threshold = obj
            .get("trae_quota_alert_threshold")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32)
            .unwrap_or(legacy_threshold);
        for key in [
            "trae_solo_quota_alert_enabled",
            "trae_cn_quota_alert_enabled",
            "trae_solo_cn_quota_alert_enabled",
        ] {
            if !obj.contains_key(key) {
                obj.insert(key.to_string(), json!(inherited_trae_quota_enabled));
            }
        }
        for key in [
            "trae_solo_quota_alert_threshold",
            "trae_cn_quota_alert_threshold",
            "trae_solo_cn_quota_alert_threshold",
        ] {
            if !obj.contains_key(key) {
                obj.insert(key.to_string(), json!(inherited_trae_quota_threshold));
            }
        }
        if !obj.contains_key("workbuddy_quota_alert_enabled") {
            obj.insert(
                "workbuddy_quota_alert_enabled".to_string(),
                json!(legacy_enabled),
            );
        }
        if !obj.contains_key("workbuddy_quota_alert_threshold") {
            obj.insert(
                "workbuddy_quota_alert_threshold".to_string(),
                json!(legacy_threshold),
            );
        }
    }

    let mut config: UserConfig = match serde_json::from_value(value) {
        Ok(config) => config,
        Err(error) => {
            match crate::modules::atomic_write::quarantine_file(&config_path, "invalid-shape") {
                Ok(Some(backup_path)) => crate::modules::logger::log_warn(&format!(
                    "配置文件结构无效，已隔离并使用默认配置: path={}, backup={}, error={}",
                    config_path.display(),
                    backup_path.display(),
                    error
                )),
                Ok(None) => crate::modules::logger::log_warn(&format!(
                    "配置文件结构无效，文件已不存在，使用默认配置: path={}, error={}",
                    config_path.display(),
                    error
                )),
                Err(backup_error) => crate::modules::logger::log_warn(&format!(
                    "配置文件结构无效，隔离失败，使用默认配置: path={}, parse_error={}, backup_error={}",
                    config_path.display(),
                    error,
                    backup_error
                )),
            }
            return Ok(UserConfig::default());
        }
    };
    let (include_accounts, include_config) = normalize_auto_backup_selection(
        config.auto_backup_include_accounts,
        config.auto_backup_include_config,
    );
    config.auto_backup_include_accounts = include_accounts;
    config.auto_backup_include_config = include_config;
    config.auto_backup_retention_days =
        sanitize_auto_backup_retention_days(config.auto_backup_retention_days);
    config.auto_backup_last_backup_at = config.auto_backup_last_backup_at.and_then(|value| {
        let trimmed = value.trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    });

    Ok(config)
}

fn persist_user_config(config: &UserConfig) -> Result<(), String> {
    let config_path = get_user_config_path()?;
    let data_dir = get_data_dir()?;

    // 确保目录存在
    if !data_dir.exists() {
        fs::create_dir_all(&data_dir).map_err(|e| format!("创建配置目录失败: {}", e))?;
    }

    let json =
        serde_json::to_string_pretty(config).map_err(|e| format!("序列化配置失败: {}", e))?;

    crate::modules::atomic_write::write_string_atomic(&config_path, &json)
        .map_err(|e| format!("写入配置文件失败: {}", e))?;

    Ok(())
}

fn acquire_config_file_lock(path: &Path) -> Result<fs::File, String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("创建配置目录失败: {}", error))?;
    }
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .open(path)
        .map_err(|error| format!("打开配置锁文件失败: {}", error))?;
    file.lock()
        .map_err(|error| format!("锁定配置文件失败: {}", error))?;
    Ok(file)
}

fn finish_user_config_update(config: &UserConfig) {
    sync_global_proxy_env(config);

    crate::modules::logger::log_info(&format!(
        "[Config] 用户配置已保存: ws_enabled={}, ws_port={}, report_enabled={}, report_port={}",
        config.ws_enabled, config.ws_port, config.report_enabled, config.report_port
    ));
}

fn patch_runtime_state<F, L, P, C>(
    state: &RwLock<RuntimeState>,
    lock_path: &Path,
    load_latest: L,
    persist: P,
    commit: C,
    patch: F,
) -> Result<UserConfig, String>
where
    F: FnOnce(&mut UserConfig) -> Result<(), String>,
    L: FnOnce() -> Result<UserConfig, String>,
    P: FnOnce(&UserConfig) -> Result<(), String>,
    C: FnOnce(&UserConfig),
{
    let mut state = state
        .write()
        .map_err(|_| "用户配置状态锁已损坏".to_string())?;
    let _file_lock_guard = acquire_config_file_lock(lock_path)?;
    let mut next_config = load_latest()?;
    patch(&mut next_config)?;
    persist(&next_config)?;
    state.user_config = next_config.clone();
    commit(&next_config);
    Ok(next_config)
}

/// 基于锁内重读到的最新磁盘配置修改并保存指定字段。
pub fn patch_user_config<F>(patch: F) -> Result<UserConfig, String>
where
    F: FnOnce(&mut UserConfig) -> Result<(), String>,
{
    let lock_path = get_data_dir()?.join(USER_CONFIG_LOCK_FILE);
    patch_runtime_state(
        get_runtime_state(),
        &lock_path,
        load_user_config,
        persist_user_config,
        finish_user_config_update,
        patch,
    )
}

/// 保存完整用户配置。
pub fn save_user_config(config: &UserConfig) -> Result<(), String> {
    let replacement = config.clone();
    let mut state = get_runtime_state()
        .write()
        .map_err(|_| "用户配置状态锁已损坏".to_string())?;
    let lock_path = get_data_dir()?.join(USER_CONFIG_LOCK_FILE);
    let _file_lock_guard = acquire_config_file_lock(&lock_path)?;
    persist_user_config(&replacement)?;
    state.user_config = replacement.clone();
    finish_user_config_update(&replacement);
    Ok(())
}

/// 获取用户配置（从内存）
pub fn get_user_config() -> UserConfig {
    get_runtime_state()
        .read()
        .map(|state| state.user_config.clone())
        .unwrap_or_default()
}

/// 获取用户配置的首选端口
pub fn get_preferred_port() -> u16 {
    get_user_config().ws_port
}

/// 获取当前实际使用的端口
pub fn get_actual_port() -> Option<u16> {
    get_runtime_state()
        .read()
        .ok()
        .and_then(|state| state.actual_port)
}

/// 保存服务状态到共享文件
pub fn save_server_status(status: &ServerStatus) -> Result<(), String> {
    let status_path = get_server_status_path()?;
    let data_dir = get_data_dir()?;

    // 确保目录存在
    if !data_dir.exists() {
        fs::create_dir_all(&data_dir).map_err(|e| format!("创建配置目录失败: {}", e))?;
    }

    // 写入状态文件
    let json =
        serde_json::to_string_pretty(status).map_err(|e| format!("序列化状态失败: {}", e))?;

    crate::modules::atomic_write::write_string_atomic(&status_path, &json)
        .map_err(|e| format!("写入状态文件失败: {}", e))?;

    crate::modules::logger::log_info(&format!(
        "[Config] 服务状态已保存: ws_port={}, pid={}",
        status.ws_port, status.pid
    ));

    Ok(())
}

/// 初始化服务状态（WebSocket 启动后调用）
pub fn init_server_status(actual_port: u16) -> Result<(), String> {
    // 更新运行时状态
    if let Ok(mut state) = get_runtime_state().write() {
        state.actual_port = Some(actual_port);
    }

    let status = ServerStatus {
        ws_port: actual_port,
        version: env!("CARGO_PKG_VERSION").to_string(),
        pid: std::process::id(),
        started_at: chrono::Utc::now().timestamp(),
    };

    save_server_status(&status)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn config_unknown_enum_values_fall_back_without_losing_other_preferences() {
        let fields = [
            "close_behavior",
            "minimize_behavior",
            "antigravity_desktop_layout",
            "antigravity_desktop_permission",
        ];
        let defaults = serde_json::to_value(UserConfig::default()).unwrap();
        let mut persisted = serde_json::json!({"language": "fr"});
        for field in fields {
            persisted[field] = serde_json::json!("future_variant");
        }
        let config: UserConfig = serde_json::from_value(persisted.clone()).unwrap();
        let saved = serde_json::to_value(config).unwrap();
        assert_eq!(saved["language"], "fr");
        for field in fields {
            assert_eq!(saved[field], defaults[field], "{field}");
        }

        persisted["close_behavior"] = serde_json::json!("quit");
        let known: UserConfig = serde_json::from_value(persisted).unwrap();
        assert_eq!(known.close_behavior, super::CloseWindowBehavior::Quit);
    }

    #[test]
    fn codex_refresh_scope_legacy_defaults_and_explicit_empty_round_trip() {
        let defaults = UserConfig::default();
        let expected = vec!["free", "go", "plus", "pro", "team", "business", "enterprise", "edu_k12", "unknown"];
        assert_eq!(defaults.codex_auto_refresh_plan_types, expected);
        let mut legacy = serde_json::to_value(defaults).unwrap();
        legacy.as_object_mut().unwrap().remove("codex_auto_refresh_plan_types");
        let mut restored: UserConfig = serde_json::from_value(legacy).unwrap();
        assert_eq!(restored.codex_auto_refresh_plan_types, expected);
        restored.codex_auto_refresh_plan_types.clear();
        let empty: UserConfig = serde_json::from_value(serde_json::to_value(restored).unwrap()).unwrap();
        assert!(empty.codex_auto_refresh_plan_types.is_empty());
    }

    use super::{patch_runtime_state, RuntimeState, UserConfig};
    use std::fs;
    use std::path::Path;
    use std::sync::{Arc, Barrier, RwLock};
    use std::thread;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(prefix: &str) -> std::path::PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time should be after unix epoch")
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("{}_{}_{}", prefix, std::process::id(), unique));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn make_runtime_state() -> RwLock<RuntimeState> {
        RwLock::new(RuntimeState {
            actual_port: None,
            user_config: UserConfig::default(),
        })
    }

    fn persist_test_config(path: &Path, config: &UserConfig) -> Result<(), String> {
        let content = serde_json::to_string_pretty(config).map_err(|error| error.to_string())?;
        crate::modules::atomic_write::write_string_atomic(path, &content)
    }

    fn load_test_config(path: &Path) -> Result<UserConfig, String> {
        let content = fs::read_to_string(path).map_err(|error| error.to_string())?;
        serde_json::from_str(&content).map_err(|error| error.to_string())
    }

    #[test]
    fn openclaw_auth_overwrite_default_is_disabled() {
        let cfg = UserConfig::default();
        assert!(!cfg.openclaw_auth_overwrite_on_switch);
    }

    #[test]
    fn codex_api_service_quota_display_defaults_to_enabled() {
        let default_cfg = UserConfig::default();
        assert!(default_cfg.codex_app_ui_injection_enabled);

        let upgraded_cfg: UserConfig =
            serde_json::from_value(serde_json::json!({})).expect("旧配置反序列化应成功");
        assert!(upgraded_cfg.codex_app_ui_injection_enabled);

        let disabled_cfg: UserConfig = serde_json::from_value(serde_json::json!({
            "codex_app_ui_injection_enabled": false
        }))
        .expect("显式关闭配置反序列化应成功");
        assert!(!disabled_cfg.codex_app_ui_injection_enabled);
    }

    #[test]
    fn openclaw_auth_overwrite_missing_field_falls_back_to_disabled() {
        let cfg: UserConfig =
            serde_json::from_value(serde_json::json!({})).expect("反序列化默认配置应成功");
        assert!(!cfg.openclaw_auth_overwrite_on_switch);
    }

    #[test]
    fn unknown_host_fields_survive_cli_config_round_trip() {
        let cfg: UserConfig = serde_json::from_value(serde_json::json!({
            "language": "zh-cn",
            "diagnostics_error_reporting_enabled": false,
            "grok_auto_refresh_minutes": 5,
            "webdav_sync_remote_dir": "backups"
        }))
        .expect("CLI 应能读取宿主新增配置字段");

        let serialized = serde_json::to_value(cfg).expect("CLI 配置应能重新序列化");
        assert_eq!(serialized["diagnostics_error_reporting_enabled"], false);
        assert_eq!(serialized["grok_auto_refresh_minutes"], 5);
        assert_eq!(serialized["webdav_sync_remote_dir"], "backups");
    }

    #[test]
    fn separate_cli_runtime_states_merge_through_shared_file_lock() {
        let dir = make_temp_dir("core_config_cross_runtime_patch");
        let path = Arc::new(dir.join("config.json"));
        let lock_path = Arc::new(dir.join("config.json.lock"));
        persist_test_config(path.as_path(), &UserConfig::default()).expect("seed config");

        let language_state = Arc::new(make_runtime_state());
        let theme_state = Arc::new(make_runtime_state());
        let barrier = Arc::new(Barrier::new(3));

        let language_thread = {
            let path = Arc::clone(&path);
            let lock_path = Arc::clone(&lock_path);
            let state = Arc::clone(&language_state);
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                patch_runtime_state(
                    &state,
                    lock_path.as_path(),
                    || load_test_config(path.as_path()),
                    |config| persist_test_config(path.as_path(), config),
                    |_| {},
                    |config| {
                        config.language = "en-us".to_string();
                        Ok(())
                    },
                )
                .expect("patch language from first CLI runtime");
            })
        };
        let theme_thread = {
            let path = Arc::clone(&path);
            let lock_path = Arc::clone(&lock_path);
            let state = Arc::clone(&theme_state);
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                patch_runtime_state(
                    &state,
                    lock_path.as_path(),
                    || load_test_config(path.as_path()),
                    |config| persist_test_config(path.as_path(), config),
                    |_| {},
                    |config| {
                        config.theme = "light".to_string();
                        Ok(())
                    },
                )
                .expect("patch theme from second CLI runtime");
            })
        };

        barrier.wait();
        language_thread.join().expect("join language runtime");
        theme_thread.join().expect("join theme runtime");

        let disk = load_test_config(path.as_path()).expect("load merged config");
        assert_eq!(disk.language, "en-us");
        assert_eq!(disk.theme, "light");

        fs::remove_dir_all(dir).expect("remove temp dir");
    }
}
