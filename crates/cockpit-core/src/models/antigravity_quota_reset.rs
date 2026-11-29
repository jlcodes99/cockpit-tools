use std::collections::HashMap;

use super::{ModelQuota, QuotaData, QuotaSummaryWindow};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowPeriod {
    FiveHour,
    Weekly,
    Other,
}

#[derive(Debug, Default, Clone, Copy)]
struct FamilyWeeklyState {
    active_exhausted: bool,
    expired_and_restored: bool,
}

fn parse_reset_time_ms(reset_time: &str) -> Option<i64> {
    let trimmed = reset_time.trim();
    if trimmed.is_empty() {
        return None;
    }
    chrono::DateTime::parse_from_rfc3339(trimmed)
        .ok()
        .map(|dt| dt.timestamp_millis())
}

fn is_expired_reset(reset_time: &str, now_ms: i64) -> bool {
    parse_reset_time_ms(reset_time).is_some_and(|reset_ms| reset_ms <= now_ms)
}

fn normalize_family_key(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "3p" | "claude" => "claude".to_string(),
        "gemini-carbon-wtu" | "gemini-carbon" | "carbon" => "carbon".to_string(),
        "gemini" => "gemini".to_string(),
        other => other.to_string(),
    }
}

fn resolve_window_period(id: &str, raw_period: &str) -> WindowPeriod {
    let period = raw_period.trim().to_ascii_lowercase();
    if period == "weekly" {
        return WindowPeriod::Weekly;
    }
    if period == "5h" {
        return WindowPeriod::FiveHour;
    }
    let lower_id = id.trim().to_ascii_lowercase();
    if lower_id.ends_with(":weekly") || lower_id.ends_with("-weekly") || lower_id == "weekly" {
        WindowPeriod::Weekly
    } else if lower_id.ends_with(":5h") || lower_id.ends_with("-5h") || lower_id == "5h" {
        WindowPeriod::FiveHour
    } else {
        WindowPeriod::Other
    }
}

fn classify_summary_bucket(raw_id: &str) -> Option<(String, WindowPeriod)> {
    let lower = raw_id.trim().to_ascii_lowercase();
    if lower.is_empty() || QuotaSummaryWindow::is_retired_argon(&lower) {
        return None;
    }
    match lower.as_str() {
        "3p-5h" | "claude:5h" => Some(("claude".to_string(), WindowPeriod::FiveHour)),
        "3p-weekly" | "claude:weekly" => Some(("claude".to_string(), WindowPeriod::Weekly)),
        "gemini-5h" | "gemini:5h" => Some(("gemini".to_string(), WindowPeriod::FiveHour)),
        "gemini-weekly" | "gemini:weekly" => Some(("gemini".to_string(), WindowPeriod::Weekly)),
        "carbon:weekly" | "gemini-carbon-wtu-weekly" => {
            Some(("carbon".to_string(), WindowPeriod::Weekly))
        }
        _ => {
            let period = resolve_window_period(&lower, "");
            if period == WindowPeriod::Other {
                return None;
            }
            let suffix = match period {
                WindowPeriod::Weekly => "weekly",
                WindowPeriod::FiveHour => "5h",
                WindowPeriod::Other => unreachable!(),
            };
            let prefix = lower
                .strip_suffix(suffix)
                .map(|part| part.trim_end_matches([':', '-']))
                .filter(|part| !part.is_empty())?;
            Some((normalize_family_key(prefix), period))
        }
    }
}

fn model_family_for_weekly_gating(raw_name: &str) -> Option<String> {
    let lower = raw_name.trim().to_ascii_lowercase();
    if lower.is_empty() || QuotaSummaryWindow::is_retired_argon(&lower) || lower.contains("argon") {
        return None;
    }
    if lower.contains("carbon") {
        return Some("carbon".to_string());
    }
    if lower.contains("claude") || lower.contains("gpt") || lower.starts_with("3p") {
        return Some("claude".to_string());
    }
    if lower.contains("gemini") {
        return Some("gemini".to_string());
    }
    None
}

fn pick_effective_reset<'a>(primary: &'a str, fallback: Option<&'a str>) -> &'a str {
    if !primary.trim().is_empty() {
        primary
    } else {
        fallback.unwrap_or("")
    }
}

fn record_weekly_observation(
    state: &mut FamilyWeeklyState,
    percentage: i32,
    summary_exhausted: Option<bool>,
    reset_time: &str,
    now_ms: i64,
) {
    if is_expired_reset(reset_time, now_ms) {
        state.expired_and_restored = true;
    } else if percentage <= 0 || summary_exhausted == Some(true) {
        state.active_exhausted = true;
    }
}

fn apply_bucket_reset(
    percentage: &mut i32,
    summary_exhausted: &mut Option<bool>,
    reset_time: &str,
    period: WindowPeriod,
    weekly_state: FamilyWeeklyState,
    now_ms: i64,
) {
    let expired = is_expired_reset(reset_time, now_ms);
    match period {
        WindowPeriod::Weekly => {
            if expired {
                *percentage = 100;
                *summary_exhausted = Some(false);
            }
        }
        WindowPeriod::FiveHour | WindowPeriod::Other => {
            if weekly_state.active_exhausted {
                if expired {
                    *percentage = 0;
                    *summary_exhausted = Some(true);
                }
                return;
            }
            let unblocked_by_weekly_reset = weekly_state.expired_and_restored
                && parse_reset_time_ms(reset_time).is_none()
                && (*percentage <= 0 || *summary_exhausted == Some(true));
            if expired || unblocked_by_weekly_reset {
                *percentage = 100;
                *summary_exhausted = Some(false);
            }
        }
    }
}

fn model_reset_lookup(models: &[ModelQuota]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for model in models {
        if !model.reset_time.trim().is_empty() {
            map.entry(model.name.trim().to_ascii_lowercase())
                .or_insert_with(|| model.reset_time.clone());
        }
    }
    map
}

impl QuotaData {
    /// Returns a view of this quota snapshot with any expired `reset_time`
    /// windows restored locally, respecting active exhausted weekly caps.
    pub fn effective_at(&self, now_ms: i64) -> Self {
        if self.is_forbidden {
            return self.clone();
        }

        let mut effective = self.clone();
        let model_resets = model_reset_lookup(&self.models);
        let mut summary_window_meta: HashMap<String, (String, WindowPeriod, String)> =
            HashMap::new();
        let mut weekly_states: HashMap<String, FamilyWeeklyState> = HashMap::new();

        if let Some(groups) = self.quota_summary_groups.as_ref() {
            for group in groups {
                for window in &group.windows {
                    if QuotaSummaryWindow::is_retired_argon(&window.id) {
                        continue;
                    }
                    let lower_id = window.id.trim().to_ascii_lowercase();
                    let family = normalize_family_key(window.group_key());
                    let period = resolve_window_period(&window.id, &window.period);
                    let resolved_reset = pick_effective_reset(
                        &window.reset_time,
                        model_resets.get(&lower_id).map(String::as_str),
                    )
                    .to_string();

                    if period == WindowPeriod::Weekly {
                        let entry = weekly_states.entry(family.clone()).or_default();
                        record_weekly_observation(
                            entry,
                            window.percentage,
                            window.summary_exhausted,
                            &resolved_reset,
                            now_ms,
                        );
                    }

                    summary_window_meta.insert(lower_id, (family, period, resolved_reset));
                }
            }
        }

        for model in &self.models {
            let lower_id = model.name.trim().to_ascii_lowercase();
            let classified = summary_window_meta
                .get(&lower_id)
                .map(|(family, period, reset)| (family.clone(), *period, reset.as_str()))
                .or_else(|| {
                    classify_summary_bucket(&model.name)
                        .map(|(family, period)| (family, period, ""))
                });
            let Some((family, WindowPeriod::Weekly, window_reset)) = classified else {
                continue;
            };
            let resolved_reset = pick_effective_reset(
                &model.reset_time,
                (!window_reset.is_empty()).then_some(window_reset),
            );
            let entry = weekly_states.entry(family).or_default();
            record_weekly_observation(
                entry,
                model.percentage,
                model.summary_exhausted,
                resolved_reset,
                now_ms,
            );
        }

        if let Some(groups) = effective.quota_summary_groups.as_mut() {
            for group in groups {
                for window in &mut group.windows {
                    if QuotaSummaryWindow::is_retired_argon(&window.id) {
                        continue;
                    }
                    let lower_id = window.id.trim().to_ascii_lowercase();
                    let family = normalize_family_key(window.group_key());
                    let period = resolve_window_period(&window.id, &window.period);
                    let weekly_state = weekly_states.get(&family).copied().unwrap_or_default();
                    let resolved_reset = pick_effective_reset(
                        &window.reset_time,
                        model_resets.get(&lower_id).map(String::as_str),
                    );
                    apply_bucket_reset(
                        &mut window.percentage,
                        &mut window.summary_exhausted,
                        resolved_reset,
                        period,
                        weekly_state,
                        now_ms,
                    );
                }
            }
        }

        for model in &mut effective.models {
            if QuotaSummaryWindow::is_retired_argon(&model.name) {
                continue;
            }
            let lower_id = model.name.trim().to_ascii_lowercase();
            if let Some((family, period, window_reset)) = summary_window_meta
                .get(&lower_id)
                .map(|(family, period, reset)| (family.clone(), *period, reset.as_str()))
                .or_else(|| {
                    classify_summary_bucket(&model.name)
                        .map(|(family, period)| (family, period, ""))
                })
            {
                let weekly_state = weekly_states.get(&family).copied().unwrap_or_default();
                let resolved_reset = pick_effective_reset(
                    &model.reset_time,
                    (!window_reset.is_empty()).then_some(window_reset),
                );
                apply_bucket_reset(
                    &mut model.percentage,
                    &mut model.summary_exhausted,
                    resolved_reset,
                    period,
                    weekly_state,
                    now_ms,
                );
            } else if is_expired_reset(&model.reset_time, now_ms) {
                let blocked_by_weekly = model_family_for_weekly_gating(&model.name)
                    .and_then(|family| weekly_states.get(&family))
                    .is_some_and(|state| state.active_exhausted);
                if blocked_by_weekly {
                    model.percentage = 0;
                    model.summary_exhausted = Some(true);
                } else {
                    model.percentage = 100;
                    model.summary_exhausted = Some(false);
                }
            }
        }

        effective
    }

    pub fn effective_now(&self) -> Self {
        self.effective_at(chrono::Utc::now().timestamp_millis())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::models::quota::QuotaSummaryGroup;

    fn now_ms(ts: &str) -> i64 {
        chrono::DateTime::parse_from_rfc3339(ts)
            .unwrap()
            .timestamp_millis()
    }

    #[test]
    fn expired_5h_restores_to_100_while_active_weekly_keeps_stored_percentage() {
        let mut quota = QuotaData::new();
        quota.quota_summary_groups = QuotaSummaryGroup::parse(&json!({
            "groups": [{
                "displayName": "Claude",
                "buckets": [
                    {
                        "bucketId": "claude:5h",
                        "window": "5h",
                        "remainingFraction": 0.34,
                        "resetTime": "2026-11-30T10:00:00Z"
                    },
                    {
                        "bucketId": "claude:weekly",
                        "window": "weekly",
                        "remainingFraction": 0.84,
                        "resetTime": "2026-12-05T10:00:00Z"
                    }
                ]
            }]
        }));
        quota.models.push(ModelQuota {
            name: "claude:5h".into(),
            display_name: None,
            percentage: 34,
            reset_time: "2026-11-30T10:00:00Z".into(),
            summary_exhausted: Some(false),
        });
        quota.models.push(ModelQuota {
            name: "claude:weekly".into(),
            display_name: None,
            percentage: 84,
            reset_time: "2026-12-05T10:00:00Z".into(),
            summary_exhausted: Some(false),
        });

        let effective = quota.effective_at(now_ms("2026-11-30T10:05:00Z"));
        let windows = &effective.quota_summary_groups.as_ref().unwrap()[0].windows;
        assert_eq!(windows[0].percentage, 100);
        assert_eq!(windows[0].summary_exhausted, Some(false));
        assert_eq!(windows[1].percentage, 84);
        assert_eq!(effective.models[0].percentage, 100);
        assert_eq!(effective.models[1].percentage, 84);
    }

    #[test]
    fn expired_5h_stays_blocked_when_weekly_cap_is_active_and_exhausted() {
        let mut quota = QuotaData::new();
        quota.quota_summary_groups = QuotaSummaryGroup::parse(&json!({
            "groups": [{
                "displayName": "Claude",
                "buckets": [
                    {
                        "bucketId": "3p-5h",
                        "window": "5h",
                        "remainingFraction": 0.0,
                        "resetTime": "2026-11-30T10:00:00Z"
                    },
                    {
                        "bucketId": "3p-weekly",
                        "window": "weekly",
                        "remainingFraction": 0.0,
                        "resetTime": "2026-12-05T10:00:00Z"
                    }
                ]
            }]
        }));
        quota.models.push(ModelQuota {
            name: "3p-5h".into(),
            display_name: None,
            percentage: 0,
            reset_time: "2026-11-30T10:00:00Z".into(),
            summary_exhausted: Some(true),
        });
        quota.models.push(ModelQuota {
            name: "3p-weekly".into(),
            display_name: None,
            percentage: 0,
            reset_time: "2026-12-05T10:00:00Z".into(),
            summary_exhausted: Some(true),
        });
        quota.models.push(ModelQuota {
            name: "claude-sonnet-4-6".into(),
            display_name: Some("Claude Sonnet 4.6".into()),
            percentage: 0,
            reset_time: "2026-11-30T10:00:00Z".into(),
            summary_exhausted: Some(true),
        });

        let effective = quota.effective_at(now_ms("2026-11-30T11:00:00Z"));
        let windows = &effective.quota_summary_groups.as_ref().unwrap()[0].windows;
        assert_eq!(windows[0].percentage, 0);
        assert_eq!(windows[0].summary_exhausted, Some(true));
        assert_eq!(windows[1].percentage, 0);
        assert_eq!(effective.models[0].percentage, 0);
        assert_eq!(effective.models[2].percentage, 0);
    }

    #[test]
    fn expired_weekly_restores_both_weekly_and_short_windows() {
        let mut quota = QuotaData::new();
        quota.quota_summary_groups = QuotaSummaryGroup::parse(&json!({
            "groups": [{
                "displayName": "Gemini",
                "buckets": [
                    {
                        "bucketId": "gemini:5h",
                        "window": "5h",
                        "remainingFraction": 0.0,
                        "resetTime": ""
                    },
                    {
                        "bucketId": "gemini:weekly",
                        "window": "weekly",
                        "remainingFraction": 0.0,
                        "resetTime": "2026-12-05T10:00:00Z"
                    }
                ]
            }]
        }));
        quota.models.push(ModelQuota {
            name: "gemini:5h".into(),
            display_name: None,
            percentage: 0,
            reset_time: String::new(),
            summary_exhausted: Some(true),
        });
        quota.models.push(ModelQuota {
            name: "gemini:weekly".into(),
            display_name: None,
            percentage: 0,
            reset_time: "2026-12-05T10:00:00Z".into(),
            summary_exhausted: Some(true),
        });

        let effective = quota.effective_at(now_ms("2026-12-05T10:01:00Z"));
        let windows = &effective.quota_summary_groups.as_ref().unwrap()[0].windows;
        assert_eq!(windows[0].percentage, 100);
        assert_eq!(windows[1].percentage, 100);
        assert_eq!(effective.models[0].percentage, 100);
        assert_eq!(effective.models[1].percentage, 100);
    }

    #[test]
    fn forbidden_and_future_or_missing_resets_stay_untouched() {
        let mut quota = QuotaData::new();
        quota.is_forbidden = true;
        quota.models.push(ModelQuota {
            name: "claude-sonnet-4-6".into(),
            display_name: None,
            percentage: 0,
            reset_time: "2026-11-30T10:00:00Z".into(),
            summary_exhausted: Some(true),
        });
        let forbidden_effective = quota.effective_at(now_ms("2026-12-01T00:00:00Z"));
        assert_eq!(forbidden_effective.models[0].percentage, 0);

        quota.is_forbidden = false;
        quota.models.push(ModelQuota {
            name: "gemini-3-flash".into(),
            display_name: None,
            percentage: 25,
            reset_time: String::new(),
            summary_exhausted: None,
        });
        let partial = quota.effective_at(now_ms("2026-11-30T09:00:00Z"));
        assert_eq!(partial.models[0].percentage, 0);
        assert_eq!(partial.models[1].percentage, 25);
    }
}
