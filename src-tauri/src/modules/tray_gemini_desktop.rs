use chrono::{Local, TimeZone};
use tauri::{AppHandle, Emitter};

use crate::models::gemini_desktop::{GeminiDesktopAccount, GeminiUsageWindow};

use super::{gemini_desktop_account::Store, i18n, logger};

pub(super) fn emit_accounts_changed(app: &AppHandle, reason: &str) {
    let _ = app.emit(
        "accounts:changed",
        serde_json::json!({
            "platformId": super::tray_layout::PLATFORM_GEMINI_DESKTOP,
            "reason": reason,
        }),
    );
}

pub(super) fn accounts() -> (Vec<GeminiDesktopAccount>, Option<String>) {
    match Store::open().and_then(|store| store.index()) {
        Ok(index) => {
            let mut accounts: Vec<_> = index.accounts.into_values().map(|row| row.view).collect();
            accounts.sort_by(|left, right| {
                right
                    .last_used_at
                    .unwrap_or(right.created_at)
                    .cmp(&left.last_used_at.unwrap_or(left.created_at))
                    .then_with(|| left.id.cmp(&right.id))
            });
            (accounts, index.current_account_id)
        }
        Err(error) => {
            logger::log_warn(&format!("[Tray][Gemini] {error}"));
            (Vec::new(), None)
        }
    }
}

pub(super) fn account_name(account: &GeminiDesktopAccount) -> &str {
    [
        account.email.as_deref(),
        account.display_name.as_deref(),
        account.user_alias.as_deref(),
    ]
    .into_iter()
    .flatten()
    .find(|name| !name.trim().is_empty())
    .unwrap_or(&account.id)
}

pub(super) fn plan(account: &GeminiDesktopAccount) -> Option<&str> {
    account
        .plan_tier
        .as_deref()
        .filter(|plan| !plan.trim().is_empty())
}

pub(super) struct UsageRow {
    pub label: String,
    pub value: String,
    pub remaining_percent: Option<i32>,
    pub reset: Option<String>,
}

pub(super) fn usage_rows(account: &GeminiDesktopAccount, lang: &str) -> Vec<UsageRow> {
    let Some(usage) = account.usage.as_ref().filter(|usage| usage.status == "ok") else {
        return Vec::new();
    };
    let windows = [
        (&usage.five_hour, "geminiDesktop.fiveHour", "%H:%M"),
        (&usage.weekly, "geminiDesktop.weekly", "%Y-%m-%d %H:%M"),
    ];
    let mut rows: Vec<_> = windows
        .into_iter()
        .filter_map(|(window, key, format)| {
            window
                .as_ref()
                .map(|window| window_row(lang, window, key, format))
        })
        .collect();
    if let Some(credits) = usage
        .overage_credits
        .as_ref()
        .and_then(|credits| credits.credits_remaining)
    {
        rows.push(UsageRow {
            label: i18n::translate(lang, "geminiDesktop.aiCredits", &[]),
            value: i18n::translate(
                lang,
                "geminiDesktop.remainingCredits",
                &[("credits", &credits.to_string())],
            ),
            remaining_percent: None,
            reset: None,
        });
    }
    rows
}

fn window_row(lang: &str, window: &GeminiUsageWindow, key: &str, format: &str) -> UsageRow {
    let pct_used = window
        .pct_used
        .filter(|value| value.is_finite())
        .map(|value| value.clamp(0.0, 100.0) as i32);
    let value = pct_used.map_or_else(
        || "—".to_owned(),
        |value| {
            i18n::translate(
                lang,
                "geminiDesktop.usedPercent",
                &[("percent", &value.to_string())],
            )
        },
    );
    let reset = window
        .refreshes_at
        .filter(|timestamp| *timestamp > 0)
        .and_then(|timestamp| Local.timestamp_opt(timestamp, 0).single())
        .map(|time| {
            i18n::translate(
                lang,
                "geminiDesktop.resetTime",
                &[("time", &time.format(format).to_string())],
            )
        });
    UsageRow {
        label: i18n::translate(lang, key, &[]),
        value,
        remaining_percent: pct_used.map(|used| 100 - used),
        reset,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::gemini_desktop::{GeminiOverageCredits, GeminiUsageSnapshot};

    #[test]
    fn gemini_desktop_tray_keeps_used_text_and_remaining_progress_distinct() {
        let account = GeminiDesktopAccount {
            usage: Some(GeminiUsageSnapshot {
                status: "ok".to_owned(),
                five_hour: Some(GeminiUsageWindow {
                    pct_used: Some(0.0),
                    refreshes_at: Some(1_800_000_000),
                    ..Default::default()
                }),
                weekly: Some(GeminiUsageWindow {
                    pct_used: Some(100.0),
                    ..Default::default()
                }),
                overage_credits: Some(GeminiOverageCredits {
                    credits_remaining: Some(0),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let rows = usage_rows(&account, "en");
        assert!(rows[0].value.contains("0%"));
        assert_eq!(rows[0].remaining_percent, Some(100));
        assert!(rows[0].reset.is_some());
        assert!(rows[1].value.contains("100%"));
        assert_eq!(rows[1].remaining_percent, Some(0));
        assert!(rows[2].value.contains('0'));
        assert_eq!(rows[2].remaining_percent, None);
    }
}
