use std::collections::BTreeMap;
use tauri::AppHandle;

fn resolve_provider_current_account_id(platform: &str) -> Result<Option<String>, String> {
    match platform {
        "windsurf" => {
            let accounts = crate::modules::windsurf_account::list_accounts();
            Ok(crate::modules::windsurf_account::resolve_current_account_id(&accounts))
        }
        "kiro" => {
            let accounts = crate::modules::kiro_account::list_accounts();
            Ok(crate::modules::kiro_account::resolve_current_account_id(
                &accounts,
            ))
        }
        "cursor" => {
            let accounts = crate::modules::cursor_account::list_accounts();
            Ok(crate::modules::cursor_account::resolve_current_account_id(
                &accounts,
            ))
        }
        "codebuddy" => {
            let accounts = crate::modules::codebuddy_account::list_accounts();
            Ok(crate::modules::codebuddy_account::resolve_current_account_id(&accounts))
        }
        "codebuddy_cn" | "codebuddy-cn" => {
            let accounts = crate::modules::codebuddy_cn_account::list_accounts();
            Ok(crate::modules::codebuddy_cn_account::resolve_current_account_id(&accounts))
        }
        "qoder" => crate::modules::qoder_account::reconcile_current_account(),
        // The CN clients keep their state in their own stores, so the current account
        // is whatever the app recorded; reconciliation would need a live client read.
        "qoder_cn" => crate::modules::provider_current_state::get_current_account_id("qoder_cn"),
        "trae" | "trae_solo" | "trae-solo" | "trae_cn" | "trae-cn" | "trae_solo_cn"
        | "trae-solo-cn" => {
            let platform = crate::modules::trae_account::TraePlatformKind::parse(Some(platform))?;
            let accounts = crate::modules::trae_account::list_accounts();
            Ok(
                crate::modules::trae_account::resolve_current_account_id_for_platform(
                    &accounts, platform,
                ),
            )
        }
        "workbuddy_ai" => crate::modules::workbuddy_ai_account::current_id(),
        "workbuddy" => {
            let accounts = crate::modules::workbuddy_account::list_accounts();
            Ok(crate::modules::workbuddy_account::resolve_current_account_id(&accounts))
        }
        "minimaxcode" => {
            let accounts = crate::modules::minimax_code_account::list_accounts();
            Ok(crate::modules::minimax_code_account::resolve_current_account_id(&accounts))
        }
        "github_copilot" | "github-copilot" | "ghcp" => {
            let accounts = crate::modules::github_copilot_account::list_accounts();
            Ok(crate::modules::github_copilot_account::resolve_current_account_id(&accounts))
        }
        "zed" => Ok(crate::modules::zed_account::resolve_current_account_id()),
        other => Err(format!("不支持的平台: {}", other)),
    }
}

#[tauri::command]
pub async fn get_provider_current_account_id(
    app: AppHandle,
    platform: String,
) -> Result<Option<String>, String> {
    if platform.trim() == "workbuddy_ai" {
        return tauri::async_runtime::spawn_blocking(crate::modules::workbuddy_ai_account::current_id)
            .await
            .map_err(|error| error.to_string())?;
    }
    let current_account_id = match platform.trim() {
        #[cfg(target_os = "macos")]
        "gemini_desktop" | "gemini-desktop" => {
            super::gemini_desktop_accounts::get_current_gemini_desktop_account_id().await?
        }
        "qoder" => {
            tauri::async_runtime::spawn_blocking(crate::modules::qoder_account::reconcile_current_account)
                .await.map_err(|error| error.to_string())??
        }
        platform => resolve_provider_current_account_id(platform)?,
    };
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(current_account_id)
}

#[derive(serde::Serialize)]
pub struct TraeCurrentAccount {
    id: String,
    email: String,
}

fn resolve_trae_current_accounts(
    platforms: Vec<String>,
) -> Result<BTreeMap<String, Option<TraeCurrentAccount>>, String> {
    use crate::modules::trae_account::{self, TraePlatformKind};

    let mut targets = BTreeMap::new();
    for value in platforms {
        let platform = TraePlatformKind::parse(Some(&value))?;
        targets.insert(platform.provider_key(), platform);
    }
    if targets.is_empty() {
        return Ok(BTreeMap::new());
    }
    Ok(trae_account::read_current_accounts_for_platforms(targets.into_values())?
        .into_iter()
        .map(|(key, account)| {
            (key, account.map(|account| TraeCurrentAccount {
                id: account.id,
                email: account.email,
            }))
        })
        .collect())
}

#[tauri::command]
pub async fn get_trae_current_accounts(
    platforms: Vec<String>,
) -> Result<BTreeMap<String, Option<TraeCurrentAccount>>, String> {
    tauri::async_runtime::spawn_blocking(move || resolve_trae_current_accounts(platforms))
        .await
        .map_err(|error| error.to_string())?
}
