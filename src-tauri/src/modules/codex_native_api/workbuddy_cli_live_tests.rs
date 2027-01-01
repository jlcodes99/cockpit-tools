//! Opt-in smoke test for a personal, independently logged-in CodeBuddy CLI.
//! Never touches the running gateway, its keys, or its conversation store.
#![cfg(windows)]

use super::{
    contract::{
        Caller, Host, RequestReport, Route, RouteRequest, ServiceError, WorkbuddyDelegateSelection,
    },
    server,
};
use crate::modules::codex_local_access::{standalone_cli_test_route, StandaloneTestPool};

#[path = "workbuddy_cli_pool_tests.rs"]
mod pool_tests;
use futures_util::future::BoxFuture;
use serde_json::{json, Value};
use std::{sync::Arc, time::Duration};
use tokio::sync::mpsc;
use uuid::Uuid;

const DEEPSEEK: &str = "workbuddy/deepseek-v4.1-flash";
const MINIMAX: &str = "workbuddy/minimax-m4";
const CREDIT_LIMIT: f64 = 5.0;
type Check<T> = Result<T, &'static str>;

// Use the settlement report rather than assuming the client-facing context
// gauge is a bill. Keep identifiers, responses and authorization data out.
struct Receipt {
    member: String,
    thread: Option<String>,
    model: &'static str,
    credits: f64,
    start_ms: i64,
    end_ms: i64,
}

impl Receipt {
    fn from_report(report: RequestReport) -> Check<Self> {
        let model = match report.requested_model.as_str() {
            DEEPSEEK => DEEPSEEK,
            MINIMAX => MINIMAX,
            _ => return Err("unexpected model in receipt"),
        };
        let attempts = report.diagnostics.as_ref().ok_or("missing diagnostics")?;
        let [attempt] = attempts.attempts.as_slice() else {
            return Err("unexpected number of gateway attempts");
        };
        if !report.success
            || report.status != 200
            || report.error.is_some()
            || report.credential_scope
            || report.official_authorization_error.is_some()
            || !attempt.success
            || attempt.status != Some(200)
            || attempt.error_category.is_some()
            || Some(report.upstream_model.as_str()) != model.strip_prefix("workbuddy/")
        {
            return Err("unsuccessful or mismatched gateway attempt");
        }
        let credits = report
            .usage
            .as_ref()
            .and_then(|u| u.pointer("/acp/credits"))
            .and_then(Value::as_f64)
            .filter(|amount| amount.is_finite() && *amount >= 0.0)
            .ok_or("missing or invalid ACP credits")?;
        eprintln!(
            "CLI_PROBE {model} status=200 attempts=1 ms={} credits={credits}",
            attempt.latency_ms
        );
        Ok(Self {
            member: report.account_id,
            thread: attempts.client_thread_id.clone(),
            model,
            credits,
            start_ms: attempt.started_at_ms,
            end_ms: attempt.started_at_ms + attempt.latency_ms as i64,
        })
    }
}

struct Probe {
    delayed_grant: Option<Arc<pool_tests::DelayedGrant>>,
    multi: Option<StandaloneTestPool>,
    fixture: Option<Arc<super::workbuddy_cli::Binding>>,
    key: String,
    receipts: mpsc::Sender<Check<Receipt>>,
}

fn refused() -> ServiceError {
    ServiceError::new(
        403,
        "cli_probe_refused",
        "Not an authorized standalone CLI test route",
    )
}

impl Host for Probe {
    fn authorize<'a>(&'a self, bearer: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>> {
        Box::pin(async move {
            if bearer != self.key {
                return Err(refused());
            }
            Ok(Caller {
                id: "cli-probe".into(),
                label: "cli-probe".into(),
            })
        })
    }

    fn route<'a>(
        &'a self,
        _: &'a Caller,
        _: RouteRequest,
    ) -> BoxFuture<'a, Result<Route, ServiceError>> {
        Box::pin(async { Err(refused()) })
    }

    fn models<'a>(&'a self, _: &'a Caller) -> BoxFuture<'a, Result<Value, ServiceError>> {
        Box::pin(async { Ok(json!({"data":[{"id": DEEPSEEK}, {"id": MINIMAX}]})) })
    }

    fn workbuddy_delegate_route<'a>(
        &'a self,
        caller: &'a Caller,
        model: &'a str,
        member: Option<&'a str>,
        required: bool,
        effort: Option<&'a str>,
        excluded: &'a [String],
    ) -> BoxFuture<'a, Result<Option<WorkbuddyDelegateSelection>, ServiceError>> {
        Box::pin(async move {
            // No reassignment, catalog retries, or other model/provider.
            if !matches!(model, DEEPSEEK | MINIMAX)
                || effort != Some("low")
                || (required && member.is_none())
                || !excluded.is_empty()
            {
                return Err(refused());
            }
            let s = if let Some(pool) = &self.multi {
                if model != DEEPSEEK {
                    return Err(refused());
                }
                pool.select(caller, model, member, required, effort, excluded)
                    .await?
            } else if let Some(cli) = &self.fixture {
                crate::modules::codex_local_access::standalone_fixture_route(
                    cli.clone(),
                    model,
                    "low",
                )?
            } else {
                standalone_cli_test_route(model, effort).await?
            };
            if s.standalone_cli.is_none()
                || !s.access_token.is_empty()
                || s.antigravity_source.is_some()
                || !s.source_generation.starts_with("wbcli1:")
                || s.effort != "low"
                || member.is_some_and(|id| id != s.route.account_id.as_str())
                || Some(s.route.model.as_str()) != model.strip_prefix("workbuddy/")
            {
                return Err(refused());
            }
            if let Some(barrier) = &self.delayed_grant {
                barrier.pause_first().await?;
            }
            Ok(Some(s))
        })
    }

    fn record(&self, report: RequestReport) -> BoxFuture<'_, ()> {
        let _ = self.receipts.try_send(Receipt::from_report(report));
        Box::pin(async {})
    }
}

// This tool only exercises native delegation registration. There is no
// implementation, and receiving any executable call fails the test.
async fn ask(
    client: &reqwest::Client,
    url: &str,
    key: &str,
    model: &'static str,
    code: &str,
    previous: Option<&str>,
    new_thread: Option<&str>,
) -> Check<String> {
    let prompt = if previous.is_some() {
        "请只复述第一条消息中的代号，不要调用任何工具。".to_owned()
    } else {
        format!("请记住代号 {code}，仅回复这个代号，不要调用任何工具。")
    };
    let mut body = json!({
        "model": model, "input":prompt, "reasoning":{"effort":"low"}, "stream":false,
        "tools":[{"type":"function","name":"inert_probe","description":"Test declaration only. Do not call.",
                  "parameters":{"type":"object","properties":{},"additionalProperties":false}}]
    });
    let mut request = client.post(url).bearer_auth(key);
    if let Some(id) = previous {
        body["previous_response_id"] = json!(id);
    } else {
        request = request.header(
            "thread-id",
            new_thread
                .map(str::to_owned)
                .unwrap_or_else(|| Uuid::new_v4().to_string()),
        );
    }
    let response = request
        .json(&body)
        .send()
        .await
        .map_err(|_| "local request failed")?;
    let status = response.status().as_u16();
    let doc: Value = response
        .json()
        .await
        .map_err(|_| "invalid gateway response")?;
    if status != 200 || doc["status"] != "completed" || doc["model"] != model {
        let error = doc
            .pointer("/error/code")
            .and_then(Value::as_str)
            .unwrap_or("no_code");
        let code =
            if error.len() <= 72 && error.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') {
                error
            } else {
                "redacted"
            };
        eprintln!("CLI_PROBE {model} status={status} code={code} completed=false");
        return Err("CLI request failed or model did not match");
    }
    let items = doc["output"].as_array().ok_or("missing output")?;
    if items
        .iter()
        .any(|i| !matches!(i["type"].as_str(), Some("message" | "reasoning")))
    {
        return Err("unexpected tool or output item");
    }
    let text: String = items
        .iter()
        .filter(|i| i["type"] == "message" && i["phase"] != "commentary")
        .flat_map(|i| i["content"].as_array().into_iter().flatten())
        .filter_map(|p| p["text"].as_str())
        .collect();
    if text.trim() != code {
        return Err("unexpected reply or cross-session context");
    }
    doc["id"]
        .as_str()
        .filter(|s| s.starts_with("resp_wb_"))
        .map(str::to_owned)
        .ok_or("missing native response ID")
}

async fn exercise(url: &str, key: &str, mut receipts: mpsc::Receiver<Check<Receipt>>) -> Check<()> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(135))
        .build()
        .map_err(|_| "could not build test client")?;
    let deep = format!("A-{}", &Uuid::new_v4().simple().to_string()[..8]);
    let mini = format!("B-{}", &Uuid::new_v4().simple().to_string()[..8]);
    let (first, other) = tokio::try_join!(
        ask(&client, url, key, DEEPSEEK, &deep, None, None),
        ask(&client, url, key, MINIMAX, &mini, None, None),
    )?;
    let a = receipt(&mut receipts).await?;
    let b = receipt(&mut receipts).await?;
    let spent = check_pair(&first, &other, &a, &b)?;
    let last = ask(&client, url, key, DEEPSEEK, &deep, Some(&first), None).await?;
    let c = receipt(&mut receipts).await?;
    if c.model != DEEPSEEK || last == first || last == other {
        return Err("invalid continuation");
    }
    eprintln!(
        "CLI_PROBE independent=true dispatch_overlap=true continued=true credits={}",
        spent + c.credits
    );
    Ok(())
}

fn check_pair(first: &str, other: &str, a: &Receipt, b: &Receipt) -> Check<f64> {
    if first == other || a.model == b.model || a.start_ms.max(b.start_ms) >= a.end_ms.min(b.end_ms)
    {
        return Err("independent overlapping dispatches were not demonstrated");
    }
    let spent = a.credits + b.credits;
    if !spent.is_finite() || spent >= CREDIT_LIMIT {
        return Err("credit limit reached; no follow-up sent");
    }
    Ok(spent)
}

#[test]
fn followup_requires_distinct_overlapping_turns_below_the_credit_limit() {
    let a = Receipt {
        member: "first".into(),
        thread: None,
        model: MINIMAX,
        credits: 2.0,
        start_ms: 10,
        end_ms: 20,
    };
    let mut b = Receipt {
        member: "second".into(),
        thread: None,
        model: DEEPSEEK,
        credits: 3.0,
        start_ms: 9,
        end_ms: 16,
    };
    assert!(check_pair("a", "b", &a, &b).is_err());
    b.credits = 1.0;
    assert_eq!(check_pair("a", "b", &a, &b), Ok(3.0));
    assert!(check_pair("a", "a", &a, &b).is_err());
    b.end_ms = a.start_ms;
    assert!(check_pair("a", "b", &a, &b).is_err());
}

async fn receipt(rx: &mut mpsc::Receiver<Check<Receipt>>) -> Check<Receipt> {
    tokio::time::timeout(Duration::from_secs(6), rx.recv())
        .await
        .map_err(|_| "gateway receipt timed out")?
        .ok_or("receipt channel closed")?
}

#[tokio::test]
#[ignore = "uses real account credits; requires explicit approval and COCKPIT_WB_CLI_LIVE=1"]
async fn standalone_cli_concurrent_and_continue() -> Check<()> {
    if std::env::var("COCKPIT_WB_CLI_LIVE").as_deref() != Ok("1") {
        return Err("live CLI test not authorized");
    }
    gateway_check(None).await
}

async fn gateway_check(fixture: Option<Arc<super::workbuddy_cli::Binding>>) -> Check<()> {
    let dir = tempfile::tempdir().map_err(|_| "temporary directory unavailable")?;
    let key = Uuid::new_v4().to_string();
    let (tx, rx) = mpsc::channel(3);
    let host = Arc::new(Probe {
        delayed_grant: None,
        multi: None,
        fixture,
        key: key.clone(),
        receipts: tx,
    });
    let mut gateway = server::start(
        ([127, 0, 0, 1], 0).into(),
        host,
        dir.path().join("identity.sqlite"),
        Default::default(),
    )
    .await
    .map_err(|_| "isolated gateway could not start")?;
    let url = format!("http://{}/v1/responses", gateway.addr);
    let result = exercise(&url, &key, rx).await;
    gateway
        .shutdown(Duration::from_secs(15))
        .await
        .map_err(|_| "isolated gateway did not stop")?;
    result
}

#[tokio::test]
async fn standalone_cli_offline_gateway_and_login_switch() {
    let temp = tempfile::tempdir().unwrap();
    let mut cli = super::workbuddy_cli::Binding::fixture("workbuddy-oauth:fixture");
    let binding = Arc::get_mut(&mut cli).unwrap();
    binding.home = temp.path().join("isolated login");
    binding.entry = temp.path().join("offline cli.cjs");
    binding.node = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|p| p.join("node.exe"))
        .find(|p| p.is_file())
        .unwrap();
    std::fs::create_dir_all(binding.home.join(".codebuddy")).unwrap();
    std::fs::write(&binding.entry, include_str!("workbuddy_cli_fixture.cjs")).unwrap();
    let result = tokio::time::timeout(Duration::from_secs(35), gateway_check(Some(cli.clone())))
        .await
        .unwrap();
    assert_eq!(result, Ok(()));
    let counts = std::fs::read_to_string(cli.home.join("prompts")).unwrap();
    assert_eq!(counts.lines().count(), 3);
    std::fs::write(cli.home.join("account-changed"), "").unwrap();
    let refused = super::standalone_workbuddy_catalog(cli.clone(), None).await;
    assert!(refused.unwrap_err().contains("different account"));
    assert_eq!(
        std::fs::read_to_string(cli.home.join("prompts")).unwrap(),
        counts
    );
}

#[tokio::test]
#[ignore = "checks the explicitly authorized CLI profile without sending a model prompt"]
async fn standalone_cli_check_catalog_only() -> Check<()> {
    if std::env::var("COCKPIT_WB_CLI_LIVE").as_deref() != Ok("1") {
        return Err("explicit CLI verification is required");
    }
    let source = super::workbuddy_cli::binding()
        .map_err(|e| e.code)?
        .ok_or("missing CLI config")?;
    let catalog = super::standalone_workbuddy_catalog(source, None)
        .await
        .map_err(|err| {
            eprintln!("Catalog verification: {err}");
            "catalog unavailable"
        })?;
    let list = catalog
        .pointer("/models/availableModels")
        .and_then(Value::as_array)
        .ok_or("no model list")?;
    for target in [DEEPSEEK, MINIMAX] {
        let entry = list
            .iter()
            .find(|m| m["modelId"].as_str() == target.strip_prefix("workbuddy/"))
            .ok_or("missing model")?;
        let efforts = entry
            .pointer("/_meta/effortOptions")
            .and_then(Value::as_array)
            .ok_or("missing effort choices")?;
        if !efforts.iter().any(|e| *e == "low" || e["value"] == "low") {
            return Err("missing low effort");
        }
    }
    eprintln!(
        "CLI_CATALOG verified=true models={} requested_models_and_efforts=true",
        list.len()
    );
    Ok(())
}
