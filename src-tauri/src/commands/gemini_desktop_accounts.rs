use tauri::AppHandle;

#[cfg(target_os = "windows")]
use crate::{
    models::gemini_desktop::GeminiWindowsLoginStartResponse,
    modules::gemini_desktop_windows_web as windows_web,
};
use crate::{
    models::gemini_desktop::{
        GeminiAccountNote, GeminiDesktopAccount, GeminiOAuthStartResponse, GeminiRecycledAccount,
    },
    modules::{
        gemini_desktop_account as accounts, gemini_desktop_notes as notes,
        gemini_desktop_oauth as oauth, gemini_desktop_recycle_bin as recycle,
    },
};

#[tauri::command]
pub async fn list_gemini_desktop_accounts() -> Result<Vec<GeminiDesktopAccount>, String> {
    accounts::blocking(|store| store.list()).await
}

#[tauri::command]
pub async fn get_current_gemini_desktop_account_id() -> Result<Option<String>, String> {
    accounts::blocking(|store| store.index().map(|index| index.current_account_id)).await
}

#[tauri::command]
pub async fn delete_gemini_desktop_account(
    app: AppHandle,
    account_id: String,
) -> Result<(), String> {
    delete_gemini_desktop_accounts(app, vec![account_id]).await
}

#[tauri::command]
pub async fn delete_gemini_desktop_accounts(
    app: AppHandle,
    account_ids: Vec<String>,
) -> Result<(), String> {
    let result =
        accounts::blocking(move |store| recycle::remove_accounts(&store, &account_ids)).await;
    let _ = crate::modules::tray::update_tray_menu(&app);
    result
}

#[tauri::command]
pub async fn update_gemini_desktop_account_tags(
    app: AppHandle,
    account_id: String,
    tags: Vec<String>,
) -> Result<GeminiDesktopAccount, String> {
    let tags = normalize_tags(tags);
    let result = accounts::blocking(move |store| {
        store.modify_summary(&account_id, |account| account.tags = tags)
    })
    .await;
    let _ = crate::modules::tray::update_tray_menu(&app);
    result
}

fn normalize_tags(tags: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    tags
        .into_iter()
        .map(|tag| tag.trim().to_owned())
        .filter(|tag| !tag.is_empty() && seen.insert(tag.clone()))
        .collect()
}

#[tauri::command]
pub async fn get_gemini_desktop_account_note(
    account_id: String,
) -> Result<GeminiAccountNote, String> {
    accounts::blocking(move |store| notes::read(&store, &account_id)).await
}

#[tauri::command]
pub async fn update_gemini_desktop_account_note(
    app: AppHandle,
    account_id: String,
    fields: GeminiAccountNote,
) -> Result<GeminiDesktopAccount, String> {
    let result = accounts::blocking(move |store| notes::save(&store, &account_id, fields)).await;
    let _ = crate::modules::tray::update_tray_menu(&app);
    result
}

#[tauri::command]
pub async fn gemini_desktop_oauth_start(
    target_account_id: Option<String>,
    login_hint: Option<String>,
) -> Result<GeminiOAuthStartResponse, String> {
    oauth::start(target_account_id, login_hint).await
}

#[tauri::command]
pub async fn gemini_desktop_oauth_peek() -> Result<Option<GeminiOAuthStartResponse>, String> {
    Ok(oauth::pending().await)
}

#[tauri::command]
pub async fn gemini_desktop_oauth_complete(
    app: AppHandle,
    login_id: String,
) -> Result<GeminiDesktopAccount, String> {
    let account = oauth::complete(&login_id).await?;
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(account)
}

#[tauri::command]
pub async fn gemini_desktop_oauth_submit_callback(
    login_id: String,
    callback_url_or_code: String,
) -> Result<(), String> {
    oauth::submit_callback(&login_id, &callback_url_or_code).await
}

#[tauri::command]
pub async fn gemini_desktop_oauth_cancel(login_id: Option<String>) -> Result<(), String> {
    match login_id.or(oauth::pending().await.map(|login| login.login_id)) {
        Some(login_id) => oauth::cancel(&login_id).await,
        None => Ok(()),
    }
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn gemini_desktop_windows_login_start(
    target_account_id: Option<String>,
) -> Result<GeminiWindowsLoginStartResponse, String> {
    windows_web::start_windows_login(target_account_id).await
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn gemini_desktop_windows_login_complete(
    app: AppHandle,
    login_id: String,
) -> Result<GeminiDesktopAccount, String> {
    let account = windows_web::complete_windows_login(&login_id).await?;
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(account)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn gemini_desktop_windows_login_cancel(login_id: Option<String>) -> Result<(), String> {
    windows_web::cancel_windows_login(login_id.as_deref()).await
}

#[tauri::command]
pub async fn refresh_gemini_desktop_account(
    app: AppHandle,
    account_id: String,
) -> Result<GeminiDesktopAccount, String> {
    let result = accounts::refresh(account_id).await;
    let _ = crate::modules::tray::update_tray_menu(&app);
    result
}

#[tauri::command]
pub async fn refresh_all_gemini_desktop_accounts(app: AppHandle) -> Result<usize, String> {
    static BATCH: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let _permit = BATCH
        .try_acquire()
        .map_err(|_| "GEMINI_REFRESH_BATCH_BUSY")?;
    let all = accounts::blocking(|store| store.list()).await?;
    let result = refresh_batch(all, accounts::refresh).await;
    let _ = crate::modules::tray::update_tray_menu(&app);
    result
}

async fn refresh_batch<F>(
    all: Vec<GeminiDesktopAccount>,
    mut refresh_account: impl FnMut(String) -> F,
) -> Result<usize, String>
where
    F: std::future::Future<Output = Result<GeminiDesktopAccount, String>>,
{
    let eligible = all
        .into_iter()
        .filter(|account| !account.pending_oauth && account.has_refresh_token);
    let mut succeeded = 0;
    let mut last_error = None;
    for account in eligible {
        match refresh_account(account.id).await {
            Ok(_) => succeeded += 1,
            Err(error) => last_error = Some(error),
        }
    }
    match (succeeded, last_error) {
        (0, Some(error)) => Err(error),
        (count, _) => Ok(count),
    }
}

#[tauri::command]
pub async fn list_gemini_desktop_recycled_accounts() -> Result<Vec<GeminiRecycledAccount>, String> {
    accounts::blocking(|store| recycle::list(&store)).await
}

#[tauri::command]
pub async fn restore_gemini_desktop_recycled_account(
    app: AppHandle,
    recycle_id: String,
) -> Result<GeminiDesktopAccount, String> {
    let result = accounts::blocking(move |store| recycle::restore(&store, &recycle_id)).await;
    let _ = crate::modules::tray::update_tray_menu(&app);
    result
}

#[tauri::command]
pub async fn delete_gemini_desktop_recycled_accounts(
    recycle_ids: Vec<String>,
) -> Result<(), String> {
    accounts::blocking(move |store| recycle::delete(&store, &recycle_ids)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::ready;

    fn account(id: &str, pending_oauth: bool, has_refresh_token: bool) -> GeminiDesktopAccount {
        GeminiDesktopAccount {
            id: id.to_owned(),
            pending_oauth,
            has_refresh_token,
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn batch_refresh_skips_ineligible_accounts_and_counts_partial_success() {
        let all = vec![
            account("fixture-first", false, true),
            account("fixture-failure", false, true),
            account("fixture-waiting", true, true),
            account("fixture-local-only", false, false),
            account("fixture-last", false, true),
        ];
        let mut requested = Vec::new();
        let count = refresh_batch(all, |id| {
            requested.push(id.clone());
            ready(if id == "fixture-failure" {
                Err("GEMINI_USAGE_NETWORK".into())
            } else {
                Ok(account(&id, false, true))
            })
        })
        .await
        .unwrap();
        assert_eq!(
            requested,
            ["fixture-first", "fixture-failure", "fixture-last"]
        );
        assert_eq!(count, 2);
    }

    #[tokio::test]
    async fn batch_refresh_distinguishes_an_empty_batch_from_a_failed_batch() {
        let count = refresh_batch(vec![account("fixture-waiting", true, false)], |_| {
            ready(Err("unexpected refresh".into()))
        })
        .await
        .unwrap();
        assert_eq!(count, 0);
        let error = refresh_batch(vec![account("fixture-error", false, true)], |_| {
            ready(Err("GEMINI_USAGE_AUTH_REQUIRED".into()))
        })
        .await
        .unwrap_err();
        assert_eq!(error, "GEMINI_USAGE_AUTH_REQUIRED");
    }

    #[test]
    fn account_metadata_normalization_preserves_useful_input_and_clears_whitespace() {
        let tags = normalize_tags(vec![
            " team ".into(),
            "team".into(),
            " ".into(),
            "个人".into(),
            " secondary ".into(),
            "个人 ".into(),
        ]);
        assert_eq!(tags, ["team", "个人", "secondary"]);
    }

    #[tokio::test]
    async fn oauth_command_roundtrip_reports_pending_and_rejects_replayed_input() {
        let started = gemini_desktop_oauth_start(None, Some("user@example.test".into()))
            .await
            .unwrap();
        assert_eq!(started.login_hint.as_deref(), Some("user@example.test"));
        assert_eq!(
            oauth::complete(&started.login_id).await.unwrap_err(),
            "GEMINI_OAUTH_CALLBACK_PENDING",
        );
        gemini_desktop_oauth_submit_callback(started.login_id.clone(), "fixture-code".into())
            .await
            .unwrap();
        assert_eq!(
            gemini_desktop_oauth_submit_callback(started.login_id.clone(), "duplicate".into())
                .await
                .unwrap_err(),
            "GEMINI_OAUTH_CALLBACK_ALREADY_RECEIVED",
        );
        gemini_desktop_oauth_cancel(Some(started.login_id.clone()))
            .await
            .unwrap();
        assert_eq!(
            oauth::complete(&started.login_id).await.unwrap_err(),
            "GEMINI_OAUTH_SESSION_EXPIRED",
        );
    }
}
