use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuotaSummaryGroup {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<String>,
    pub windows: Vec<QuotaSummaryWindow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuotaSummaryWindow {
    pub id: String,
    pub period: String,
    pub percentage: i32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reset_time: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_exhausted: Option<bool>,
}

const KNOWN_PERIODS: [&str; 2] = ["weekly", "5h"];

fn strip_period<'a>(id: &'a str, period: &str) -> Option<&'a str> {
    if !KNOWN_PERIODS.contains(&period) {
        return id.strip_suffix(period);
    }
    let (prefix, suffix) = id.split_at_checked(id.len().checked_sub(period.len())?)?;
    suffix.eq_ignore_ascii_case(period).then_some(prefix)
}

// Saved windows can still have a blank period. Resolve it the same way as
// a missing API field so the weekly cap and the 5h window share a family.
fn normalized_period<'a>(id: &str, raw: &'a str) -> &'a str {
    let period = raw.trim();
    for known in KNOWN_PERIODS {
        if period.eq_ignore_ascii_case(known)
            || (period.is_empty() && strip_period(id, known).is_some())
        {
            return known;
        }
    }
    raw
}

impl QuotaSummaryGroup {
    pub(crate) fn parse(summary: &Value) -> Option<Vec<Self>> {
        let mut groups = Vec::new();
        for group in summary.get("groups")?.as_array()? {
            let mut windows = Vec::new();
            for bucket in group.get("buckets")?.as_array()? {
                let id = bucket.get("bucketId")?.as_str()?.trim();
                if id.is_empty() {
                    return None;
                }
                // Argon retired into the shared Gemini pool; its legacy buckets
                // must not resurrect an independent auto-switch group.
                if QuotaSummaryWindow::is_retired_argon(id) {
                    continue;
                }
                let remaining_fraction = bucket.get("remainingFraction")?.as_f64()?;
                let period = bucket
                    .get("window")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                windows.push(QuotaSummaryWindow {
                    id: id.to_owned(),
                    period: normalized_period(id, period).to_owned(),
                    percentage: (remaining_fraction * 100.0) as i32,
                    reset_time: bucket
                        .get("resetTime")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    summary_exhausted: Some(remaining_fraction == 0.0),
                });
            }
            let Some(id) = windows.iter().map(QuotaSummaryWindow::group_key).min() else {
                continue;
            };
            groups.push(Self {
                id: id.to_owned(),
                name: group
                    .get("displayName")
                    .and_then(Value::as_str)
                    .unwrap_or(id)
                    .to_owned(),
                models: group
                    .get("description")
                    .and_then(Value::as_str)
                    .and_then(|description| {
                        description.trim().strip_prefix("Models within this group:")
                    })
                    .map(|models| {
                        models
                            .split(',')
                            .map(str::trim)
                            .filter(|model| !model.is_empty())
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default(),
                windows,
            });
        }
        Some(groups)
    }

    /// Drop retired Argon pool groups and windows from previously persisted
    /// summaries so legacy data matches fresh snapshots (filtering only, no
    /// full migration). Other official groups and custom groupings are kept.
    pub fn without_retired_argon(groups: Vec<Self>) -> Vec<Self> {
        groups
            .into_iter()
            .filter(|group| {
                !matches!(group.id.as_str(), "argon" | "gemini-argon" | "gemini-argon-wtu")
            })
            .filter_map(|mut group| {
                group
                    .windows
                    .retain(|window| !QuotaSummaryWindow::is_retired_argon(&window.id));
                (!group.windows.is_empty()).then_some(group)
            })
            .collect()
    }
}

impl QuotaSummaryWindow {
    fn group_and_period(&self) -> (&str, &str) {
        // The quota response identifies windows, but carries no separate group ID.
        let period = normalized_period(&self.id, &self.period);
        let key = strip_period(&self.id, period)
            .map(|id| id.trim_end_matches([':', '-']))
            .filter(|id| !id.is_empty())
            .unwrap_or(&self.id);
        let group = match key {
            "3p" => "claude",
            "gemini-carbon-wtu" | "gemini-carbon" => "carbon",
            _ => key,
        };
        (group, period)
    }

    pub fn group_key(&self) -> &str {
        self.group_and_period().0
    }

    pub fn canonical_id(&self) -> String {
        let (group, period) = self.group_and_period();
        if period.is_empty() {
            self.id.clone()
        } else {
            format!("{group}:{period}")
        }
    }

    pub fn is_retired_argon(id: &str) -> bool {
        let id = id.trim().to_ascii_lowercase();
        matches!(id.as_str(), "argon:weekly" | "argon:5h")
            || (id.starts_with("gemini-argon-") && (id.ends_with("-weekly") || id.ends_with("-5h")))
    }
}

#[cfg(test)]
mod tests {
    use super::{QuotaSummaryGroup, QuotaSummaryWindow};
    use crate::models::quota::QuotaData;
    use serde_json::json;

    #[test]
    fn blank_or_mixed_case_period_keeps_weekly_cap_on_expired_5h_window() {
        let now_ms = 1_796_299_200_000; // 2026-12-03T12:00:00Z
        let past = "2026-12-03T11:59:00Z";
        let future = "2026-12-04T12:00:00Z";
        let mut quota = QuotaData::new();
        quota.add_model("gemini-5h".into(), None, 0, past.into());
        quota.add_model("gemini-weekly".into(), None, 0, future.into());
        assert_eq!(quota.effective_at(now_ms).models[0].percentage, 0);

        for period in ["weekly", "", "  ", " WEEKLY "] {
            quota.quota_summary_groups = QuotaSummaryGroup::parse(&json!({
                "groups": [{"buckets": [
                    {"bucketId": "gemini-5h", "remainingFraction": 0.0, "resetTime": past},
                    {"bucketId": "gemini-weekly", "window": period, "remainingFraction": 0.0,
                     "resetTime": future}
                ]}]
            }));
            let effective = quota.effective_at(now_ms);
            let windows = &effective.quota_summary_groups.as_ref().unwrap()[0].windows;
            assert_eq!(windows[0].percentage, 0, "window = {period:?}");
            assert_eq!(effective.models[0].percentage, 0, "window = {period:?}");
            assert_eq!(windows[1].period, "weekly");
            assert_eq!(windows[1].canonical_id(), "gemini:weekly");

            let restored = quota.effective_at(now_ms + 86_400_000);
            assert_eq!(restored.models[0].percentage, 100, "window = {period:?}");
        }
    }

    #[test]
    fn saved_summary_uses_the_same_period_for_grouping_and_canonical_ids() {
        for (id, period, group, canonical) in [
            ("3p-5h", "", "claude", "claude:5h"),
            ("gemini:WEEKLY", " weekly ", "gemini", "gemini:weekly"),
            ("custom-daily", "daily", "custom", "custom:daily"),
            ("workday", "DAY", "workday", "workday:DAY"),
            ("custom", "", "custom", "custom"),
        ] {
            let window: QuotaSummaryWindow = serde_json::from_value(json!({
                "id": id, "period": period, "percentage": 25
            }))
            .unwrap();
            assert_eq!(window.group_key(), group);
            assert_eq!(window.canonical_id(), canonical);
        }
    }
}
