use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;
use tauri::{Emitter, Listener, Manager};
use tokio::sync::oneshot;

const QUERY_EVENT: &str = "automation:codebuddy-rate-limits";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Query<'a> {
    account_ids: &'a [&'a str],
    reply_event: &'a str,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Source {
    Probe,
    ClientLog,
    Both,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Evidence {
    model: Option<String>,
    source: Source,
    reset_at_ms: Option<i64>,
    recovered_at_ms: Option<i64>,
    observed_at_ms: i64,
}

type EvidenceByAccount = HashMap<String, Vec<Evidence>>;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Unavailable,
    NotObserved,
    Recovered,
    ResetElapsed,
    ResetUnknown,
    RateLimited,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Limit {
    status: Status,
    #[serde(flatten)]
    evidence: Evidence,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Summary {
    status: Status,
    entries: Vec<Limit>,
}

pub(super) async fn read(account_ids: &[&str]) -> Option<EvidenceByAccount> {
    let app = crate::get_app_handle()?;
    app.get_webview_window("main")?;
    let reply_event = format!("automation:codebuddy-rate-limits:{}", uuid::Uuid::new_v4());
    let (send, receive) = oneshot::channel();
    let listener = app.once(&reply_event, move |event| {
        let _ = send.send(serde_json::from_str(event.payload()).ok());
    });
    let result = if app
        .emit_to(
            "main",
            QUERY_EVENT,
            Query {
                account_ids,
                reply_event: &reply_event,
            },
        )
        .is_ok()
    {
        tokio::time::timeout(Duration::from_secs(5), receive)
            .await
            .ok()
            .and_then(Result::ok)
            .flatten()
    } else {
        None
    };
    app.unlisten(listener);
    result
}

pub(super) fn summarize(evidence: Option<Vec<Evidence>>) -> Summary {
    let now_ms = Utc::now().timestamp_millis();
    summary_at(evidence, now_ms)
}

fn summary_at(evidence: Option<Vec<Evidence>>, now_ms: i64) -> Summary {
    let Some(evidence) = evidence else {
        return Summary {
            status: Status::Unavailable,
            entries: Vec::new(),
        };
    };
    let entries: Vec<_> = evidence
        .into_iter()
        .map(|item| {
            let status = if item.recovered_at_ms.is_some() {
                Status::Recovered
            } else {
                match item.reset_at_ms {
                    Some(reset) if reset > now_ms => Status::RateLimited,
                    Some(_) => Status::ResetElapsed,
                    None => Status::ResetUnknown,
                }
            };
            Limit {
                status,
                evidence: item,
            }
        })
        .collect();
    let status = entries
        .iter()
        .map(|item| item.status)
        .max()
        .unwrap_or(Status::NotObserved);
    Summary { status, entries }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn classifies_limits_without_assuming_recovery_at_the_reset_time() {
        let evidence = serde_json::from_value(json!([
            { "model": "active", "source": "client_log", "resetAtMs": 101, "observedAtMs": 90 },
            { "model": "elapsed", "source": "probe", "resetAtMs": 100, "observedAtMs": 90 },
            { "model": "recovered", "source": "both", "resetAtMs": 99, "recoveredAtMs": 100, "observedAtMs": 100 },
            { "model": null, "source": "probe", "observedAtMs": 90, "message": "fixture-secret" },
        ])).unwrap();
        let summary = serde_json::to_value(summary_at(Some(evidence), 100)).unwrap();
        assert_eq!(summary["status"], "rate_limited");
        assert_eq!(summary["entries"][0]["resetAtMs"], 101);
        assert_eq!(summary["entries"][1]["status"], "reset_elapsed");
        assert_eq!(summary["entries"][2]["status"], "recovered");
        assert_eq!(summary["entries"][2]["recoveredAtMs"], 100);
        assert_eq!(summary["entries"][3]["status"], "reset_unknown");
        assert!(summary["entries"][3]["resetAtMs"].is_null());
        assert!(!summary.to_string().contains("fixture-secret"));
        assert!(summary_at(Some(Vec::new()), 100).status == Status::NotObserved);
        assert!(summary_at(None, 100).status == Status::Unavailable);
    }
}
