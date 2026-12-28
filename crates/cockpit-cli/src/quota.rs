//! Standalone quota reads. Project only quota metrics, never serialize accounts,
//! provider payloads, or error bodies. Keep refresh results in this process.
use chrono::{DateTime, NaiveDate, Utc};
use clap::ValueEnum;
use cockpit_core::{
    models::{
        codex::CodexQuota, cursor::CursorAccount, github_copilot::GitHubCopilotAccount, QuotaData,
    },
    modules::{
        account, codex_account, codex_quota, cursor_account, github_copilot_account,
        github_copilot_oauth, quota,
    },
};
use futures_util::{stream, StreamExt};
use serde::Serialize;
use std::future::Future;
use std::time::Duration;
use tabled::{Table, Tabled};

#[derive(Clone, Copy, Debug, Serialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Codex,
    Cursor,
    #[value(alias = "github_copilot", alias = "github-copilot")]
    Copilot,
    Antigravity,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Window {
    name: String,
    used_percent: i32,
    reset_at: Option<i64>,
    window_minutes: Option<i64>,
}

impl Window {
    fn remaining(
        name: &str,
        remaining: i32,
        reset_at: Option<i64>,
        window_minutes: Option<i64>,
    ) -> Self {
        Self {
            name: name.into(),
            used_percent: 100 - remaining.clamp(0, 100),
            reset_at,
            window_minutes,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Reading {
    platform: Platform,
    account_id: String,
    status: &'static str,
    updated_at: Option<i64>,
    windows: Vec<Window>,
}

impl Reading {
    fn cached(
        platform: Platform,
        account_id: String,
        updated_at: Option<i64>,
        failed: bool,
        windows: Vec<Window>,
    ) -> Self {
        let status = match (failed, windows.is_empty()) {
            (true, true) => "failed",
            (true, false) => "stale",
            (false, true) => "unavailable",
            (false, false) => "cached",
        };
        Self {
            platform,
            account_id,
            status,
            updated_at,
            windows,
        }
    }

    async fn refresh(mut self, query: impl Future<Output = Option<Vec<Window>>>) -> Self {
        match tokio::time::timeout(Duration::from_secs(30), query).await {
            Ok(Some(windows)) if !windows.is_empty() => {
                self.windows = windows;
                self.status = "live";
                self.updated_at = Some(Utc::now().timestamp());
            }
            _ => {
                self.status = if self.windows.is_empty() {
                    "failed"
                } else {
                    "stale"
                }
            }
        }
        self
    }
}

fn timestamp(value: &str) -> Option<i64> {
    if let Ok(date) = DateTime::parse_from_rfc3339(value) {
        return Some(date.timestamp());
    }
    if let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        return Some(date.and_hms_opt(0, 0, 0)?.and_utc().timestamp());
    }
    let epoch = value.parse::<i64>().ok().filter(|n| *n > 0)?;
    Some(if epoch >= 1_000_000_000_000 {
        epoch / 1000
    } else {
        epoch
    })
}

fn codex_windows(q: &CodexQuota) -> Vec<Window> {
    let mut result = Vec::new();
    if q.hourly_window_present != Some(false) {
        result.push(Window::remaining(
            "hourly",
            q.hourly_percentage,
            q.hourly_reset_time,
            q.hourly_window_minutes,
        ));
    }
    if q.weekly_window_present != Some(false) {
        result.push(Window::remaining(
            "weekly",
            q.weekly_percentage,
            q.weekly_reset_time,
            q.weekly_window_minutes,
        ));
    }
    result
}

fn antigravity_windows(q: &QuotaData) -> Vec<Window> {
    q.models
        .iter()
        .map(|model| {
            Window::remaining(
                &model.name,
                model.percentage,
                timestamp(&model.reset_time),
                None,
            )
        })
        .collect()
}

fn cursor_windows(account: &CursorAccount) -> Vec<Window> {
    let end = account.cursor_usage_raw.as_ref().and_then(|raw| {
        let value = raw
            .get("billingCycleEnd")
            .or_else(|| raw.get("billing_cycle_end"))?;
        match value {
            serde_json::Value::String(s) => timestamp(s),
            serde_json::Value::Number(n) => timestamp(&n.to_string()),
            _ => None,
        }
    });
    cursor_account::extract_quota_metrics(account)
        .into_iter()
        .map(|(name, remaining)| Window::remaining(&name, remaining, end, None))
        .collect()
}

fn copilot_windows(account: &GitHubCopilotAccount) -> Vec<Window> {
    github_copilot_account::extract_quota_metrics(account)
        .into_iter()
        .map(|(name, remaining)| {
            let reset = if name == "Premium Interactions" {
                account
                    .copilot_quota_reset_date
                    .as_deref()
                    .and_then(timestamp)
            } else {
                account
                    .copilot_limited_user_reset_date
                    .and_then(|t| timestamp(&t.to_string()))
            };
            Window::remaining(&name, remaining, reset, None)
        })
        .collect()
}

fn catalog<T>(items: Result<(Vec<T>, Option<String>), String>) -> anyhow::Result<Vec<T>> {
    let (items, warning) = items.map_err(anyhow::Error::msg)?;
    if let Some(warning) = warning {
        eprintln!("Warning: {warning}");
    }
    Ok(items)
}

async fn read(platform: Platform, refresh: bool) -> anyhow::Result<Vec<Reading>> {
    // Keep output in catalog order and cap the number of simultaneous provider requests.
    let rows = match platform {
        Platform::Codex => {
            stream::iter(catalog(codex_account::list_accounts_for_cli())?)
                .map(|a| async move {
                    if a.is_api_key_auth() {
                        return Reading::cached(platform, a.id, None, false, vec![]);
                    }
                    let row = Reading::cached(
                        platform,
                        a.id.clone(),
                        a.usage_updated_at,
                        a.quota_error.is_some(),
                        a.quota.as_ref().map(codex_windows).unwrap_or_default(),
                    );
                    if !refresh {
                        return row;
                    }
                    row.refresh(async {
                        if a.requires_reauth
                            || a.is_agent_identity_auth()
                            || a.egress_proxy_url.is_some()
                            || a.tokens.access_token.is_empty()
                        {
                            return None;
                        }
                        let q = codex_quota::fetch_quota(&a).await.ok()?.quota;
                        if let Some(raw) = &q.raw_data {
                            for (key, expected) in [
                                ("account_id", a.account_id.as_deref()),
                                ("user_id", a.user_id.as_deref()),
                            ] {
                                if expected.zip(raw[key].as_str()).is_some_and(|(x, y)| x != y) {
                                    return None;
                                }
                            }
                        }
                        Some(codex_windows(&q))
                    })
                    .await
                })
                .buffered(3)
                .collect()
                .await
        }
        Platform::Antigravity => {
            stream::iter(account::list_accounts().map_err(anyhow::Error::msg)?)
                .map(|a| async move {
                    let q = a.quota.as_ref();
                    let row = Reading::cached(
                        platform,
                        a.id,
                        a.usage_updated_at.or_else(|| q.map(|q| q.last_updated)),
                        a.quota_error.is_some()
                            || q.is_some_and(|q| {
                                q.is_forbidden || q.quota_data_stale || q.quota_summary_stale
                            }),
                        q.map(antigravity_windows).unwrap_or_default(),
                    );
                    if !refresh {
                        return row;
                    }
                    row.refresh(async {
                        if a.disabled
                            || a.egress_proxy_url.is_some()
                            || a.token.access_token.is_empty()
                            || q.is_some_and(|q| q.quota_unsupported == Some(true))
                        {
                            return None;
                        }
                        let result = quota::fetch_quota_for_token(&a.token, &a.email, true)
                            .await
                            .ok()?;
                        if result.error.is_some()
                            || result.quota.is_forbidden
                            || result.quota.quota_data_stale
                            || result.quota.quota_summary_stale
                        {
                            return None;
                        }
                        Some(antigravity_windows(&result.quota))
                    })
                    .await
                })
                .buffered(3)
                .collect()
                .await
        }
        Platform::Cursor => {
            stream::iter(catalog(cursor_account::list_accounts_for_cli())?)
                .map(|mut a| async move {
                    let row = Reading::cached(
                        platform,
                        a.id.clone(),
                        a.usage_updated_at,
                        a.quota_query_last_error.is_some(),
                        cursor_windows(&a),
                    );
                    if !refresh {
                        return row;
                    }
                    row.refresh(async {
                        a.cursor_usage_raw =
                            Some(cursor_account::fetch_usage_summary(&a).await.ok()?);
                        Some(cursor_windows(&a))
                    })
                    .await
                })
                .buffered(3)
                .collect()
                .await
        }
        Platform::Copilot => {
            stream::iter(catalog(github_copilot_account::list_accounts_for_cli())?)
                .map(|mut a| async move {
                    let row = Reading::cached(
                        platform,
                        a.id.clone(),
                        a.usage_updated_at,
                        a.quota_query_last_error.is_some(),
                        copilot_windows(&a),
                    );
                    if !refresh {
                        return row;
                    }
                    row.refresh(async {
                        let bundle =
                            github_copilot_oauth::refresh_copilot_token(&a.github_access_token)
                                .await
                                .ok()?;
                        a.copilot_token = bundle.token;
                        a.copilot_quota_snapshots = bundle.quota_snapshots;
                        a.copilot_quota_reset_date = bundle.quota_reset_date;
                        a.copilot_limited_user_quotas = bundle.limited_user_quotas;
                        a.copilot_limited_user_reset_date = bundle.limited_user_reset_date;
                        Some(copilot_windows(&a))
                    })
                    .await
                })
                .buffered(3)
                .collect()
                .await
        }
    };
    Ok(rows)
}

#[derive(Tabled)]
struct Row {
    platform: String,
    account: String,
    status: &'static str,
    window: String,
    used: String,
    reset_at: String,
}

pub async fn run(platform: Option<Platform>, refresh: bool, json: bool) -> anyhow::Result<()> {
    let mut readings = Vec::new();
    let platforms = match &platform {
        Some(p) => std::slice::from_ref(p),
        None => Platform::value_variants(),
    };
    for &p in platforms {
        readings.extend(read(p, refresh).await?);
    }
    if json {
        println!("{}", serde_json::to_string(&readings)?);
    } else if readings.is_empty() {
        println!("No accounts found.");
    } else {
        let mut rows = Vec::new();
        for r in readings {
            for i in 0..r.windows.len().max(1) {
                let w = r.windows.get(i);
                rows.push(Row {
                    platform: format!("{:?}", r.platform),
                    account: r.account_id.clone(),
                    status: r.status,
                    window: w.map(|w| w.name.clone()).unwrap_or_default(),
                    used: w
                        .map(|w| format!("{}%", w.used_percent))
                        .unwrap_or_default(),
                    reset_at: w
                        .and_then(|w| w.reset_at)
                        .and_then(|ts| DateTime::from_timestamp(ts, 0))
                        .map(|t| t.to_rfc3339())
                        .unwrap_or_default(),
                });
            }
        }
        println!("{}", Table::new(rows));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn failed_refresh_preserves_cache_and_success_replaces_it() {
        let row = Reading::cached(
            Platform::Codex,
            "fixture".into(),
            Some(42),
            false,
            vec![Window::remaining("weekly", 60, None, None)],
        );
        let stale = row.refresh(async { None }).await;
        assert_eq!(stale.status, "stale");
        assert_eq!(stale.updated_at, Some(42));
        assert_eq!(stale.windows[0].used_percent, 40);
        let live = stale
            .refresh(async { Some(vec![Window::remaining("weekly", 0, Some(123), None)]) })
            .await;
        assert_eq!(live.status, "live");
        assert!(live.updated_at.unwrap() > 42);
        assert_eq!(live.windows.len(), 1);
        assert_eq!(live.windows[0].used_percent, 100);
    }

    #[tokio::test]
    async fn empty_refresh_without_cache_does_not_report_zero_usage() {
        let row = Reading::cached(Platform::Cursor, "fixture".into(), None, false, vec![]);
        assert_eq!(row.status, "unavailable");
        let failed = row.refresh(async { Some(vec![]) }).await;
        assert_eq!(failed.status, "failed");
        assert!(failed.windows.is_empty());
        assert!(failed.updated_at.is_none());
    }
}
