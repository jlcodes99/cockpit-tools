//! Keep the first WKWebView out of macOS's concurrent login restoration.
//! A normal launch, an explicit reopen and a login item are not session restores.
use crate::modules::{app_lifecycle, diagnostics, floating_card_window, logger, main_window_state};
use std::time::Duration;
use tokio::{process::Command, sync::oneshot};
use tauri::{AppHandle, Manager, WebviewWindowBuilder};

const RESTORE_GRACE: Duration = Duration::from_secs(8);

fn is_restored(output: &[u8]) -> bool {
    output
        .split(|byte| *byte == b'\n')
        .any(|line| line.trim_ascii() == br#""LSModifierLaunchedForPersistence"=true"#)
}

pub(super) fn probe() -> oneshot::Receiver<bool> {
    let (tx, rx) = oneshot::channel();
    tauri::async_runtime::spawn(async move {
        let mut command = Command::new("/usr/bin/lsappinfo");
        command.args(["info", "-only", "LSModifierLaunchedForPersistence"])
            .arg(format!("#{}", std::process::id()))
            .kill_on_drop(true);
        let restored = match tokio::time::timeout(Duration::from_millis(500), command.output()).await {
            Ok(Ok(output)) if output.status.success() => is_restored(&output.stdout),
            _ => false,
        };
        let _ = tx.send(restored);
    });
    rx
}

pub(super) fn prepare(config: &mut tauri::Config, mut probe: oneshot::Receiver<bool>) -> Option<oneshot::Receiver<bool>> {
    // Normal launches usually finish the probe while Tauri loads configuration.
    // A pending lookup must never block the startup thread.
    match probe.try_recv() {
        Ok(false) | Err(oneshot::error::TryRecvError::Closed) => None,
        Ok(true) => {
            let (tx, rx) = oneshot::channel();
            let _ = tx.send(true);
            defer_main(config, true).then_some(rx)
        }
        Err(oneshot::error::TryRecvError::Empty) => defer_main(config, true).then_some(probe),
    }
}

fn defer_main(config: &mut tauri::Config, restored: bool) -> bool {
    let Some(main) = config.app.windows.iter_mut().find(|w| w.label == "main") else {
        return false;
    };
    if !restored || !main.create {
        return false;
    }
    // Tauri builds auto-created windows before calling setup.
    main.create = false;
    true
}

pub(super) fn schedule(app: &AppHandle, state: Option<main_window_state::MainWindowState>, probe: oneshot::Receiver<bool>) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let restored = probe.await.unwrap_or(false);
        if restored {
            logger::log_info("[Window] macOS 登录恢复，延后创建 WebView");
            tokio::time::sleep(RESTORE_GRACE).await;
        }
        let app = handle.clone();
        if let Err(err) = handle.run_on_main_thread(move || restore_windows(&app, state, restored)) {
            logger::log_error(&format!("[Window] 调度登录恢复失败: {err}"));
        }
    });
}

fn restore_windows(app: &AppHandle, state: Option<main_window_state::MainWindowState>, restored: bool) {
    // A Dock click, tray action or deep link can open the window early.
    // Never reopen a dismissed window or minimize one the user just opened.
    if app.get_webview_window("main").is_some() { diagnostics::start_frontend_ready_watchdog(); }
    if app_lifecycle::is_shutdown_started()
        || !should_create_main(
            app.get_webview_window("main").is_some(),
            floating_card_window::should_keep_alive_after_main_window_destroyed(),
        )
    {
        return;
    }
    let Some(main) = app.config().app.windows.iter().find(|w| w.label == "main") else {
        return;
    };
    diagnostics::start_frontend_ready_watchdog();
    match WebviewWindowBuilder::from_config(app, main).and_then(|b| if restored { b.focused(false).build() } else { b.build() }) {
        Ok(_) => crate::finish_main_window_startup(app, state),
        Err(err) => logger::log_error(&format!("[Window] 登录恢复创建主窗口失败: {err}")),
    }
    if app
        .get_webview_window(floating_card_window::FLOATING_CARD_WINDOW_LABEL)
        .is_none()
    {
        crate::show_startup_floating_card(app);
    }
}

fn should_create_main(open: bool, dismissed: bool) -> bool {
    !open && !dismissed
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::utils::config::WindowConfig;

    #[test]
    fn only_explicit_persistence_launches_are_deferred() {
        assert!(is_restored(b"\"LSModifierLaunchedForPersistence\"=true\n"));
        for info in [
            &b"\"LSModifierLaunchedForPersistence\"=[ NULL ] "[..],
            b"\"LSModifierLaunchedForPersistence\"=false",
            b"\"LSLaunchedAsLoginItem\"=true",
            b"",
        ] {
            assert!(!is_restored(info));
        }
    }

    #[test]
    fn preserve_window_config_and_respect_opt_out() {
        let mut config = tauri::Config::default();
        assert!(!defer_main(&mut config, true));
        config.app.windows = vec![
            WindowConfig {
                label: "floating-card".into(),
                create: false,
                ..Default::default()
            },
            WindowConfig {
                label: "main".into(),
                width: 1234.,
                create: true,
                ..Default::default()
            },
        ];
        assert!(!defer_main(&mut config, false));
        assert!(config.app.windows[1].create);
        assert!(defer_main(&mut config, true));
        assert!(!config.app.windows[0].create);
        assert!(!config.app.windows[1].create);
        assert_eq!(config.app.windows[1].width, 1234.);
        assert!(!defer_main(&mut config, true));
    }

    #[test]
    fn early_user_actions_win_over_the_timer() {
        assert!(should_create_main(false, false));
        assert!(!should_create_main(true, false));
        assert!(!should_create_main(true, true));
        assert!(!should_create_main(false, true));
    }
}
