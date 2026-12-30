//! Local prerequisites only. Never send account credentials or contact a model.
use super::workbuddy_delegate_runtime::discover_cli;
use crate::modules::codex_local_access::AcpLaunchPlatform as Platform;
use tauri::Emitter;

pub(crate) fn issue(code: &str) -> Option<Platform> {
    match code {
        "workbuddy_cli_unavailable" | "workbuddy_delegate_unsupported" => Some(Platform::Workbuddy),
        "antigravity_acp_cli_missing"
        | "antigravity_acp_cli_unavailable"
        | "antigravity_acp_http_required" => Some(Platform::Antigravity),
        _ => None,
    }
}

pub(super) fn message(platform: Platform) -> String {
    let key = match platform {
        Platform::Workbuddy => "acpRuntime.workbuddy",
        Platform::Antigravity => "acpRuntime.antigravity",
    };
    crate::modules::i18n::translate(
        &crate::modules::config::get_user_config().language,
        key,
        &[],
    )
}

async fn check(platform: Platform, force: bool) -> Result<bool, String> {
    match platform {
        Platform::Workbuddy => tokio::task::spawn_blocking(|| {
            match super::workbuddy_cli::configured() {
                Ok(false) => Ok(discover_cli().is_ok()),
                Ok(true) => Ok(true),
                // The API view displays a CLI-specific setup warning. Do
                // not offer the unrelated desktop installer on startup.
                Err(_) => Err("WORKBUDDY_STANDALONE_CLI_SETUP_FAILED".to_string()),
            }
        })
            .await
            .map_err(|error| error.to_string())?,
        Platform::Antigravity => {
            let status = crate::modules::antigravity_cli_install::status(force).await;
            match status.state.as_str() {
                "ready" => Ok(true),
                "missing" | "outdated" => Ok(false),
                _ => Err("ACP_RUNTIME_CHECK_FAILED".into()),
            }
        }
    }
}

#[tauri::command]
pub async fn codex_acp_runtime_ready(platform: Platform, force: bool) -> Result<bool, String> {
    let ready = check(platform, force).await?;
    if ready && force {
        super::acp_activity::clear_unavailable(platform.name());
    }
    Ok(ready)
}

pub(crate) fn open_help(platform: Platform, focus: bool) {
    let Some(app) = crate::get_app_handle().cloned() else {
        return;
    };
    let app_name = match platform {
        Platform::Workbuddy => "workbuddy",
        Platform::Antigravity => "antigravity_cli",
    };
    let window = app.clone();
    let _ = app.run_on_main_thread(move || {
        if focus {
            let _ = crate::modules::floating_card_window::show_main_window(&window);
        }
        let _ = window.emit_to(
            "main",
            "app:path_missing",
            serde_json::json!({
                "app": app_name, "retry": {"kind":"configure"}, "acpRuntime":platform.slug()
            }),
        );
    });
}

// Launching Codex or a listener must not wait on a version probe. A failure
// to obtain the version is not evidence that the installation is missing.
pub(crate) fn check_on_launch(platform: Platform) {
    if crate::get_app_handle().is_none() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        match check(platform, false).await {
            Ok(false) => open_help(platform, false),
            Err(error) => crate::modules::logger::log_warn(&format!(
                "[Codex ACP] {} dependency check inconclusive: {error}",
                platform.name()
            )),
            Ok(true) => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn acp_runtime_never_treats_authorization_quota_or_model_failures_as_missing_cli() {
        for code in [
            "antigravity_acp_authentication_required",
            "acp_pool_member_rejected",
            "acp_model_unavailable",
            "workbuddy_tool_choice_unsupported",
            "workbuddy_profile_unavailable",
        ] {
            assert_eq!(issue(code), None);
        }
        for code in [
            "workbuddy_cli_unavailable",
            "workbuddy_delegate_unsupported",
        ] {
            assert_eq!(issue(code), Some(Platform::Workbuddy));
        }
        for code in [
            "antigravity_acp_cli_missing",
            "antigravity_acp_cli_unavailable",
            "antigravity_acp_http_required",
        ] {
            assert_eq!(issue(code), Some(Platform::Antigravity));
        }
    }
}
