// HTTP/2 transport and credential-refresh futures need the same trait-checking
// depth in Windows production builds as in the test harness.
#![recursion_limit = "256"]

#[cfg(windows)]
#[path = "../../crates/cockpit-core/src/modules/codex_cua_proxy.rs"]
mod codex_cua_proxy;
mod commands;
pub mod error;
mod models;
mod modules;
mod utils;
mod frontend_smoke;
#[cfg(target_os = "macos")]
mod macos_login_restore;
#[cfg(windows)]
mod windows_startup;

#[cfg(windows)]
pub fn try_run_antigravity_background_worker() -> Option<i32> {
    modules::antigravity_background::windows::try_run()
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub fn try_record_antigravity_ssh_host_key_proof() -> Option<i32> {
    modules::antigravity_ssh::try_record_host_key_proof()
}

#[cfg(target_os = "windows")]
pub fn try_run_codex_package_launcher() -> Option<i32> {
    modules::process::codex_package_launcher::try_run()
}

pub fn try_run_codebuddy_cli() -> Option<i32> {
    use modules::codebuddy_cli::{
        run_follow_pointer_from_terminal, run_from_terminal, FOLLOW_POINTER_ARG, RUN_ARG,
    };
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new(RUN_ARG)) {
        return None;
    }
    let result = match args.next().and_then(|arg| arg.into_string().ok()) {
        Some(arg) if arg == FOLLOW_POINTER_ARG => match args.next() {
            Some(pointer_path) => {
                return Some(run_follow_pointer_from_terminal(std::path::Path::new(
                    &pointer_path,
                )));
            }
            None => Err("launchFailed".into()),
        },
        Some(encoded) => run_from_terminal(&encoded),
        None => Err("launchFailed".into()),
    };
    Some(result.unwrap_or_else(|error| modules::codebuddy_cli::report_terminal_error("en", &error)))
}

pub fn try_run_codex_cli_resume() -> Option<i32> {
    use commands::codex_instance::cli_resume::{run_from_terminal, RUN_ARG};
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new(RUN_ARG)) {
        return None;
    }
    let instance = args.next().and_then(|arg| arg.into_string().ok());
    let data_dir = args.next();
    let codex_home = args.next();
    let result = match (instance, data_dir, codex_home, args.next()) {
        (Some(instance), Some(data_dir), Some(codex_home), None) => {
            // Login shells can have a different Cockpit profile or CODEX_HOME.
            // This runs before Cockpit initializes any config or worker threads.
            std::env::set_var("COCKPIT_TOOLS_DATA_DIR", data_dir);
            std::env::set_var("CODEX_HOME", &codex_home);
            run_from_terminal(&instance, std::path::Path::new(&codex_home))
        }
        _ => Err("缺少要续跑的 Codex 实例或目录".into()),
    };
    Some(result.unwrap_or_else(|error| {
        eprintln!("Codex session resume: {error}");
        1
    }))
}

use modules::config::CloseWindowBehavior;
use modules::logger;
use std::sync::OnceLock;
use tauri::RunEvent;
use tauri::WindowEvent;
use tauri::{Emitter, Manager};
use tauri_plugin_deep_link::DeepLinkExt;
use tracing::info;

/// 全局 AppHandle 存储
static APP_HANDLE: OnceLock<tauri::AppHandle> = OnceLock::new();

/// 获取全局 AppHandle
pub fn get_app_handle() -> Option<&'static tauri::AppHandle> {
    APP_HANDLE.get()
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn raise_process_file_descriptor_limit() {
    const TARGET_NOFILE_LIMIT: libc::rlim_t = 4096;

    unsafe {
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) != 0 {
            logger::log_warn(&format!(
                "[Startup] 读取进程文件句柄上限失败: {}",
                std::io::Error::last_os_error()
            ));
            return;
        }

        let target = if limit.rlim_max == libc::RLIM_INFINITY {
            TARGET_NOFILE_LIMIT
        } else {
            TARGET_NOFILE_LIMIT.min(limit.rlim_max)
        };
        if target <= limit.rlim_cur || target == 0 {
            return;
        }

        let previous = limit.rlim_cur;
        limit.rlim_cur = target;
        if libc::setrlimit(libc::RLIMIT_NOFILE, &limit) == 0 {
            logger::log_info(&format!(
                "[Startup] 已提升进程文件句柄软限制: {} -> {}",
                previous, target
            ));
        } else {
            logger::log_warn(&format!(
                "[Startup] 提升进程文件句柄软限制失败: {} -> {}, error={}",
                previous,
                target,
                std::io::Error::last_os_error()
            ));
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn raise_process_file_descriptor_limit() {}

fn should_hide_startup_minimized_window(
    config: &modules::config::UserConfig,
    is_macos: bool,
    is_windows: bool,
    tray_available: bool,
) -> bool {
    config.startup_minimized
        && ((is_macos && config.hide_dock_icon)
            || (is_windows && config.show_tray_icon && tray_available))
}

#[cfg(test)]
mod startup_minimized_tests {
    use super::should_hide_startup_minimized_window;
    use crate::modules::config::UserConfig;

    #[test]
    fn hides_on_windows_only_when_start_minimized_and_tray_can_restore_the_window() {
        let mut config = UserConfig::default();
        config.startup_minimized = true;
        config.show_tray_icon = true;
        assert!(should_hide_startup_minimized_window(&config, false, true, true));
        assert!(!should_hide_startup_minimized_window(&config, false, true, false));
        assert!(!should_hide_startup_minimized_window(&config, false, false, true));
        config.show_tray_icon = false;
        assert!(!should_hide_startup_minimized_window(&config, false, true, true));
        config.startup_minimized = false;
        config.show_tray_icon = true;
        assert!(!should_hide_startup_minimized_window(&config, false, true, true));
    }

    #[test]
    fn macos_respects_the_dock_preference() {
        let mut config = UserConfig::default();
        config.startup_minimized = true;
        config.hide_dock_icon = true;
        assert!(should_hide_startup_minimized_window(&config, true, false, false));
        config.hide_dock_icon = false;
        assert!(!should_hide_startup_minimized_window(&config, true, false, true));
    }
}

fn should_preserve_main_window_for_menu_bar_refresh(
    is_macos: bool,
    menu_bar_quota_enabled: bool,
) -> bool {
    is_macos && menu_bar_quota_enabled
}

pub(crate) fn has_enabled_periodic_account_refresh(config: &modules::config::UserConfig) -> bool {
    [
        config.codex_auto_refresh_minutes,
        config.zed_auto_refresh_minutes,
        config.ghcp_auto_refresh_minutes,
        config.windsurf_auto_refresh_minutes,
        config.kiro_auto_refresh_minutes,
        config.cursor_auto_refresh_minutes,
        config.grok_auto_refresh_minutes,
        config.claude_auto_refresh_minutes,
        config.codebuddy_auto_refresh_minutes,
        config.codebuddy_cn_auto_refresh_minutes,
        config.workbuddy_auto_refresh_minutes,
        config.minimax_code_auto_refresh_minutes,
        config.qoder_auto_refresh_minutes,
        config.qoder_cn_auto_refresh_minutes,
        config.zcode_auto_refresh_minutes,
        config.t3code_auto_refresh_minutes,
        config.trae_auto_refresh_minutes,
        config.trae_solo_auto_refresh_minutes,
        config.trae_cn_auto_refresh_minutes,
        config.trae_solo_cn_auto_refresh_minutes,
    ]
    .into_iter()
    .any(|minutes| minutes > 0)
}

pub(crate) fn should_preserve_main_window_for_background_refresh(
    is_macos: bool,
    is_windows: bool,
    menu_bar_quota_enabled: bool,
    config: &modules::config::UserConfig,
) -> bool {
    should_preserve_main_window_for_menu_bar_refresh(is_macos, menu_bar_quota_enabled)
        || (is_windows && has_enabled_periodic_account_refresh(config))
}

pub(crate) fn minimize_or_hide_main_window_on_close(
    window: &tauri::Window,
    config: &modules::config::UserConfig,
) -> Result<(), String> {
    let app = window.app_handle();
    let tray_available = app.tray_by_id(modules::tray::TRAY_ID).is_some();
    if !config.show_tray_icon || !tray_available {
        return match window.minimize() {
            Ok(()) => {
                modules::process_memory::sync_main_webview_memory_target(app);
                Ok(())
            }
            Err(err) => {
                logger::log_warn(&format!("[Window] 最小化主窗口失败: {}", err));
                Err(err.to_string())
            }
        };
    }

    let preserve_for_menu_bar = should_preserve_main_window_for_menu_bar_refresh(
        cfg!(target_os = "macos"),
        config.menu_bar_quota_enabled,
    );
    let preserve_for_background_refresh =
        cfg!(target_os = "windows") && has_enabled_periodic_account_refresh(config);
    if should_preserve_main_window_for_background_refresh(
        cfg!(target_os = "macos"),
        cfg!(target_os = "windows"),
        config.menu_bar_quota_enabled,
        config,
    ) {
        // Keep the WebView alive so its configured quota refresh scheduler can continue running.
        match window.hide() {
            Ok(()) => {
                modules::process_memory::sync_main_webview_memory_target(app);
                let _ = modules::tray::update_tray_menu(app);
                if preserve_for_menu_bar {
                    info!("[Window] 主窗口已隐藏到托盘，保留 WebView 以刷新菜单栏额度");
                } else if preserve_for_background_refresh {
                    info!("[Window] 主窗口已隐藏到托盘，保留 WebView 以继续后台额度刷新");
                } else {
                    info!("[Window] 主窗口已隐藏到托盘");
                }
                Ok(())
            }
            Err(err) => {
                logger::log_warn(&format!(
                    "[Window] 隐藏主窗口失败，回退为销毁 WebView: {}",
                    err
                ));
                modules::floating_card_window::destroy_main_window_to_tray(window).map_err(
                    |destroy_err| {
                        logger::log_warn(&format!(
                            "[Window] 销毁主窗口 WebView 失败: {}",
                            destroy_err
                        ));
                        destroy_err
                    },
                )
            }
        }
    } else {
        match modules::floating_card_window::destroy_main_window_to_tray(window) {
            Ok(()) => {
                info!("[Window] 窗口已关闭到托盘");
                Ok(())
            }
            Err(err) => {
                // Full #686 behavior: destroy main WebView, keep tray process alive.
                logger::log_warn(&format!(
                    "[Window] 销毁主窗口 WebView 失败，回退为隐藏: {}",
                    err
                ));
                match window.hide() {
                    Ok(()) => {
                        modules::process_memory::sync_main_webview_memory_target(app);
                        let _ = modules::tray::update_tray_menu(app);
                        modules::process_memory::trim_idle_process_memory();
                        info!("[Window] 主窗口已回退隐藏到托盘");
                        Ok(())
                    }
                    Err(hide_err) => {
                        logger::log_warn(&format!(
                            "[Window] 回退隐藏主窗口也失败: {}",
                            hide_err
                        ));
                        Err(hide_err.to_string())
                    }
                }
            }
        }
    }
}

fn apply_startup_minimized(app: &tauri::AppHandle) {
    let config = modules::config::get_user_config();
    if !config.startup_minimized {
        return;
    }

    let should_hide = should_hide_startup_minimized_window(
        &config,
        cfg!(target_os = "macos"),
        cfg!(target_os = "windows"),
        app.tray_by_id(modules::tray::TRAY_ID).is_some(),
    );
    let Some(window) = app.get_webview_window("main") else {
        logger::log_warn("[Window] 启动后自动最小化失败: main window not found");
        return;
    };

    let (result, action_label) = if should_hide {
        (window.hide(), "隐藏")
    } else {
        (window.minimize(), "最小化")
    };

    if result.is_ok() {
        modules::process_memory::sync_main_webview_memory_target(app);
    }
    match result {
        Ok(()) => logger::log_info(&format!("[Window] 启动后已自动{}主窗口", action_label)),
        Err(err) => logger::log_warn(&format!("[Window] 启动后自动最小化失败: {}", err)),
    }
}

fn apply_tray_visibility(app: &tauri::AppHandle, visible: bool) -> Result<(), String> {
    modules::tray::set_tray_visibility(app, visible)
}

fn finish_main_window_startup(
    app: &tauri::AppHandle,
    state: Option<modules::main_window_state::MainWindowState>,
) {
    // The initial size is already in the config. Restore placement before startup minimize.
    if let (Some(main), Some(state)) = (app.get_webview_window("main"), state) {
        modules::main_window_state::restore_saved_placement(&main, state);
    }
    #[cfg(windows)]
    if let Some(main) = app.get_webview_window("main") {
        modules::floating_card_window::watch_main_webview(&main);
    }
    modules::process_memory::sync_main_webview_memory_target(app);
    apply_startup_minimized(app);
}

fn show_startup_floating_card(app: &tauri::AppHandle) {
    if let Err(err) = modules::floating_card_window::show_floating_card_window_on_startup(app) {
        logger::log_warn(&format!("[FloatingCard] 启动时显示悬浮卡片失败: {}", err));
    }
}

fn handle_zcode_oauth_deep_links(args: &[String]) -> bool {
    let callbacks: Vec<String> = args
        .iter()
        .filter(|value| value.trim().to_ascii_lowercase().starts_with("zcode://"))
        .cloned()
        .collect();
    if callbacks.is_empty() {
        return false;
    }
    for callback in callbacks {
        tauri::async_runtime::spawn(async move {
            modules::zcode_oauth::handle_deep_link(&callback).await;
        });
    }
    true
}

fn configure_main_window_decorations(config: &mut tauri::Config, disable_decorations: bool) {
    if disable_decorations {
        if let Some(main) = config.app.windows.iter_mut().find(|window| window.label == "main") {
            main.decorations = false;
        }
    }
}

fn create_app_context() -> tauri::Context<tauri::Wry> {
    // A single expansion embeds the macOS Info.plist symbol once.
    tauri::generate_context!()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if frontend_smoke::try_run() {
        return;
    }
    if let Some(code) = modules::codex_continuity_worker::try_run() {
        std::process::exit(code);
    }
    #[cfg(target_os = "macos")]
    let launch_probe = macos_login_restore::probe();
    logger::init_logger();
    modules::diagnostics::install_panic_hook();
    raise_process_file_descriptor_limit();
    // 启动时先加载一次配置，确保进程级代理环境与用户设置同步。
    let _ = modules::config::get_user_config();

    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
            logger::log_info("[Linux] 设置 WEBKIT_DISABLE_DMABUF_RENDERER=1");
        }
    }

    // Tauri and the tray's window recreation both read this configuration.
    let mut context = create_app_context();
    #[cfg(windows)]
    let mut startup_guard = match windows_startup::acquire(&context.config().identifier) {
        Ok(Some(guard)) => Some(guard),
        Ok(None) => {
            logger::log_warn(
                "[SingleInstance] Timed out waiting for startup, canceling this launch",
            );
            return;
        }
        Err(err) => {
            logger::log_warn(&format!(
                "[SingleInstance] Startup lock unavailable, falling back to the plugin: {err}"
            ));
            None
        }
    };
    configure_main_window_decorations(
        context.config_mut(),
        cfg!(any(target_os = "linux", target_os = "windows")),
    );
    let startup_main_window_state = context
        .config_mut()
        .app
        .windows
        .iter_mut()
        .find(|window| window.label == "main")
        .and_then(modules::main_window_state::apply_state_to_window_config);
    #[cfg(target_os = "macos")]
    let window_probe = macos_login_restore::prepare(context.config_mut(), launch_probe);
    #[cfg(target_os = "macos")]
    let defer_windows = window_probe.is_some();
    #[cfg(not(target_os = "macos"))]
    let defer_windows = false;
    if !defer_windows {
        modules::diagnostics::start_frontend_ready_watchdog();
    }
    // Tauri creates the main window before it calls setup.
    let startup_creation = (!defer_windows).then(modules::webview_creation::begin);
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            logger::log_info(&format!(
                "[SingleInstance] 收到唤起请求: arg_count={}",
                args.len()
            ));
            let zcode_oauth_handled = handle_zcode_oauth_deep_links(&args);
            let handled = zcode_oauth_handled
                || modules::external_import::handle_external_import_args(
                    app,
                    &args,
                    "single-instance",
                );
            logger::log_info(&format!(
                "[SingleInstance] 外部导入处理结果: handled={}",
                handled
            ));
            if handled {
                return;
            }
            if let Err(err) = modules::floating_card_window::show_main_window(app) {
                logger::log_warn(&format!("[Window] 单实例唤起恢复主窗口失败: {}", err));
            }
        }))
        .setup(move |app| {
            modules::qoder_oauth::set_account_proxy_resolver(modules::platform_account_proxy::qoder_request_proxy);
            info!("Cockpit Tools 启动...");
            let current_exe = std::env::current_exe()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|err| format!("unknown: {}", err));
            let build_mode = if cfg!(debug_assertions) {
                "debug"
            } else {
                "release"
            };
            logger::log_info(&format!(
                "[Startup] 启动诊断: marker=tray-diagnostics-v1, version={}, mode={}, exe={}",
                env!("CARGO_PKG_VERSION"),
                build_mode,
                current_exe
            ));

            // 存储全局 AppHandle
            let _ = APP_HANDLE.set(app.handle().clone());
            modules::codex_quota_history::start_maintenance();
            modules::acp_storage::start_maintenance();
            modules::claude_account::start_desktop_storage_maintenance();

            if let Err(err) = modules::app_lifecycle::install_system_shutdown_listener() {
                logger::log_warn(&format!("[Lifecycle] 安装系统关机监听失败: {}", err));
            }

            // 启动时清理 WebKit LocalStorage WAL，防止无限膨胀
            std::thread::spawn(|| {
                modules::webkit_cache_maintenance::checkpoint_webkit_localstorage();
                modules::workbuddy_auto_checkin::schedule_log_migration();
                modules::workbuddy_ai_auto_checkin::schedule_log_migration();
                modules::trae_auto_checkin::schedule_log_migration();
                modules::minimax_code_auto_checkin::schedule_log_migration();
                for result in [
                    modules::wakeup_history::schedule_migration(),
                    modules::account_groups_store::schedule_legacy_groups(),
                    modules::account::schedule_index_migration(),
                    modules::codex_account::schedule_codex_index_migration(),
                    modules::instance_store::schedule_legacy_registries(),
                    modules::provider_index_maintenance::schedule_all(),
                    modules::workbuddy_session_transfer::schedule_recovery(),
                    modules::cursor_account::schedule_index_migration(),
                    modules::provider_current_state::schedule_migration(),
                    modules::wakeup_verification::schedule_migration(),
                    modules::codex_wakeup::schedule_history_migration(),
                    modules::antigravity_switch_history::schedule_migration(),
                ] {
                    if let Err(error) = result {
                        logger::log_warn(&format!("[LocalHistory] 无法启动历史迁移: {error}"));
                    }
                }
                modules::kiro_account::schedule_identity_maintenance();
                modules::windsurf_account::schedule_identity_maintenance();
                modules::trae_account::schedule_identity_maintenance();
            });

            // 当前主线不再使用 platform-packages；启动时回收旧版本遗留的孤儿 adapter。
            std::thread::spawn(|| {
                match modules::process::close_orphaned_legacy_platform_adapter_processes(5) {
                    Ok(0) => {}
                    Ok(count) => logger::log_info(&format!(
                        "[LegacyAdapterCleanup] 已清理旧平台 adapter 进程: count={}",
                        count
                    )),
                    Err(err) => logger::log_warn(&format!(
                        "[LegacyAdapterCleanup] 清理旧平台 adapter 进程失败: {}",
                        err
                    )),
                }
            });

            // 一次性迁移：历史版本可能被自动开启的「模型管理」统一关闭，之后由用户自己决定。
            std::thread::spawn(|| {
                modules::config::persist_codex_native_predictions_default();
                // Recover interrupted explicit imports before other model maintenance
                // can touch the same profiles. None of this gates the main window.
                modules::codex_account::recover_pending_model_config_imports_for_known_profiles();
                let migrated =
                    modules::codex_account::migrate_model_management_default_off_for_all_profiles();
                if migrated > 0 {
                    logger::log_info(&format!(
                        "[Codex模型目录] 已按新默认关闭历史模型管理: profiles={}",
                        migrated
                    ));
                }
                // 受管模型目录版本校验在恢复和迁移后继续执行。
                let rebuilt = modules::codex_account::rebuild_stale_managed_model_catalogs();
                if rebuilt > 0 {
                    logger::log_info(&format!(
                        "[Codex模型目录] 启动校验已重建落后模型目录: profiles={}",
                        rebuilt
                    ));
                }
            });

            // 初始化 Updater 插件
            #[cfg(desktop)]
            {
                // Windows registers the updater from the background runtime probe.
                // MSI uninstall-key enumeration must not delay the first window.
                #[cfg(not(target_os = "windows"))]
                app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
                app.handle().plugin(tauri_plugin_process::init())?;
                app.handle().plugin(tauri_plugin_autostart::init(
                    tauri_plugin_autostart::MacosLauncher::LaunchAgent,
                    None::<Vec<&'static str>>,
                ))?;
                #[cfg(not(target_os = "windows"))]
                info!("[Updater] Tauri Updater + Process 插件已初始化");
            }

            // 启动时同步设置合并（移至后台线程，不阻塞窗口显示）
            std::thread::spawn(modules::sync_settings::sync_startup_language);

            tauri::async_runtime::spawn(modules::codex_proxy_catalog::auto_refresh_loop());
            tauri::async_runtime::spawn(commands::account::auto_refresh::run(app.handle().clone()));
            tauri::async_runtime::spawn(modules::account_usage_attribution::run());
            tauri::async_runtime::spawn(modules::t3code_provider_bindings::workbuddy_sync::run());
            modules::codex_reset_automation::schedule_migration();
            tauri::async_runtime::spawn(modules::codex_subscription_refresh::run());
            tauri::async_runtime::spawn(async {
                modules::codex_proxy_desktop_router::restore_on_startup().await;
                // T3 providers also need their stable entries after a host restart,
                // independently of whether composer UI injection is enabled.
                modules::t3code_provider_bindings::schedule_codex_proxy_sync();
            });
            tauri::async_runtime::spawn(modules::ssh_server::run_api_service_sync());

            // 启动 WebSocket 服务（使用 Tauri 的 async runtime）
            tauri::async_runtime::spawn(async {
                modules::websocket::start_server().await;
            });

            // 启动网页查询服务（网络服务配置中的独立模块）
            tauri::async_runtime::spawn(async {
                if let Err(error) = modules::web_report::apply_server_config().await {
                    logger::log_warn(&format!("[WebReport] {error}"));
                }
            });

            tauri::async_runtime::spawn(modules::codex_model_catalog::initialize());
            tauri::async_runtime::spawn(async {
                modules::codex_local_access::restore_local_access_gateway().await;
            });
            tauri::async_runtime::spawn(async {
                modules::codex_local_access::restore_instance_gateways_on_startup().await;
            });

            // 后台一次性迁移各 profile 的 SQLite 会话历史，修复第三方推理项。
            std::thread::spawn(|| {
                match modules::codex_session_history_sanitize::run_one_time_reasoning_history_sanitize()
                {
                    Ok(summary) if summary.changed_anything() => logger::log_info(&format!(
                        "[Codex History Sanitize] 一次性清理第三方推理历史完成: databases={}, updated_items={}, changed_threads={}",
                        summary.database_count,
                        summary.updated_item_count,
                        summary.changed_thread_count
                    )),
                    Ok(_) => {}
                    Err(error) => logger::log_warn(&format!(
                        "[Codex History Sanitize] 一次性清理第三方推理历史失败: error={}",
                        error
                    )),
                }
            });

            commands::codex_instance::start_mixed_model_gateway_watchdog(app.handle().clone());

            {
                let app_handle = app.handle().clone();
                std::thread::spawn(move || {
                    match modules::codex_app_injection::restore_running_profiles(app_handle) {
                        Ok(0) => {}
                        Ok(count) => logger::log_info(&format!(
                            "[Codex App Injection] 启动恢复完成: count={}",
                            count
                        )),
                        Err(err) => logger::log_warn(&format!(
                            "[Codex App Injection] 启动恢复失败: {}",
                            err
                        )),
                    }
                });
            }

            tauri::Listener::listen(app.handle(), "codex-local-access-usage-committed", |_| {
                modules::t3code_app_injection::notify_gateway_usage_committed();
            });
            std::thread::spawn(|| {
                if let Err(error) = modules::t3code_app_injection::restore_running_instances() {
                    logger::log_warn(&format!("[T3 Code Injection] 启动恢复失败: {error}"));
                }
            });

            {
                let app_handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    modules::codex_oauth::restore_pending_oauth_listener(app_handle);
                    modules::kiro_oauth::restore_pending_oauth_listener();
                    modules::trae_oauth::restore_pending_oauth_listener();
                    modules::zed_oauth::restore_pending_oauth_listener();
                });
            }

            modules::provider_token_keeper::ensure_started(app.handle().clone());
            modules::auto_local_import::ensure_started(app.handle().clone());
            // 官方客户端临时登录会留下一次性 profile，成功/失败/取消都会清理；
            // 这里额外启动巡检，兜住异常退出后残留的临时目录与钥匙串条目。
            modules::codex_temp_login::ensure_cleanup_loop_started();
            modules::codex_quota_sync::ensure_started();

            // Wakeup restore/start and Deep Link registration/read can hit disk or OS
            // APIs — never block setup (window + skeleton tray first).
            {
                let app_handle = app.handle().clone();
                std::thread::spawn(move || {
                    modules::wakeup_scheduler::restore_state_from_disk();
                    modules::wakeup_scheduler::ensure_started(app_handle.clone());
                    modules::codex_wakeup_scheduler::ensure_started(app_handle.clone());
                    modules::codex_pelican::monitor::start(app_handle.clone());
                    modules::codex_wakeup_scheduler::trigger_startup_tasks_if_needed(app_handle);
                });
            }

            #[cfg(target_os = "macos")]
            modules::app_presence::apply_configured_policy(&app.handle());

            #[cfg(any(windows, target_os = "linux"))]
            {
                let app_handle = app.handle().clone();
                std::thread::spawn(move || {
                    if let Err(err) = app_handle.deep_link().register_all() {
                        logger::log_warn(&format!("[DeepLink] register_all 失败: {}", err));
                    } else {
                        logger::log_info("[DeepLink] register_all 已完成");
                    }
                });
            }

            {
                let app_handle = app.handle().clone();
                app.deep_link().on_open_url(move |event| {
                    let urls = event.urls();
                    let args: Vec<String> = urls.iter().map(|url| url.to_string()).collect();
                    logger::log_info(&format!(
                        "[DeepLink] 收到 on_open_url 事件: url_count={}",
                        args.len()
                    ));
                    let zcode_oauth_handled = handle_zcode_oauth_deep_links(&args);
                    let handled = zcode_oauth_handled
                        || modules::external_import::handle_external_import_args(
                            &app_handle,
                            &args,
                            "deep-link-open-url",
                        );
                    logger::log_info(&format!(
                        "[DeepLink] on_open_url 外部导入处理结果: handled={}",
                        handled
                    ));
                });
            }

            {
                let app_handle = app.handle().clone();
                std::thread::spawn(move || match app_handle.deep_link().get_current() {
                    Ok(Some(urls)) => {
                        let args: Vec<String> = urls.iter().map(|url| url.to_string()).collect();
                        logger::log_info(&format!(
                            "[DeepLink] 启动时 get_current 命中: url_count={}",
                            args.len()
                        ));
                        let zcode_oauth_handled = handle_zcode_oauth_deep_links(&args);
                        let handled = zcode_oauth_handled
                            || modules::external_import::handle_external_import_args(
                                &app_handle,
                                &args,
                                "deep-link-current",
                            );
                        logger::log_info(&format!(
                            "[DeepLink] get_current 外部导入处理结果: handled={}",
                            handled
                        ));
                    }
                    Ok(None) => {
                        logger::log_info("[DeepLink] 启动时 get_current: empty");
                    }
                    Err(err) => {
                        logger::log_warn(&format!("[DeepLink] get_current 失败: {}", err));
                    }
                });
            }

            if modules::config::get_user_config().show_tray_icon {
                // 创建骨架托盘（无账号文件 I/O，秒出）
                if let Err(err) = modules::tray::set_tray_visibility(app.handle(), true) {
                    logger::log_error(&format!("[Tray] 创建骨架托盘失败: {}", err));
                }

                #[cfg(target_os = "macos")]
                {
                    let tray_app_handle = app.handle().clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(800));
                        if let Err(err) = modules::tray::apply_tray_icon_style(&tray_app_handle) {
                            logger::log_warn(&format!(
                                "[Tray] macOS 启动后重应用菜单栏图标样式失败: {}",
                                err
                            ));
                        }
                    });
                }
            }

            if !defer_windows {
                show_startup_floating_card(app.handle());
            }

            let startup_args: Vec<String> = std::env::args().collect();
            logger::log_info(&format!("[Startup] 启动参数数量: {}", startup_args.len()));
            let startup_external_import_handled =
                modules::external_import::handle_external_import_args(
                    &app.handle(),
                    &startup_args,
                    "startup",
                );
            logger::log_info(&format!(
                "[Startup] 外部导入处理结果: handled={}",
                startup_external_import_handled
            ));

            #[cfg(windows)]
            if let Some(main) = app.get_webview_window("main") {
                modules::main_window_theme::apply_to_window(&main);
            }
            if defer_windows {
                #[cfg(target_os = "macos")]
                if let Some(probe) = window_probe {
                    macos_login_restore::schedule(app.handle(), startup_main_window_state, probe);
                }
            } else {
                finish_main_window_startup(app.handle(), startup_main_window_state);
            }
            drop(startup_creation);
            modules::workbuddy_auto_checkin::start_auto_checkin_scheduler(app.handle().clone());
            modules::workbuddy_ai_auto_checkin::start_auto_checkin_scheduler(app.handle().clone());
            modules::trae_auto_checkin::start_trae_auto_checkin_scheduler(app.handle().clone());
            modules::minimax_code_auto_checkin::start_auto_checkin_scheduler(app.handle().clone());

            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                if window.label() != "main" {
                    return;
                }
                // Always snapshot geometry before close / tray-destroy / quit.
                modules::main_window_state::capture_and_save_from_window_handle(window);
                let config = modules::config::get_user_config();

                match config.close_behavior {
                    CloseWindowBehavior::Minimize => {
                        api.prevent_close();
                        let _ = minimize_or_hide_main_window_on_close(window, &config);
                    }
                    CloseWindowBehavior::Quit => {
                        modules::floating_card_window::request_app_exit();
                        info!("[Window] 用户选择退出应用");
                        window.app_handle().exit(0);
                    }
                    CloseWindowBehavior::Ask => {
                        api.prevent_close();
                        let _ = window.emit("window:close_requested", config.show_tray_icon);
                        info!("[Window] 等待用户选择关闭行为");
                    }
                }
            }
            WindowEvent::Resized(_) | WindowEvent::Moved(_) => {
                if window.label() == "main" {
                    #[cfg(target_os = "windows")]
                    if matches!(event, WindowEvent::Resized(_)) {
                        modules::process_memory::sync_main_webview_memory_target(
                            window.app_handle(),
                        );
                    }
                    modules::main_window_state::capture_and_save_from_window_handle_debounced(
                        window,
                    );
                }
            }
            #[cfg(target_os = "windows")]
            WindowEvent::Focused(true) if window.label() == "main" => {
                modules::process_memory::sync_main_webview_memory_target(window.app_handle());
            }
            #[cfg(target_os = "macos")]
            WindowEvent::Focused(_) if window.label() == "main" => {
                modules::process_memory::sync_main_webview_memory_target(window.app_handle());
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::codex_pelican::codex_pelican_start,
            commands::codex_pelican::codex_pelican_monitor_list,
            commands::codex_pelican::codex_pelican_monitor_set,
            commands::codex_pelican::codex_pelican_monitor_set_many,
            commands::codex_pelican::codex_pelican_monitor_release,
            commands::codex_pelican::codex_pelican_monitor_history,
            commands::codex_pelican::codex_pelican_retry,
            commands::codex_pelican::codex_pelican_fingerprint_data_status,
            commands::codex_pelican::codex_pelican_fingerprint_data_refresh,
            commands::codex_pelican::codex_pelican_fingerprint_prepare_challenges,
            commands::codex_pelican::codex_pelican_fingerprint_stop_probe,
            commands::codex_pelican::codex_pelican_active,
            commands::codex_pelican::codex_pelican_get,
            commands::codex_pelican::codex_pelican_history,
            commands::codex_pelican::codex_pelican_retention_settings,
            commands::codex_pelican::codex_pelican_update_retention_days,
            commands::codex_pelican::codex_pelican_cleanup_expired,
            commands::codex_pelican::codex_pelican_clear_all,
            commands::codex_pelican::codex_pelican_cancel,
            commands::codex_pelican::codex_pelican_dismiss,
            commands::codex_pelican::codex_pelican_artifact,
            commands::codex_pelican::codex_pelican_delete,
            modules::codex_pelican_preview::codex_pelican_preview,
            modules::codex_pelican_preview::codex_pelican_browser,
            modules::codex_pelican_preview::codex_pelican_frame,
            // Account Commands
            commands::account::list_accounts,
            commands::account::add_account,
            commands::account::create_pending_oauth_account,
            commands::account::delete_account,
            commands::account::delete_accounts,
            commands::account::start_antigravity_batch_delete,
            commands::account::list_antigravity_recycled_accounts,
            commands::account::restore_antigravity_recycled_account,
            commands::account::export_antigravity_recycled_accounts,
            commands::account::delete_antigravity_recycled_accounts,
            commands::account::reorder_accounts,
            commands::account::get_current_account,
            commands::account::get_antigravity_quota_capsule_sync_status,
            commands::account::set_current_account,
            commands::account::fetch_account_quota,
            commands::account::set_antigravity_direct_quota,
            commands::account::refresh_all_quotas,
            commands::account::refresh_current_quota,
            commands::account::switch_account,
            commands::account::switch_antigravity_account_from_dialog,
            modules::antigravity_ssh::list_antigravity_ssh_targets,
            modules::antigravity_ssh::get_antigravity_ssh_sync_config,
            modules::antigravity_ssh::save_antigravity_ssh_sync_config,
            commands::account::antigravity_launch_current,
            commands::account::sync_antigravity_standalone_acp,
            commands::account::sync_agy_powertools_accounts,
            commands::account::sync_antigravity_t3code_account,
            commands::account::cli_launch::switch_antigravity_cli,
            commands::account::cli_launch::launch_antigravity_cli,
            commands::account::cli_launch::launch_isolated_antigravity_cli,
            commands::account::cli_launch::antigravity_cli_launch_command,
            commands::account::load_antigravity_switch_history,
            commands::account::clear_antigravity_switch_history,
            commands::account::update_account_tags,
            commands::account::update_account_notes,
            commands::account::update_account_note,
            commands::antigravity_cli_install::antigravity_cli_install_status,
            commands::antigravity_cli_install::antigravity_cli_install_start,
            commands::antigravity_cli_install::antigravity_cli_install_cancel,
            commands::antigravity_proxy::antigravity_proxy_list,
            commands::platform_account_proxy::platform_account_proxy_list,
            commands::platform_account_proxy::platform_account_proxy_get,
            commands::platform_account_proxy::platform_account_proxy_bind,
            commands::platform_account_proxy::platform_account_proxy_clear,
            commands::antigravity_proxy::antigravity_proxy_get,
            commands::antigravity_proxy::antigravity_proxy_bind,
            commands::antigravity_proxy::antigravity_proxy_bind_direct,
            commands::antigravity_proxy::antigravity_proxy_set_mode,
            commands::antigravity_proxy::antigravity_proxy_clear,
            commands::account::fetch_account_note_mail_url,
            commands::account::load_account_group_revision,
            commands::account::load_account_group_snapshot,
            commands::account::seed_account_groups,
            commands::account::load_account_groups,
            commands::account::save_account_groups,
            commands::account::load_platform_account_groups,
            commands::account::save_platform_account_groups,
            commands::account::sync_current_from_client,
            commands::account::reconcile_antigravity_active_account,
            commands::account::sync_from_extension,
            // Device Commands
            // OAuth Commands
            commands::oauth::start_oauth_login,
            commands::oauth::prepare_oauth_url,
            commands::oauth::complete_oauth_login,
            commands::oauth::submit_oauth_callback_url,
            commands::oauth::cancel_oauth_login,
            // Import/Export Commands
            commands::import::import_from_old_tools,
            commands::import::import_from_local,
            commands::import::import_from_json,
            commands::import::import_from_files,
            commands::import::export_accounts,
            commands::data_transfer::data_transfer_get_user_config,
            commands::data_transfer::data_transfer_apply_user_config,
            commands::data_transfer::data_transfer_get_instance_store,
            commands::data_transfer::data_transfer_replace_instance_store,
            commands::provider_current::get_provider_current_account_id,
            commands::provider_current::get_trae_current_accounts,
            // Claude Commands
            commands::claude::list_claude_accounts,
            commands::claude::delete_claude_account,
            commands::claude::delete_claude_accounts,
            commands::claude::claude_uninstall_desktop_login_component,
            commands::claude::claude_get_desktop_login_component_storage,
            commands::claude::import_claude_from_json,
            commands::claude::import_claude_api_key,
            commands::claude::import_claude_desktop_gateway,
            commands::claude::update_claude_desktop_gateway,
            commands::claude::claude_desktop_gateway_list_models,
            commands::claude::claude_cli_login_open,
            commands::claude::claude_cli_login_status,
            commands::claude::login_ip::claude_login_ip,
            commands::claude::import_claude_cli_from_local,
            commands::claude::claude_desktop_login_start,
            commands::claude::claude_desktop_login_complete,
            commands::claude::claude_desktop_login_cancel,
            commands::claude::claude_open_verification_window,
            commands::claude::export_claude_accounts,
            commands::claude::refresh_claude_quota,
            commands::claude::refresh_all_claude_quotas,
            commands::claude::update_claude_account_tags,
            commands::claude::update_claude_account_plan,
            commands::claude::update_claude_account_note,
            commands::claude::get_claude_accounts_index_path,
            commands::claude::claude_get_cli_launch_command,
            commands::claude::claude_execute_cli_launch_command,
            commands::claude::claude_launch_cli,
            commands::claude::switch_claude_account,
            commands::claude_instance::claude_apply_cli_account_to_user_config,
            // Claude Instance Commands
            commands::claude_instance::claude_get_instance_defaults,
            commands::claude_instance::claude_list_instances,
            commands::claude_instance::claude_create_instance,
            commands::claude_instance::claude_update_instance,
            commands::claude_instance::claude_delete_instance,
            commands::claude_instance::claude_start_instance,
            commands::claude_instance::claude_stop_instance,
            commands::claude_instance::claude_open_instance_window,
            commands::claude_instance::claude_close_all_instances,
            commands::claude_instance::claude_get_instance_launch_command,
            commands::claude_instance::claude_execute_instance_launch_command,
            // System Commands
            commands::system::open_data_folder,
            commands::system::get_data_directory_settings,
            commands::system::set_data_directory,
            commands::system::open_local_path,
            commands::system::windows_elevated_close_processes,
            commands::system::save_text_file,
            commands::system::get_downloads_dir,
            commands::system::get_auto_backup_settings,
            commands::system::save_auto_backup_settings,
            commands::system::update_auto_backup_last_run,
            commands::system::write_auto_backup_file,
            commands::system::read_auto_backup_file,
            commands::system::copy_auto_backup_file,
            commands::system::list_auto_backup_files,
            commands::system::find_mfa_recovery_records,
            commands::system::read_mfa_vault,
            commands::system::create_mfa_recovery_checkpoint,
            commands::system::verify_mfa_recovery_checkpoint,
            commands::system::restore_mfa_recovery_checkpoint,
            commands::system::read_legacy_webkit_vault,
            commands::system::import_mfa_vault_batch,
            commands::system::change_mfa_vault,
            commands::system::load_apikey_fun_vault,
            commands::system::write_apikey_fun_vault,
            commands::system::schedule_apikey_fun_recovery_checkpoint,
            commands::system::restore_apikey_fun_vault,
            commands::system::export_legacy_apikey_fun_vault,
            commands::system::apply_apikey_fun_gemini_cli_env,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop::gemini_desktop_status,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop::gemini_desktop_launch,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop::gemini_desktop_client_info,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop::switch_gemini_desktop_account,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop_accounts::list_gemini_desktop_accounts,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop_accounts::get_current_gemini_desktop_account_id,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop_accounts::delete_gemini_desktop_account,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop_accounts::delete_gemini_desktop_accounts,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop_accounts::update_gemini_desktop_account_tags,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop_accounts::get_gemini_desktop_account_note,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop_accounts::update_gemini_desktop_account_note,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop_accounts::gemini_desktop_oauth_start,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop_accounts::gemini_desktop_oauth_peek,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop_accounts::gemini_desktop_oauth_complete,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop_accounts::gemini_desktop_oauth_submit_callback,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop_accounts::gemini_desktop_oauth_cancel,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop_accounts::refresh_gemini_desktop_account,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop_accounts::refresh_all_gemini_desktop_accounts,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop_accounts::list_gemini_desktop_recycled_accounts,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop_accounts::restore_gemini_desktop_recycled_account,
            #[cfg(target_os = "macos")]
            commands::gemini_desktop_accounts::delete_gemini_desktop_recycled_accounts,
            commands::system::delete_auto_backup_file,
            commands::system::cleanup_auto_backup_files,
            commands::system::open_auto_backup_dir,
            commands::system::get_backup_usage,
            commands::system::preview_backup_directory_change,
            commands::system::change_backup_directory,
            commands::system::cancel_backup_directory_change,
            commands::system::cleanup_behavior_backups,
            commands::system::get_webdav_sync_settings,
            commands::system::save_webdav_sync_settings,
            commands::system::test_webdav_sync_connection,
            commands::system::upload_auto_backup_to_webdav,
            commands::system::list_webdav_backup_files,
            commands::system::read_webdav_backup_file,
            commands::system::delete_webdav_backup_file,
            commands::system::get_network_config,
            commands::system::get_global_proxy_config,
            commands::system::save_global_proxy_config,
            commands::system::get_platform_proxy_config,
            commands::system::get_platform_proxy_overrides,
            commands::system::save_platform_proxy_config,
            commands::system::save_network_config,
            commands::system::get_diagnostics_config,
            commands::system::save_diagnostics_config,
            commands::system::diagnostics_frontend_stage,
            commands::system::diagnostics_frontend_ready,
            commands::system::diagnostics_capture_event,

            commands::system::get_general_config,
            commands::system::get_available_terminals,
            commands::system::patch_general_config,
            commands::system::scan_auto_local_import,
            commands::system::codex_ssh_list_servers,
            commands::system::codex_ssh_upsert_server,
            commands::system::codex_ssh_delete_server,
            commands::system::codex_ssh_select_server,
            commands::system::codex_ssh_test_connection,
            commands::system::codex_ssh_sync_current,
            commands::system::codex_managed_lb_provider_id,
            commands::system::save_refresh_interval_config,
            commands::system::save_tray_platform_layout,
            commands::system::set_app_path,
            commands::cli_launch_path::inspect_cli_launch_path,
            commands::cli_launch_path::get_platform_launch_path,
            commands::cli_launch_path::scan_platform_launch_paths,
            commands::cli_launch_path::save_cli_launch_path,
            commands::desktop_cli::desktop_cli_status,
            commands::desktop_cli::desktop_cli_install,
            commands::desktop_cli::desktop_cli_add_to_path,
            commands::desktop_cli::desktop_cli_mcp_config,
            commands::desktop_cli::desktop_cli_export_skill,
            commands::client_extensions::client_extensions_reload,
            commands::client_extensions::client_extensions_get_mcp_snapshot,
            commands::client_extensions::client_extensions_sync_mcp,
            commands::client_extensions::client_extensions_toggle_mcp,
            commands::client_extensions::client_extensions_remove_mcp,
            commands::client_extensions::client_extensions_get_skills_snapshot,
            commands::client_extensions::client_extensions_get_skill_detail,
            commands::client_extensions::client_extensions_sync_skill,
            commands::client_extensions::client_extensions_remove_skill,
            commands::client_extensions::client_extensions_save_mcp_library,
            commands::client_extensions::client_extensions_remove_mcp_library,
            commands::client_extensions::client_extensions_import_skill,
            commands::client_extensions::client_extensions_import_skill_path,
            commands::client_extensions::client_extensions_search_skills,
            commands::client_extensions::client_extensions_install_remote_skill,
            commands::client_extensions::client_extensions_remove_skill_library,
            commands::system::launch_opencode_current,
            commands::system::validate_codex_app_path,
            commands::system::set_claude_app_scan_roots,
            commands::system::set_trae_app_scan_roots,
            commands::system::set_codex_launch_on_switch,
            commands::system::set_codex_local_access_entry_visible,
            commands::system::detect_app_path,
            commands::system::scan_claude_desktop_launch_targets,
            commands::system::scan_app_launch_targets,
            commands::system::get_antigravity_installed_version_info,
            commands::system::set_wakeup_override,
            commands::system::handle_window_close,
            commands::system::main_window_take_pending_navigation,
            commands::system::show_floating_card_window,
            commands::system::show_instance_floating_card_window,
            commands::system::get_floating_card_context,
            commands::system::get_local_timezone,
            commands::system::sync_main_window_theme,
            commands::system::hide_floating_card_window,
            commands::system::hide_current_floating_card_window,
            commands::system::set_floating_card_always_on_top,
            commands::system::update_floating_card_appearance,
            commands::system::resize_current_floating_card_window,
            commands::system::set_current_floating_card_window_always_on_top,
            commands::system::set_floating_card_confirm_on_close,
            commands::system::save_floating_card_position,
            commands::system::show_main_window_and_navigate,
            commands::system::external_import_take_pending,
            commands::system::external_import_fetch_import_url,
            commands::system::load_user_memory,
            commands::system::mark_user_memory_dismissed,
            commands::system::save_user_memory_list,
            commands::system::load_ui_preferences,
            commands::system::migrate_ui_preference_values,
            commands::system::update_ui_preference,
            commands::system::save_ui_preferences,
            // Logs Commands
            commands::logs::logs_get_snapshot,
            commands::logs::logs_open_log_directory,
            // Wakeup Commands
            commands::wakeup::wakeup_get_default_transport_mode,
            commands::wakeup::wakeup_ensure_runtime_ready,
            commands::wakeup::trigger_wakeup,
            commands::wakeup::fetch_available_models,
            commands::wakeup::wakeup_validate_crontab,
            commands::wakeup::wakeup_sync_state,
            commands::wakeup::wakeup_load_state,
            commands::wakeup::wakeup_initialize_state,
            commands::wakeup::wakeup_run_enabled_tasks,
            commands::wakeup::wakeup_take_failure_alerts,
            commands::wakeup::wakeup_load_history,
            commands::wakeup::wakeup_add_history,
            commands::wakeup::wakeup_clear_history,
            commands::wakeup::wakeup_verification_load_state,
            commands::wakeup::wakeup_verification_load_history,
            commands::wakeup::wakeup_verification_delete_history,
            commands::wakeup::wakeup_verification_run_batch,
            commands::wakeup::confirm_wakeup_task,
            commands::wakeup::cancel_wakeup_task,
            commands::wakeup::check_wakeup_timeouts,
            commands::wakeup::wakeup_cancel_scope,
            commands::wakeup::wakeup_release_scope,
            // Update Commands
            commands::update::should_check_updates,
            commands::update::update_last_check_time,
            commands::update::get_update_settings,
            commands::update::patch_update_settings,
            commands::update::check_version_jump,
            commands::update::get_release_history,
            commands::update::get_bundled_release_notes,
            commands::update::get_pending_release_notes,
            commands::update::save_pending_update_notes,
            commands::update::update_log,
            commands::update::get_update_runtime_info,
            commands::update::install_linux_update,
            commands::update::relaunch_after_update,
            // Announcement Commands
            commands::announcement::announcement_get_state,
            commands::announcement::announcement_mark_as_read,
            commands::announcement::announcement_mark_all_as_read,
            commands::announcement::announcement_force_refresh,
            commands::announcement::announcement_get_top_right_ad,
            commands::announcement::announcement_force_refresh_top_right_ad,
            commands::announcement::announcement_get_sponsor_module,
            commands::announcement::announcement_force_refresh_sponsor_module,
            commands::announcement::announcement_sync_sponsor_routes,
            commands::remote_config::remote_config_cached_routes,
            commands::remote_config::remote_config_get_state,
            commands::remote_config::remote_config_force_refresh,
            // Group Commands
            commands::group::get_group_settings,
            commands::group::save_group_settings,
            commands::group::set_model_group,
            commands::group::remove_model_group,
            commands::group::set_group_name,
            commands::group::delete_group,
            commands::group::update_group_order,
            commands::group::get_display_groups,
            // Codex Commands
            commands::codex::list_codex_accounts,
            commands::codex::get_codex_account,
            commands::codex::get_current_codex_account,
            commands::codex::get_local_codex_display_account_id,
            commands::codex::get_codex_profile_lifetime_tokens,
            commands::codex::get_codex_config_toml_path,
            commands::codex::get_codex_storage_paths,
            commands::codex::open_codex_config_toml,
            commands::codex::get_codex_quick_config,
            commands::codex::get_codex_model_instructions,
            commands::codex::set_codex_model_instructions,
            commands::codex::get_codex_subagent_defaults,
            commands::codex::set_codex_subagent_defaults,
            commands::codex::save_codex_context_management,
            commands::codex::save_codex_quick_config,
            commands::codex::save_codex_model_catalog,
            commands::codex::restore_codex_active_takeover_if_enabled,
            commands::codex::get_codex_app_speed_config,
            commands::codex::save_codex_app_speed,
            commands::codex::get_codex_api_service_app_speed_config,
            commands::codex::save_codex_api_service_app_speed,
            commands::codex::update_codex_account_app_speed,
            commands::codex::refresh_codex_account_profile,
            commands::codex::force_refresh_codex_tokens,
            commands::codex::switch_codex_account,
            commands::codex::codex_cancel_account_switch,
            commands::codex::active_switch::codex_defer_active_switch,
            commands::codex::list_codex_recycled_accounts,
            commands::codex::export_codex_recycled_accounts,
            commands::codex::restore_codex_recycled_account,
            commands::codex::delete_codex_recycled_account,
            commands::codex::empty_codex_recycle_bin,
            commands::codex::delete_codex_account,
            commands::codex::delete_codex_accounts,
            commands::codex::start_codex_batch_delete,
            commands::codex::get_codex_batch_delete,
            commands::codex::resume_codex_batch_delete,
            commands::codex::pause_codex_batch_delete,
            commands::codex::retry_failed_codex_batch_delete,
            commands::codex::clear_codex_batch_delete,
            commands::codex::import_codex_access_token_account,
            commands::codex::import_codex_from_local,
            commands::codex::start_codex_temp_login,
            commands::codex::cancel_codex_temp_login,
            commands::codex::retry_codex_temp_login_import,
            commands::codex::cleanup_codex_temp_login_artifacts,
            commands::codex::import_codex_from_json,
            commands::codex::export_codex_accounts,
            commands::codex::import_codex_from_files,
            commands::codex::start_codex_batch_import_from_files,
            commands::codex::cancel_codex_batch_import,
            commands::codex::resume_codex_batch_import,
            commands::codex::get_codex_batch_import_preview,
            commands::codex::confirm_codex_batch_import,
            commands::codex::refresh_codex_quota,
            modules::codex_quota_sync::set_codex_quota_sync_disabled_emails,
            modules::codex_quota_history::get_codex_quota_history,
            modules::codex_quota_history::get_codex_pool_quota_history,
            modules::codex_session_visibility::pin_restore::codex_restore_backup_pins,
            modules::codex_app_injection::quota_resume::codex_quota_resume_queue,
            modules::platform_quota_history::get_platform_quota_history,
            modules::codex_quota_history::management::codex_quota_history_settings,
            modules::codex_quota_history::management::set_codex_quota_history_settings,
            modules::codex_quota_history::management::codex_quota_history_stats,
            modules::codex_quota_history::management::codex_quota_history_cleanup_preview,
            modules::codex_quota_history::management::codex_quota_history_cleanup,
            modules::codex_quota_recovery::codex_quota_recovery_enabled,
            modules::codex_quota_recovery::codex_quota_recovery_set_token,
            modules::codex_device_restrictions::codex_list_device_restrictions,
            modules::codex_device_restrictions::codex_allow_device_restriction_retry,
            commands::codex::refresh_codex_quotas_batch,
            commands::codex::get_codex_reset_credits,
            commands::codex::get_codex_reset_credit_confirmation,
            commands::codex::get_codex_reset_credit_history,
            commands::codex::get_codex_reset_usage_history,
            commands::codex::consume_codex_reset_credit,
            commands::codex::refresh_codex_subscription_info,
            commands::codex::refresh_all_codex_quotas,
            commands::codex::refresh_current_codex_quota,
            commands::codex::codex_oauth_login_start,
            commands::chatgpt_plan::chatgpt_plan_list_accounts,
            commands::codex::codex_oauth_device_auth_start,
            modules::authorization_browser::authorization_list_browsers,
            modules::authorization_browser::authorization_validate_browser,
            commands::codex::codex_oauth_open_browser,
            modules::authorization_browser::authorization_open_link,
            commands::codex::codex_oauth_open_incognito_window,
            commands::codex::codex_oauth_browser_proxy_supported,
            commands::codex::codex_oauth_open_incognito_browser,
            commands::codex::codex_oauth_login_completed,
            commands::codex::codex_oauth_submit_callback_url,
            commands::codex::codex_oauth_login_cancel,
            commands::codex::add_codex_account_with_token,
            commands::codex::add_codex_account_with_api_key,
            commands::codex::add_codex_account_from_grok,
            commands::codex::codex_acp_preview,
            modules::codex_native_api::acp_runtime::codex_acp_runtime_ready,
            commands::codex::codex_save_acp_launch,
            commands::codex::codex_refresh_acp_models,
            commands::codex::add_codex_account_from_zcode,
            commands::codex::update_codex_account_name,
            commands::codex::update_codex_account_egress_proxy,
            commands::codex::use_codex_client_proxy_defaults,
            commands::codex_proxy_country::get_codex_proxy_country_policy,
            commands::codex_proxy_country::set_codex_proxy_country_policy,
            commands::codex_proxy_country::reset_damaged_codex_proxy_country_policies,
            commands::codex_proxy_country::get_codex_proxy_env,
            commands::codex_proxy_country::set_codex_proxy_env,
            commands::codex_proxy_country::get_codex_proxy_country_checks,
            commands::codex_proxy_country::check_codex_proxy_country,
            commands::codex::test_codex_account_egress_proxy,
            commands::codex::cancel_codex_account_egress_proxy,
            commands::codex::get_codex_account_proxy_status,
            commands::codex::measure_codex_account_proxy_latency,
            commands::codex::restore_codex_account_proxy_entry,
            commands::codex_proxy_catalog::codex_proxy_catalog_list,
            commands::codex_proxy_catalog::codex_proxy_catalog_reorder,
            commands::codex_proxy_catalog::codex_proxy_catalog_import,
            commands::codex_proxy_catalog::codex_proxy_catalog_preview,
            commands::codex_proxy_catalog::codex_proxy_catalog_network,
            commands::codex_proxy_catalog::codex_proxy_catalog_insecure,
            commands::codex_proxy_catalog::codex_proxy_catalog_group_insecure,
            commands::codex_proxy_catalog::codex_proxy_catalog_rename,
            commands::codex_proxy_catalog::codex_proxy_catalog_latency,
            commands::codex_proxy_catalog::codex_proxy_catalog_refresh,
            commands::codex_proxy_catalog::codex_proxy_catalog_cancel,
            commands::codex_proxy_catalog::codex_proxy_catalog_dependencies,
            commands::codex_proxy_catalog::codex_proxy_catalog_remove,
            commands::codex_proxy_catalog::codex_proxy_catalog_set_auto_update,
            commands::codex_proxy_catalog::codex_proxy_catalog_set_default,
            commands::codex_proxy_catalog::codex_proxy_catalog_clear_default,
            commands::codex_proxy_catalog::codex_proxy_catalog_bind,
            commands::codex_proxy_catalog::codex_proxy_catalog_probe,
            commands::codex_proxy_catalog::codex_proxy_strategy_save,
            commands::codex_proxy_catalog::codex_proxy_strategy_remove,
            commands::codex_proxy_engine::codex_proxy_engine_status,
            commands::codex_proxy_engine::codex_proxy_engine_preflight,
            commands::codex_proxy_engine::codex_proxy_instance_preflight,
            commands::codex_proxy_engine::codex_proxy_activity_snapshot,
            commands::codex_proxy_engine::codex_proxy_activity_summary,
            commands::codex_proxy_engine::codex_proxy_activity_set_enabled,
            commands::codex_proxy_engine::codex_proxy_activity_clear,
            commands::codex_client_proxy::codex_proxy_target_get,
            commands::codex_client_proxy::codex_proxy_direct_hosts_get,
            commands::codex_client_proxy::codex_proxy_direct_hosts_save,
            commands::codex_unified_proxy::codex_unified_proxy_get,
            commands::codex_unified_proxy::codex_unified_proxy_preview,
            commands::codex_unified_proxy::codex_unified_proxy_apply,
            commands::codex_unified_proxy::codex_unified_proxy_disable,
            commands::codex_proxy_engine::codex_proxy_engine_install,
            commands::codex_proxy_engine::codex_proxy_engine_cancel,
            commands::codex::update_codex_api_key_credentials,
            commands::codex::sync_codex_api_key_provider_accounts,
            commands::codex::update_codex_api_key_bound_oauth_account,
            commands::codex::is_codex_oauth_port_in_use,
            commands::codex::close_codex_oauth_port,
            commands::codex::update_codex_account_tags,
            commands::codex::update_codex_account_pinned,
            commands::codex::update_codex_account_alias,
            commands::codex::update_codex_account_note,
            commands::codex::update_codex_account_api_model_mappings,
            commands::codex::update_codex_account_instance_access,
            commands::codex::create_pending_codex_oauth_account,
            commands::codex::fetch_codex_account_note_mail_url,
            commands::codex::codex_wakeup_get_cli_status,
            #[cfg(any(unix, windows))]
            modules::codex_cli_daemon::codex_restart_cli_daemon,
            commands::codex::codex_wakeup_update_runtime_config,
            commands::codex::codex_wakeup_get_overview,
            commands::codex::codex_wakeup_get_state,
            commands::codex::codex_wakeup_get_pool_accounts,
            modules::codex_app_injection::wakeup::codex_wakeup_sessions,
            commands::codex::codex_wakeup_save_state,
            commands::codex::codex_wakeup_load_history,
            commands::codex::codex_wakeup_clear_history,
            commands::codex::codex_wakeup_cancel_scope,
            commands::codex::codex_wakeup_release_scope,
            commands::codex::codex_wakeup_test,
            commands::codex::codex_wakeup_pending_confirmations,
            commands::codex::codex_wakeup_respond_confirmation,
            commands::codex::codex_wakeup_run_task,
            commands::codex::codex_wakeup_cancel_stagger_round,
            commands::codex::codex_wakeup_run_enabled_tasks,
            commands::codex::load_codex_account_groups,
            commands::codex::save_codex_account_groups,
            commands::codex::load_codex_model_providers,
            commands::codex::save_codex_model_providers,
            commands::codex::codex_test_model_provider_connection,
            commands::codex::codex_model_provider_chat_test_batch,
            commands::codex::codex_cancel_model_provider_chat_test,
            commands::codex::codex_list_model_provider_models,
            commands::codex::get_codex_model_reasoning_efforts,
            commands::codex::get_codex_base_catalog_source,
            commands::codex::preview_codex_model_config_import,
            commands::codex::import_codex_model_config,
            commands::codex::export_codex_model_config,
            commands::codex::codex_query_model_provider_usage,
            commands::codex::codex_discover_remote_service,
            commands::codex::codex_query_remote_key_data,
            commands::codex::codex_local_access_get_overview,
            commands::codex::codex_local_access_is_current,
            commands::codex::codex_local_access_get_state,
            commands::codex::codex_local_access_refresh_model_data,
            commands::codex::codex_local_access_preview_claude_code_settings,
            commands::codex::codex_local_access_apply_claude_code_settings,
            commands::codex::codex_local_access_restore_claude_code_settings,
            commands::codex::codex_local_access_query_overload_counts,
            commands::codex::codex_local_access_query_overload_attempts,
            commands::codex::codex_local_access_get_request_detail,
            commands::codex::codex_local_access_clear_request_affinity,
            commands::codex::codex_local_access_get_request_payload_logging,
            modules::codex_native_api::large_upload::codex_large_upload_status,
            modules::codex_native_api::large_upload::codex_large_upload_update,
            commands::codex::codex_local_access_get_request_payload_logging_status,
            commands::codex::codex_local_access_update_request_payload_logging,
            commands::codex::codex_local_access_clear_request_payloads,
            commands::codex::codex_list_instance_gateways,
            commands::codex::codex_stop_instance_gateway,
            commands::codex::codex_restart_instance_gateway,
            commands::codex::codex_local_access_save_accounts,
            commands::codex::codex_local_access_append_accounts,
            commands::codex::codex_local_access_remove_account,
            commands::codex::codex_local_access_recover_accounts,
            commands::codex::codex_local_access_clear_pool_failure,
            commands::codex::codex_local_access_rotate_api_key,
            commands::codex::codex_local_access_update_bound_oauth_account,
            commands::codex::codex_local_access_clear_stats,
            commands::codex::codex_local_access_query_stats,
            commands::codex::codex_local_access_monthly_token_alert,
            commands::codex::codex_local_access_query_account_window_stats,

            commands::codex::codex_local_access_query_request_logs,
            commands::codex::codex_account_proxy_recent_requests,
            commands::codex::codex_local_access_prepare_restart,
            commands::codex::codex_local_access_resume_after_failed_update,
            commands::codex::codex_local_access_restart_sidecar,
            commands::codex::codex_local_access_kill_port,
            commands::codex::codex_local_access_change_random_port,
            commands::codex::codex_local_access_update_port,
            commands::codex::codex_local_access_update_routing_strategy,
            commands::codex::codex_local_access_update_custom_routing,
            commands::codex::codex_local_access_update_account_model_rules,
            commands::codex::codex_local_access_update_account_quota_floor,
            commands::codex::codex_local_access_update_account_speed,
            commands::codex::get_codex_prediction_settings,
            commands::codex::set_codex_prediction_policy,
            commands::codex::codex_local_access_update_account_concurrency_limit,
            commands::codex::get_codex_local_access_acp_status,
            commands::codex::update_codex_local_access_acp_limits,
            commands::codex::release_codex_local_access_acp_idle,
            commands::codex::codex_local_access_update_model_rules,
            commands::codex::codex_local_access_update_model_pricings,
            commands::codex::codex_local_access_reprice_request_logs,
            commands::codex::codex_local_access_update_routing_options,
            commands::codex::codex_local_access_update_timeouts,
            commands::codex::codex_local_access_update_timeout_presets,
            commands::codex::codex_local_access_update_upstream_proxy_config,
            commands::codex::codex_local_access_update_debug_logs,
            commands::codex::codex_local_access_update_image_generation_model,
            commands::codex::codex_local_access_update_image_generation_model_catalog,
            commands::codex::codex_local_access_update_image_generation_main_model,
            commands::codex::codex_local_access_update_image_generation_accounts,
            commands::codex::codex_local_access_update_access_scope,
            commands::codex::codex_local_access_update_client_base_url_host,
            commands::codex::antigravity_api_service,
            commands::codex::codex_local_access_create_api_key,
            commands::codex::codex_local_access_save_account_pool,
            commands::codex::codex_local_access_delete_account_pool,
            commands::codex::codex_local_access_detach_api_key_from_pool,
            commands::codex::codex_local_access_update_api_key,
            commands::codex::codex_local_access_set_api_key_account_priority,
            commands::codex::codex_local_access_rotate_named_api_key,
            commands::codex::codex_local_access_delete_api_key,
            commands::codex::codex_local_access_set_enabled,
            commands::codex::codex_local_access_activate,
            commands::codex::codex_local_access_test_models,
            commands::codex::codex_local_access_test,
            commands::codex::codex_local_access_chat_test,
            commands::codex::codex_local_access_chat_test_stream,
            // GitHub Copilot Commands
            commands::github_copilot::list_github_copilot_accounts,
            commands::github_copilot::delete_github_copilot_account,
            commands::github_copilot::delete_github_copilot_accounts,
            commands::github_copilot::import_github_copilot_from_json,
            commands::github_copilot::import_github_copilot_from_local,
            commands::github_copilot::export_github_copilot_accounts,
            commands::github_copilot::refresh_github_copilot_token,
            commands::github_copilot::refresh_all_github_copilot_tokens,
            commands::github_copilot::github_copilot_oauth_login_start,
            commands::github_copilot::github_copilot_oauth_login_complete,
            commands::github_copilot::github_copilot_oauth_login_cancel,
            commands::github_copilot::add_github_copilot_account_with_token,
            commands::github_copilot::update_github_copilot_account_tags,
            commands::github_copilot::get_github_copilot_accounts_index_path,
            commands::github_copilot::inject_github_copilot_to_vscode,
            // GitHub Copilot Instance Commands
            commands::github_copilot_instance::github_copilot_get_instance_defaults,
            commands::github_copilot_instance::github_copilot_list_instances,
            commands::github_copilot_instance::github_copilot_create_instance,
            commands::github_copilot_instance::github_copilot_update_instance,
            commands::github_copilot_instance::github_copilot_delete_instance,
            commands::github_copilot_instance::github_copilot_start_instance,
            commands::github_copilot_instance::github_copilot_stop_instance,
            commands::github_copilot_instance::github_copilot_open_instance_window,
            commands::github_copilot_instance::github_copilot_close_all_instances,
            // Windsurf Commands
            commands::windsurf::list_windsurf_accounts,
            commands::windsurf::delete_windsurf_account,
            commands::windsurf::delete_windsurf_accounts,
            commands::windsurf::import_windsurf_from_json,
            commands::windsurf::import_windsurf_from_local,
            commands::windsurf::export_windsurf_accounts,
            commands::windsurf::refresh_windsurf_token,
            commands::windsurf::refresh_all_windsurf_tokens,
            commands::windsurf::add_windsurf_account_with_devin_code,
            commands::windsurf::add_windsurf_account_with_token,
            commands::windsurf::add_windsurf_account_with_password,
            commands::windsurf::add_windsurf_accounts_with_password,
            commands::windsurf::update_windsurf_account_tags,
            commands::windsurf::get_windsurf_accounts_index_path,
            commands::windsurf::inject_windsurf_to_vscode,
            // Kiro Commands
            commands::kiro::list_kiro_accounts,
            commands::kiro::delete_kiro_account,
            commands::kiro::delete_kiro_accounts,
            commands::kiro::import_kiro_from_json,
            commands::kiro::import_kiro_from_local,
            commands::kiro::export_kiro_accounts,
            commands::kiro::refresh_kiro_token,
            commands::kiro::refresh_all_kiro_tokens,
            commands::kiro::refresh_all_kiro_quotas,
            commands::kiro::kiro_open_official_login,
            commands::kiro::kiro_oauth_login_start,
            commands::kiro::kiro_oauth_login_complete,
            commands::kiro::kiro_oauth_submit_callback_url,
            commands::kiro::kiro_oauth_login_cancel,
            commands::kiro::add_kiro_account_with_token,
            commands::kiro::update_kiro_account_tags,
            commands::kiro::get_kiro_accounts_index_path,
            commands::kiro::inject_kiro_to_vscode,
            // CodeBuddy Commands
            commands::codebuddy::list_codebuddy_accounts,
            commands::codebuddy::delete_codebuddy_account,
            commands::codebuddy::delete_codebuddy_accounts,
            commands::codebuddy::import_codebuddy_from_json,
            commands::codebuddy::import_codebuddy_from_local,
            commands::codebuddy::export_codebuddy_accounts,
            commands::codebuddy::refresh_codebuddy_token,
            commands::codebuddy::refresh_all_codebuddy_tokens,
            commands::codebuddy::codebuddy_oauth_login_start,
            commands::codebuddy::codebuddy_oauth_login_complete,
            commands::codebuddy::codebuddy_oauth_login_cancel,
            commands::codebuddy::add_codebuddy_account_with_token,
            commands::codebuddy::update_codebuddy_account_tags,
            commands::codebuddy::get_codebuddy_accounts_index_path,
            commands::codebuddy::inject_codebuddy_to_vscode,
            commands::codebuddy_cli::codebuddy_cli_available,
            commands::codebuddy_cli::codebuddy_cli_working_dir,
            commands::codebuddy_cli::list_codebuddy_cli_sessions,
            commands::codebuddy_cli::sync_codebuddy_cli_sessions,
            commands::codebuddy_cli::codebuddy_cli_list_instances,
            commands::codebuddy_cli::codebuddy_cli_save_instance,
            commands::codebuddy_cli::codebuddy_cli_remove_instance,
            commands::codebuddy_cli::codebuddy_cli_launch,
            commands::codebuddy_cli::codebuddy_cli_launch_command,
            commands::codebuddy_cli::codebuddy_cli_terminal_follow_status,
            commands::codebuddy_cli::codebuddy_cli_terminal_follow_install,
            commands::codebuddy_cli::codebuddy_cli_terminal_follow_uninstall,
            commands::codebuddy_session::codebuddy_list_sessions,
            commands::codebuddy_session::codebuddy_list_session_overview,
            commands::codebuddy_session::workbuddy_rebind_workspace,
            commands::ssh_server::list_ssh_servers,
            commands::ssh_server::upsert_ssh_server,
            commands::ssh_server::delete_ssh_server,
            commands::ssh_server::select_ssh_servers,
            commands::ssh_server::set_ssh_server_selected,
            commands::ssh_server::test_ssh_server_connection,
            commands::ssh_server::sync_current_codex_account_to_ssh_server,
            // Remote Environments (SSH) Commands
            commands::remote_environment::list_remote_environments,
            commands::remote_environment::upsert_remote_environment,
            commands::remote_environment::delete_remote_environment,
            commands::remote_environment::list_remote_ssh_config_hosts,
            commands::remote_environment::test_remote_environment_connection,
            commands::remote_environment::probe_remote_agent,
            commands::remote_environment::switch_remote_agent_account,
            commands::remote_environment::import_remote_agent_account,
            commands::remote_environment::set_remote_account_binding,
            // CodeBuddy CN Commands
            commands::codebuddy_cn::list_codebuddy_cn_accounts,
            commands::codebuddy_cn::delete_codebuddy_cn_account,
            commands::codebuddy_cn::delete_codebuddy_cn_accounts,
            commands::codebuddy_cn::import_codebuddy_cn_from_json,
            commands::codebuddy_cn::import_codebuddy_cn_from_local,
            commands::codebuddy_cn::export_codebuddy_cn_accounts,
            commands::codebuddy_cn::refresh_codebuddy_cn_token,
            commands::codebuddy_cn::refresh_all_codebuddy_cn_tokens,
            commands::codebuddy_cn::codebuddy_cn_oauth_login_start,
            commands::codebuddy_cn::codebuddy_cn_oauth_login_complete,
            commands::codebuddy_cn::codebuddy_cn_oauth_login_cancel,
            commands::codebuddy_cn::codebuddy_cn_wxide_login_start,
            commands::codebuddy_cn::codebuddy_cn_wxide_login_complete,
            commands::codebuddy_cn::codebuddy_cn_wxide_login_cancel,
            commands::codebuddy_cn::add_codebuddy_cn_account_with_token,
            commands::codebuddy_cn::update_codebuddy_cn_account_tags,
            commands::codebuddy_cn::get_codebuddy_cn_accounts_index_path,
            commands::codebuddy_cn::inject_codebuddy_cn_to_vscode,
            commands::codebuddy_cn::issue_inject_confirm_token,
            commands::codebuddy_cn::inject_codebuddy_cn_to_vscode_ext,
            commands::codebuddy_cn::inject_codebuddy_cn_to_cli,
            commands::codebuddy_cn::sync_codebuddy_cn_to_workbuddy,
            commands::jetbrains::jetbrains_list_targets,
            commands::jetbrains::inject_codebuddy_cn_to_jetbrains,
            // WorkBuddy Commands
            commands::workbuddy_ai::list_workbuddy_ai_accounts,
            commands::workbuddy_ai::delete_workbuddy_ai_accounts,
            commands::workbuddy_ai::import_workbuddy_ai_from_json,
            commands::workbuddy_ai::import_workbuddy_ai_from_local,
            commands::workbuddy_ai::export_workbuddy_ai_accounts,
            commands::workbuddy_ai::workbuddy_ai_oauth_login_start,
            commands::workbuddy_ai::workbuddy_ai_oauth_login_complete,
            commands::workbuddy_ai::workbuddy_ai_oauth_login_cancel,
            commands::workbuddy_ai::add_workbuddy_ai_account_with_token,
            commands::workbuddy_ai::refresh_workbuddy_ai_token,
            commands::workbuddy_ai::refresh_all_workbuddy_ai_tokens,
            commands::workbuddy_ai::update_workbuddy_ai_account_tags,
            commands::workbuddy_ai::switch_workbuddy_ai_account,
            commands::workbuddy_ai::workbuddy_ai_launch_current,
            commands::workbuddy_ai::get_checkin_status_workbuddy_ai,
            commands::workbuddy_ai::checkin_workbuddy_ai,
            commands::workbuddy_ai::get_workbuddy_ai_auto_checkin_config,
            commands::workbuddy_ai::migrate_workbuddy_ai_auto_checkin_config,
            commands::workbuddy_ai::save_workbuddy_ai_auto_checkin_config,
            commands::workbuddy_ai::get_workbuddy_ai_auto_checkin_logs,
            commands::workbuddy_ai::clear_workbuddy_ai_auto_checkin_logs,
            commands::workbuddy_ai::run_workbuddy_ai_auto_checkin_now,
            commands::workbuddy::list_workbuddy_accounts,
            commands::codebuddy_cn::list_codebuddy_cli_logins,
            commands::codebuddy_cn::schedule_codebuddy_cli_refresh,
            commands::codebuddy_cn::codebuddy_cli_recent_usage,
            commands::codebuddy_cn::update_codebuddy_cli_labels,
            commands::codebuddy_cn::recycle_codebuddy_cli_accounts,
            commands::codebuddy_cn::list_codebuddy_cli_recycled_accounts,
            commands::codebuddy_cn::restore_codebuddy_cli_recycled_account,
            commands::codebuddy_cn::start_codebuddy_cli_login,
            commands::codebuddy_cn::cancel_codebuddy_cli_login,
            commands::workbuddy::get_workbuddy_cli_credit_status,
            commands::workbuddy::refresh_workbuddy_cli_credits,
            commands::workbuddy::get_workbuddy_credit_packages,
            commands::workbuddy::get_workbuddy_recent_credit_usage,
            commands::workbuddy::delete_workbuddy_account,
            commands::workbuddy::delete_workbuddy_accounts,
            commands::workbuddy::import_workbuddy_from_json,
            commands::workbuddy::import_workbuddy_from_local,
            commands::workbuddy::export_workbuddy_accounts,
            commands::workbuddy::refresh_workbuddy_token,
            commands::workbuddy::refresh_all_workbuddy_tokens,
            commands::workbuddy::workbuddy_oauth_login_start,
            commands::workbuddy::workbuddy_oauth_login_complete,
            commands::workbuddy::workbuddy_oauth_login_cancel,
            commands::workbuddy::add_workbuddy_account_with_token,
            commands::workbuddy::update_workbuddy_account_tags,
            commands::workbuddy::get_workbuddy_accounts_index_path,
            commands::workbuddy::inject_workbuddy_to_vscode,
            commands::workbuddy::sync_workbuddy_to_codebuddy_cn,
            commands::workbuddy::get_checkin_status_workbuddy,
            commands::workbuddy::checkin_workbuddy,
            // WorkBuddy WebView (网页会话) Commands
            modules::workbuddy_webview::is_workbuddy_webview_supported,
            modules::workbuddy_webview::open_workbuddy_webview,
            modules::workbuddy_webview::close_workbuddy_webview,
            modules::workbuddy_webview::list_workbuddy_webview_sessions,
            modules::workbuddy_webview::is_codebuddy_cn_webview_supported,
            modules::workbuddy_webview::open_codebuddy_cn_webview,
            modules::workbuddy_webview::close_codebuddy_cn_webview,
            modules::workbuddy_webview::list_codebuddy_cn_webview_sessions,
            commands::workbuddy::get_workbuddy_auto_checkin_config,
            commands::workbuddy::migrate_workbuddy_auto_checkin_config,
            commands::workbuddy::save_workbuddy_auto_checkin_config,
            commands::workbuddy::get_workbuddy_auto_checkin_logs,
            commands::workbuddy::stage_workbuddy_auto_checkin_legacy_logs,
            commands::workbuddy::clear_workbuddy_auto_checkin_logs,
            commands::workbuddy::run_workbuddy_auto_checkin_now,
            commands::workbuddy::probe_workbuddy_model,
            commands::workbuddy::fetch_buddy_model_free_quota,
            commands::workbuddy::fetch_workbuddy_cloud_models,
            modules::workbuddy_log_limits::scan_workbuddy_log_limits,
            commands::workbuddy::probe_codebuddy_cn_model,
            commands::workbuddy::fetch_codebuddy_cn_cloud_models,
            // MiniMax Code Commands
            commands::minimax_code::list_minimax_code_accounts,
            commands::minimax_code::delete_minimax_code_account,
            commands::minimax_code::delete_minimax_code_accounts,
            commands::minimax_code::import_minimax_code_from_json,
            commands::minimax_code::import_minimax_code_from_local,
            commands::minimax_code::export_minimax_code_accounts,
            commands::minimax_code::refresh_minimax_code_token,
            commands::minimax_code::refresh_all_minimax_code_tokens,
            commands::minimax_code::add_minimax_code_account_with_token,
            commands::minimax_code::update_minimax_code_account_tags,
            commands::minimax_code::get_minimax_code_accounts_index_path,
            commands::minimax_code::inject_minimax_code_to_client,
            commands::minimax_code::minimax_code_oauth_login_start,
            commands::minimax_code::minimax_code_oauth_login_peek,
            commands::minimax_code::minimax_code_oauth_login_complete,
            commands::minimax_code::minimax_code_oauth_login_cancel,
            commands::minimax_code::get_checkin_status_minimax_code,
            commands::minimax_code::checkin_minimax_code,
            commands::minimax_code::get_minimax_code_auto_checkin_config,
            commands::minimax_code::migrate_minimax_code_auto_checkin_config,
            commands::minimax_code::save_minimax_code_auto_checkin_config,
            commands::minimax_code::get_minimax_code_auto_checkin_logs,
            commands::minimax_code::clear_minimax_code_auto_checkin_logs,
            commands::minimax_code::run_minimax_code_auto_checkin_now,
            // WorkBuddy Instance Commands
            commands::workbuddy_instance::workbuddy_get_instance_defaults,
            commands::workbuddy_instance::workbuddy_list_instances,
            commands::workbuddy_instance::workbuddy_create_instance,
            commands::workbuddy_instance::workbuddy_update_instance,
            commands::workbuddy_instance::workbuddy_delete_instance,
            commands::workbuddy_instance::workbuddy_start_instance,
            commands::workbuddy_instance::workbuddy_stop_instance,
            commands::workbuddy_instance::workbuddy_open_instance_window,
            commands::workbuddy_instance::workbuddy_close_all_instances,
            // MiniMax Code Instance Commands
            commands::minimax_code_instance::minimax_code_get_instance_defaults,
            commands::minimax_code_instance::minimax_code_list_instances,
            commands::minimax_code_instance::minimax_code_create_instance,
            commands::minimax_code_instance::minimax_code_update_instance,
            commands::minimax_code_instance::minimax_code_delete_instance,
            commands::minimax_code_instance::minimax_code_start_instance,
            commands::minimax_code_instance::minimax_code_stop_instance,
            commands::minimax_code_instance::minimax_code_open_instance_window,
            commands::minimax_code_instance::minimax_code_close_all_instances,
            // CodeBuddy Instance Commands
            commands::codebuddy_instance::codebuddy_get_instance_defaults,
            commands::codebuddy_instance::codebuddy_list_instances,
            commands::codebuddy_instance::codebuddy_create_instance,
            commands::codebuddy_instance::codebuddy_update_instance,
            commands::codebuddy_instance::codebuddy_delete_instance,
            commands::codebuddy_instance::codebuddy_start_instance,
            commands::codebuddy_instance::codebuddy_launch_current,
            commands::codebuddy_instance::codebuddy_stop_instance,
            commands::codebuddy_instance::codebuddy_open_instance_window,
            commands::codebuddy_instance::codebuddy_close_all_instances,
            // CodeBuddy CN Instance Commands
            commands::codebuddy_cn_instance::codebuddy_cn_get_instance_defaults,
            commands::codebuddy_cn_instance::codebuddy_cn_list_instances,
            commands::codebuddy_cn_instance::codebuddy_cn_create_instance,
            commands::codebuddy_cn_instance::codebuddy_cn_update_instance,
            commands::codebuddy_cn_instance::codebuddy_cn_delete_instance,
            commands::codebuddy_cn_instance::codebuddy_cn_start_instance,
            commands::codebuddy_cn_instance::codebuddy_cn_launch_current,
            commands::codebuddy_cn_instance::codebuddy_cn_stop_instance,
            commands::codebuddy_cn_instance::codebuddy_cn_open_instance_window,
            commands::codebuddy_cn_instance::codebuddy_cn_close_all_instances,
            // Qoder Commands
            commands::qoder::list_qoder_accounts,
            commands::qoder::delete_qoder_account,
            commands::qoder::delete_qoder_accounts,
            commands::qoder::import_qoder_from_json,
            commands::qoder::import_qoder_from_local,
            commands::qoder::import_qoder_native,
            commands::qoder::inject_qoder_native,
            commands::qoder::qoder_oauth_login_start,
            commands::qoder::qoder_oauth_login_peek,
            commands::qoder::qoder_oauth_login_complete,
            commands::qoder::qoder_oauth_login_cancel,
            commands::qoder::export_qoder_accounts,
            commands::qoder::refresh_qoder_token,
            commands::qoder::refresh_all_qoder_tokens,
            commands::qoder::inject_qoder_account,
            commands::qoder::update_qoder_account_tags,
            commands::qoder::get_qoder_accounts_index_path,
            commands::qoder_cn::list_qoder_cn_accounts,
            commands::qoder_cn::import_qoder_cn_native,
            commands::qoder_cn::import_qoder_cn_from_local,
            commands::qoder_cn::import_qoder_cn_from_json,
            commands::qoder_cn::export_qoder_cn_accounts,
            commands::qoder_cn::inject_qoder_cn_native,
            commands::qoder_cn::qoder_open_client,
            commands::qoder_cn::inject_qoder_cn_account,
            commands::qoder_cn::get_qoder_cn_checkin_status,
            commands::qoder_cn::claim_qoder_cn_checkin,
            commands::qoder_cn::delete_qoder_cn_account,
            commands::qoder_cn::delete_qoder_cn_accounts,
            commands::qoder_cn::update_qoder_cn_account_tags,
            commands::qoder_cn::get_qoder_cn_accounts_index_path,
            commands::qoder_cn::qoder_cn_oauth_login_start,
            commands::qoder_cn::qoder_cn_oauth_login_peek,
            commands::qoder_cn::qoder_cn_oauth_login_complete,
            commands::qoder_cn::qoder_cn_oauth_login_cancel,
            commands::qoder_cn::refresh_qoder_cn_token,
            commands::qoder_cn::refresh_all_qoder_cn_tokens,
            // Zed Commands
            commands::zed::list_zed_accounts,
            commands::zed::delete_zed_account,
            commands::zed::delete_zed_accounts,
            commands::zed::import_zed_from_json,
            commands::zed::import_zed_from_local,
            commands::zed::export_zed_accounts,
            commands::zed::refresh_zed_token,
            commands::zed::refresh_all_zed_tokens,
            commands::zed::update_zed_account_tags,
            commands::zed::zed_oauth_login_start,
            commands::zed::zed_oauth_login_peek,
            commands::zed::zed_oauth_login_complete,
            commands::zed::zed_oauth_login_cancel,
            commands::zed::zed_oauth_submit_callback_url,
            commands::zed::inject_zed_account,
            commands::zed::zed_logout_current_account,
            commands::zed::zed_get_runtime_status,
            commands::zed::zed_start_default_session,
            commands::zed::zed_stop_default_session,
            commands::zed::zed_restart_default_session,
            commands::zed::zed_focus_default_session,
            // ZCode Commands
            commands::zcode::list_zcode_accounts,
            commands::zcode::delete_zcode_account,
            commands::zcode::delete_zcode_accounts,
            commands::zcode::import_zcode_from_json,
            commands::zcode::import_zcode_from_file,
            commands::zcode::import_zcode_from_local,
            commands::zcode::import_zcode_api_key,
            commands::zcode::export_zcode_accounts,
            commands::zcode::zcode_oauth_login_start,
            commands::zcode::zcode_oauth_login_complete,
            commands::zcode::zcode_oauth_submit_callback_url,
            commands::zcode::zcode_oauth_open_window,
            commands::zcode::zcode_oauth_login_cancel,
            commands::zcode::refresh_zcode_account,
            commands::zcode::refresh_all_zcode_accounts,
            commands::zcode::inject_zcode_account,
            commands::zcode::zcode_launch_current,
            commands::zcode::update_zcode_account_tags,
            commands::zcode::get_zcode_current_account_id,
            commands::zcode::get_zcode_accounts_index_path,
            // ZCode Instance Commands
            commands::zcode_instance::zcode_get_instance_defaults,
            commands::zcode_instance::zcode_list_instances,
            commands::zcode_instance::zcode_create_instance,
            commands::zcode_instance::zcode_update_instance,
            commands::zcode_instance::zcode_delete_instance,
            commands::zcode_instance::zcode_start_instance,
            commands::zcode_instance::zcode_stop_instance,
            commands::zcode_instance::zcode_open_instance_window,
            commands::zcode_instance::zcode_close_all_instances,
            // T3 Code Commands
            commands::t3code::list_t3code_accounts,
            commands::t3code::delete_t3code_account,
            commands::t3code::delete_t3code_accounts,
            commands::t3code::import_t3code_from_json,
            commands::t3code::import_t3code_from_file,
            commands::t3code::import_t3code_from_local,
            commands::t3code::import_t3code_token,
            commands::t3code::export_t3code_accounts,
            commands::t3code::refresh_t3code_account,
            commands::t3code::refresh_all_t3code_accounts,
            commands::t3code::inject_t3code_account,
            commands::t3code::t3code_launch_current,
            commands::t3code::update_t3code_account_tags,
            commands::t3code::get_t3code_current_account_id,
            commands::t3code::get_t3code_accounts_index_path,
            commands::t3code::get_t3code_native_settings,
            commands::t3code::update_t3code_native_settings,
            commands::t3code::get_t3code_privacy_settings,
            commands::t3code::update_t3code_privacy_settings,
            commands::t3code::get_t3code_provider_workspace,
            commands::t3code::get_t3code_api_service_quota,
            commands::t3code::t3code_sync_provider_launch_paths,
            commands::t3code::t3code_install_antigravity_runtime,
            commands::t3code::get_t3code_provider_runtime_status,
            commands::t3code::bind_t3code_provider_instance_account,
            commands::t3code::switch_t3code_provider_instance_account,
            commands::t3code::promote_t3code_provider_account,
            commands::t3code::upsert_t3code_provider_instance,
            commands::t3code::remove_t3code_provider_instance,
            commands::t3code::refresh_t3code_provider_account_quota,
            commands::t3code::retry_t3code_provider_models,
            commands::t3code::get_t3code_usage_summary,
            // Orca Commands
            commands::orca::get_orca_workspace,
            commands::orca::get_orca_api_service_quota,
            commands::orca::add_orca_provider_account,
            commands::orca::activate_orca_provider_binding,
            commands::orca::switch_orca_provider_binding_account,
            commands::orca::remove_orca_provider_binding,
            commands::orca::update_orca_agent_runtime,
            commands::orca::refresh_orca_binding_quota,
            commands::orca::get_orca_native_settings,
            commands::orca::update_orca_native_settings,
            commands::orca::orca_start_or_restart,
            commands::orca::orca_launch_current,
            commands::orca::import_accounts_from_local_orca,
            commands::orca::get_orca_usage_summary,
            // T3 Code Instance Commands
            commands::t3code_instance::t3code_get_instance_defaults,
            commands::t3code_instance::t3code_list_instances,
            commands::t3code_instance::t3code_create_instance,
            commands::t3code_instance::t3code_update_instance,
            commands::t3code_instance::t3code_delete_instance,
            commands::t3code_instance::t3code_start_instance,
            commands::t3code_instance::t3code_stop_instance,
            commands::t3code_instance::t3code_open_instance_window,
            commands::t3code_instance::t3code_close_all_instances,
            // Qoder Instance Commands
            commands::qoder_instance::qoder_get_instance_defaults,
            commands::qoder_instance::qoder_list_instances,
            commands::qoder_instance::qoder_create_instance,
            commands::qoder_instance::qoder_update_instance,
            commands::qoder_instance::qoder_delete_instance,
            commands::qoder_instance::qoder_start_instance,
            commands::qoder_instance::qoder_stop_instance,
            commands::qoder_instance::qoder_open_instance_window,
            commands::qoder_instance::qoder_close_all_instances,
            // Trae Commands
            commands::trae::list_trae_accounts,
            commands::trae::delete_trae_account,
            commands::trae::delete_trae_accounts,
            commands::trae::import_trae_from_json,
            commands::trae::import_trae_from_local,
            commands::trae::trae_oauth_login_start,
            commands::trae::trae_oauth_login_complete,
            commands::trae::trae_oauth_submit_callback_url,
            commands::trae::trae_oauth_login_cancel,
            commands::trae::export_trae_accounts,
            commands::trae::refresh_trae_token,
            commands::trae::refresh_all_trae_tokens,
            commands::trae::refresh_trae_tokens_for_platform,
            commands::trae::add_trae_account_with_token,
            commands::trae::update_trae_account_tags,
            commands::trae::get_trae_accounts_index_path,
            commands::trae::inject_trae_account,
            commands::trae::get_trae_checkin_status,
            commands::trae::claim_trae_checkin,
            commands::trae::get_trae_auto_checkin_config,
            commands::trae::migrate_trae_auto_checkin_config,
            commands::trae::save_trae_auto_checkin_config,
            commands::trae::get_trae_auto_checkin_logs,
            commands::trae::clear_trae_auto_checkin_logs,
            commands::trae::run_trae_auto_checkin_now,
            // Trae Instance Commands
            commands::trae_instance::trae_get_instance_defaults,
            commands::trae_instance::trae_list_instances,
            commands::trae_instance::trae_create_instance,
            commands::trae_instance::trae_update_instance,
            commands::trae_instance::trae_delete_instance,
            commands::trae_instance::trae_start_instance,
            commands::trae_instance::trae_launch_current,
            commands::trae_instance::trae_stop_instance,
            commands::trae_instance::trae_open_instance_window,
            commands::trae_instance::trae_close_all_instances,
            // Cursor Commands
            commands::cursor::list_cursor_accounts,
            commands::cursor::delete_cursor_account,
            commands::cursor::delete_cursor_accounts,
            commands::cursor::import_cursor_from_json,
            commands::cursor::import_cursor_from_local,
            commands::cursor::export_cursor_accounts,
            commands::cursor::refresh_cursor_token,
            commands::cursor::refresh_all_cursor_tokens,
            commands::cursor::retry_cursor_failed_quotas,
            commands::cursor::add_cursor_account_with_token,
            commands::cursor::update_cursor_account_tags,
            commands::cursor::get_cursor_accounts_index_path,
            commands::cursor::cursor_oauth_login_start,
            commands::cursor::cursor_oauth_login_complete,
            commands::cursor::cursor_oauth_login_cancel,
            commands::cursor::inject_cursor_account,
            // Grok Commands
            commands::grok::grok_get_cli_status,
            commands::grok::grok_execute_cli_install_command,
            commands::grok::grok_update_cli_runtime_config,
            commands::grok::list_grok_accounts,
            commands::grok::delete_grok_account,
            commands::grok::delete_grok_accounts,
            commands::grok::import_grok_from_json,
            commands::grok::add_grok_account_with_api_key,
            commands::grok::import_grok_from_local,
            commands::grok::export_grok_accounts,
            commands::grok::grok_oauth_login_start,
            commands::grok::grok_oauth_login_complete,
            commands::grok::grok_oauth_login_cancel,
            commands::grok::refresh_grok_account,
            commands::grok::force_refresh_grok_account,
            commands::grok::refresh_all_grok_accounts,
            commands::grok::switch_grok_account,
            commands::grok::update_grok_account_tags,
            commands::grok::update_grok_account_working_dir,
            commands::grok::get_grok_current_account_id,
            commands::grok::get_grok_accounts_index_path,
            // Grok Instance Commands
            commands::grok_instance::grok_get_instance_defaults,
            commands::grok_instance::grok_list_instances,
            commands::grok_instance::grok_create_instance,
            commands::grok_instance::grok_update_instance,
            commands::grok_instance::grok_delete_instance,
            commands::grok_instance::grok_start_instance,
            commands::grok_instance::grok_stop_instance,
            commands::grok_instance::grok_close_all_instances,
            commands::grok_instance::grok_open_instance_window,
            commands::grok_instance::grok_get_instance_launch_command,
            commands::grok_instance::grok_execute_instance_launch_command,
            // Cursor Instance Commands
            commands::cursor_instance::cursor_get_instance_defaults,
            commands::cursor_instance::cursor_list_instances,
            commands::cursor_instance::cursor_create_instance,
            commands::cursor_instance::cursor_update_instance,
            commands::cursor_instance::cursor_delete_instance,
            commands::cursor_instance::cursor_start_instance,
            commands::cursor_instance::cursor_launch_current,
            commands::cursor_instance::cursor_stop_instance,
            commands::cursor_instance::cursor_open_instance_window,
            commands::cursor_instance::cursor_close_all_instances,
            // Windsurf Instance Commands
            commands::windsurf_instance::windsurf_get_instance_defaults,
            commands::windsurf_instance::windsurf_list_instances,
            commands::windsurf_instance::windsurf_create_instance,
            commands::windsurf_instance::windsurf_update_instance,
            commands::windsurf_instance::windsurf_delete_instance,
            commands::windsurf_instance::windsurf_start_instance,
            commands::windsurf_instance::windsurf_stop_instance,
            commands::windsurf_instance::windsurf_open_instance_window,
            commands::windsurf_instance::windsurf_close_all_instances,
            // Kiro Instance Commands
            commands::kiro_instance::kiro_get_instance_defaults,
            commands::kiro_instance::kiro_list_instances,
            commands::kiro_instance::kiro_create_instance,
            commands::kiro_instance::kiro_update_instance,
            commands::kiro_instance::kiro_delete_instance,
            commands::kiro_instance::kiro_start_instance,
            commands::kiro_instance::kiro_stop_instance,
            commands::kiro_instance::kiro_open_instance_window,
            commands::kiro_instance::kiro_close_all_instances,
            // Codex Instance Commands
            commands::codex_instance::codex_get_instance_defaults,
            commands::codex_instance::codex_list_instances,
            commands::codex_instance::maintenance::codex_config_maintenance_status,
            commands::codex_instance::maintenance::codex_apply_config_maintenance,
            commands::codex_instance::maintenance::codex_open_instance_config_dir,
            commands::codex_instance::maintenance::codex_save_websocket_transport,
            commands::codex_instance::codex_get_instance_quick_config,
            commands::codex_instance::codex_save_instance_context_management,
            commands::codex_instance::codex_save_instance_quick_config,
            commands::codex_instance::codex_save_instance_model_catalog,
            commands::codex_instance::codex_save_instance_configuration,
            commands::codex_instance::codex_open_instance_config_toml,
            commands::codex_instance::codex_sync_threads_across_instances,
            commands::codex_instance::codex_sync_sessions_to_instance,
            commands::codex_instance::codex_repair_session_visibility_across_instances,
            commands::codex_instance::codex_list_session_visibility_repair_providers,
            commands::codex_instance::codex_list_session_visibility_repair_instances,
            commands::codex_instance::codex_list_sessions_across_instances,
            commands::codex_instance::codex_get_session_token_stats_across_instances,
            commands::codex_instance::codex_query_session_usage,
            commands::codex_session_usage::codex_query_session_usage_requests,
            commands::codex_instance::codex_sync_session_usage,
            commands::codex_instance::codex_move_sessions_to_trash_across_instances,
            commands::codex_instance::codex_list_trashed_sessions_across_instances,
            commands::codex_instance::codex_restore_sessions_from_trash_across_instances,
            commands::codex_instance::codex_delete_trashed_sessions_across_instances,
            commands::codex_instance::codex_empty_session_trash_across_instances,
            commands::codex_instance::codex_preview_session_export,
            commands::codex_instance::codex_export_sessions,
            commands::codex_instance::codex_preview_session_import,
            commands::codex_instance::codex_validate_session_import_paths,
            commands::codex_instance::codex_import_sessions,
            commands::codex_instance::codex_open_session_location,
            commands::codex_instance::codex_open_session_rollout,
            commands::codex_instance::codex_get_session_resume_settings,
            commands::codex_instance::codex_retry_desktop_resume,
            commands::codex_instance::codex_cancel_pending_resume,
            commands::codex_instance::codex_save_session_resume_settings,
            commands::codex_instance::codex_create_instance,
            commands::codex_instance::codex_update_instance,
            commands::codex_instance::profile_switch::codex_switch_instance_account,
            commands::codex_instance::codex_delete_instance,
            commands::codex_instance::codex_start_instance,
            commands::codex_instance::codex_cancel_instance_start,
            commands::codex_instance::codex_stop_instance,
            commands::codex_instance::codex_open_instance_window,
            commands::codex_instance::codex_focus_runtime_owner,
            commands::codex_instance::codex_close_all_instances,
            commands::codex_instance::codex_preview_instance_launch_command,
            commands::codex_instance::codex_get_instance_launch_command,
            commands::codex_instance::codex_execute_instance_launch_command,
            // Instance Commands
            commands::instance::get_instance_defaults,
            commands::instance_storage_cleanup::read_cached_storage_overview,
            commands::instance_storage_cleanup::refresh_storage_overview,
            commands::instance_storage_cleanup::cancel_storage_overview_scan,
            commands::instance_storage_cleanup::scan_acp_storage,
            commands::instance_storage_cleanup::cancel_acp_storage_scan,
            commands::instance_storage_cleanup::clear_acp_storage,
            commands::instance_storage_cleanup::scan_orphan_instance_dirs,
            commands::instance_storage_cleanup::delete_orphan_instance_dirs,
            commands::instance::list_instances,
            commands::instance::create_instance,
            commands::instance::update_instance,
            commands::instance::delete_instance,
            commands::instance::start_instance,
            commands::instance::initialization::antigravity_ide_needs_initialization,
            commands::instance::initialization::initialize_antigravity_ide,
            commands::instance::stop_instance,
            commands::instance::open_instance_window,
            commands::instance::close_all_instances,
            commands::antigravity_legacy_instance::antigravity_legacy_get_instance_defaults,
            commands::antigravity_legacy_instance::antigravity_legacy_list_instances,
            commands::antigravity_legacy_instance::antigravity_legacy_active_accounts,
            commands::antigravity_legacy_instance::antigravity_legacy_create_instance,
            commands::antigravity_legacy_instance::antigravity_legacy_update_instance,
            commands::antigravity_legacy_instance::antigravity_legacy_delete_instance,
            commands::antigravity_legacy_instance::antigravity_legacy_start_instance,
            commands::antigravity_legacy_instance::antigravity_legacy_stop_instance,
            commands::antigravity_legacy_instance::antigravity_legacy_open_instance_window,
            commands::antigravity_legacy_instance::antigravity_legacy_close_all_instances,
            commands::antigravity_token_usage::antigravity_query_token_usage,
            commands::antigravity_token_usage::antigravity_read_cached_usage_overview,
            commands::antigravity_token_usage::antigravity_query_account_window_costs,
            commands::antigravity_token_usage::antigravity_sync_token_usage,
            commands::antigravity_token_usage::antigravity_get_conversation_token_detail,
            commands::antigravity_token_usage::antigravity_get_token_usage_settings,
            commands::antigravity_token_usage::antigravity_set_token_usage_data_dir,
            commands::antigravity_token_usage::antigravity_set_rehydrate_enabled,
            commands::antigravity_token_usage::antigravity_analyze_quota_capacity,
        ])
        .build(context)
        .expect("error while building tauri application");

    app.run(move |app_handle, event| {
        match &event {
            // Ready runs on the acquiring thread, after Tauri creates the configured WebViews.
            #[cfg(windows)]
            RunEvent::Ready => drop(startup_guard.take()),
            RunEvent::WindowEvent {
                label,
                event: WindowEvent::Destroyed,
                ..
            } if label == "main" => {
                modules::process_memory::reset_main_webview_visibility_cache();
                modules::floating_card_window::resume_requested_main_window_restore(app_handle);
            }
            RunEvent::ExitRequested { api, .. } => {
                use modules::app_lifecycle::ExitRequestDecision;

                match modules::app_lifecycle::handle_exit_request(
                    modules::floating_card_window::should_keep_alive_after_main_window_destroyed(),
                    modules::codex_local_access::native_api_running(),
                ) {
                    ExitRequestDecision::KeepAliveInTray => {
                        api.prevent_exit();
                        modules::logger::log_info("[Window] 主窗口已销毁，应用继续在托盘运行");
                    }
                    ExitRequestDecision::PreventExitWhileDraining => {
                        // Destroying the last WebviewWindow during gateway drain triggers a second
                        // ExitRequested from Wry; keep the event loop alive until drain finishes.
                        api.prevent_exit();
                    }
                    ExitRequestDecision::ProceedExitAlreadyCleaned => {}
                    decision @ (ExitRequestDecision::BeginDrainAndPreventExit
                    | ExitRequestDecision::ProceedExitWithCleanup) => {
                        let wait_for_native =
                            matches!(decision, ExitRequestDecision::BeginDrainAndPreventExit);
                        let _ = modules::app_lifecycle::begin_shutdown();
                        if wait_for_native {
                            api.prevent_exit();
                            // An async timeout cannot preempt a synchronous filesystem/process probe.
                            let watchdog_app = app_handle.clone();
                            if let Err(error) = std::thread::Builder::new()
                                .name("native-api-exit-watchdog".into())
                                .spawn(move || {
                                    std::thread::sleep(std::time::Duration::from_secs(20));
                                    modules::app_lifecycle::mark_exit_drain_complete();
                                    watchdog_app.exit(0);
                                })
                            {
                                modules::logger::log_warn(&format!(
                                    "Unable to start API exit watchdog: {error}"
                                ));
                                modules::app_lifecycle::mark_exit_drain_complete();
                                app_handle.exit(0);
                            }
                        }
                        if let Some(main) = app_handle.get_webview_window("main") {
                            modules::main_window_state::capture_and_save_main_window(&main);
                        }
                        commands::codex_instance::restore_mixed_model_profiles_for_app_exit();
                        if wait_for_native {
                            for (label, webview_window) in app_handle.webview_windows() {
                                if let Err(err) = webview_window.destroy() {
                                    modules::logger::log_warn(&format!(
                                        "[Window] 退出阶段销毁窗口 {} 失败: {}",
                                        label, err
                                    ));
                                }
                            }
                        }
                        modules::codex_app_injection::stop_all();
                        modules::t3code_app_injection::stop_all();
                        modules::antigravity_composer_status::stop_all();
                        modules::codex_proxy_engine::shutdown_all();
                        let app_to_exit = app_handle.clone();
                        tauri::async_runtime::spawn(async move {
                            let previews = async {
                                if !wait_for_native {
                                    return;
                                }
                                match tokio::time::timeout(
                                    std::time::Duration::from_secs(3),
                                    modules::codex_pelican_preview::close_all(&app_to_exit),
                                )
                                .await
                                {
                                    Ok(Ok(())) => {}
                                    Ok(Err(err)) => modules::logger::log_warn(&format!(
                                        "[Window] Pelican preview exit cleanup failed: {err}"
                                    )),
                                    Err(_) => modules::logger::log_warn(
                                        "[Window] Pelican preview exit cleanup timed out",
                                    ),
                                }
                            };
                            let gateway = tokio::time::timeout(
                                std::time::Duration::from_secs(20),
                                modules::codex_local_access::shutdown_local_access_gateway_for_app_exit(),
                            );
                            let (drained, ()) = tokio::join!(gateway, previews);
                            if drained.is_err() {
                                modules::logger::log_warn(
                                    "API service shutdown exceeded the exit deadline",
                                );
                            }
                            if wait_for_native {
                                modules::app_lifecycle::mark_exit_drain_complete();
                                app_to_exit.exit(0);
                            }
                        });
                    }
                }
            }
            RunEvent::Exit => {
                let first_shutdown = modules::app_lifecycle::begin_shutdown();
                if first_shutdown {
                    commands::codex_instance::restore_mixed_model_profiles_for_app_exit();
                }
                modules::codex_app_injection::stop_all();
                modules::t3code_app_injection::stop_all();
                modules::antigravity_composer_status::stop_all();
                modules::codex_proxy_engine::shutdown_all();
                tauri::async_runtime::spawn(async {
                    modules::codex_local_access::shutdown_local_access_gateway_for_app_exit().await;
                });
            }
            _ => {}
        }

        #[cfg(target_os = "macos")]
        {
            match event {
                RunEvent::Reopen { .. } => {
                    if let Err(err) = modules::floating_card_window::show_main_window(app_handle) {
                        logger::log_warn(&format!("[Window] Dock 重新打开主窗口失败: {}", err));
                    }
                }
                RunEvent::Opened { urls } => {
                    let args: Vec<String> = urls.iter().map(|url| url.to_string()).collect();
                    logger::log_info(&format!(
                        "[RunEvent] 收到 Opened 事件: url_count={}",
                        args.len()
                    ));
                    let zcode_oauth_handled = handle_zcode_oauth_deep_links(&args);
                    let handled = zcode_oauth_handled
                        || modules::external_import::handle_external_import_args(
                            app_handle,
                            &args,
                            "run-event-opened",
                        );
                    logger::log_info(&format!(
                        "[RunEvent] Opened 外部导入处理结果: handled={}",
                        handled
                    ));
                }
                _ => {}
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (app_handle, event);
        }
    });
}
