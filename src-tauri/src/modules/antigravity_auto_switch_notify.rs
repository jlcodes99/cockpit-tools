use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use super::{available_ai_credits, Account, AutoSwitchGroups, AutoSwitchTriggerContext};
use crate::modules::{i18n, logger};

const COOLDOWN: Duration = Duration::from_secs(10 * 60);
type SwitchCooldowns = HashMap<(String, String), Instant>;
static LAST_SENT: LazyLock<Mutex<SwitchCooldowns>> = LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AutoSwitchEvent<'a> {
    from_account_id: &'a str,
    from: &'a str,
    from_quota: String,
    to_account_id: &'a str,
    to: &'a str,
    to_quota: String,
}

fn quota_text(account: &Account, groups: &AutoSwitchGroups, show_credits: bool) -> String {
    if show_credits {
        if let Some(credits) = available_ai_credits(account).filter(|amount| amount.is_finite()) {
            return format!("{credits:.2}")
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned();
        }
    }

    groups
        .collect_quotas(account)
        .iter()
        .map(|group| group.percentage)
        .min()
        .map_or_else(|| "—".to_owned(), |percentage| format!("{percentage}%"))
}

fn reserve_notification(
    cooldowns: &mut SwitchCooldowns,
    from_id: &str,
    to_id: &str,
    now: Instant,
) -> bool {
    cooldowns.retain(|_, last_sent| now.duration_since(*last_sent) < COOLDOWN);
    match cooldowns.entry((from_id.to_owned(), to_id.to_owned())) {
        std::collections::hash_map::Entry::Occupied(_) => false,
        std::collections::hash_map::Entry::Vacant(entry) => {
            entry.insert(now);
            true
        }
    }
}

pub(super) fn dispatch(
    locale: &str,
    current: &Account,
    switched: &Account,
    groups: &AutoSwitchGroups,
    trigger: &AutoSwitchTriggerContext,
    restart_notice: Option<&str>,
) {
    if let Some(notice) = restart_notice {
        logger::log_warn(&format!(
            "[AutoSwitch] 凭据已切换，桌面端需要手动重启: from_id={}, to_id={}, rule={}, notice={notice}",
            current.id, switched.id, trigger.rule
        ));
    } else {
        logger::log_info(&format!(
            "[AutoSwitch] 自动切号成功: from_id={}, to_id={}, rule={}",
            current.id, switched.id, trigger.rule
        ));
    }
    let Some(app) = crate::get_app_handle() else {
        return;
    };
    let event = AutoSwitchEvent {
        from_account_id: &current.id,
        from: &current.email,
        from_quota: quota_text(current, groups, trigger.credits_triggered),
        to_account_id: &switched.id,
        to: &switched.email,
        to_quota: quota_text(switched, groups, trigger.credits_triggered),
    };
    if let Err(error) = app.emit("antigravity:auto-switched", &event) {
        logger::log_warn(&format!("[AutoSwitch] 广播切号事件失败: {error}"));
    }

    let should_send = restart_notice.is_some() || {
        let mut cooldowns = LAST_SENT.lock().unwrap_or_else(|error| error.into_inner());
        reserve_notification(&mut cooldowns, &current.id, &switched.id, Instant::now())
    };
    if should_send {
        let title = i18n::translate(locale, "accounts.autoSwitch.notificationTitle", &[]);
        let body = restart_notice.map(str::to_owned).unwrap_or_else(|| {
            i18n::translate(
                locale,
                "accounts.autoSwitch.notificationBody",
                &[
                    ("from", event.from),
                    ("fromQuota", &event.from_quota),
                    ("to", event.to),
                    ("toQuota", &event.to_quota),
                ],
            )
        });
        send_native_notification(app, title, body);
    }
}

#[cfg(not(target_os = "macos"))]
fn send_native_notification(app: &AppHandle, title: String, body: String) {
    use tauri_plugin_notification::NotificationExt;

    if let Err(error) = app.notification().builder().title(title).body(body).show() {
        logger::log_warn(&format!("[AutoSwitch] 原生通知发送失败: {error}"));
    }
}

#[cfg(target_os = "macos")]
fn send_native_notification(app: &AppHandle, title: String, body: String) {
    let bundle_identifier = app.config().identifier.clone();
    std::thread::spawn(move || {
        let mut notification = mac_notification_sys::Notification::new();
        notification
            .title(&title)
            .message(&body)
            .wait_for_click(false)
            .asynchronous(true);

        if let Err(error) = mac_notification_sys::set_application(&bundle_identifier) {
            logger::log_warn(&format!("[AutoSwitch] 设置通知应用标识失败: {error}"));
        }
        if let Err(error) = notification.send() {
            logger::log_warn(&format!("[AutoSwitch] 原生通知发送失败: {error}"));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{quota::CreditInfo, QuotaData, TokenData};

    fn sample_account() -> Account {
        Account::new(
            "current".into(),
            "current@example.test".into(),
            TokenData::new("access".into(), "refresh".into(), 3600, None, None, None),
        )
    }

    #[test]
    fn quota_text_uses_lowest_monitored_group_and_falls_back_when_unknown() {
        let groups = AutoSwitchGroups::legacy(
            super::super::default_auto_switch_groups()
                .into_iter()
                .filter(|group| matches!(group.id.as_str(), "g4_carbon" | "claude_45"))
                .collect(),
        );
        let mut account = sample_account();
        assert_eq!(quota_text(&account, &groups, false), "—");

        let mut quota = QuotaData::new();
        quota.add_model("gemini-4-carbon-high".into(), None, 95, String::new());
        quota.add_model("claude-opus-5-5".into(), None, 18, String::new());
        quota.add_model("gemini-3.8-flash".into(), None, 0, String::new());
        account.quota = Some(quota);
        assert_eq!(quota_text(&account, &groups, false), "18%");
        assert_eq!(quota_text(&account, &groups, true), "18%");

        account.quota.as_mut().unwrap().credits.push(CreditInfo {
            credit_type: "AI".into(),
            credit_amount: Some("1,250.50".into()),
            minimum_credit_amount_for_usage: None,
        });
        assert_eq!(quota_text(&account, &groups, true), "1250.5");
        assert_eq!(quota_text(&account, &groups, false), "18%");
    }

    #[test]
    fn repeated_switch_is_suppressed_until_ten_minutes_have_elapsed() {
        let mut cooldowns = SwitchCooldowns::new();
        let now = Instant::now();
        assert!(reserve_notification(&mut cooldowns, "a", "b", now));
        assert!(!reserve_notification(
            &mut cooldowns,
            "a",
            "b",
            now + COOLDOWN - Duration::from_millis(1),
        ));
        assert!(reserve_notification(
            &mut cooldowns,
            "a",
            "b",
            now + COOLDOWN,
        ));
    }

    #[test]
    fn different_targets_and_reverse_switches_use_independent_cooldowns() {
        let mut cooldowns = SwitchCooldowns::new();
        let now = Instant::now();
        assert!(reserve_notification(&mut cooldowns, "a", "b", now));
        assert!(reserve_notification(&mut cooldowns, "a", "c", now));
        assert!(reserve_notification(&mut cooldowns, "b", "a", now));
        assert!(!reserve_notification(&mut cooldowns, "a", "b", now));
    }
}
