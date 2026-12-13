//! Render only display fields for accounts visible to this key. This path
//! performs no refreshes and never needs an account's credentials on the wire.
use super::{native_scoped_account_ids, CodexLocalAccessApiKey, CodexLocalAccessCollection};
use crate::models::codex_local_access::SwitchNoticeMode as Mode;
use crate::modules::{
    account, automation::workbuddy_credits, codex_account, i18n,
    t3code_provider_bindings as bindings, workbuddy_account,
};
use std::time::Duration;

pub(super) async fn render(
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    from: &str,
    to: &str,
    model: &str,
    reason: String,
) -> Option<String> {
    let mode = key
        .and_then(|k| k.switch_notice_mode)
        .unwrap_or(collection.switch_notice_mode);
    match mode {
        Mode::Off => return None,
        Mode::Simple => return Some(reason),
        _ => {}
    }
    let scope = native_scoped_account_ids(collection, key);
    if ![from, to].iter().all(|id| scope.iter().any(|v| v == id)) {
        return Some(reason);
    }
    let Ok(permit) = super::NATIVE_ACCOUNT_IO.clone().try_acquire_owned() else {
        return Some(reason);
    };
    let (from, to, model) = (from.to_owned(), to.to_owned(), model.to_owned());
    let job = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let lang = crate::modules::config::get_user_config().language;
        let before = read(&from, &model, &lang)?.format(mode, &lang)?;
        let after = read(&to, &model, &lang)?.format(mode, &lang)?;
        Some(format!("{before} → {after}"))
    });
    match tokio::time::timeout(Duration::from_millis(150), job).await {
        Ok(Ok(Some(details))) => Some(format!("[Cockpit] {reason}\n\n{details}")),
        _ => Some(reason),
    }
}

#[derive(Default)]
struct Details {
    email: String,
    plan: Option<String>,
    as_of: Option<i64>,
    quota: Vec<(String, Option<i64>)>,
}

fn time(value: i64) -> Option<String> {
    let seconds = if value > 1_000_000_000_000 {
        value / 1000
    } else {
        value
    };
    chrono::DateTime::from_timestamp(seconds, 0)
        .filter(|_| seconds > 0)
        .map(|v| {
            v.with_timezone(&chrono::Local)
                .format("%m-%d %H:%M %:z")
                .to_string()
        })
}

impl Details {
    fn format(&self, mode: Mode, lang: &str) -> Option<String> {
        let (name, domain) = self.email.trim().split_once('@')?;
        if name.is_empty()
            || domain.is_empty()
            || domain.contains('@')
            || self
                .email
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || c == '`')
        {
            return None;
        }
        let full = mode == Mode::Full;
        let address = if full {
            self.email.trim().to_owned()
        } else {
            let n = name.chars().count().saturating_sub(1).min(2);
            format!("{}***@{domain}", name.chars().take(n).collect::<String>())
        };
        let mut parts = vec![format!("`{address}`")];
        if full {
            if let Some(plan) = self
                .plan
                .as_deref()
                .filter(|s| !s.is_empty() && s.len() <= 64 && !s.contains(['\r', '\n', '`', '@']))
            {
                parts.push(plan.to_owned());
            }
        }
        if let Some(note) = self.quota_note(full, lang) {
            parts.push(note);
        }
        Some(parts.join(" · "))
    }

    fn quota_note(&self, full: bool, lang: &str) -> Option<String> {
        let mut parts = Vec::new();
        if let Some(stamp) = self.as_of.and_then(time).filter(|_| !self.quota.is_empty()) {
            for (label, reset) in &self.quota {
                let mut line = label.clone();
                if let Some(t) = reset
                    .filter(|t| full && *t > chrono::Utc::now().timestamp())
                    .and_then(time)
                {
                    line.push_str(" · ");
                    line.push_str(&i18n::translate(
                        lang,
                        "switchNotice.reset",
                        &[("time", &t)],
                    ));
                }
                parts.push(line);
            }
            parts.push(i18n::translate(
                lang,
                "switchNotice.saved",
                &[("time", &stamp)],
            ));
        }
        (!parts.is_empty()).then(|| parts.join(" · "))
    }
}

// The desktop displays the latest observation, with its time, next to the
// historical attempt. Load only for a failure or multiple routes.
pub(super) async fn add_usage_notes(
    attempts: &mut [crate::models::codex_local_access::CodexLocalAccessRequestAttempt],
) {
    use std::collections::{HashMap, HashSet};
    let keys: HashSet<_> = attempts
        .iter()
        .filter(|a| !a.account_id.is_empty())
        .map(|a| (a.account_id.clone(), a.model_id.clone()))
        .collect();
    if keys.is_empty() || (keys.len() == 1 && attempts.iter().all(|a| a.success)) {
        return;
    }
    let Ok(permit) = super::NATIVE_ACCOUNT_IO.clone().try_acquire_owned() else {
        return;
    };
    let task = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let lang = crate::modules::config::get_user_config().language;
        keys.into_iter()
            .filter_map(|(id, model)| {
                let note = read(&id, &model, &lang)?.quota_note(true, &lang)?;
                Some(((id, model), note))
            })
            .collect::<HashMap<_, _>>()
    });
    if let Ok(Ok(notes)) = tokio::time::timeout(Duration::from_millis(250), task).await {
        for a in attempts {
            a.account_quota_note = notes
                .get(&(a.account_id.clone(), a.model_id.clone()))
                .cloned();
        }
    }
}

fn read(id: &str, model: &str, lang: &str) -> Option<Details> {
    if id.contains(['/', '\\']) || matches!(id, "" | "." | "..") {
        return None;
    }
    if let Some(id) = id.strip_prefix("workbuddy-oauth:") {
        let source = workbuddy_account::load_account(id)?;
        let mut info = Details {
            plan: bindings::extensions::workbuddy_display_plan(&source),
            email: source.email.clone(),
            as_of: source.usage_updated_at,
            ..Default::default()
        };
        if source.quota_query_last_error.is_none() {
            let balance = workbuddy_credits::read(&source, super::now_ms());
            if let Some(v) = balance
                .remaining_credits
                .filter(|n| n.is_finite() && *n >= 0.0)
            {
                let reset = balance
                    .packages
                    .iter()
                    .find(|p| p.group == Some("planBase"))
                    .and_then(|p| p.reset_at_ms)
                    .map(|v| v / 1000);
                info.quota.push((
                    i18n::translate(
                        lang,
                        "switchNotice.credits",
                        &[("count", &format!("{v:.2}"))],
                    ),
                    reset,
                ));
            }
        }
        return Some(info);
    }
    if let Some(id) = id.strip_prefix("antigravity-oauth:") {
        let source = account::load_account(id).ok()?;
        let mut info = Details {
            email: source.email,
            plan: bindings::antigravity_plan(source.quota.as_ref()).map(str::to_owned),
            ..Default::default()
        };
        if let Some(q) = source.quota.filter(|q| {
            source.quota_error.is_none() && !q.quota_data_stale && !q.quota_summary_stale
        }) {
            info.as_of = Some(q.last_updated);
            let windows = super::acp_notice_windows(model);
            let mut add = |name: &str, value: i32, reset: &str| {
                if (name == model || windows.contains(&name))
                    && (0..=100).contains(&value)
                    && info.quota.len() < 2
                    && !info
                        .quota
                        .iter()
                        .any(|(label, _)| label.split_whitespace().next() == Some(name))
                {
                    let when = chrono::DateTime::parse_from_rfc3339(reset)
                        .ok()
                        .map(|v| v.timestamp());
                    info.quota.push((format!("{name} {value}%"), when));
                }
            };
            for g in q.quota_summary_groups.iter().flatten() {
                for w in &g.windows {
                    add(&w.id, w.percentage, &w.reset_time);
                }
            }
            for w in &q.models {
                add(&w.name, w.percentage, &w.reset_time);
            }
        }
        return Some(info);
    }
    let source = codex_account::load_account(id)?;
    // A provider key's display string can be an arbitrary label, not a mailbox.
    if source.is_api_key_auth() {
        return None;
    }
    let mut info = Details {
        email: source.email,
        plan: source.plan_type.or(source.auth_file_plan_type),
        as_of: source.usage_updated_at,
        ..Default::default()
    };
    if let Some(q) = source.quota.filter(|_| source.quota_error.is_none()) {
        for (present, minutes, value, reset) in [
            (
                q.hourly_window_present,
                q.hourly_window_minutes.unwrap_or(300),
                q.hourly_percentage,
                q.hourly_reset_time,
            ),
            (
                q.weekly_window_present,
                q.weekly_window_minutes.unwrap_or(10080),
                q.weekly_percentage,
                q.weekly_reset_time,
            ),
        ] {
            if present != Some(false) && minutes > 0 && (0..=100).contains(&value) {
                let label = if minutes % 1440 == 0 {
                    format!("{}d", minutes / 1440)
                } else if minutes % 60 == 0 {
                    format!("{}h", minutes / 60)
                } else {
                    format!("{minutes}m")
                };
                info.quota.push((format!("{label} {value}%"), reset));
            }
        }
    }
    Some(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_notice_masking_and_freshness() {
        let mut details = Details {
            email: "alice@example.invalid".into(),
            plan: Some("Pro".into()),
            quota: vec![("5h 77%".into(), Some(4_102_444_800))],
            as_of: Some(1_785_000_000),
        };
        let masked = details.format(Mode::Detailed, "zh-CN").unwrap();
        assert!(
            masked.contains("al***@example.invalid")
                && masked.contains("77%")
                && masked.contains("记录于")
        );
        assert!(!masked.contains("alice") && !masked.contains("Pro") && !masked.contains("重置"));
        let full = details.format(Mode::Full, "zh-CN").unwrap();
        assert!(full.contains("alice@") && full.contains("Pro") && full.contains("重置"));
        details.as_of = None;
        assert!(!details.format(Mode::Full, "zh-CN").unwrap().contains("77%"));
        details.email = "a@b.com".to_owned();
        assert!(!details.format(Mode::Detailed, "en").unwrap().contains("a@"));
    }

    #[tokio::test]
    async fn switch_notice_key_override_and_old_configuration() {
        let mut saved =
            serde_json::to_value(super::super::new_local_access_collection().unwrap()).unwrap();
        saved.as_object_mut().unwrap().remove("switchNoticeMode");
        let mut c: CodexLocalAccessCollection = serde_json::from_value(saved).unwrap();
        assert_eq!(c.switch_notice_mode, Mode::Simple);
        let mut key = super::super::build_local_access_api_key(None);
        c.switch_notice_mode = Mode::Off;
        let info = || "reason".to_owned();
        assert!(render(&c, Some(&key), "A", "B", "gpt", info())
            .await
            .is_none());
        key.switch_notice_mode = Some(Mode::Simple);
        assert_eq!(
            render(&c, Some(&key), "A", "B", "gpt", info()).await,
            Some(info())
        );
        c.switch_notice_mode = Mode::Full;
        key.switch_notice_mode = Some(Mode::Off);
        assert!(render(&c, Some(&key), "A", "B", "gpt", info())
            .await
            .is_none());
        key.switch_notice_mode = None;
        assert_eq!(
            render(&c, Some(&key), "unscoped", "B", "gpt", info()).await,
            Some(info())
        );
    }
}
