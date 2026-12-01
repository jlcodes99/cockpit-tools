//! 配置服务模块
//! 管理应用配置，包括 WebSocket 端口等

use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, RwLock};

#[path = "../../../crates/cockpit-core/src/modules/antigravity_launch_preferences.rs"]
mod antigravity_launch_preferences;
pub use antigravity_launch_preferences::{AntigravityDesktopLayout, AntigravityDesktopPermission};

pub(crate) fn deserialize_enum_or_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    Ok(parse_persisted_enum(String::deserialize(deserializer)?).unwrap_or_default())
}

pub(crate) fn parse_persisted_enum<T: serde::de::DeserializeOwned>(value: String) -> Option<T> {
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

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodexAutomaticSessionRepair {
    Off,
    IndexOnly,
    #[default]
    Quick,
}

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
    /// 当前进程 WebSocket 会话鉴权 token（高危操作必填，#1104）
    #[serde(default)]
    pub auth_token: String,
    #[serde(default)]
    pub automation_version: u32,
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
    #[serde(default)]
    pub codex_proxy_direct_hosts: Vec<String>,
    /// 是否启用匿名错误诊断上报
    #[serde(default = "default_diagnostics_error_reporting_enabled")]
    pub diagnostics_error_reporting_enabled: bool,
    /// 是否输出错误诊断上报调试日志
    #[serde(default = "default_diagnostics_error_reporting_debug")]
    pub diagnostics_error_reporting_debug: bool,
    /// 界面语言
    #[serde(default = "default_language")]
    pub language: String,
    /// 默认终端
    #[serde(default = "default_default_terminal")]
    pub default_terminal: String,
    /// 应用主题
    #[serde(default = "default_theme")]
    pub theme: String,
    /// 主题色套件：default / nord / tokyo-night / catppuccin / gruvbox / everforest
    #[serde(default = "default_theme_color")]
    pub theme_color: String,
    /// 是否允许受控外连：当前闸 WebDAV 同步与 OpenRouter 用量刷新（非全局网络 kill switch）
    #[serde(default = "default_external_network_enabled")]
    pub external_network_enabled: bool,
    /// WebDAV 允许域名（逗号分隔，空=不限制）；非空时同步 URL 主机必须匹配
    #[serde(default = "default_webdav_allowed_domains")]
    pub webdav_allowed_domains: String,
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
    /// 官方客户端增强，仅在重启目标实例后应用。
    #[serde(default = "default_codex_app_enhancements_enabled")]
    pub codex_app_api_quota_compat_enabled: bool,
    /// 本地 API 模式下的原生下一步预测；额外消耗供应商额度，默认开启。
    #[serde(default = "default_codex_app_native_predictions_enabled")]
    pub codex_app_native_predictions_enabled: bool,
    /// 旧配置首次升级后开启预测，之后保留用户偏好。
    #[serde(default)]
    pub(crate) codex_app_native_predictions_default_on_migrated: bool,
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
    /// Grok CLI 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_grok_auto_refresh")]
    pub grok_auto_refresh_minutes: i32,
    /// 默认实例切号时是否同步写入官方 ~/.grok/auth.json
    #[serde(default)]
    pub grok_sync_official_auth_on_switch: bool,
    /// 切换 Grok 时是否自动重启 OpenCode
    #[serde(default = "default_grok_opencode_sync_on_switch")]
    pub grok_opencode_sync_on_switch: bool,
    /// 切换 Grok 时是否覆盖 OpenCode 登录信息
    #[serde(default = "default_grok_opencode_auth_overwrite_on_switch")]
    pub grok_opencode_auth_overwrite_on_switch: bool,
    /// Claude 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_claude_auto_refresh")]
    pub claude_auto_refresh_minutes: i32,
    /// CodeBuddy 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_codebuddy_auto_refresh")]
    pub codebuddy_auto_refresh_minutes: i32,
    /// CodeBuddy CN 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_codebuddy_cn_auto_refresh")]
    pub codebuddy_cn_auto_refresh_minutes: i32,
    /// WorkBuddy 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_workbuddy_auto_refresh")]
    pub workbuddy_auto_refresh_minutes: i32,
    /// MiniMax Code 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_minimax_code_auto_refresh")]
    pub minimax_code_auto_refresh_minutes: i32,
    /// Qoder 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_qoder_auto_refresh")]
    pub qoder_auto_refresh_minutes: i32,
    /// Qoder CN 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_qoder_auto_refresh")]
    pub qoder_cn_auto_refresh_minutes: i32,
    /// ZCode 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_zcode_auto_refresh")]
    pub zcode_auto_refresh_minutes: i32,
    /// T3 Code 自动刷新间隔（分钟），-1 表示禁用
    #[serde(default = "default_t3code_auto_refresh")]
    pub t3code_auto_refresh_minutes: i32,
    /// 是否启用 T3 Code 聊天底部 Composer 栏常驻额度胶囊注入
    #[serde(default = "default_t3code_app_ui_injection_enabled")]
    pub t3code_app_ui_injection_enabled: bool,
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
    #[serde(default = "default_show_tray_icon")]
    pub show_tray_icon: bool,
    /// 菜单栏图标样式（macOS）
    #[serde(default = "default_tray_icon_style", deserialize_with = "deserialize_enum_or_default")]
    pub tray_icon_style: TrayIconStyle,
    #[serde(default)]
    pub menu_bar_left_click_opens_main_window: bool,
    /// 是否在 macOS 菜单栏图标旁显示当前账号剩余额度
    #[serde(default = "default_menu_bar_quota_enabled")]
    pub menu_bar_quota_enabled: bool,
    /// macOS 菜单栏额度布局：horizontal（默认）或 stacked（紧凑双行）。
    #[serde(default = "default_menu_bar_quota_layout")]
    pub menu_bar_quota_layout: String,
    /// 是否在 macOS 菜单栏额度前显示账号标识前 4 位
    #[serde(default = "default_menu_bar_show_account_prefix")]
    pub menu_bar_show_account_prefix: bool,
    /// macOS 菜单栏额度监控平台
    #[serde(default = "default_menu_bar_quota_platform")]
    pub menu_bar_quota_platform: String,
    /// Antigravity 模型或配额窗口；空值沿用最低剩余额度。
    #[serde(default)]
    pub menu_bar_antigravity_metric: String,
    /// 是否在启动后自动显示悬浮卡片
    #[serde(default = "default_floating_card_show_on_startup")]
    pub floating_card_show_on_startup: bool,
    /// 是否在启动后自动最小化主窗口
    #[serde(default = "default_startup_minimized")]
    pub startup_minimized: bool,
    /// 是否已将「启动后自动最小化」一次性默认关闭
    #[serde(default = "default_startup_minimized_default_off_migrated")]
    pub startup_minimized_default_off_migrated: bool,
    /// 是否记住主窗口尺寸和位置
    #[serde(default = "default_remember_main_window_state")]
    pub remember_main_window_state: bool,
    /// 启动默认页面：`last` 表示恢复上次页面，其它为页面 id（如 dashboard、codex）
    #[serde(default = "default_startup_page")]
    pub startup_page: String,
    /// 悬浮卡片是否默认置顶
    #[serde(default = "default_floating_card_always_on_top")]
    pub floating_card_always_on_top: bool,
    #[serde(default)]
    pub floating_card_minimal: bool,
    #[serde(default = "default_floating_card_background_opacity")]
    pub floating_card_background_opacity: f64,
    /// 是否启用应用开机自启动
    #[serde(default = "default_app_auto_launch_enabled")]
    pub app_auto_launch_enabled: bool,
    /// 是否启用后台账号授权保活
    #[serde(default = "default_token_keeper_enabled")]
    pub token_keeper_enabled: bool,
    /// 是否启用本机账号变更后自动导入
    #[serde(default = "default_auto_import_from_local_enabled")]
    pub auto_import_from_local_enabled: bool,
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
    /// 自动备份保留天数是否已执行 v0.22.1 迁移（3 -> 15）
    #[serde(default = "default_auto_backup_retention_days_migrated")]
    pub auto_backup_retention_days_migrated: bool,
    /// 最近一次自动备份时间（ISO 8601）
    #[serde(default)]
    pub auto_backup_last_backup_at: Option<String>,
    /// Cockpit 生成的本地备份根目录；为空时使用数据目录下的 backups
    #[serde(default)]
    pub backup_directory: String,
    /// WebDAV 备份同步是否启用
    #[serde(default = "default_webdav_sync_enabled")]
    pub webdav_sync_enabled: bool,
    /// WebDAV 服务地址
    #[serde(default = "default_webdav_sync_url")]
    pub webdav_sync_url: String,
    /// WebDAV 用户名
    #[serde(default = "default_webdav_sync_username")]
    pub webdav_sync_username: String,
    /// WebDAV 密码或应用密码
    #[serde(default = "default_webdav_sync_password")]
    pub webdav_sync_password: String,
    /// WebDAV 远端备份目录
    #[serde(default = "default_webdav_sync_remote_dir")]
    pub webdav_sync_remote_dir: String,
    /// WebDAV 远端备份保留天数
    #[serde(default = "default_webdav_sync_retention_days")]
    pub webdav_sync_retention_days: i32,
    /// 最近一次 WebDAV 上传时间（ISO 8601）
    #[serde(default)]
    pub webdav_sync_last_upload_at: Option<String>,
    /// 最近一次 WebDAV 上传文件名
    #[serde(default)]
    pub webdav_sync_last_upload_file_name: Option<String>,
    /// 最近一次 WebDAV 下载时间（ISO 8601）
    #[serde(default)]
    pub webdav_sync_last_download_at: Option<String>,
    /// 最近一次 WebDAV 下载文件名
    #[serde(default)]
    pub webdav_sync_last_download_file_name: Option<String>,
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
    #[serde(default)]
    pub antigravity_legacy_app_path: String,
    /// Codex 启动路径（为空则使用默认路径）
    #[serde(default = "default_codex_app_path")]
    pub codex_app_path: String,
    /// OAuth hosted login 使用的官方桌面版本（为空则跟随远端默认值）
    #[serde(default)]
    pub codex_oauth_app_version: String,
    /// Grok CLI 路径（为空则自动检测）
    #[serde(default)]
    pub grok_cli_path: Option<String>,
    /// Claude 桌面应用启动路径（为空则使用默认路径）
    #[serde(default = "default_claude_app_path")]
    pub claude_app_path: String,
    #[serde(default)]
    pub claude_cli_path: String,
    #[serde(default)]
    pub antigravity_cli_path: String,
    #[serde(default)]
    pub codebuddy_cli_path: String,
    #[serde(default = "default_claude_app_scan_roots")]
    pub claude_app_scan_roots: String,
    #[serde(default)]
    pub claude_share_code_sessions_on_switch: bool,
    /// 切换 Codex 后需联动重启的指定应用路径
    #[serde(default = "default_codex_specified_app_path")]
    pub codex_specified_app_path: String,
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
    /// 切换 CodeBuddy CN 账号时是否在本机账号间合并本地会话
    #[serde(default = "default_codebuddy_cn_share_sessions_on_switch")]
    pub codebuddy_cn_share_sessions_on_switch: bool,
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
    /// ZCode 启动路径（为空则使用默认路径）
    #[serde(default = "default_zcode_app_path")]
    pub zcode_app_path: String,
    /// T3 Code 启动路径（为空则使用默认路径）
    #[serde(default = "default_t3code_app_path")]
    pub t3code_app_path: String,
    /// Trae 启动路径（为空则使用默认路径）
    #[serde(default = "default_trae_app_path")]
    pub trae_app_path: String,
    #[serde(default = "default_trae_app_path")]
    pub trae_solo_app_path: String,
    #[serde(default = "default_trae_app_path")]
    pub trae_cn_app_path: String,
    #[serde(default = "default_trae_app_path")]
    pub trae_solo_cn_app_path: String,
    /// 切换 Trae 系列账号时是否共享本地 workspace 会话状态
    #[serde(default)]
    pub trae_share_sessions_on_switch: bool,
    #[serde(default)]
    pub trae_solo_share_sessions_on_switch: bool,
    #[serde(default)]
    pub trae_cn_share_sessions_on_switch: bool,
    #[serde(default)]
    pub trae_solo_cn_share_sessions_on_switch: bool,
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
    #[serde(default)]
    pub workbuddy_ai_app_path: String,
    /// MiniMax Code 启动路径（为空则使用默认路径）
    #[serde(default = "default_minimax_code_app_path")]
    pub minimax_code_app_path: String,
    /// MiniMax Code 区域
    #[serde(default = "default_minimax_code_region")]
    pub minimax_code_region: String,
    /// 切换 WorkBuddy 账号时是否在本机账号间合并本地会话
    #[serde(default = "default_workbuddy_share_sessions_on_switch")]
    pub workbuddy_share_sessions_on_switch: bool,
    #[serde(default = "default_workbuddy_ai_share_sessions_on_switch")]
    pub workbuddy_ai_share_sessions_on_switch: bool,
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
    /// 切换 GitHub Copilot 时是否自动启动 GitHub Copilot
    #[serde(default = "default_ghcp_launch_on_switch")]
    pub ghcp_launch_on_switch: bool,
    /// 切换 Codex 时是否覆盖 OpenClaw 登录信息
    #[serde(default = "default_openclaw_auth_overwrite_on_switch")]
    pub openclaw_auth_overwrite_on_switch: bool,
    /// 切换 Codex 时是否同步 Hermes auth.json（默认关）
    #[serde(default = "default_hermes_auth_overwrite_on_switch")]
    pub hermes_auth_overwrite_on_switch: bool,
    /// 切换 Codex 时是否自动启动/重启 Codex App
    #[serde(default = "default_codex_launch_on_switch")]
    pub codex_launch_on_switch: bool,
    #[serde(default)]
    pub codex_cli_auto_refresh_on_switch: bool,
    #[serde(default, deserialize_with = "deserialize_enum_or_default")]
    pub codex_automatic_session_repair: CodexAutomaticSessionRepair,
    /// 启动时是否自动恢复 Codex 代理接管状态
    #[serde(default = "default_codex_auto_restore_takeover_on_launch")]
    pub codex_auto_restore_takeover_on_launch: bool,
    /// 保留旧版 IDE 隐式切号偏好，账号弹框的显式选择优先。
    #[serde(default = "default_antigravity_launch_on_switch")]
    pub antigravity_launch_on_switch: bool,
    #[serde(default)]
    pub antigravity_desktop_chinese_enabled: bool,
    #[serde(default, deserialize_with = "deserialize_enum_or_default")]
    pub antigravity_desktop_layout: AntigravityDesktopLayout,
    #[serde(default, deserialize_with = "deserialize_enum_or_default")]
    pub antigravity_desktop_permission: AntigravityDesktopPermission,
    #[serde(default = "default_antigravity_desktop_quota_capsule_enabled")]
    pub antigravity_desktop_quota_capsule_enabled: bool,
    /// 切换 Codex 时是否自动重启指定应用
    #[serde(default = "default_codex_restart_specified_app_on_switch")]
    pub codex_restart_specified_app_on_switch: bool,
    /// 是否在 Codex 总览中显示 API 服务入口
    #[serde(default = "default_codex_local_access_entry_visible")]
    pub codex_local_access_entry_visible: bool,
    /// 是否隐藏 Codex 总览中的中转站 / New API 类额度面板
    #[serde(default = "default_codex_hide_relay_quota")]
    pub codex_hide_relay_quota: bool,
    /// 是否显示顶部推广位
    #[serde(default = "default_top_right_ad_visible")]
    pub top_right_ad_visible: bool,
    /// Antigravity 切号是否启用“本地落盘 + 扩展无感”且不重启
    #[serde(default = "default_antigravity_dual_switch_no_restart_enabled")]
    pub antigravity_dual_switch_no_restart_enabled: bool,
    /// 是否启用自动切号
    #[serde(default = "default_auto_switch_enabled")]
    pub auto_switch_enabled: bool,
    /// 自动切号阈值（百分比），任意模型配额低于此值触发
    #[serde(default = "default_auto_switch_threshold")]
    pub auto_switch_threshold: i32,
    /// Antigravity account model families; absent thresholds inherit legacy window rules.
    #[serde(default = "default_auto_switch_family_enabled")]
    pub auto_switch_claude_enabled: bool,
    #[serde(default)]
    pub auto_switch_claude_threshold: Option<i32>,
    #[serde(default = "default_auto_switch_family_enabled")]
    pub auto_switch_antigravity_enabled: bool,
    #[serde(default)]
    pub auto_switch_antigravity_threshold: Option<i32>,
    /// 是否启用 Credits 阈值自动切号
    #[serde(default = "default_auto_switch_credits_enabled")]
    pub auto_switch_credits_enabled: bool,
    /// Credits 自动切号阈值（剩余值）
    #[serde(default = "default_auto_switch_credits_threshold")]
    pub auto_switch_credits_threshold: i32,
    /// 是否按 5h / 周 配额窗口分别设置切号阈值（类似 Codex）
    #[serde(default = "default_auto_switch_window_thresholds_enabled")]
    pub auto_switch_window_thresholds_enabled: bool,
    /// 5h 配额窗口切号阈值（百分比）
    #[serde(default = "default_auto_switch_window_threshold")]
    pub auto_switch_five_hour_threshold: i32,
    /// 周配额窗口切号阈值（百分比）
    #[serde(default = "default_auto_switch_window_threshold")]
    pub auto_switch_weekly_threshold: i32,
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
    /// 是否启用 Grok CLI 配额预警通知
    #[serde(default = "default_grok_quota_alert_enabled")]
    pub grok_quota_alert_enabled: bool,
    /// Grok CLI 配额预警阈值（剩余百分比）
    #[serde(default = "default_grok_quota_alert_threshold")]
    pub grok_quota_alert_threshold: i32,
    /// 是否启用 Claude 配额预警通知
    #[serde(default = "default_claude_quota_alert_enabled")]
    pub claude_quota_alert_enabled: bool,
    /// Claude 配额预警阈值（百分比）
    #[serde(default = "default_claude_quota_alert_threshold")]
    pub claude_quota_alert_threshold: i32,
    /// Claude 额度 UI 是否显示「剩余%」（默认 false，保持历史「已用%」）
    #[serde(default = "default_claude_quota_display_remaining")]
    pub claude_quota_display_remaining: bool,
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
    /// 是否启用 Qoder CN 配额预警通知
    #[serde(default = "default_qoder_cn_quota_alert_enabled")]
    pub qoder_cn_quota_alert_enabled: bool,
    /// Qoder CN 配额预警阈值（百分比）
    #[serde(default = "default_qoder_cn_quota_alert_threshold")]
    pub qoder_cn_quota_alert_threshold: i32,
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
    /// 是否启用 MiniMax Code 配额预警通知
    #[serde(default = "default_minimax_code_quota_alert_enabled")]
    pub minimax_code_quota_alert_enabled: bool,
    /// MiniMax Code 配额预警阈值（百分比）
    #[serde(default = "default_minimax_code_quota_alert_threshold")]
    pub minimax_code_quota_alert_threshold: i32,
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

/// 菜单栏图标样式（macOS）
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TrayIconStyle {
    /// 使用 macOS template 单色图标
    Template,
    /// 使用原始彩色 App 图标
    Color,
}

impl TrayIconStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            TrayIconStyle::Template => "template",
            TrayIconStyle::Color => "color",
        }
    }

    pub fn from_str(value: &str) -> Self {
        match value {
            "color" => TrayIconStyle::Color,
            _ => TrayIconStyle::Template,
        }
    }
}

impl Default for TrayIconStyle {
    fn default() -> Self {
        TrayIconStyle::Template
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
fn default_diagnostics_error_reporting_enabled() -> bool {
    true
}
fn default_diagnostics_error_reporting_debug() -> bool {
    false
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
fn default_theme_color() -> String {
    "default".to_string()
}
fn default_external_network_enabled() -> bool {
    true
}
fn default_webdav_allowed_domains() -> String {
    String::new()
}

/// Normalize theme color pack id.
pub fn normalize_theme_color(raw: &str) -> String {
    let v = raw.trim().to_ascii_lowercase().replace('_', "-");
    match v.as_str() {
        "nord" | "tokyo-night" | "tokyonight" => {
            if v == "tokyonight" {
                "tokyo-night".to_string()
            } else {
                v
            }
        }
        "catppuccin" | "gruvbox" | "everforest" | "oled" | "ayu" | "one-dark" | "onedark" => {
            if v == "onedark" {
                "one-dark".to_string()
            } else {
                v
            }
        }
        "default" | "" => "default".to_string(),
        _ => "default".to_string(),
    }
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

fn default_codex_app_enhancements_enabled() -> bool {
    true
}

fn default_codex_app_native_predictions_enabled() -> bool {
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
fn default_grok_auto_refresh() -> i32 {
    10
}
fn default_claude_auto_refresh() -> i32 {
    10
}
fn default_codebuddy_auto_refresh() -> i32 {
    10
}
fn default_codebuddy_cn_auto_refresh() -> i32 {
    10
}
fn default_workbuddy_auto_refresh() -> i32 {
    10
}
fn default_minimax_code_auto_refresh() -> i32 {
    -1
}
fn default_qoder_auto_refresh() -> i32 {
    10
}
fn default_zcode_auto_refresh() -> i32 {
    10
}
fn default_t3code_auto_refresh() -> i32 {
    10
}
fn default_t3code_app_ui_injection_enabled() -> bool {
    true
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
fn default_show_tray_icon() -> bool {
    true
}

fn default_hide_dock_icon() -> bool {
    false
}
fn default_tray_icon_style() -> TrayIconStyle {
    TrayIconStyle::Template
}
fn default_menu_bar_quota_enabled() -> bool {
    false
}
fn default_menu_bar_quota_layout() -> String {
    "horizontal".to_string()
}
fn default_menu_bar_show_account_prefix() -> bool {
    true
}
pub(crate) const MENU_BAR_QUOTA_CLAUDE_CLI: &str = "claude_cli";

fn default_menu_bar_quota_platform() -> String {
    "codex".to_string()
}
fn default_floating_card_show_on_startup() -> bool {
    false
}
fn default_startup_minimized() -> bool {
    false
}
fn default_startup_minimized_default_off_migrated() -> bool {
    true
}
fn default_remember_main_window_state() -> bool {
    false
}
fn default_startup_page() -> String {
    "last".to_string()
}

/// 规范化 MiniMax Code 区域；仅支持 `cn` / `en`，非法值回退为 `cn`。
pub fn normalize_minimax_code_region(value: &str) -> String {
    match value.trim().to_ascii_lowercase().as_str() {
        "en" | "global" | "us" => "en".to_string(),
        _ => "cn".to_string(),
    }
}

/// 规范化启动页配置；非法值回退为 `last`。
pub fn normalize_startup_page(value: &str) -> String {
    let normalized = value.trim().to_ascii_lowercase();
    if normalized.is_empty() || normalized == "last" {
        return "last".to_string();
    }
    const ALLOWED: &[&str] = &[
        "dashboard",
        "api-relay",
        "overview",
        "antigravity",
        "antigravity-ide",
        "codex",
        "claude",
        "claude-cli",
        "codex-api-service",
        "github-copilot",
        "windsurf",
        "kiro",
        "cursor",
        "grok",
        "codebuddy",
        "codebuddy-cn",
        "qoder",
        "qoder-cn",
        "zcode",
        "t3code",
        "trae",
        "trae-solo",
        "trae-cn",
        "trae-solo-cn",
        "workbuddy",
        "minimaxcode",
        "zed",
        "instances",
        "wakeup",
        "verification",
        "2fa",
        "manual",
        "settings",
    ];
    if ALLOWED.contains(&normalized.as_str()) {
        normalized
    } else {
        "last".to_string()
    }
}
fn default_floating_card_always_on_top() -> bool {
    false
}
fn default_floating_card_background_opacity() -> f64 { 1.0 }

pub fn normalize_floating_card_background_opacity(value: f64) -> f64 {
    if value.is_finite() { value.clamp(0.0, 1.0) } else { 1.0 }
}
fn default_app_auto_launch_enabled() -> bool {
    false
}
fn default_token_keeper_enabled() -> bool {
    true
}
fn default_auto_import_from_local_enabled() -> bool {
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
    15
}
fn default_auto_backup_retention_days_migrated() -> bool {
    true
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
pub fn default_webdav_sync_enabled() -> bool {
    true
}
pub fn default_webdav_sync_url() -> String {
    "https://dav.jianguoyun.com/dav/".to_string()
}
pub fn default_webdav_sync_username() -> String {
    String::new()
}
pub fn default_webdav_sync_password() -> String {
    String::new()
}
pub fn default_webdav_sync_remote_dir() -> String {
    "cockpit-tools".to_string()
}
pub fn default_webdav_sync_retention_days() -> i32 {
    15
}
pub fn sanitize_webdav_sync_retention_days(raw: i32) -> i32 {
    raw.clamp(1, 365)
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
fn default_claude_app_path() -> String {
    String::new()
}
fn default_claude_app_scan_roots() -> String {
    String::new()
}
fn default_codex_specified_app_path() -> String {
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
fn default_codebuddy_cn_share_sessions_on_switch() -> bool {
    false
}
fn default_qoder_app_path() -> String {
    String::new()
}
fn default_qoder_cn_app_path() -> String {
    String::new()
}
fn default_zcode_app_path() -> String {
    String::new()
}
fn default_t3code_app_path() -> String {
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
fn default_minimax_code_app_path() -> String {
    String::new()
}
fn default_minimax_code_region() -> String {
    "cn".to_string()
}
fn default_workbuddy_share_sessions_on_switch() -> bool {
    true
}
fn default_workbuddy_ai_share_sessions_on_switch() -> bool {
    true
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
fn default_hermes_auth_overwrite_on_switch() -> bool {
    false
}
fn default_codex_launch_on_switch() -> bool {
    true
}
fn default_codex_auto_restore_takeover_on_launch() -> bool {
    true
}
fn default_antigravity_launch_on_switch() -> bool {
    true
}

fn default_antigravity_desktop_quota_capsule_enabled() -> bool {
    true
}
fn default_codex_restart_specified_app_on_switch() -> bool {
    false
}
fn default_codex_local_access_entry_visible() -> bool {
    true
}
fn default_codex_hide_relay_quota() -> bool {
    false
}
fn default_top_right_ad_visible() -> bool {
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
fn default_auto_switch_family_enabled() -> bool {
    true
}
fn default_auto_switch_credits_enabled() -> bool {
    false
}
fn default_auto_switch_credits_threshold() -> i32 {
    5
}
fn default_auto_switch_window_thresholds_enabled() -> bool {
    false
}
fn default_auto_switch_window_threshold() -> i32 {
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
fn default_grok_quota_alert_enabled() -> bool {
    false
}
fn default_grok_quota_alert_threshold() -> i32 {
    20
}
fn default_claude_quota_display_remaining() -> bool {
    false
}
fn default_claude_quota_alert_enabled() -> bool {
    false
}
fn default_claude_quota_alert_threshold() -> i32 {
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
fn default_qoder_cn_quota_alert_enabled() -> bool {
    false
}
fn default_qoder_cn_quota_alert_threshold() -> i32 {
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
fn default_minimax_code_quota_alert_enabled() -> bool {
    false
}
fn default_minimax_code_quota_alert_threshold() -> i32 {
    200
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
            codex_proxy_direct_hosts: Vec::new(),
            diagnostics_error_reporting_enabled: default_diagnostics_error_reporting_enabled(),
            diagnostics_error_reporting_debug: default_diagnostics_error_reporting_debug(),
            language: default_language(),
            default_terminal: default_default_terminal(),
            theme: default_theme(),
            theme_color: default_theme_color(),
            external_network_enabled: default_external_network_enabled(),
            webdav_allowed_domains: default_webdav_allowed_domains(),
            reduced_motion_enabled: default_reduced_motion_enabled(),
            ui_scale: default_ui_scale(),
            auto_refresh_minutes: default_auto_refresh(),
            codex_auto_refresh_minutes: default_codex_auto_refresh(),
            codex_auto_refresh_plan_types: default_codex_auto_refresh_plan_types(),
            codex_sync_wsl: default_codex_sync_wsl(),
            codex_app_ui_injection_enabled: default_codex_app_ui_injection_enabled(),
            codex_app_api_quota_compat_enabled: default_codex_app_enhancements_enabled(),
            codex_app_native_predictions_enabled: default_codex_app_native_predictions_enabled(),
            codex_app_native_predictions_default_on_migrated: true,
            codex_wsl_config_dir: default_codex_wsl_config_dir(),
            zed_auto_refresh_minutes: default_zed_auto_refresh(),
            ghcp_auto_refresh_minutes: default_ghcp_auto_refresh(),
            windsurf_auto_refresh_minutes: default_windsurf_auto_refresh(),
            kiro_auto_refresh_minutes: default_kiro_auto_refresh(),
            cursor_auto_refresh_minutes: default_cursor_auto_refresh(),
            grok_auto_refresh_minutes: default_grok_auto_refresh(),
            grok_sync_official_auth_on_switch: false,
            grok_opencode_sync_on_switch: default_grok_opencode_sync_on_switch(),
            grok_opencode_auth_overwrite_on_switch: default_grok_opencode_auth_overwrite_on_switch(
            ),
            claude_auto_refresh_minutes: default_claude_auto_refresh(),
            codebuddy_auto_refresh_minutes: default_codebuddy_auto_refresh(),
            codebuddy_cn_auto_refresh_minutes: default_codebuddy_cn_auto_refresh(),
            workbuddy_auto_refresh_minutes: default_workbuddy_auto_refresh(),
            minimax_code_auto_refresh_minutes: default_minimax_code_auto_refresh(),
            qoder_auto_refresh_minutes: default_qoder_auto_refresh(),
            qoder_cn_auto_refresh_minutes: default_qoder_auto_refresh(),
            zcode_auto_refresh_minutes: default_zcode_auto_refresh(),
            t3code_auto_refresh_minutes: default_t3code_auto_refresh(),
            t3code_app_ui_injection_enabled: default_t3code_app_ui_injection_enabled(),
            trae_auto_refresh_minutes: default_trae_auto_refresh(),
            trae_solo_auto_refresh_minutes: default_trae_auto_refresh(),
            trae_cn_auto_refresh_minutes: default_trae_auto_refresh(),
            trae_solo_cn_auto_refresh_minutes: default_trae_auto_refresh(),
            close_behavior: default_close_behavior(),
            minimize_behavior: default_minimize_behavior(),
            hide_dock_icon: default_hide_dock_icon(),
            show_tray_icon: default_show_tray_icon(),
            tray_icon_style: default_tray_icon_style(),
            menu_bar_left_click_opens_main_window: false,
            menu_bar_quota_enabled: default_menu_bar_quota_enabled(),
            menu_bar_quota_layout: default_menu_bar_quota_layout(),
            menu_bar_show_account_prefix: default_menu_bar_show_account_prefix(),
            menu_bar_quota_platform: default_menu_bar_quota_platform(),
            menu_bar_antigravity_metric: String::new(),
            floating_card_show_on_startup: default_floating_card_show_on_startup(),
            startup_minimized: default_startup_minimized(),
            startup_minimized_default_off_migrated:
                default_startup_minimized_default_off_migrated(),
            remember_main_window_state: default_remember_main_window_state(),
            startup_page: default_startup_page(),
            floating_card_always_on_top: default_floating_card_always_on_top(),
            floating_card_minimal: false,
            floating_card_background_opacity: default_floating_card_background_opacity(),
            app_auto_launch_enabled: default_app_auto_launch_enabled(),
            token_keeper_enabled: default_token_keeper_enabled(),
            auto_import_from_local_enabled: default_auto_import_from_local_enabled(),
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
            auto_backup_retention_days_migrated: default_auto_backup_retention_days_migrated(),
            auto_backup_last_backup_at: None,
            backup_directory: String::new(),
            webdav_sync_enabled: default_webdav_sync_enabled(),
            webdav_sync_url: default_webdav_sync_url(),
            webdav_sync_username: default_webdav_sync_username(),
            webdav_sync_password: default_webdav_sync_password(),
            webdav_sync_remote_dir: default_webdav_sync_remote_dir(),
            webdav_sync_retention_days: default_webdav_sync_retention_days(),
            webdav_sync_last_upload_at: None,
            webdav_sync_last_upload_file_name: None,
            webdav_sync_last_download_at: None,
            webdav_sync_last_download_file_name: None,
            floating_card_position_x: None,
            floating_card_position_y: None,
            opencode_app_path: default_opencode_app_path(),
            antigravity_app_path: default_antigravity_app_path(),
            antigravity_legacy_app_path: String::new(),
            codex_app_path: default_codex_app_path(),
            codex_oauth_app_version: String::new(),
            grok_cli_path: None,
            claude_app_path: default_claude_app_path(),
            claude_cli_path: String::new(),
            antigravity_cli_path: String::new(),
            codebuddy_cli_path: String::new(),
            claude_app_scan_roots: default_claude_app_scan_roots(),
            claude_share_code_sessions_on_switch: false,
            codex_specified_app_path: default_codex_specified_app_path(),
            zed_app_path: default_zed_app_path(),
            vscode_app_path: default_vscode_app_path(),
            windsurf_app_path: default_windsurf_app_path(),
            kiro_app_path: default_kiro_app_path(),
            cursor_app_path: default_cursor_app_path(),
            codebuddy_app_path: default_codebuddy_app_path(),
            codebuddy_share_sessions_on_switch: default_codebuddy_share_sessions_on_switch(),
            codebuddy_cn_app_path: default_codebuddy_cn_app_path(),
            codebuddy_cn_share_sessions_on_switch: default_codebuddy_cn_share_sessions_on_switch(),
            qoder_app_path: default_qoder_app_path(),
            qoder_desktop_app_path: String::new(),
            qoder_cn_app_path: default_qoder_cn_app_path(),
            qoder_cn_ide_path: String::new(),
            qoder_cn_cli_path: String::new(),
            qoder_cli_path: String::new(),
            zcode_app_path: default_zcode_app_path(),
            t3code_app_path: default_t3code_app_path(),
            trae_app_path: default_trae_app_path(),
            trae_solo_app_path: default_trae_app_path(),
            trae_cn_app_path: default_trae_app_path(),
            trae_solo_cn_app_path: default_trae_app_path(),
            trae_share_sessions_on_switch: false,
            trae_solo_share_sessions_on_switch: false,
            trae_cn_share_sessions_on_switch: false,
            trae_solo_cn_share_sessions_on_switch: false,
            trae_app_scan_roots: default_trae_app_scan_roots(),
            trae_solo_app_scan_roots: default_trae_app_scan_roots(),
            trae_cn_app_scan_roots: default_trae_app_scan_roots(),
            trae_solo_cn_app_scan_roots: default_trae_app_scan_roots(),
            workbuddy_app_path: default_workbuddy_app_path(),
            workbuddy_ai_app_path: String::new(),
            minimax_code_app_path: default_minimax_code_app_path(),
            minimax_code_region: default_minimax_code_region(),
            workbuddy_share_sessions_on_switch: default_workbuddy_share_sessions_on_switch(),
            workbuddy_ai_share_sessions_on_switch: default_workbuddy_ai_share_sessions_on_switch(),
            opencode_sync_on_switch: default_opencode_sync_on_switch(),
            opencode_auth_overwrite_on_switch: default_opencode_auth_overwrite_on_switch(),
            ghcp_opencode_sync_on_switch: default_ghcp_opencode_sync_on_switch(),
            ghcp_opencode_auth_overwrite_on_switch: default_ghcp_opencode_auth_overwrite_on_switch(
            ),
            ghcp_launch_on_switch: default_ghcp_launch_on_switch(),
            openclaw_auth_overwrite_on_switch: default_openclaw_auth_overwrite_on_switch(),
            hermes_auth_overwrite_on_switch: default_hermes_auth_overwrite_on_switch(),
            codex_launch_on_switch: default_codex_launch_on_switch(),
            codex_cli_auto_refresh_on_switch: false,
            codex_automatic_session_repair: CodexAutomaticSessionRepair::default(),
            codex_auto_restore_takeover_on_launch:
                default_codex_auto_restore_takeover_on_launch(),
            antigravity_launch_on_switch: default_antigravity_launch_on_switch(),
            antigravity_desktop_chinese_enabled: false,
            antigravity_desktop_layout: AntigravityDesktopLayout::default(),
            antigravity_desktop_permission: AntigravityDesktopPermission::default(),
            antigravity_desktop_quota_capsule_enabled:
                default_antigravity_desktop_quota_capsule_enabled(),
            codex_restart_specified_app_on_switch: default_codex_restart_specified_app_on_switch(),
            codex_local_access_entry_visible: default_codex_local_access_entry_visible(),
            codex_hide_relay_quota: default_codex_hide_relay_quota(),
            top_right_ad_visible: default_top_right_ad_visible(),
            antigravity_dual_switch_no_restart_enabled:
                default_antigravity_dual_switch_no_restart_enabled(),
            auto_switch_enabled: default_auto_switch_enabled(),
            auto_switch_threshold: default_auto_switch_threshold(),
            auto_switch_claude_enabled: true,
            auto_switch_claude_threshold: None,
            auto_switch_antigravity_enabled: true,
            auto_switch_antigravity_threshold: None,
            auto_switch_credits_enabled: default_auto_switch_credits_enabled(),
            auto_switch_credits_threshold: default_auto_switch_credits_threshold(),
            auto_switch_window_thresholds_enabled: default_auto_switch_window_thresholds_enabled(),
            auto_switch_five_hour_threshold: default_auto_switch_window_threshold(),
            auto_switch_weekly_threshold: default_auto_switch_window_threshold(),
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
            grok_quota_alert_enabled: default_grok_quota_alert_enabled(),
            grok_quota_alert_threshold: default_grok_quota_alert_threshold(),
            claude_quota_alert_enabled: default_claude_quota_alert_enabled(),
            claude_quota_display_remaining: default_claude_quota_display_remaining(),
            claude_quota_alert_threshold: default_claude_quota_alert_threshold(),
            codebuddy_quota_alert_enabled: default_codebuddy_quota_alert_enabled(),
            codebuddy_quota_alert_threshold: default_codebuddy_quota_alert_threshold(),
            codebuddy_cn_quota_alert_enabled: default_codebuddy_cn_quota_alert_enabled(),
            codebuddy_cn_quota_alert_threshold: default_codebuddy_cn_quota_alert_threshold(),
            qoder_quota_alert_enabled: default_qoder_quota_alert_enabled(),
            qoder_quota_alert_threshold: default_qoder_quota_alert_threshold(),
            qoder_cn_quota_alert_enabled: default_qoder_cn_quota_alert_enabled(),
            qoder_cn_quota_alert_threshold: default_qoder_cn_quota_alert_threshold(),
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
            minimax_code_quota_alert_enabled: default_minimax_code_quota_alert_enabled(),
            minimax_code_quota_alert_threshold: default_minimax_code_quota_alert_threshold(),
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

    let no_proxy =
        crate::modules::codex_protocol::merge_local_no_proxy(config.global_proxy_no_proxy.trim());
    if !no_proxy.is_empty() {
        for key in MANAGED_PROXY_NO_PROXY_KEYS {
            pairs.push((key, no_proxy.clone()));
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
    // Capture the startup values before either branch clears or replaces them.
    // The first call may already have the application proxy enabled.
    let _ = inherited_proxy_env();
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
    crate::modules::account::get_data_dir()
}

/// 获取共享目录路径（供其他模块使用）
/// 与 get_data_dir 相同，但不返回 Result
pub fn get_shared_dir() -> PathBuf {
    crate::modules::account::resolve_data_dir()
        .unwrap_or_else(|_| crate::modules::data_paths::fallback_data_dir())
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

fn split_legacy_antigravity_app_path(config: &mut serde_json::Map<String, serde_json::Value>) {
    if config.contains_key("antigravity_legacy_app_path") {
        return;
    }
    let Some(path) = config.get("antigravity_app_path").and_then(|value| value.as_str()) else {
        return;
    };
    let normalized = path.trim().trim_matches('"').replace('\\', "/");
    let lower = normalized.to_ascii_lowercase();
    let desktop_bundle = lower.split('/').any(|part| part == "antigravity.app");
    let windows_desktop = lower.as_bytes().get(1) == Some(&b':')
        && lower.split('/').any(|part| part == "antigravity")
        && !lower.contains("antigravity ide")
        && !lower.contains("antigravity-ide");
    let linux_desktop = normalized.trim_end_matches('/') == "/opt/Antigravity"
        || normalized.starts_with("/opt/Antigravity/");
    if desktop_bundle || windows_desktop || linux_desktop {
        let desktop_path = config.remove("antigravity_app_path").unwrap_or_default();
        config.insert("antigravity_legacy_app_path".to_string(), desktop_path);
    }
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
        split_legacy_antigravity_app_path(obj);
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

        if !obj.contains_key("claude_auto_refresh_minutes") {
            let inherited_refresh = obj
                .get("codex_auto_refresh_minutes")
                .and_then(|v| v.as_i64())
                .map(|v| v as i32)
                .unwrap_or_else(default_claude_auto_refresh);
            obj.insert(
                "claude_auto_refresh_minutes".to_string(),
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

        if !obj.contains_key("zcode_auto_refresh_minutes") {
            let inherited_refresh = obj
                .get("qoder_auto_refresh_minutes")
                .and_then(|v| v.as_i64())
                .map(|v| v as i32)
                .unwrap_or_else(default_zcode_auto_refresh);
            obj.insert(
                "zcode_auto_refresh_minutes".to_string(),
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

        if !obj.contains_key("minimax_code_auto_refresh_minutes") {
            let inherited_refresh = obj
                .get("workbuddy_auto_refresh_minutes")
                .or_else(|| obj.get("codebuddy_cn_auto_refresh_minutes"))
                .or_else(|| obj.get("codebuddy_auto_refresh_minutes"))
                .and_then(|v| v.as_i64())
                .map(|v| v as i32)
                .unwrap_or_else(default_minimax_code_auto_refresh);
            obj.insert(
                "minimax_code_auto_refresh_minutes".to_string(),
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

        if !obj.contains_key("tray_icon_style") {
            obj.insert(
                "tray_icon_style".to_string(),
                json!(default_tray_icon_style()),
            );
        }

        if !obj.contains_key("menu_bar_quota_enabled") {
            obj.insert(
                "menu_bar_quota_enabled".to_string(),
                json!(default_menu_bar_quota_enabled()),
            );
        }

        if !obj.contains_key("menu_bar_show_account_prefix") {
            obj.insert(
                "menu_bar_show_account_prefix".to_string(),
                json!(default_menu_bar_show_account_prefix()),
            );
        }

        if !obj.contains_key("menu_bar_quota_platform") {
            obj.insert(
                "menu_bar_quota_platform".to_string(),
                json!(default_menu_bar_quota_platform()),
            );
        }

        if !obj.contains_key("floating_card_show_on_startup") {
            obj.insert(
                "floating_card_show_on_startup".to_string(),
                json!(default_floating_card_show_on_startup()),
            );
        }

        if !obj.contains_key("startup_minimized") {
            obj.insert(
                "startup_minimized".to_string(),
                json!(default_startup_minimized()),
            );
        }
        if !obj.contains_key("startup_minimized_default_off_migrated") {
            // 老配置没有该标记时，默认视为“尚未迁移”，以便执行一次默认关闭。
            obj.insert(
                "startup_minimized_default_off_migrated".to_string(),
                json!(false),
            );
        }

        if !obj.contains_key("remember_main_window_state") {
            obj.insert(
                "remember_main_window_state".to_string(),
                json!(default_remember_main_window_state()),
            );
        }

        if !obj.contains_key("startup_page") {
            obj.insert("startup_page".to_string(), json!(default_startup_page()));
        } else if let Some(value) = obj.get("startup_page").and_then(|v| v.as_str()) {
            let normalized = normalize_startup_page(value);
            obj.insert("startup_page".to_string(), json!(normalized));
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

        if !obj.contains_key("codex_local_access_entry_visible") {
            obj.insert(
                "codex_local_access_entry_visible".to_string(),
                json!(default_codex_local_access_entry_visible()),
            );
        }

        if !obj.contains_key("codex_hide_relay_quota") {
            obj.insert(
                "codex_hide_relay_quota".to_string(),
                json!(default_codex_hide_relay_quota()),
            );
        }

        if !obj.contains_key("top_right_ad_visible") {
            obj.insert(
                "top_right_ad_visible".to_string(),
                json!(default_top_right_ad_visible()),
            );
        }

        if !obj.contains_key("token_keeper_enabled") {
            obj.insert(
                "token_keeper_enabled".to_string(),
                json!(default_token_keeper_enabled()),
            );
        }
        if !obj.contains_key("auto_import_from_local_enabled") {
            obj.insert(
                "auto_import_from_local_enabled".to_string(),
                json!(default_auto_import_from_local_enabled()),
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
        if !obj.contains_key("auto_backup_retention_days_migrated") {
            // 老配置没有该标记时，默认视为“尚未迁移”，以便执行一次 3->15 升级。
            obj.insert(
                "auto_backup_retention_days_migrated".to_string(),
                json!(false),
            );
        }
        if !obj.contains_key("auto_backup_last_backup_at") {
            obj.insert(
                "auto_backup_last_backup_at".to_string(),
                serde_json::Value::Null,
            );
        }
        if !obj.contains_key("webdav_sync_enabled") {
            obj.insert(
                "webdav_sync_enabled".to_string(),
                json!(default_webdav_sync_enabled()),
            );
        }
        if !obj.contains_key("webdav_sync_url") {
            obj.insert(
                "webdav_sync_url".to_string(),
                json!(default_webdav_sync_url()),
            );
        }
        if !obj.contains_key("webdav_sync_username") {
            obj.insert(
                "webdav_sync_username".to_string(),
                json!(default_webdav_sync_username()),
            );
        }
        if !obj.contains_key("webdav_sync_password") {
            obj.insert(
                "webdav_sync_password".to_string(),
                json!(default_webdav_sync_password()),
            );
        }
        if !obj.contains_key("webdav_sync_remote_dir") {
            obj.insert(
                "webdav_sync_remote_dir".to_string(),
                json!(default_webdav_sync_remote_dir()),
            );
        }
        if !obj.contains_key("webdav_sync_retention_days") {
            obj.insert(
                "webdav_sync_retention_days".to_string(),
                json!(default_webdav_sync_retention_days()),
            );
        }
        if !obj.contains_key("webdav_sync_last_upload_at") {
            obj.insert(
                "webdav_sync_last_upload_at".to_string(),
                serde_json::Value::Null,
            );
        }
        if !obj.contains_key("webdav_sync_last_upload_file_name") {
            obj.insert(
                "webdav_sync_last_upload_file_name".to_string(),
                serde_json::Value::Null,
            );
        }
        if !obj.contains_key("webdav_sync_last_download_at") {
            obj.insert(
                "webdav_sync_last_download_at".to_string(),
                serde_json::Value::Null,
            );
        }
        if !obj.contains_key("webdav_sync_last_download_file_name") {
            obj.insert(
                "webdav_sync_last_download_file_name".to_string(),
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
        if !obj.contains_key("diagnostics_error_reporting_enabled") {
            obj.insert(
                "diagnostics_error_reporting_enabled".to_string(),
                json!(default_diagnostics_error_reporting_enabled()),
            );
        }
        if !obj.contains_key("diagnostics_error_reporting_debug") {
            obj.insert(
                "diagnostics_error_reporting_debug".to_string(),
                json!(default_diagnostics_error_reporting_debug()),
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
        if !obj.contains_key("auto_switch_credits_enabled") {
            obj.insert(
                "auto_switch_credits_enabled".to_string(),
                json!(default_auto_switch_credits_enabled()),
            );
        }
        if !obj.contains_key("auto_switch_credits_threshold") {
            obj.insert(
                "auto_switch_credits_threshold".to_string(),
                json!(default_auto_switch_credits_threshold()),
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
        if !obj.contains_key("claude_quota_alert_enabled") {
            obj.insert(
                "claude_quota_alert_enabled".to_string(),
                json!(legacy_enabled),
            );
        }
        if !obj.contains_key("claude_quota_alert_threshold") {
            obj.insert(
                "claude_quota_alert_threshold".to_string(),
                json!(legacy_threshold),
            );
        }
        if !obj.contains_key("claude_quota_display_remaining") {
            obj.insert(
                "claude_quota_display_remaining".to_string(),
                json!(default_claude_quota_display_remaining()),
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
        if !obj.contains_key("qoder_cn_quota_alert_enabled") {
            obj.insert(
                "qoder_cn_quota_alert_enabled".to_string(),
                json!(default_qoder_cn_quota_alert_enabled()),
            );
        }
        if !obj.contains_key("qoder_cn_quota_alert_threshold") {
            obj.insert(
                "qoder_cn_quota_alert_threshold".to_string(),
                json!(default_qoder_cn_quota_alert_threshold()),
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
        if !obj.contains_key("minimax_code_quota_alert_enabled") {
            obj.insert(
                "minimax_code_quota_alert_enabled".to_string(),
                json!(legacy_enabled),
            );
        }
        if !obj.contains_key("minimax_code_quota_alert_threshold") {
            obj.insert(
                "minimax_code_quota_alert_threshold".to_string(),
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
    if !config.codex_app_native_predictions_default_on_migrated {
        config.codex_app_native_predictions_enabled = default_codex_app_native_predictions_enabled();
    }
    let (include_accounts, include_config) = normalize_auto_backup_selection(
        config.auto_backup_include_accounts,
        config.auto_backup_include_config,
    );
    config.auto_backup_include_accounts = include_accounts;
    config.auto_backup_include_config = include_config;
    if !config.auto_backup_retention_days_migrated {
        if config.auto_backup_retention_days == 3 {
            // 兼容迁移：历史默认值为 3 天，统一升级为 15 天。
            config.auto_backup_retention_days = 15;
        }
        config.auto_backup_retention_days_migrated = true;
    }
    let startup_minimized_migrated = apply_startup_minimized_default_off_migration(&mut config);
    config.auto_backup_retention_days =
        sanitize_auto_backup_retention_days(config.auto_backup_retention_days);
    config.webdav_sync_retention_days =
        sanitize_webdav_sync_retention_days(config.webdav_sync_retention_days);
    config.auto_backup_last_backup_at = config.auto_backup_last_backup_at.and_then(|value| {
        let trimmed = value.trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    });

    if startup_minimized_migrated {
        if let Err(error) = persist_user_config(&config) {
            crate::modules::logger::log_warn(&format!(
                "关闭启动后自动最小化失败，已在本次运行生效，下次启动将重试: {}",
                error
            ));
        }
    }

    Ok(config)
}

fn apply_startup_minimized_default_off_migration(config: &mut UserConfig) -> bool {
    if config.startup_minimized_default_off_migrated {
        return false;
    }
    config.startup_minimized = false;
    config.startup_minimized_default_off_migrated = true;
    true
}

/// 保存用户配置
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
    let started = std::time::Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(std::fs::TryLockError::WouldBlock) if started.elapsed() < std::time::Duration::from_secs(5) => std::thread::sleep(std::time::Duration::from_millis(10)),
            Err(std::fs::TryLockError::WouldBlock) => return Err("common.configSaveTimeout".into()),
            Err(error) => return Err(format!("锁定配置文件失败: {}", error)),
        }
    }
    Ok(file)
}

fn load_latest_user_config_with_lock(
    _cached: &UserConfig,
) -> Result<(UserConfig, fs::File), String> {
    let lock_path = get_data_dir()?.join(USER_CONFIG_LOCK_FILE);
    let guard = acquire_config_file_lock(&lock_path)?;
    let latest = load_user_config()?;
    Ok((latest, guard))
}

fn patch_runtime_state<F, L, G, P, C>(
    state: &RwLock<RuntimeState>,
    load_latest: L,
    persist: P,
    commit: C,
    patch: F,
) -> Result<UserConfig, String>
where
    F: FnOnce(&mut UserConfig) -> Result<(), String>,
    L: FnOnce(&UserConfig) -> Result<(UserConfig, G), String>,
    P: FnOnce(&UserConfig) -> Result<(), String>,
    C: FnOnce(&UserConfig),
{
    // Serialize writers independently of the cache lock. Disk/file-lock waits
    // must never block account/startup readers of the last committed config.
    static TRANSACTION_LOCK: Mutex<()> = Mutex::new(());
    let started = std::time::Instant::now();
    let _transaction = loop {
        match TRANSACTION_LOCK.try_lock() {
            Ok(guard) => break guard,
            Err(std::sync::TryLockError::WouldBlock) if started.elapsed() < std::time::Duration::from_secs(5) => std::thread::sleep(std::time::Duration::from_millis(10)),
            Err(std::sync::TryLockError::WouldBlock) => return Err("common.configSaveTimeout".into()),
            Err(_) => return Err("用户配置事务锁已损坏".into()),
        }
    };
    let cached = state
        .read()
        .map_err(|_| "用户配置状态锁已损坏".to_string())?;
    let cached_config = cached.user_config.clone();
    drop(cached);
    let (mut next_config, _file_lock_guard) = load_latest(&cached_config)?;
    patch(&mut next_config)?;
    next_config.codex_app_native_predictions_default_on_migrated = true;

    // Keep the writer transaction and cross-process file lock through commit,
    // while only holding the cache write lock for the in-memory assignment.
    persist(&next_config)?;
    state.write().map_err(|_| "用户配置状态锁已损坏".to_string())?.user_config = next_config.clone();
    commit(&next_config);

    Ok(next_config)
}

fn finish_user_config_update(config: &UserConfig) {
    sync_global_proxy_env(config);

    crate::modules::logger::log_info(&format!(
        "[Config] 用户配置已保存: ws_enabled={}, ws_port={}, report_enabled={}, report_port={}",
        config.ws_enabled, config.ws_port, config.report_enabled, config.report_port
    ));
}

/// 基于最新运行态原子修改并保存用户配置。
///
/// patch 在写入事务内执行，磁盘操作不占用配置读取锁。调用方应只修改自己负责的字段，避免用读取到的旧快照覆盖
/// 其他并发设置更新。
pub fn patch_user_config<F>(patch: F) -> Result<UserConfig, String>
where
    F: FnOnce(&mut UserConfig) -> Result<(), String>,
{
    patch_runtime_state(
        get_runtime_state(),
        load_latest_user_config_with_lock,
        persist_user_config,
        finish_user_config_update,
        patch,
    )
}

pub(crate) fn persist_codex_native_predictions_default() {
    if get_user_config().codex_app_native_predictions_default_on_migrated {
        return;
    }
    // Reuse the settings transaction so a concurrent user change is preserved.
    if let Err(error) = patch_user_config(|_| Ok(())) {
        crate::modules::logger::log_warn(&format!(
            "[Config] 保存 Codex 下一步预测默认值失败，下次启动将重试: {error}"
        ));
    }
}

/// 保存完整用户配置。
pub fn save_user_config(config: &UserConfig) -> Result<(), String> {
    let replacement = config.clone();
    patch_runtime_state(
        get_runtime_state(),
        |cached| {
            let lock_path = get_data_dir()?.join(USER_CONFIG_LOCK_FILE);
            let guard = acquire_config_file_lock(&lock_path)?;
            Ok((cached.clone(), guard))
        },
        persist_user_config,
        finish_user_config_update,
        move |current| {
            *current = replacement;
            Ok(())
        },
    )?;

    Ok(())
}

/// 获取用户配置（从内存）
pub fn get_user_config() -> UserConfig {
    get_runtime_state()
        .read()
        .map(|state| state.user_config.clone())
        .unwrap_or_default()
}

#[cfg(target_os = "macos")]
pub(super) fn menu_bar_left_click_opens_main_window() -> bool {
    get_runtime_state()
        .read()
        .is_ok_and(|state| state.user_config.menu_bar_left_click_opens_main_window)
}

pub(crate) fn get_codex_proxy_direct_hosts() -> Vec<String> {
    get_runtime_state()
        .read()
        .map(|state| state.user_config.codex_proxy_direct_hosts.clone())
        .unwrap_or_default()
}

/// 更新 Grok CLI 路径；空白值恢复为自动检测。
pub fn set_grok_cli_path(path: Option<String>) -> Result<(), String> {
    let normalized = path.and_then(|value| {
        let trimmed = value.trim().to_string();
        (!trimmed.is_empty()).then_some(trimmed)
    });
    patch_user_config(move |config| {
        config.grok_cli_path = normalized;
        Ok(())
    })?;
    Ok(())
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

    crate::modules::atomic_write::write_secret_string_atomic(&status_path, &json)
        .map_err(|e| format!("写入状态文件失败: {}", e))?;

    crate::modules::logger::log_info(&format!(
        "[Config] 服务状态已保存: ws_port={}, pid={}",
        status.ws_port, status.pid
    ));

    Ok(())
}

/// 初始化服务状态（WebSocket 启动后调用）
pub fn init_server_status(actual_port: u16, auth_token: String) -> Result<(), String> {
    // 更新运行时状态
    if let Ok(mut state) = get_runtime_state().write() {
        state.actual_port = Some(actual_port);
    }

    let status = ServerStatus {
        ws_port: actual_port,
        version: env!("CARGO_PKG_VERSION").to_string(),
        pid: std::process::id(),
        started_at: chrono::Utc::now().timestamp(),
        auth_token,
        automation_version: super::automation_protocol::VERSION,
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
            "tray_icon_style",
            "codex_automatic_session_repair",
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
    fn antigravity_desktop_path_migrates_once_without_overwriting_an_explicit_setting() {
        use serde_json::json;

        for path in [
            "/Applications/Antigravity.app/Contents/MacOS/Antigravity",
            r"C:\Users\fixture\AppData\Local\Programs\Antigravity\Antigravity.exe",
            "/opt/Antigravity/antigravity",
        ] {
            let mut old = json!({"antigravity_app_path": path});
            super::split_legacy_antigravity_app_path(old.as_object_mut().unwrap());
            let config: UserConfig = serde_json::from_value(old).unwrap();
            assert_eq!(config.antigravity_legacy_app_path, path);
            assert!(config.antigravity_app_path.is_empty());
        }
        for mut config in [
            json!({"antigravity_app_path": "/Applications/Antigravity IDE.app"}),
            json!({"antigravity_app_path": "/opt/custom-app", "antigravity_legacy_app_path": ""}),
        ] {
            let expected = config.clone();
            super::split_legacy_antigravity_app_path(config.as_object_mut().unwrap());
            assert_eq!(config, expected);
        }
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

    include!("config_tests_nonblocking.rs");
    include!("config_tests_proxy_env.rs");
    #[test]
    fn startup_client_preferences_preserve_app_ide_and_legacy_overview() {
        for value in ["antigravity", "antigravity-ide", "overview", "qoder-cn", "last"] {
            assert_eq!(super::normalize_startup_page(value), value);
        }
        assert_eq!(
            super::normalize_startup_page(" Antigravity "),
            "antigravity"
        );
        assert_eq!(super::normalize_startup_page("unknown"), "last");
    }

    #[test]
    fn normalize_theme_color_maps_aliases() {
        assert_eq!(super::normalize_theme_color("TokyoNight"), "tokyo-night");
        assert_eq!(super::normalize_theme_color("onedark"), "one-dark");
        assert_eq!(super::normalize_theme_color("nope"), "default");
        assert_eq!(super::normalize_theme_color(" OLED "), "oled");
    }
    use super::{acquire_config_file_lock, patch_runtime_state, RuntimeState, UserConfig};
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

    fn load_test_config(path: &Path) -> UserConfig {
        let content = fs::read_to_string(path).expect("read persisted config");
        serde_json::from_str(&content).expect("parse persisted config")
    }

    fn load_test_config_with_lock(
        config_path: &Path,
        lock_path: &Path,
        cached: &UserConfig,
    ) -> Result<(UserConfig, fs::File), String> {
        let guard = acquire_config_file_lock(lock_path)?;
        let latest = if config_path.exists() {
            load_test_config(config_path)
        } else {
            cached.clone()
        };
        Ok((latest, guard))
    }

    #[test]
    fn openclaw_auth_overwrite_default_is_disabled() {
        let cfg = UserConfig::default();
        assert!(!cfg.openclaw_auth_overwrite_on_switch);
    }

    #[test]
    fn retired_codex_client_policy_is_ignored_when_loading_old_config() {
        for enabled in [false, true] {
            let cfg: UserConfig = serde_json::from_value(serde_json::json!({
                "theme": "dark",
                "codex_cli_only_allow_app_server_clients": enabled,
            }))
            .expect("old config remains readable");
            let encoded = serde_json::to_value(&cfg).expect("serialize config");
            assert_eq!(cfg.theme, "dark");
            assert!(encoded.get("codex_cli_only_allow_app_server_clients").is_none());
        }
    }

    #[test]
    fn openclaw_auth_overwrite_missing_field_falls_back_to_disabled() {
        let cfg: UserConfig =
            serde_json::from_value(serde_json::json!({})).expect("反序列化默认配置应成功");
        assert!(!cfg.openclaw_auth_overwrite_on_switch);
    }

    #[test]
    fn grok_official_auth_sync_defaults_to_disabled() {
        let default_cfg = UserConfig::default();
        assert!(!default_cfg.grok_sync_official_auth_on_switch);

        let migrated_cfg: UserConfig =
            serde_json::from_value(serde_json::json!({})).expect("旧配置反序列化应成功");
        assert!(!migrated_cfg.grok_sync_official_auth_on_switch);
    }

    #[test]
    fn grok_opencode_sync_defaults_to_disabled() {
        let default_cfg = UserConfig::default();
        assert!(!default_cfg.grok_opencode_sync_on_switch);
        assert!(!default_cfg.grok_opencode_auth_overwrite_on_switch);

        let migrated_cfg: UserConfig =
            serde_json::from_value(serde_json::json!({})).expect("旧配置反序列化应成功");
        assert!(!migrated_cfg.grok_opencode_sync_on_switch);
        assert!(!migrated_cfg.grok_opencode_auth_overwrite_on_switch);
    }

    #[test]
    fn startup_minimized_defaults_to_disabled() {
        let default_cfg = UserConfig::default();
        assert!(!default_cfg.startup_minimized);
        assert!(default_cfg.startup_minimized_default_off_migrated);

        let missing_field_cfg: UserConfig =
            serde_json::from_value(serde_json::json!({})).expect("缺字段配置反序列化应成功");
        assert!(!missing_field_cfg.startup_minimized);
        assert!(missing_field_cfg.startup_minimized_default_off_migrated);
    }

    #[test]
    fn startup_minimized_legacy_enabled_is_turned_off_once() {
        let mut legacy_cfg: UserConfig = serde_json::from_value(serde_json::json!({
            "startup_minimized": true,
            "startup_minimized_default_off_migrated": false,
        }))
        .expect("旧配置反序列化应成功");

        assert!(super::apply_startup_minimized_default_off_migration(
            &mut legacy_cfg
        ));
        assert!(!legacy_cfg.startup_minimized);
        assert!(legacy_cfg.startup_minimized_default_off_migrated);

        legacy_cfg.startup_minimized = true;
        assert!(!super::apply_startup_minimized_default_off_migration(
            &mut legacy_cfg
        ));
        assert!(legacy_cfg.startup_minimized);
        assert!(legacy_cfg.startup_minimized_default_off_migrated);
    }

    #[test]
    fn load_user_config_turns_off_legacy_startup_minimized_once() {
        let _lock = crate::modules::test_support::env_lock()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let data_dir = make_temp_dir("config_startup_minimized_migrate");
        std::env::set_var("COCKPIT_TOOLS_TEST_DATA_DIR", &data_dir);

        let config_path = data_dir.join("config.json");
        fs::write(
            &config_path,
            r#"{
  "startup_minimized": true
}
"#,
        )
        .expect("write legacy config");

        let loaded = super::load_user_config().expect("load legacy config");
        assert!(!loaded.startup_minimized);
        assert!(loaded.startup_minimized_default_off_migrated);

        let persisted: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&config_path).expect("read persisted config"))
                .expect("parse persisted config");
        assert_eq!(
            persisted.get("startup_minimized").and_then(|value| value.as_bool()),
            Some(false)
        );
        assert_eq!(
            persisted
                .get("startup_minimized_default_off_migrated")
                .and_then(|value| value.as_bool()),
            Some(true)
        );

        let mut persisted_cfg: UserConfig =
            serde_json::from_value(persisted).expect("deserialize persisted config");
        persisted_cfg.startup_minimized = true;
        persist_test_config(&config_path, &persisted_cfg).expect("rewrite user-enabled config");

        let reloaded = super::load_user_config().expect("reload user-enabled config");
        assert!(reloaded.startup_minimized);
        assert!(reloaded.startup_minimized_default_off_migrated);

        std::env::remove_var("COCKPIT_TOOLS_TEST_DATA_DIR");
        fs::remove_dir_all(data_dir).expect("remove temp dir");
    }

    #[test]
    fn codex_app_enhancements_default_on_and_preserve_explicit_values() {
        for config in [
            UserConfig::default(),
            serde_json::from_value(serde_json::json!({})).unwrap(),
        ] {
            assert!(config.codex_app_api_quota_compat_enabled);
        }
        let disabled: UserConfig = serde_json::from_value(serde_json::json!({
            "codex_app_native_fast_enabled": false,
            "codex_app_api_quota_compat_enabled": false
        }))
        .unwrap();
        assert!(!disabled.codex_app_api_quota_compat_enabled);
        let config: UserConfig = serde_json::from_value(serde_json::json!({
            "codex_app_native_fast_enabled": true,
            "codex_app_api_quota_compat_enabled": true
        }))
        .unwrap();
        let restored: UserConfig =
            serde_json::from_value(serde_json::to_value(config).unwrap()).unwrap();
        assert!(restored.codex_app_api_quota_compat_enabled);
    }

    #[test]
    fn codex_native_predictions_default_to_enabled() {
        for config in [
            UserConfig::default(),
            serde_json::from_value(serde_json::json!({})).unwrap(),
            serde_json::from_value(serde_json::json!({
                "codex_app_native_fast_enabled": false,
                "codex_app_api_quota_compat_enabled": true
            }))
            .unwrap(),
        ] {
            assert!(config.codex_app_native_predictions_enabled);
        }
    }

    #[test]
    fn codex_native_predictions_upgrade_enables_legacy_off_once() {
        let _lock = crate::modules::test_support::env_lock()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let dir = tempfile::tempdir().expect("create config directory");
        std::env::set_var("COCKPIT_TOOLS_TEST_DATA_DIR", dir.path());
        let path = dir.path().join("config.json");
        fs::write(
            &path,
            serde_json::json!({
                "startup_minimized_default_off_migrated": true,
                "codex_app_native_predictions_enabled": false,
                "codex_app_api_quota_compat_enabled": false,
                "language": "ja",
            })
            .to_string(),
        )
        .expect("write legacy config");

        let loaded = super::load_user_config().expect("load legacy config");
        assert!(loaded.codex_app_native_predictions_enabled);
        assert!(!loaded.codex_app_native_predictions_default_on_migrated);
        let state = make_runtime_state();
        for setting in [None, Some(false)] {
            patch_runtime_state(
                &state,
                super::load_latest_user_config_with_lock,
                super::persist_user_config,
                |_| {},
                |config| {
                    if let Some(enabled) = setting {
                        config.codex_app_native_predictions_enabled = enabled;
                    }
                    Ok(())
                },
            )
            .expect("save upgraded preference");
            let reloaded = super::load_user_config().expect("reload persisted config");
            assert_eq!(
                reloaded.codex_app_native_predictions_enabled,
                setting.unwrap_or(true)
            );
            assert!(reloaded.codex_app_native_predictions_default_on_migrated);
            assert!(!reloaded.codex_app_api_quota_compat_enabled);
            assert_eq!(reloaded.language, "ja");
        }
        std::env::remove_var("COCKPIT_TOOLS_TEST_DATA_DIR");
    }

    #[test]
    fn retired_codex_api_dictation_fields_are_ignored_and_not_saved() {
        let dir = make_temp_dir("retired_codex_api_dictation_config");
        let path = dir.join("config.json");
        fs::write(
            &path,
            serde_json::json!({
                "language": "ja",
                "codex_app_native_fast_enabled": false,
                "codex_app_api_quota_compat_enabled": true,
                "codex_app_api_dictation_enabled": true,
                "codex_app_api_dictation_model": "previously-enabled-model"
            })
            .to_string(),
        )
        .expect("write legacy configuration");
        let legacy = load_test_config(&path);
        assert!(legacy.codex_app_api_quota_compat_enabled);
        persist_test_config(&path, &legacy).expect("save supported configuration fields");
        let persisted: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).expect("read saved configuration"))
                .expect("parse saved configuration");
        for retired in [
            "codex_app_native_fast_enabled",
            "codex_app_api_dictation_enabled",
            "codex_app_api_dictation_model",
        ] {
            assert!(persisted.get(retired).is_none());
        }
        let reloaded = load_test_config(&path);
        assert_eq!(reloaded.language, "ja");
        assert!(reloaded.codex_app_api_quota_compat_enabled);
        fs::remove_dir_all(dir).expect("remove temporary configuration");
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
    fn webdav_sync_defaults_are_safe_for_jianguoyun_backup_sync() {
        let cfg = UserConfig::default();
        assert!(cfg.webdav_sync_enabled);
        assert_eq!(cfg.webdav_sync_url, "https://dav.jianguoyun.com/dav/");
        assert_eq!(cfg.webdav_sync_username, "");
        assert_eq!(cfg.webdav_sync_password, "");
        assert_eq!(cfg.webdav_sync_remote_dir, "cockpit-tools");
        assert_eq!(cfg.webdav_sync_last_upload_at, None);
        assert_eq!(cfg.webdav_sync_last_upload_file_name, None);
        assert_eq!(cfg.webdav_sync_last_download_at, None);
        assert_eq!(cfg.webdav_sync_last_download_file_name, None);
    }

    #[test]
    fn webdav_sync_missing_fields_fall_back_to_defaults() {
        let cfg: UserConfig =
            serde_json::from_value(serde_json::json!({})).expect("反序列化默认配置应成功");
        assert!(cfg.webdav_sync_enabled);
        assert_eq!(cfg.webdav_sync_url, "https://dav.jianguoyun.com/dav/");
        assert_eq!(cfg.webdav_sync_remote_dir, "cockpit-tools");
    }

    #[test]
    fn concurrent_patches_merge_without_lost_updates() {
        let dir = make_temp_dir("config_concurrent_patch");
        let path = Arc::new(dir.join("config.json"));
        let state = Arc::new(make_runtime_state());
        let barrier = Arc::new(Barrier::new(3));

        let language_thread = {
            let path = Arc::clone(&path);
            let state = Arc::clone(&state);
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                patch_runtime_state(
                    &state,
                    |cached| Ok((cached.clone(), ())),
                    |config| persist_test_config(path.as_path(), config),
                    |_| {},
                    |config| {
                        config.language = "en-us".to_string();
                        Ok(())
                    },
                )
                .expect("patch language");
            })
        };
        let theme_thread = {
            let path = Arc::clone(&path);
            let state = Arc::clone(&state);
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                patch_runtime_state(
                    &state,
                    |cached| Ok((cached.clone(), ())),
                    |config| persist_test_config(path.as_path(), config),
                    |_| {},
                    |config| {
                        config.theme = "light".to_string();
                        Ok(())
                    },
                )
                .expect("patch theme");
            })
        };

        barrier.wait();
        language_thread.join().expect("join language patch");
        theme_thread.join().expect("join theme patch");

        let memory = state
            .read()
            .expect("read runtime state")
            .user_config
            .clone();
        let disk = load_test_config(path.as_path());
        assert_eq!(memory.language, "en-us");
        assert_eq!(memory.theme, "light");
        assert_eq!(disk.language, memory.language);
        assert_eq!(disk.theme, memory.theme);

        fs::remove_dir_all(dir).expect("remove temp dir");
    }

    #[test]
    fn separate_runtime_states_merge_through_shared_file_lock() {
        let dir = make_temp_dir("config_cross_runtime_patch");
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
                    |cached| {
                        load_test_config_with_lock(path.as_path(), lock_path.as_path(), cached)
                    },
                    |config| persist_test_config(path.as_path(), config),
                    |_| {},
                    |config| {
                        config.language = "en-us".to_string();
                        Ok(())
                    },
                )
                .expect("patch language from first runtime");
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
                    |cached| {
                        load_test_config_with_lock(path.as_path(), lock_path.as_path(), cached)
                    },
                    |config| persist_test_config(path.as_path(), config),
                    |_| {},
                    |config| {
                        config.theme = "light".to_string();
                        Ok(())
                    },
                )
                .expect("patch theme from second runtime");
            })
        };

        barrier.wait();
        language_thread.join().expect("join language runtime");
        theme_thread.join().expect("join theme runtime");

        let disk = load_test_config(path.as_path());
        assert_eq!(disk.language, "en-us");
        assert_eq!(disk.theme, "light");

        fs::remove_dir_all(dir).expect("remove temp dir");
    }

    #[test]
    fn three_way_patch_merges_account_scope_webdav_and_floating_position() {
        let dir = make_temp_dir("config_three_way_patch");
        let path = Arc::new(dir.join("config.json"));
        let state = Arc::new(make_runtime_state());
        let barrier = Arc::new(Barrier::new(4));

        let account_scope_thread = {
            let path = Arc::clone(&path);
            let state = Arc::clone(&state);
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                patch_runtime_state(
                    &state,
                    |cached| Ok((cached.clone(), ())),
                    |config| persist_test_config(path.as_path(), config),
                    |_| {},
                    |config| {
                        config.auto_switch_account_scope_mode = "selected_accounts".to_string();
                        config.auto_switch_selected_account_ids =
                            vec!["account-a".to_string(), "account-b".to_string()];
                        Ok(())
                    },
                )
                .expect("patch account scope");
            })
        };
        let webdav_thread = {
            let path = Arc::clone(&path);
            let state = Arc::clone(&state);
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                patch_runtime_state(
                    &state,
                    |cached| Ok((cached.clone(), ())),
                    |config| persist_test_config(path.as_path(), config),
                    |_| {},
                    |config| {
                        config.webdav_sync_last_upload_at =
                            Some("2026-07-12T08:00:00Z".to_string());
                        Ok(())
                    },
                )
                .expect("patch webdav timestamp");
            })
        };
        let floating_position_thread = {
            let path = Arc::clone(&path);
            let state = Arc::clone(&state);
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                patch_runtime_state(
                    &state,
                    |cached| Ok((cached.clone(), ())),
                    |config| persist_test_config(path.as_path(), config),
                    |_| {},
                    |config| {
                        config.floating_card_position_x = Some(320);
                        config.floating_card_position_y = Some(180);
                        Ok(())
                    },
                )
                .expect("patch floating position");
            })
        };

        barrier.wait();
        account_scope_thread
            .join()
            .expect("join account scope patch");
        webdav_thread.join().expect("join webdav patch");
        floating_position_thread
            .join()
            .expect("join floating position patch");

        let memory = state
            .read()
            .expect("read runtime state")
            .user_config
            .clone();
        let disk = load_test_config(path.as_path());
        assert_eq!(memory.auto_switch_account_scope_mode, "selected_accounts");
        assert_eq!(
            memory.auto_switch_selected_account_ids,
            vec!["account-a".to_string(), "account-b".to_string()]
        );
        assert_eq!(
            memory.webdav_sync_last_upload_at.as_deref(),
            Some("2026-07-12T08:00:00Z")
        );
        assert_eq!(memory.floating_card_position_x, Some(320));
        assert_eq!(memory.floating_card_position_y, Some(180));
        assert_eq!(
            disk.auto_switch_account_scope_mode,
            memory.auto_switch_account_scope_mode
        );
        assert_eq!(
            disk.auto_switch_selected_account_ids,
            memory.auto_switch_selected_account_ids
        );
        assert_eq!(
            disk.webdav_sync_last_upload_at,
            memory.webdav_sync_last_upload_at
        );
        assert_eq!(
            disk.floating_card_position_x,
            memory.floating_card_position_x
        );
        assert_eq!(
            disk.floating_card_position_y,
            memory.floating_card_position_y
        );
        assert_eq!(disk.ws_port, super::DEFAULT_WS_PORT);

        fs::remove_dir_all(dir).expect("remove temp dir");
    }
}
