#[tauri::command]
pub fn save_refresh_interval_config(
    auto_refresh_minutes: Option<i32>,
    codex_auto_refresh_minutes: Option<i32>,
) -> Result<(), String> {
    config::patch_user_config(|current| {
        if let Some(value) = auto_refresh_minutes {
            current.auto_refresh_minutes = value;
        }
        if let Some(value) = codex_auto_refresh_minutes {
            current.codex_auto_refresh_minutes = value;
        }
        Ok(())
    })?;
    Ok(())
}

#[tauri::command]
pub fn save_tray_platform_layout(
    app: tauri::AppHandle,
    sort_mode: String,
    ordered_platform_ids: Vec<String>,
    tray_platform_ids: Vec<String>,
    ordered_entry_ids: Option<Vec<String>>,
    platform_groups: Option<Vec<modules::tray_layout::TrayLayoutGroup>>,
    hidden_platform_ids: Option<Vec<String>>,
    disabled_platform_ids: Option<Vec<String>>,
) -> Result<(), String> {
    modules::tray_layout::save_tray_layout(
        sort_mode,
        ordered_platform_ids,
        tray_platform_ids,
        ordered_entry_ids,
        platform_groups,
        hidden_platform_ids,
        disabled_platform_ids,
    )?;
    modules::tray::update_tray_menu(&app)?;
    Ok(())
}

/// Explicit launch validation; settings may still save an unfinished or empty path.
#[tauri::command]
pub async fn validate_codex_app_path(path: String) -> Result<(), String> {
    static VALIDATION_SLOT: std::sync::LazyLock<std::sync::Arc<tokio::sync::Semaphore>> =
        std::sync::LazyLock::new(|| std::sync::Arc::new(tokio::sync::Semaphore::new(1)));
    let selected = modules::process::normalize_windows_user_facing_path(&path);
    // A network-mounted selection can block metadata/PE reads. The timed
    // worker is read-only and can never save a stale path after timeout.
    run_codex_path_validation(
        VALIDATION_SLOT.clone(),
        move || modules::process::validate_codex_app_path(&selected),
        Duration::from_secs(5),
    )
    .await
}

async fn run_codex_path_validation(
    slot: std::sync::Arc<tokio::sync::Semaphore>,
    validate: impl FnOnce() -> Result<(), String> + Send + 'static,
    timeout: Duration,
) -> Result<(), String> {
    let permit = slot
        .try_acquire_owned()
        .map_err(|_| "CODEX_APP_PATH_VALIDATION_BUSY".to_string())?;
    let validation = tauri::async_runtime::spawn_blocking(move || {
        // Cancellation or timeout ends only the caller's wait. Retain the slot
        // until the OS file read really returns, so retries cannot pile up workers.
        let _permit = permit;
        validate()
    });
    tokio::time::timeout(timeout, validation)
        .await
        .map_err(|_| "CODEX_APP_PATH_VALIDATION_TIMEOUT".to_string())?
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn set_app_path(app: String, path: String, validate: Option<bool>) -> Result<(), String> {
    let normalized_path = modules::process::normalize_windows_user_facing_path(path.trim());
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "windows")]
        if app == "workbuddy" {
            modules::process::validate_workbuddy_app_path(std::path::Path::new(&normalized_path))
                .map_err(|error| {
                    modules::process::format_workbuddy_app_path_error(
                        error,
                        &config::get_user_config().language,
                    )
                })?;
        }
        if app == "workbuddy_ai" && !normalized_path.is_empty()
            && modules::workbuddy_ai_account::executable_at(std::path::Path::new(&normalized_path)).is_none()
        {
            return Err(modules::workbuddy_ai_account::MISSING_APP_PATH.to_string());
        }
        if app == "qoder_cn_ide" && !normalized_path.is_empty()
            && modules::qoder_cn_clients::resolve_ide(Some(&normalized_path)).is_none()
        {
            return Err(format!("APP_PATH_NOT_FOUND:{app}"));
        }
        if app == "qoder" && !normalized_path.is_empty() && validate.unwrap_or(false)
            && modules::process::qoder_ide_launch_candidate(Some(&normalized_path)).is_none()
        {
            return Err(format!("APP_PATH_NOT_FOUND:{app}"));
        }
        if app == "qoder_desktop" && !normalized_path.is_empty()
            && modules::qoder_cn_clients::resolve_global_desktop(Some(&normalized_path)).is_none()
        {
            return Err(format!("APP_PATH_NOT_FOUND:{app}"));
        }
        #[cfg(target_os = "macos")]
        if app == "qoder_cn" && !normalized_path.is_empty()
            && modules::qoder_cn_clients::mac_executable(
                std::path::Path::new(&normalized_path), modules::qoder_cn_clients::Client::Desktop,
            ).is_none()
        {
            return Err(format!("APP_PATH_NOT_FOUND:{app}"));
        }
        if validate.unwrap_or(false) && !normalized_path.is_empty()
            && !(cfg!(windows) && app == "claude" && normalized_path.starts_with("shell:AppsFolder\\"))
        {
            let selected = std::path::Path::new(&normalized_path);
            let usable = selected.is_file()
                || cfg!(target_os = "macos") && selected.is_dir()
                    && selected.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("app"));
            if !usable {
                return Err(format!("APP_PATH_NOT_FOUND:{app}"));
            }
        }
        config::patch_user_config(move |current| {
            match app.as_str() {
                "antigravity" | "antigravity_ide" => {
                    current.antigravity_app_path = normalized_path
                }
                "antigravity_legacy" => current.antigravity_legacy_app_path = normalized_path,
                "codex" => current.codex_app_path = normalized_path,
                "claude" => current.claude_app_path = normalized_path,
                "zed" => current.zed_app_path = normalized_path,
                "vscode" => current.vscode_app_path = normalized_path,
                "windsurf" => current.windsurf_app_path = normalized_path,
                "kiro" => current.kiro_app_path = normalized_path,
                "cursor" => current.cursor_app_path = normalized_path,
                "codebuddy" => current.codebuddy_app_path = normalized_path,
                "codebuddy_cn" => current.codebuddy_cn_app_path = normalized_path,
                "qoder" => current.qoder_app_path = normalized_path,
                "qoder_desktop" => current.qoder_desktop_app_path = normalized_path,
                "qoder_cn" => current.qoder_cn_app_path = normalized_path,
                "qoder_cn_ide" => current.qoder_cn_ide_path = normalized_path,
                "zcode" => current.zcode_app_path = normalized_path,
                "t3code" => current.t3code_app_path = normalized_path,
                "orca" => current.orca_app_path = normalized_path,
                "trae" => current.trae_app_path = normalized_path,
                "trae_solo" => current.trae_solo_app_path = normalized_path,
                "trae_cn" => current.trae_cn_app_path = normalized_path,
                "trae_solo_cn" => current.trae_solo_cn_app_path = normalized_path,
                "workbuddy" => current.workbuddy_app_path = normalized_path,
                "workbuddy_ai" => current.workbuddy_ai_app_path = normalized_path,
                "minimaxcode" | "minimax_code" => current.minimax_code_app_path = normalized_path,
                "opencode" => current.opencode_app_path = normalized_path,
                _ => return Err("未知应用类型".to_string()),
            }
            Ok(())
        })?;
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn set_claude_app_scan_roots(scan_roots: String) -> Result<(), String> {
    let normalized = scan_roots.trim().to_string();
    config::patch_user_config(move |current| {
        current.claude_app_scan_roots = normalized;
        Ok(())
    })?;
    Ok(())
}

#[tauri::command]
pub fn set_trae_app_scan_roots(app: Option<String>, scan_roots: String) -> Result<(), String> {
    let normalized = scan_roots.trim().to_string();
    let target = app
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("trae")
        .to_string();
    config::patch_user_config(move |current| {
        match target.as_str() {
            "trae" => current.trae_app_scan_roots = normalized,
            "trae_solo" => current.trae_solo_app_scan_roots = normalized,
            "trae_cn" => current.trae_cn_app_scan_roots = normalized,
            "trae_solo_cn" => current.trae_solo_cn_app_scan_roots = normalized,
            _ => return Err("鏈煡搴旂敤绫诲瀷".to_string()),
        }
        Ok(())
    })?;
    Ok(())
}

#[tauri::command]
pub fn set_codex_launch_on_switch(enabled: bool) -> Result<(), String> {
    config::patch_user_config(|current| {
        current.codex_launch_on_switch = enabled;
        Ok(())
    })?;
    Ok(())
}

#[tauri::command]
pub fn set_codex_local_access_entry_visible(enabled: bool) -> Result<(), String> {
    config::patch_user_config(|current| {
        current.codex_local_access_entry_visible = enabled;
        Ok(())
    })?;
    Ok(())
}

#[tauri::command]
pub fn detect_app_path(app: String, force: Option<bool>) -> Result<Option<String>, String> {
    let force = force.unwrap_or(false);
    match app.as_str() {
        "workbuddy_ai" => Ok(modules::workbuddy_ai_account::detect_executable()
            .map(|path| path.to_string_lossy().into_owned())),
        "windsurf" => Ok(modules::windsurf_instance::detect_and_save_windsurf_launch_path(force)),
        "kiro" => Ok(modules::kiro_instance::detect_and_save_kiro_launch_path(
            force,
        )),
        "cursor" => Ok(modules::cursor_instance::detect_and_save_cursor_launch_path(force)),
        "claude" => Ok(modules::claude_instance::detect_and_save_claude_launch_path(force)),
        "t3code" => Ok(modules::t3code_instance::detect_and_save_t3code_launch_path(force)),
        "orca" => Ok(modules::orca::detect_and_save_orca_launch_path(force)),
        "antigravity" | "antigravity_ide" | "antigravity_legacy" | "codex" | "zed" | "vscode"
        | "codebuddy" | "codebuddy_cn" | "qoder" | "qoder_cn" | "zcode" | "trae" | "trae_solo"
        | "trae_cn" | "trae_solo_cn" | "opencode" | "workbuddy" | "minimaxcode" | "minimax_code" => {
            Ok(modules::process::detect_and_save_app_path(app.as_str(), force))
        }
        _ => Err("未知应用类型".to_string()),
    }
}

#[tauri::command]
pub async fn launch_opencode_current() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        let config = config::get_user_config();
        modules::process::start_opencode_with_path(Some(&config.opencode_app_path))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn scan_claude_desktop_launch_targets(
    scan_roots: Option<String>,
) -> Result<Vec<modules::claude_instance::ClaudeDesktopLaunchCandidate>, String> {
    #[cfg(target_os = "windows")]
    {
        let _ = scan_roots;
        let task = tauri::async_runtime::spawn_blocking(|| {
            modules::process::scan_app_launch_targets("claude", None)
        });
        let candidates = match tokio::time::timeout(Duration::from_secs(2), task).await {
            Ok(Ok(result)) => result?,
            Ok(Err(error)) => return Err(format!("检测运行中的 Claude 任务失败: {error}")),
            Err(_) => return Err("检测运行中的 Claude 超时，请重试".to_string()),
        };
        return Ok(candidates
            .into_iter()
            .map(
                |candidate| modules::claude_instance::ClaudeDesktopLaunchCandidate {
                    target_type: candidate.target_type,
                    label: candidate.label,
                    target: candidate.target,
                    source: candidate.source,
                    supports_multi_instance: candidate.supports_multi_instance,
                },
            )
            .collect());
    }

    #[cfg(not(target_os = "windows"))]
    {
        let roots = scan_roots
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        Ok(modules::claude_instance::scan_claude_desktop_launch_targets(roots))
    }
}

#[tauri::command]
pub async fn scan_app_launch_targets(
    app: String,
    scan_roots: Option<String>,
) -> Result<Vec<modules::process::AppLaunchCandidate>, String> {
    match app.as_str() {
        "antigravity" | "antigravity_ide" | "antigravity_legacy" | "codex" | "claude"
        | "vscode" | "windsurf" | "kiro" | "cursor" | "codebuddy" | "codebuddy_cn" | "qoder"
        | "qoder_cn" | "zcode" | "trae" | "trae_solo"
        | "trae_cn" | "trae_solo_cn" | "workbuddy" | "zed"
        | "opencode" | "minimaxcode" | "minimax_code" | "workbuddy_ai" | "t3code" | "orca" => {}
        _ => return Err("未知应用类型".to_string()),
    }
    let _ = scan_roots;

    let task = tauri::async_runtime::spawn_blocking(move || {
        modules::process::scan_app_launch_targets(app.as_str(), None)
    });
    match tokio::time::timeout(Duration::from_secs(2), task).await {
        Ok(Ok(result)) => result,
        Ok(Err(error)) => Err(format!("检测运行中的应用任务失败: {error}")),
        Err(_) => Err("检测运行中的应用超时，请重试".to_string()),
    }
}

#[tauri::command]
pub async fn get_antigravity_installed_version_info(
    target: Option<String>,
    scan_mode: Option<String>,
) -> Result<Option<AntigravityInstalledVersionInfo>, String> {
    let scan_mode = normalize_antigravity_version_scan_mode(scan_mode.as_deref());
    let timeout_ms = match scan_mode {
        AntigravityVersionScanMode::Quick => ANTIGRAVITY_VERSION_BADGE_TIMEOUT_MS,
        AntigravityVersionScanMode::Full => ANTIGRAVITY_VERSION_FULL_SCAN_TIMEOUT_MS,
    };
    let target_for_task = target.clone();

    let task = tauri::async_runtime::spawn_blocking(move || match scan_mode {
        AntigravityVersionScanMode::Quick => {
            resolve_antigravity_installed_version_info_quick_for_target(target_for_task.as_deref())
        }
        AntigravityVersionScanMode::Full => {
            resolve_antigravity_installed_version_info_for_target(target_for_task.as_deref())
        }
    });

    match tokio::time::timeout(Duration::from_millis(timeout_ms), task).await {
        Ok(Ok(result)) => Ok(result),
        Ok(Err(error)) => Err(format!("Antigravity 版本检测任务失败: {}", error)),
        Err(_) => Ok(None),
    }
}

/// 通知插件关闭/开启唤醒功能（互斥）
#[tauri::command]
pub fn set_wakeup_override(enabled: bool) -> Result<(), String> {
    websocket::broadcast_wakeup_override(enabled);
    Ok(())
}

/// 执行窗口关闭操作
/// action: "minimize" | "quit"
/// remember: 是否记住选择
#[tauri::command]
pub fn handle_window_close(
    window: tauri::Window,
    action: String,
    remember: bool,
) -> Result<(), String> {
    modules::logger::log_info(&format!(
        "[Window] 用户选择: action={}, remember={}",
        action, remember
    ));

    // 如果需要记住选择，更新配置
    if remember {
        let close_behavior = match action.as_str() {
            "minimize" => CloseWindowBehavior::Minimize,
            "quit" => CloseWindowBehavior::Quit,
            _ => CloseWindowBehavior::Ask,
        };
        config::patch_user_config(move |current| {
            current.close_behavior = close_behavior;
            Ok(())
        })?;
        modules::logger::log_info(&format!("[Window] 已保存关闭行为设置: {}", action));
    }

    // 执行操作
    match action.as_str() {
        "minimize" => {
            let config = config::get_user_config();
            crate::minimize_or_hide_main_window_on_close(&window, &config)?;
        }
        "quit" => {
            modules::floating_card_window::request_app_exit();
            window.app_handle().exit(0);
        }
        _ => {
            return Err("无效的操作".to_string());
        }
    }

    Ok(())
}

#[tauri::command]
pub fn main_window_take_pending_navigation() -> Result<Option<String>, String> {
    modules::floating_card_window::take_pending_main_window_navigation()
}

#[tauri::command]
pub fn show_floating_card_window(app: tauri::AppHandle) -> Result<(), String> {
    modules::floating_card_window::show_floating_card_window(&app, true)
}

#[tauri::command]
pub fn show_instance_floating_card_window(
    app: tauri::AppHandle,
    context: modules::floating_card_window::FloatingCardInstanceContext,
) -> Result<(), String> {
    modules::floating_card_window::show_instance_floating_card_window(&app, context, true)
}

#[tauri::command]
pub fn get_floating_card_context(
    window_label: String,
) -> Result<Option<modules::floating_card_window::FloatingCardInstanceContext>, String> {
    modules::floating_card_window::get_floating_card_context(&window_label)
}

#[tauri::command]
pub fn hide_floating_card_window(app: tauri::AppHandle) -> Result<(), String> {
    modules::floating_card_window::hide_floating_card_window(&app, false)
}

#[tauri::command]
pub fn hide_current_floating_card_window(window: tauri::Window) -> Result<(), String> {
    window.hide().map_err(|err| err.to_string())
}

#[tauri::command]
pub fn set_floating_card_always_on_top(
    app: tauri::AppHandle,
    always_on_top: bool,
) -> Result<(), String> {
    config::patch_user_config(|current| {
        current.floating_card_always_on_top = always_on_top;
        Ok(())
    })?;
    modules::floating_card_window::apply_floating_card_always_on_top(&app)
}

#[tauri::command]
pub fn set_current_floating_card_window_always_on_top(
    window: tauri::Window,
    always_on_top: bool,
) -> Result<(), String> {
    window
        .set_always_on_top(always_on_top)
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn set_floating_card_confirm_on_close(confirm_on_close: bool) -> Result<(), String> {
    config::patch_user_config(|current| {
        current.floating_card_confirm_on_close = confirm_on_close;
        Ok(())
    })?;
    Ok(())
}

#[tauri::command]
pub async fn update_floating_card_appearance(
    app: tauri::AppHandle,
    minimal: Option<bool>,
    background_opacity: Option<f64>,
) -> Result<modules::floating_card_window::FloatingCardAppearance, String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    static SAVING: AtomicBool = AtomicBool::new(false);
    if SAVING.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return Err("common.configSaveTimeout".into());
    }
    struct SaveGuard;
    impl Drop for SaveGuard { fn drop(&mut self) { SAVING.store(false, Ordering::Release); } }
    let task = tauri::async_runtime::spawn_blocking(move || {
        let _save_guard = SaveGuard;
        let updated = config::patch_user_config(|current| {
            if let Some(value) = minimal { current.floating_card_minimal = value; }
            if let Some(value) = background_opacity {
                current.floating_card_background_opacity = config::normalize_floating_card_background_opacity(value);
            }
            Ok(())
        })?;
        let appearance = modules::floating_card_window::FloatingCardAppearance::from(&updated);
        use tauri::Emitter;
        // Notify even if a slow disk completes after the caller's timeout.
        if let Err(err) = app.emit(modules::floating_card_window::FLOATING_CARD_APPEARANCE_CHANGED_EVENT, &appearance) {
            modules::logger::log_warn(&format!("[FloatingCard] 外观更新通知失败: {}", err));
        }
        Ok::<_, String>(appearance)
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), task).await
        .map_err(|_| "common.configSaveTimeout".to_string())?
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub fn resize_current_floating_card_window(window: tauri::Window, height: f64) -> Result<(), String> {
    modules::floating_card_window::resize_floating_card_window(&window, height)
}

#[tauri::command]
pub fn save_floating_card_position(x: i32, y: i32) -> Result<(), String> {
    config::patch_user_config(|current| {
        current.floating_card_position_x = Some(x);
        current.floating_card_position_y = Some(y);
        Ok(())
    })?;
    Ok(())
}

/// Must run window recreate on the UI/main thread. Sync invoke handlers run on a
/// worker pool; building a WebView there hangs on Windows after tray destroy.
#[tauri::command]
pub async fn show_main_window_and_navigate(
    app: tauri::AppHandle,
    page: String,
) -> Result<(), String> {
    modules::floating_card_window::show_main_window_and_navigate_async(app, page).await
}

#[tauri::command]
pub fn external_import_take_pending(
) -> Option<modules::external_import::ExternalProviderImportPayload> {
    modules::external_import::take_pending_external_import()
}

#[tauri::command]
pub async fn external_import_fetch_import_url(import_url: String) -> Result<String, String> {
    let import_url = import_url.trim();
    if import_url.is_empty() {
        return Err("导入包地址为空".to_string());
    }

    let parsed = Url::parse(import_url).map_err(|err| format!("导入包地址无效: {}", err))?;
    if !matches!(parsed.scheme(), "https" | "http") {
        return Err("导入包地址仅支持 http/https".to_string());
    }

    let response = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|err| format!("创建网络客户端失败: {}", err))?
        .get(parsed)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
        .map_err(|err| format!("拉取导入包失败: {}", err.without_url()))?;

    read_import_bundle(response).await
}

const MAX_IMPORT_BUNDLE_BYTES: usize = 8 * 1024 * 1024;

async fn read_import_bundle(mut response: reqwest::Response) -> Result<String, String> {
    let status = response.status();
    if !status.is_success() {
        return Err(format!("拉取导入包失败: HTTP {}", status.as_u16()));
    }

    // Enforce the existing limit on decoded bytes as they arrive, including
    // compressed and chunked responses without a trustworthy Content-Length.
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|err| format!("读取导入包失败: {}", err.without_url()))?
    {
        if chunk.len() > MAX_IMPORT_BUNDLE_BYTES - bytes.len() {
            return Err("导入包过大".to_string());
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).map_err(|_| "导入包不是有效 UTF-8 文本".to_string())
}

#[cfg(test)]
mod import_bundle_tests {
    use super::{read_import_bundle, MAX_IMPORT_BUNDLE_BYTES};
    use futures::stream;

    #[tokio::test]
    async fn accepts_the_exact_limit_and_utf8_split_between_chunks() {
        let body = reqwest::Body::wrap_stream(stream::iter([
            Ok::<_, std::io::Error>(vec![b'a'; MAX_IMPORT_BUNDLE_BYTES - 3]),
            Ok(vec![0xe4]),
            Ok(vec![0xb8, 0xad]),
        ]));
        let data = read_import_bundle(axum::http::Response::new(body).into())
            .await
            .unwrap();
        assert_eq!(data.len(), MAX_IMPORT_BUNDLE_BYTES);
        assert!(data.ends_with('中'));
    }

    #[tokio::test]
    async fn stops_at_the_first_excess_byte_without_waiting_for_the_rest() {
        use futures::StreamExt;
        let prefix = stream::iter([
            Ok::<_, std::io::Error>(vec![b'a'; MAX_IMPORT_BUNDLE_BYTES]),
            Ok(vec![b'b']),
        ]);
        let body = reqwest::Body::wrap_stream(prefix.chain(stream::once(async {
            panic!("oversized response was read past the limit")
        })));
        let result = read_import_bundle(axum::http::Response::new(body).into()).await;
        assert_eq!(result.unwrap_err(), "导入包过大");
        let bad = axum::http::Response::new(reqwest::Body::from(vec![0xff]));
        assert!(read_import_bundle(bad.into())
            .await
            .unwrap_err()
            .contains("UTF-8"));
    }
}

/// 打开指定文件夹（如不存在则创建）
#[tauri::command]
pub async fn open_folder(path: String) -> Result<(), String> {
    let folder_path = std::path::Path::new(&path);

    // 如果目录不存在则创建
    if !folder_path.exists() {
        std::fs::create_dir_all(folder_path).map_err(|e| format!("创建文件夹失败: {}", e))?;
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&path)
            .spawn()
            .map(crate::modules::process::background_child_pid)
            .map_err(|e| format!("打开文件夹失败: {}", e))?;
    }

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&path)
            .spawn()
            .map(crate::modules::process::background_child_pid)
            .map_err(|e| format!("打开文件夹失败: {}", e))?;
    }

    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&path)
            .spawn()
            .map(crate::modules::process::background_child_pid)
            .map_err(|e| format!("打开文件夹失败: {}", e))?;
    }

    Ok(())
}

/// 删除损坏的文件（会先备份）
#[tauri::command]
pub async fn delete_corrupted_file(path: String) -> Result<(), String> {
    let file_path = std::path::Path::new(&path);

    if !file_path.exists() {
        // 文件不存在，直接返回成功
        return Ok(());
    }

    // 创建备份文件名
    let timestamp = chrono::Utc::now().timestamp();
    let backup_name = format!("{}.corrupted.{}", path, timestamp);

    // 备份文件
    std::fs::rename(&path, &backup_name).map_err(|e| format!("备份损坏文件失败: {}", e))?;

    modules::logger::log_info(&format!(
        "已备份并删除损坏文件: {} -> {}",
        path, backup_name
    ));

    Ok(())
}

#[tauri::command]
pub async fn load_user_memory(
    legacy: Option<modules::user_memory::UserMemory>,
) -> Result<modules::user_memory::UserMemory, String> {
    tauri::async_runtime::spawn_blocking(move || modules::user_memory::load_user_memory(legacy))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn mark_user_memory_dismissed(id: String) -> Result<modules::user_memory::UserMemory, String> {
    tauri::async_runtime::spawn_blocking(move || modules::user_memory::mark_user_memory_dismissed(&id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn save_user_memory_list(
    id: String,
    items: Vec<String>,
) -> Result<modules::user_memory::UserMemory, String> {
    tauri::async_runtime::spawn_blocking(move || modules::user_memory::save_user_memory_list(&id, items))
        .await
        .map_err(|error| error.to_string())?
}

/// 返回操作系统真实时区相对 UTC 的偏移（分钟），如 `+08:00` -> `480`。
///
/// WebView 的 `Intl` 默认时区在部分环境会解析成 `UTC`，且部分 webview 的 ICU
/// 时区库无法解析 IANA 名称（如 `Asia/Shanghai`）而再次静默回退 UTC，导致时间
/// 偏移 N 小时。因此直接由 Rust 侧用 `chrono::Local` 读取 OS 真实偏移（与日志
/// 本地时间一致），前端以 `UTC + offset` 方式渲染，彻底绕开 webview 时区库。
/// ponytail: 仅在启动时取一次并缓存到前端，单一事实源；DST 边界的极旧时间戳
/// 可能偏差 1 小时（用“当前”偏移近似），对“最近切换时间”无影响。
#[tauri::command]
pub fn get_local_timezone() -> i64 {
    chrono::Local::now().offset().local_minus_utc() as i64 / 60
}

#[tauri::command]
pub async fn sync_main_window_theme(
    app: tauri::AppHandle,
    is_dark: bool,
    background_color: Option<String>,
) -> Result<(), String> {
    let appearance =
        modules::main_window_theme::update_saved_appearance(is_dark, background_color.as_deref());
    #[cfg(target_os = "windows")]
    {
        use tauri::Manager;
        let app_for_task = app.clone();
        app.run_on_main_thread(move || {
            if let Some(main) = app_for_task.get_webview_window("main") {
                modules::main_window_theme::apply_appearance_to_window(&main, appearance);
            }
        })
        .map_err(|err| format!("同步主窗口主题失败: {}", err))?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, appearance);
    }
    Ok(())
}
