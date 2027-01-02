//! Only synthetic loopback endpoints under a private TempDir-backed Fixture.
use super::*;

#[tokio::test]
async fn quota_then_model_rejection_preserves_both_attempts_and_later_same_model_success() {
    // A two-credential budget models one authorized quota recovery. A model
    // refusal must not be reported as a successful recovery or change the model.
    let f = Fixture::start_capturing(
        ExecutionPolicy {
            credential_retries: 2,
            ..policy()
        },
        true,
        |seq, _| match seq {
            0 => rejection(429, "usage_limit_reached"),
            1 => Reply::Json {
                status: 400,
                body: json!({"error":{"type":"invalid_request_error","code":"model_not_found",
                    "message":"The 'gpt-6.3-astra' model is not supported when using Codex with a ChatGPT account."}}),
                delay: Duration::ZERO,
            },
            _ => success(),
        },
    )
    .await;
    let path = "/v1/responses";
    let model = "gpt-6.3-astra";
    let (status, body, _) = keyed_model(&f, "quota-model", path, model).await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap()["error"]["code"],
        "model_not_found"
    );
    f.wait_idle().await;
    f.wait_reports(1).await;
    assert_eq!(*f.seen.lock().unwrap(), vec![0, 1]);
    {
        let reports = f.host.inner.reports.lock().unwrap();
        let report = &reports[0];
        assert!(!report.success && !report.credential_scope);
        assert_eq!(report.status, 400);
        assert_eq!(report.error.as_deref(), Some("model_not_found"));
        let ctx = report.diagnostics.as_ref().unwrap();
        assert_eq!(ctx.attempts.len(), 2);
        assert_eq!(ctx.attempts[0].status, Some(429));
        assert_eq!(
            ctx.attempts[0].error_category.as_deref(),
            Some("usage_limit_reached")
        );
        assert_eq!(ctx.attempts[1].status, Some(400));
        assert_eq!(
            ctx.attempts[1].error_category.as_deref(),
            Some("model_not_found")
        );
        assert!(ctx
            .attempts
            .iter()
            .all(|a| !a.success && a.model_id == model));
        assert!(ctx.payloads.is_empty());
    }
    // This fixture records cooldown notifications, not a live cooldown clock.
    // 404 is the internal model-scope hint. The actual client HTTP status is 400.
    assert_eq!(
        *f.host.inner.failures.lock().unwrap(),
        vec![("0".to_owned(), 429), ("1".to_owned(), 404)]
    );
    let (status, body, _) = keyed_model(&f, "independent-later-turn", path, model).await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("response.completed"));
    f.wait_idle().await;
    f.wait_reports(2).await;
    assert_eq!(f.seen.lock().unwrap().len(), 3);
    {
        let requests = f.captured.lock().unwrap();
        assert_eq!(requests.len(), 3);
        assert!(requests
            .iter()
            .all(|body| body.as_ref().is_some_and(|v| v["model"] == model)));
    }
    f.finish().await;
}

#[tokio::test]
async fn execution_evidence_blocks_model_replay_and_unknown_duplicate() {
    let f = Fixture::start(policy(), true, |seq, _| {
        if seq == 0 {
            Reply::Json {
                status: 400,
                body: json!({"error":{"code":"model_not_found","message":"synthetic refusal"},
                    "output":[{"type":"function_call","name":"synthetic","arguments":"{}"}]}),
                delay: Duration::ZERO,
            }
        } else {
            success()
        }
    })
    .await;
    let path = "/v1/responses";
    let r = keyed(&f, "execution-seen", path).await;
    assert_eq!(r.0, 400, "{}", r.1);
    assert!(r.1.contains("model_not_found"));
    f.wait_idle().await;
    f.wait_reports(1).await;
    let duplicate = keyed(&f, "execution-seen", path).await;
    assert_eq!(duplicate.0, 409, "{}", duplicate.1);
    assert!(duplicate.2 && duplicate.1.contains("request_outcome_unknown"));
    assert_eq!(f.seen.lock().unwrap().len(), 1);
    f.finish().await;
}

#[tokio::test]
async fn preserve_visible_text_then_report_a_broken_stream_without_resending() {
    let f = Fixture::start(
        ExecutionPolicy {
            send_retries: 3,
            stream_open_max_attempts: 3,
            ..policy()
        },
        false,
        |seq, _| {
            if seq == 0 {
                Reply::TruncatedAfterText
            } else {
                success()
            }
        },
    )
    .await;
    let (status, output, _) = keyed(&f, "partial", "/v1/responses").await;
    assert_eq!(status, 200); // SSE headers were already sent.
    assert_eq!(output.matches("unique-partial").count(), 1);
    assert!(!output.contains("response.completed"));
    assert!(output.contains("failed") || output.contains("error"));
    f.wait_idle().await;
    f.wait_reports(1).await;
    {
        let r = f.host.inner.reports.lock().unwrap();
        assert!(!r[0].success);
        assert_eq!(r[0].diagnostics.as_ref().unwrap().attempts.len(), 1);
    }
    let (status, body, deny) = keyed(&f, "partial", "/v1/responses").await;
    assert!(status == 409 && deny && body.contains("request_outcome_unknown"));
    assert_eq!(f.seen.lock().unwrap().len(), 1);
    f.finish().await;
}

#[tokio::test]
async fn upstream_rate_limit_retains_its_wait_instead_of_using_local_queue_hint() {
    let f = Fixture::start(policy(), false, |_, _| Reply::RateLimitedWithHint).await;
    let r = reqwest::Client::builder()
        .no_proxy()
        .timeout(WATCHDOG)
        .build()
        .unwrap()
        .post(format!("http://{}/v1/responses", f.handle.addr))
        .bearer_auth("synthetic-fixture")
        .header("originator", "codex_cli_rs")
        .header("idempotency-key", "timed-release")
        .json(&json!({"model":"model","input":[],"stream":true}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 429);
    assert_eq!(r.headers()["retry-after"], "90");
    assert!(!r.headers().contains_key("x-should-retry"));
    assert!(!r
        .text()
        .await
        .unwrap()
        .contains("large_upload_queue_timeout"));
    f.wait_idle().await;
    assert_eq!(f.seen.lock().unwrap().len(), 1);
    f.finish().await;
}

#[tokio::test]
async fn generic_rate_limits_do_not_sweep_unrelated_routes_or_discard_body_waits() {
    for (status, code, seconds) in [
        (429, "rate_limit_exceeded", 0),
        (429, "turn_rate_limit_exceeded", 38),
        (503, "server_is_overloaded", 90),
    ] {
        let f = Fixture::start(policy(), false, move |seq, _| {
            if seq > 0 {
                return success();
            }
            Reply::Json {
                status,
                body: json!({"error":{"code":code,"message":"synthetic refusal"},
                    "retry_after":seconds}),
                delay: Duration::ZERO,
            }
        })
        .await;
        let r = keyed(&f, "no-fanout", "/v1/responses").await;
        assert_eq!(r.0, status, "{code}");
        assert!(r.1.contains(code) && !r.1.contains("response.completed"));
        f.wait_idle().await;
        f.wait_reports(1).await;
        assert_eq!(f.seen.lock().unwrap().len(), 1, "{code}");
        if seconds > 0 {
            let reports = f.host.inner.reports.lock().unwrap();
            assert_eq!(reports[0].retry_after, Some(Duration::from_secs(seconds)));
        }
        f.finish().await;
    }
}

#[tokio::test]
async fn guarded_client_disconnect_during_output_returns_all_permits() {
    let f = Fixture::start(policy(), false, |_, _| Reply::Stream {
        header_delay: Duration::ZERO,
        gap: Duration::from_millis(450),
        chunks: 6,
    })
    .await;
    let mut r = reqwest::Client::builder()
        .no_proxy()
        .timeout(WATCHDOG)
        .build()
        .unwrap()
        .post(format!("http://{}/v1/responses", f.handle.addr))
        .bearer_auth("synthetic-fixture")
        .header("originator", "codex_cli_rs")
        .header("idempotency-key", "cancelled-on-client")
        .json(&json!({"model":"model","input":[],"stream":true}))
        .send()
        .await
        .unwrap();
    let mut seen = String::new();
    while !seen.contains("piece-0") {
        seen.push_str(&String::from_utf8_lossy(&r.chunk().await.unwrap().unwrap()));
    }
    drop(r);
    f.wait_idle().await;
    f.wait_reports(1).await;
    {
        let reports = f.host.inner.reports.lock().unwrap();
        assert_eq!(reports[0].status, 499);
        assert!(!reports[0].success);
    }
    let r = keyed(&f, "cancelled-on-client", "/v1/responses").await;
    assert_eq!(r.0, 409);
    assert_eq!(f.seen.lock().unwrap().len(), 1);
    f.finish().await;
}

#[tokio::test]
async fn unkeyed_codex_and_stateful_requests_do_not_repeat_after_unacknowledged_send() {
    for kind in 0..4 {
        let f = Fixture::start(
            ExecutionPolicy {
                send_retries: 3,
                stream_open_max_attempts: 3,
                ..policy()
            },
            false,
            |seq, _| {
                if seq == 0 {
                    Reply::Disconnect
                } else {
                    success()
                }
            },
        )
        .await;
        let mut request = reqwest::Client::builder()
            .no_proxy()
            .timeout(WATCHDOG)
            .build()
            .unwrap()
            .post(format!("http://{}/v1/responses", f.handle.addr))
            .bearer_auth("synthetic-fixture");
        let mut data = json!({"model":"model","input":[],"stream":true});
        match kind {
            0 => request = request.header("originator", "codex_cli_rs"),
            1 => request = request.header("x-codex-turn-metadata", "{}"),
            2 => {
                data["tools"] =
                    json!([{"type":"function","name":"synthetic","parameters":{"type":"object"}}])
            }
            _ => {
                data["input"] = json!([{"type":"function_call","name":"synthetic","call_id":"test","arguments":"{}"},
                {"type":"function_call_output","call_id":"test","output":"done"}])
            }
        }
        let r = request.json(&data).send().await.unwrap();
        assert_eq!(r.status(), 502, "unacknowledged send for kind {kind}");
        assert_eq!(r.headers()["x-should-retry"], "false");
        assert!(!r.text().await.unwrap().contains("response.completed"));
        f.wait_idle().await;
        assert_eq!(f.seen.lock().unwrap().len(), 1);
        f.finish().await;
    }
}

async fn keyed(f: &Fixture, key: &str, endpoint: &str) -> (u16, String, bool) {
    keyed_model(f, key, endpoint, "model").await
}

async fn keyed_model(f: &Fixture, key: &str, endpoint: &str, model: &str) -> (u16, String, bool) {
    let r = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(12))
        .build()
        .unwrap()
        .post(format!("http://{}{endpoint}", f.handle.addr))
        .bearer_auth("synthetic-fixture")
        .header("idempotency-key", key)
        .header("originator", "codex_cli_rs")
        .json(&json!({"model":model,"input":[],"stream":!endpoint.ends_with("compact")}))
        .send()
        .await
        .unwrap();
    let status = r.status().as_u16();
    let denied = r
        .headers()
        .get("x-should-retry")
        .is_some_and(|v| v == "false");
    (status, r.text().await.unwrap(), denied)
}

#[tokio::test]
async fn keyed_ambiguous_open_timeout_reset_and_generic_error_are_single_dispatch() {
    for (case, expected) in [(0, 502), (1, 504), (2, 502), (3, 520), (4, 504)] {
        let fixture = Fixture::start(
            ExecutionPolicy {
                open_timeout: Duration::from_millis(450),
                status_retries: 2,
                send_retries: 3,
                stream_open_max_attempts: 3,
                ..policy()
            },
            false,
            move |seq, _| {
                if seq > 0 {
                    success()
                } else {
                    match case {
                        0 => Reply::Disconnect,
                        1 | 4 => Reply::NoHeaders,
                        2 => rejection(502, "bad_gateway"),
                        _ => rejection(520, "origin_failure"),
                    }
                }
            },
        )
        .await;
        let endpoint = if case == 4 {
            "/v1/responses/compact"
        } else {
            "/v1/responses"
        };
        let (status, body, deny) = keyed(&fixture, "ambiguous", endpoint).await;
        assert_eq!(status, expected, "case {case}: {body}");
        assert!(!body.contains("response.completed"));
        assert!(deny);
        fixture.wait_idle().await;
        assert_eq!(fixture.seen.lock().unwrap().len(), 1);
        let (retry, body, deny) = keyed(&fixture, "ambiguous", endpoint).await;
        assert_eq!(retry, 409, "case {case}: {body}");
        assert!(deny && body.contains("request_outcome_unknown"));
        assert_eq!(fixture.seen.lock().unwrap().len(), 1);
        fixture.finish().await;
    }
}

#[tokio::test]
async fn keyed_rejects_completed_but_allows_verified_upstream_quota_recovery() {
    let f = Fixture::start(policy(), true, |seq, _| {
        if seq == 0 {
            rejection(429, "usage_limit_reached")
        } else {
            Reply::Stream {
                header_delay: Duration::from_millis(190),
                gap: Duration::ZERO,
                chunks: 1,
            }
        }
    })
    .await;
    let path = "/v1/responses";
    // This fixture has one global slot; multi-slot races are exercised in
    // large_upload_http_tests::duplicate_during_headers_has_one_wire_send.
    let r = keyed(&f, "scope-1", path).await;
    assert_eq!(r.0, 200, "{}", r.1);
    assert!(r.1.contains("response.completed"));
    f.wait_idle().await;
    f.wait_reports(1).await;
    let dup = keyed(&f, "scope-1", path).await;
    assert_eq!(dup.0, 409);
    assert!(dup.1.contains("request_already_completed") && dup.2);
    assert_eq!(*f.seen.lock().unwrap(), vec![0, 1]);
    {
        let records = f.host.inner.reports.lock().unwrap();
        let ctx = records
            .iter()
            .find(|r| r.success)
            .unwrap()
            .diagnostics
            .as_ref()
            .unwrap();
        assert_eq!(ctx.attempts.len(), 2);
        assert_eq!(ctx.attempts[0].status, Some(429));
        assert_eq!(ctx.attempts[1].status, Some(200));
        assert_ne!(ctx.attempts[0].account_id, ctx.attempts[1].account_id);
        assert!(ctx.payloads.is_empty());
    }
    f.finish().await;
}

#[tokio::test]
async fn collected_text_then_quota_cannot_release_the_claim() {
    collected_output_then_quota(false).await;
}

#[tokio::test]
async fn collected_tool_then_quota_cannot_release_the_claim() {
    collected_output_then_quota(true).await;
}

async fn collected_output_then_quota(tool: bool) {
    let f = Fixture::start(policy(), false, move |_, _| Reply::RateLimitedAfterEvent(tool)).await;
    let client = reqwest::Client::builder().no_proxy().timeout(WATCHDOG).build().unwrap();
    let submit = || client.post(format!("http://{}/v1/responses", f.handle.addr))
        .bearer_auth("synthetic-fixture")
        .header("idempotency-key", "collected-output")
        .header("originator", "codex_cli_rs")
        .json(&json!({"model":"model","input":[],"stream":false}))
        .send();
    let first = submit().await.unwrap();
    let status = first.status();
    assert_eq!(first.headers()["x-should-retry"], "false");
    let text = first.text().await.unwrap();
    assert_eq!(status, 429, "{text}");
    f.wait_idle().await;
    f.wait_reports(1).await;
    let duplicate = submit().await.unwrap();
    let status = duplicate.status();
    let text = duplicate.text().await.unwrap();
    assert_eq!(status, 409, "{text}");
    assert!(text.contains("request_outcome_unknown"));
    assert_eq!(f.seen.lock().unwrap().len(), 1);
    f.finish().await;
}
