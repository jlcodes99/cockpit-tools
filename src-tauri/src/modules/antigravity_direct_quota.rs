//! Per-account, explicitly selected read-only quota summary. Login and renewal stay with agy.
use super::{load_account, same_oauth_credentials, save_refreshed_account_token};
use crate::models::{account::AgyQuotaError, Account, QuotaData, TokenData};
use crate::modules::{
    antigravity_cli_error::CliError,
    antigravity_cli_quota::{QuotaError, QuotaSnapshot, REGION_REJECTION},
    antigravity_proxy::{self, LaunchProxy},
    antigravity_unified_oauth, quota,
};
use serde_json::{json, Value};

const FAILED: &str = "ANTIGRAVITY_DIRECT_QUOTA_FAILED";
const EMPTY: &str = "ANTIGRAVITY_DIRECT_QUOTA_EMPTY";
const SUPERSEDED: &str = "ANTIGRAVITY_QUOTA_REFRESH_SUPERSEDED";
const MAX_BYTES: usize = 1024 * 1024;

fn error(reason: &str) -> AgyQuotaError {
    AgyQuotaError {
        reason: reason.into(),
        detail: None,
        validation_url: None,
        appeal_url: None,
        exit_code: None,
        cli: None,
    }
}

fn rejected(status: u16, body: &Value, token: &TokenData) -> AgyQuotaError {
    let message = body["error"]["message"].as_str().unwrap_or_default();
    let details = body["error"]["details"].as_array().into_iter().flatten();
    let reason = details.clone().find_map(|v| v["reason"].as_str());
    let url = details
        .filter_map(|v| v["metadata"]["validation_url"].as_str())
        .find(|url| url.starts_with("https://accounts.google.com/"));
    let text = match url {
        Some(url) => format!("{message}\nVerify account: {url}"),
        None => message.to_string(),
    };
    let safe = CliError::parse(
        &text,
        &[
            &token.access_token,
            &token.refresh_token,
            token.id_token.as_deref().unwrap_or_default(),
        ],
    );
    let lower = message.to_ascii_lowercase();
    let code = match reason {
        Some("TOS_VIOLATION" | "TERMS_OF_SERVICE") => "TOS_VIOLATION",
        _ if quota::is_tos_denial(message) => "TOS_VIOLATION",
        Some("VALIDATION_REQUIRED") => "VALIDATION_REQUIRED",
        _ if safe.validation_url.is_some() || lower.contains("verify your account") => {
            "VALIDATION_REQUIRED"
        }
        Some("SUBSCRIPTION_REQUIRED") => "SUBSCRIPTION_REQUIRED",
        _ if lower.contains(REGION_REJECTION) => QuotaError::RegionIneligible.code(),
        _ if status == 401 => QuotaError::AuthRequired.code(),
        _ => FAILED,
    };
    AgyQuotaError {
        detail: Some(
            format!("HTTP {status} {}", safe.message.trim())
                .trim()
                .to_owned(),
        ),
        validation_url: safe.validation_url,
        appeal_url: safe.appeal_url,
        ..error(code)
    }
}

fn summary(body: &Value) -> Result<QuotaData, AgyQuotaError> {
    let summary = body.get("response").unwrap_or(body);
    let mut groups = Vec::new();
    for group in summary["groups"].as_array().into_iter().flatten() {
        let buckets: Vec<_> = group["buckets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|b| {
                b["disabled"] != true
                    && b["bucketId"].as_str().is_some_and(|s| !s.trim().is_empty())
                    && b["remainingFraction"]
                        .as_f64()
                        .is_some_and(|f| (0.0..=1.0).contains(&f))
            })
            .collect();
        if !buckets.is_empty() {
            groups.push(json!({"displayName":group["displayName"], "description":group["description"], "buckets":buckets}));
        }
    }
    let mut quota = quota::quota_data_from_composer_snapshot(Some(&json!({"groups":groups})), None)
        .map(|snapshot| snapshot.quota)
        .filter(|quota| {
            quota
                .quota_summary_groups
                .as_ref()
                .is_some_and(|g| !g.is_empty())
        })
        .ok_or_else(|| error(EMPTY))?;
    quota.queried_with_agy = Some(false);
    Ok(quota)
}

fn endpoint(token: &TokenData) -> (&'static str, Value) {
    let project = token
        .project_id
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty() && *p != "aicode-consumers");
    let url = if token.is_gcp_tos == Some(true) && project.is_some() {
        "https://cloudcode-pa.googleapis.com/v1internal:retrieveUserQuotaSummary"
    } else {
        "https://daily-cloudcode-pa.googleapis.com/v1internal:retrieveUserQuotaSummary"
    };
    (
        url,
        project.map_or_else(|| json!({}), |project| json!({"project":project})),
    )
}

async fn request(
    client: &reqwest::Client,
    url: &str,
    payload: Value,
    token: &TokenData,
) -> Result<QuotaData, AgyQuotaError> {
    let mut response = client
        .post(url)
        .bearer_auth(&token.access_token)
        .json(&payload)
        .send()
        .await
        .map_err(|_| error(FAILED))?;
    let status = response.status();
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| error(FAILED))? {
        if bytes.len() + chunk.len() > MAX_BYTES {
            return Err(error(FAILED));
        }
        bytes.extend_from_slice(&chunk);
    }
    let body = serde_json::from_slice::<Value>(&bytes);
    if !status.is_success() {
        return Err(rejected(status.as_u16(), &body.unwrap_or_default(), token));
    }
    let body = body.map_err(|_| error(FAILED))?;
    if body.get("error").is_some() {
        return Err(rejected(status.as_u16(), &body, token));
    }
    summary(&body)
}

fn still_selected(saved: &Account, request: &Account) -> bool {
    saved.direct_quota
        && request.direct_quota
        && saved.id == request.id
        && saved.created_at == request.created_at
        && saved.storage_generation == request.storage_generation
        && same_oauth_credentials(&saved.token, &request.token)
}

pub(super) async fn fetch(
    account: &mut Account,
    proxy: &LaunchProxy,
) -> Result<QuotaSnapshot, AgyQuotaError> {
    if account.pending_oauth {
        return Err(QuotaError::AuthRequired.into());
    }
    if account.token.access_token.trim().is_empty()
        || account.token.expiry_timestamp <= chrono::Utc::now().timestamp()
    {
        let renewed = antigravity_unified_oauth::refresh_saved_token(&account.token, proxy)
            .await
            .map_err(|message| {
                antigravity_unified_oauth::renewal_login_failure(&message)
                    .map(AgyQuotaError::from)
                    .unwrap_or_else(|| error("ANTIGRAVITY_DIRECT_RENEWAL_FAILED"))
            })?;
        let before = account.clone();
        let mut expected = before.clone();
        expected.token = renewed.clone();
        let saved =
            tokio::task::spawn_blocking(move || save_refreshed_account_token(&before, renewed))
                .await
                .map_err(|_| error(FAILED))?
                .map_err(|_| error(FAILED))?;
        if !still_selected(&saved, &expected) {
            return Err(error(SUPERSEDED));
        }
        *account = saved;
    }
    let id = account.id.clone();
    let client =
        antigravity_proxy::http_client_for_launch_proxy(proxy, 15).map_err(|_| error(FAILED))?;
    // Batch refresh may have queued this account before the user switched back to the CLI.
    let saved = tokio::task::spawn_blocking(move || load_account(&id))
        .await
        .map_err(|_| error(FAILED))?
        .map_err(|_| error(FAILED))?;
    if !still_selected(&saved, account) {
        return Err(error(SUPERSEDED));
    }
    let (url, payload) = endpoint(&saved.token);
    let quota = request(&client, url, payload, &saved.token).await?;
    Ok(QuotaSnapshot {
        quota,
        renewed_token: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{http::HeaderMap, routing::post, Json, Router};

    fn fixture() -> Account {
        Account::new(
            "first".into(),
            "test@example.invalid".into(),
            TokenData::new(
                "fake-access".into(),
                "fake-refresh".into(),
                3600,
                None,
                None,
                None,
            ),
        )
    }

    #[test]
    fn preference_is_per_account_persistent_and_off_for_existing_data() {
        let mut a = fixture();
        let mut old = serde_json::to_value(&a).unwrap();
        old.as_object_mut().unwrap().remove("direct_quota");
        assert!(!serde_json::from_value::<Account>(old).unwrap().direct_quota);
        a.direct_quota = true;
        let mut saved: Account =
            serde_json::from_value(super::super::storage_value(&a).unwrap()).unwrap();
        assert!(still_selected(&saved, &a));
        saved.direct_quota = false;
        assert!(!still_selected(&saved, &a));
        saved.direct_quota = true;
        saved.id = "other".into();
        assert!(!still_selected(&saved, &a));
        saved.id = a.id.clone();
        saved.token.refresh_token = "replaced".into();
        assert!(!still_selected(&saved, &a));
    }

    #[tokio::test]
    async fn summary_uses_only_access_and_project_and_rejects_denials() {
        let app=Router::new().route("/summary",post(|headers:HeaderMap,Json(body):Json<Value>| async move {
            assert_eq!(headers["authorization"],"Bearer fake-access");
            assert_eq!(body,json!({"project":"project-a"}));
            Json(json!({"groups":[{"buckets":[
                {"bucketId":"gemini-5h","remainingFraction":0.0},
                {"bucketId":"gemini-weekly","remainingFraction":0.74}
            ]}]}))
        })).route("/denied",post(|| async {
            (axum::http::StatusCode::FORBIDDEN,Json(json!({"error":{
                "message":"Verify your account fake-access fake-refresh",
                "details":[{"reason":"VALIDATION_REQUIRED","metadata":{"validation_url":"https://accounts.google.com/verify"}}]
            }})))
        }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let mut t = fixture().token;
        assert_eq!(endpoint(&t).1, json!({}));
        t.project_id = Some("project-a".into());
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(4))
            .build()
            .unwrap();
        let q = request(
            &client,
            &format!("http://{addr}/summary"),
            endpoint(&t).1,
            &t,
        )
        .await
        .unwrap();
        assert_eq!(q.queried_with_agy, Some(false));
        assert_eq!(q.models[0].percentage, 0);
        assert_eq!(q.models[1].percentage, 74);
        let e = request(&client, &format!("http://{addr}/denied"), json!({}), &t)
            .await
            .unwrap_err();
        assert_eq!(e.reason, "VALIDATION_REQUIRED");
        assert_eq!(
            e.validation_url.as_deref(),
            Some("https://accounts.google.com/verify")
        );
        assert!(!e.detail.unwrap().contains("fake-"));
        server.abort();
    }

    #[test]
    fn missing_or_invalid_summary_is_not_a_successful_zero() {
        for response in [
            json!({}),
            json!({"groups":[]}),
            json!({"groups":[{"buckets":[
                {"bucketId":"gemini-5h"},{"bucketId":"other","remainingFraction":1.5},
                {"bucketId":"gemini-weekly","disabled":true,"remainingFraction":0.0}
            ]}]}),
        ] {
            assert_eq!(summary(&response).unwrap_err().reason, EMPTY);
        }
    }
}
