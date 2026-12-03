const GEMINI_DESKTOP_REFRESH: &str = "platform:gemini_desktop:refresh";

fn build_gemini_desktop_display_info(lang: &str) -> AccountDisplayInfo {
    use super::tray_gemini_desktop as gemini;

    let (accounts, current_id) = gemini::accounts();
    let account = accounts
        .iter()
        .find(|account| Some(&account.id) == current_id.as_ref())
        .or_else(|| accounts.first());
    let Some(account) = account else {
        return AccountDisplayInfo {
            account: format!("📧 {}", get_text("not_logged_in", lang)),
            quota_lines: Vec::new(),
        };
    };
    let name = gemini::account_name(account);
    let account_label = match gemini::plan(account) {
        Some(plan) => format!("📧 {name} · {plan}"),
        None => format!("📧 {name}"),
    };
    let quota_lines = gemini::usage_rows(account, lang)
        .into_iter()
        .map(|row| match row.reset {
            Some(reset) => format!("{}: {} · {reset}", row.label, row.value),
            None => format!("{}: {}", row.label, row.value),
        })
        .collect();
    AccountDisplayInfo {
        account: account_label,
        quota_lines,
    }
}

fn spawn_gemini_desktop_tray_refresh(respect_disabled: bool) {
    let Some(app) = crate::get_app_handle().cloned() else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        if respect_disabled
            && !crate::modules::tray_layout::is_platform_enabled(
                crate::modules::tray_layout::PLATFORM_GEMINI_DESKTOP,
            )
        {
            return;
        }
        let result = crate::commands::gemini_desktop_accounts::refresh_all_gemini_desktop_accounts(
            app.clone(),
        )
        .await;
        super::tray_gemini_desktop::emit_accounts_changed(&app, "tray-refresh");
        if let Err(error) = result {
            logger::log_warn(&format!("[Tray][Gemini] {error}"));
        }
    });
}
