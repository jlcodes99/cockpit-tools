//! Real socket fixture. Uses ephemeral local ports and synthetic identities only.
//! No network measurements here are intended as production capacity estimates.
use super::*;

/// Unpaused wall-clock cross-check. One injected congestion observation
/// starts both real admission gates at one. Every socket is local.
#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
#[ignore = "full-duration, ephemeral local mock; approximately 4-6 min per build"]
async fn compare_real_wait_under_sustained_load() {
    let f = Fixture::start(Duration::from_millis(20), 0).await;
    let queue = f.handle.upload_queue();
    queue
        .reserve_test_retry(22 * MIB as u64)
        .await
        .finish(false, true);
    f.upstream
        .synthetic_slow_headers
        .store(true, Ordering::Release);
    let addr = f.handle.addr;
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(390))
        .build()
        .unwrap();
    let heavy = exact_bytes(LARGE_THRESHOLD + 1);
    let mut tasks = vec![];
    let t = Instant::now();
    for i in 0..10 {
        let http = client.clone();
        let bytes = heavy.clone();
        tasks.push(tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(i * 50)).await;
            let start = Instant::now();
            let mut r = http
                .post(format!("http://{addr}/v1/responses"))
                .bearer_auth("local-wall-only")
                .header("originator", "codex_cli_rs")
                .header("content-type", "application/json")
                .body(bytes)
                .send()
                .await
                .unwrap();
            let status = r.status().as_u16();
            let mut data = vec![];
            let mut first = None;
            while let Some(bytes) = r.chunk().await.unwrap() {
                data.extend_from_slice(&bytes);
                if first.is_none() && data.windows(5).any(|t| t == b"data:") {
                    first = Some(start.elapsed().as_millis());
                }
            }
            let body = std::str::from_utf8(&data).unwrap();
            if status == 200 {
                assert!(first.is_some());
                assert_eq!(body.matches("response.completed").count(), 1);
            } else {
                assert_eq!(status, 429);
                assert!(body.contains("large_upload_queue_timeout") && first.is_none());
            }
            let row = json!([i, status, first, start.elapsed().as_millis()]);
            println!("WALL_STEP {row}");
            row
        }));
    }
    let small = tokio::spawn(async move {
        let mut times = vec![];
        for _ in 0..18 {
            tokio::time::sleep(Duration::from_secs(10)).await;
            let start = Instant::now();
            let (status, body) = submit(client.clone(), addr, "/v1/responses", small_payload())
                .await
                .unwrap();
            assert_eq!(status, 200);
            assert_eq!(body.matches("response.completed").count(), 1);
            times.push(start.elapsed().as_micros());
        }
        times
    });
    let mut rows = vec![];
    for task in tasks {
        rows.push(task.await.unwrap());
    }
    let elapsed = t.elapsed().as_millis();
    let light = small.await.unwrap();
    f.wait_reports(28).await;
    let ok = rows.iter().filter(|v| v[1] == 200).count();
    assert_eq!(f.host.reports.lock().unwrap().len(), 28);
    assert_eq!(f.upstream.records.lock().unwrap().len(), ok + 18);
    assert_eq!(f.upstream.large_seen.load(Ordering::Acquire), ok);
    assert_eq!(f.handle.upload_counters(), (0, 0, 1 + ok as u64));
    assert_eq!(f.handle.upload_waiting_bytes(), 0);
    let waits = queue.measured_preparation.lock().unwrap().clone();
    assert_eq!(waits.len(), ok);
    println!(
        "AB_WALL {}",
        json!({"rows":rows,"elapsed_ms":elapsed,"small_us":light,
        "prepare_wait_ms":waits,"peak_headers":f.upstream.pre_header_peak.load(Ordering::Acquire)})
    );
    f.finish().await;
}

fn exact_bytes(target: usize) -> Bytes {
    let mut body = json!({"model":"model","input":[{"role":"user","content":""}],"stream":true});
    let base = serde_json::to_vec(&body).unwrap().len();
    body["input"][0]["content"] = Value::String("x".repeat(target - base));
    let data = serde_json::to_vec(&body).unwrap();
    assert_eq!(data.len(), target);
    data.into()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
#[ignore = "offline A/B, localhost synthetic uploads"]
async fn compare_same_loopback_load() {
    let clients = std::env::var("AB_CLIENTS")
        .unwrap()
        .parse::<usize>()
        .unwrap();
    assert!([1, 2, 4, 8, 10, 16].contains(&clients));
    let cases = [
        8192,
        LARGE_THRESHOLD - 1,
        LARGE_THRESHOLD,
        LARGE_THRESHOLD + 1,
        28 * MIB,
    ];
    let fixtures = cases.map(exact_bytes);
    for round in 0..3 {
        let f = Fixture::start(Duration::from_millis(15), 0).await;
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let addr = f.handle.addr;
        let t = Instant::now();
        let mut tasks = Vec::new();
        for c in 0..clients {
            let bodies = fixtures.clone();
            let http = client.clone();
            tasks.push(tokio::spawn(async move {
                let mut rows = Vec::new();
                for j in 0..5 {
                    let idx = (c + round + j) % 5;
                    let t0 = Instant::now();
                    let mut r = http
                        .post(format!("http://{addr}/v1/responses"))
                        .bearer_auth("local-comparison")
                        .header("content-type", "application/json")
                        .body(bodies[idx].clone())
                        .send()
                        .await
                        .unwrap();
                    let headers = t0.elapsed().as_micros();
                    assert_eq!(r.status(), 200);
                    let mut bytes = Vec::new();
                    let mut first = None;
                    while let Some(piece) = r.chunk().await.unwrap() {
                        bytes.extend_from_slice(&piece);
                        if first.is_none() && bytes.windows(5).any(|w| w == b"data:") {
                            first = Some(t0.elapsed().as_micros());
                        }
                    }
                    let text = std::str::from_utf8(&bytes).unwrap();
                    assert_eq!(text.matches("response.completed").count(), 1);
                    rows.push(json!([
                        c,
                        j,
                        idx,
                        headers,
                        first.unwrap(),
                        t0.elapsed().as_micros()
                    ]));
                }
                rows
            }));
        }
        let mut rows = Vec::new();
        for task in tasks {
            rows.extend(
                tokio::time::timeout(CASE_WATCHDOG, task)
                    .await
                    .unwrap()
                    .unwrap(),
            );
        }
        let elapsed = t.elapsed().as_micros();
        f.wait_reports(clients * 5).await;
        assert_eq!(f.host.reports.lock().unwrap().len(), 5 * clients);
        assert!(f.host.reports.lock().unwrap().iter().all(|r| r.success));
        assert_eq!(f.upstream.records.lock().unwrap().len(), 5 * clients);
        assert_eq!(f.handle.upload_counters(), (0, 0, 3 * clients as u64));
        assert_eq!(f.handle.upload_waiting_bytes(), 0);
        let waits = f
            .handle
            .upload_queue()
            .measured_preparation
            .lock()
            .unwrap()
            .clone();
        assert_eq!(waits.len(), 3 * clients);
        println!(
            "AB_SOCKET {}",
            json!({"clients":clients,"round":round,"elapsed_us":elapsed,"rows":rows,
            "prepare_wait_ms":waits,"peak_headers":f.upstream.pre_header_peak.load(Ordering::Acquire)})
        );
        f.finish().await;
    }
}

// Verify the received JSON values rather than just the aggregate size.
// The data URI and silence string are test data, never submitted to a provider.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "one long local multiframe HTTP request"]
async fn original_history_images_audio_and_tool_arguments_survive() {
    let f = Fixture::start(Duration::ZERO, 0).await;
    *f.upstream.audit_bodies.lock().unwrap() = Some(Vec::new());
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let fixture = multimodal_fixture("high");
    check_plain_history(f, http, fixture).await;
}

fn multimodal_fixture(effort: &str) -> Value {
    json!({
        "model":"model","stream":true,"reasoning":{"effort":effort},
        "instructions":"offline policy 日本語 中文","input":[
            {"role":"user","content":[{"type":"input_text","text":format!("start{}end", "a".repeat(20*MIB))},
              {"type":"input_image","detail":"high","image_url":"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="},
              {"type":"input_audio","input_audio":{"format":"wav","data":"UklGRioAAABXQVZFZm10IBAAAAABAAEAgD4AAAB9AAACABAAZGF0YQYAAAAAAAAAAAA="}}]},
            {"type":"function_call","call_id":"offline_01","name":"local_test","arguments":"{\"q\":\"甲乙\",\"n\":42}"},
            {"type":"function_call_output","call_id":"offline_01","output":"done ✓"},
            {"role":"user","content":"continue without replay"}
        ],
        "tools":[{"type":"function","name":"local_test","parameters":{"type":"object","properties":{"n":{"type":"integer"},"q":{"type":"string"}}}}]
    })
}

async fn check_plain_history(f: Fixture, http: reqwest::Client, fixture: Value) {
    let (status, _) = submit(
        http,
        f.handle.addr,
        "/v1/responses",
        serde_json::to_vec(&fixture).unwrap().into(),
    )
    .await
    .unwrap();
    assert_eq!(status, 200);
    let seen = f.upstream.audit_bodies.lock().unwrap().take().unwrap();
    assert_eq!(seen.len(), 1);
    for key in [
        "model",
        "stream",
        "reasoning",
        "instructions",
        "input",
        "tools",
    ] {
        assert!(seen[0][key] == fixture[key], "changed JSON subtree {key}");
    }
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
#[ignore = "two compressed synthetic histories on private loopback"]
async fn mw15_compressed_ultra_history_images_audio_and_tool_arguments_survive() {
    use std::io::Write;
    let f = Fixture::start(Duration::ZERO, 0).await;
    *f.upstream.audit_bodies.lock().unwrap() = Some(Vec::new());
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(75))
        .build()
        .unwrap();
    let fixture = multimodal_fixture("ultra");
    let source = serde_json::to_vec(&fixture).unwrap();
    assert!(source.len() > LARGE_THRESHOLD);
    let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gzip.write_all(&source).unwrap();
    for (coding, body) in [
        ("zstd", zstd::stream::encode_all(&source[..], 1).unwrap()),
        ("gzip", gzip.finish().unwrap()),
    ] {
        assert!(body.len() < MIB);
        let response = client
            .post(format!("http://{}/v1/responses", f.handle.addr))
            .bearer_auth("large-upload-fixture")
            .header("content-type", "application/json")
            .header("content-encoding", coding)
            .body(body)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 200);
        let output = response.text().await.unwrap();
        assert_eq!(output.matches("response.completed").count(), 1);
    }
    f.wait_reports(2).await;
    let sent = f.upstream.audit_bodies.lock().unwrap().take().unwrap();
    assert_eq!(sent.len(), 2);
    for seen in &sent {
        for key in [
            "model",
            "stream",
            "reasoning",
            "instructions",
            "input",
            "tools",
        ] {
            assert!(seen[key] == fixture[key], "changed subtree {key}");
        }
    }
    assert_eq!(f.upstream.large_seen.load(Ordering::Acquire), 2);
    assert_eq!(f.handle.upload_counters(), (0, 0, 2));
    assert_eq!(f.handle.upload_waiting_bytes(), 0);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "16 x 20 MiB on ephemeral mock, no real accounts"]
async fn mw15_fifteen_before_headers_hot_downshift_drain_one_light_passes() {
    let f = Fixture::start(Duration::ZERO, 15).await;
    let q = f.handle.upload_queue();
    q.warm_width_for_test(15).await;
    let before = f.handle.upload_counters().2;
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(180))
        .build()
        .unwrap();
    let addr = f.handle.addr;
    let mut tasks = Vec::new();
    let start = Instant::now();
    for i in 0..15 {
        let heavy = exact_bytes(LARGE_THRESHOLD + 2048 + i);
        tasks.push(tokio::spawn(submit(
            client.clone(),
            addr,
            "/v1/responses",
            heavy,
        )));
    }
    tokio::time::timeout(Duration::from_secs(90), f.wait_large(15))
        .await
        .expect("15 mocked requests must reach upstream before release");
    assert_eq!(f.upstream.pre_header_peak.load(Ordering::Acquire), 15);
    let filled_ms = start.elapsed().as_millis();
    for cap in [10, 6] {
        q.set_cap_for_test(cap);
        assert_eq!(f.handle.upload_counters().0, 15);
    }
    tasks.push(tokio::spawn(submit(
        client.clone(),
        addr,
        "/v1/responses",
        exact_bytes(LARGE_THRESHOLD + 3072),
    )));
    tokio::time::timeout(Duration::from_secs(30), async {
        while f.handle.upload_counters().1 != 1 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("pending request must not jump ahead of draining traffic");
    let light_at = Instant::now();
    let (status, body) = tokio::time::timeout(
        Duration::from_secs(10),
        submit(client, addr, "/v1/responses", small_payload()),
    )
    .await
    .unwrap()
    .unwrap();
    let light_ms = light_at.elapsed().as_millis();
    assert_eq!(status, 200);
    assert_eq!(body.matches("response.completed").count(), 1);
    assert_eq!(f.upstream.large_seen.load(Ordering::Acquire), 15);
    assert_eq!(f.handle.upload_counters().1, 1);
    f.upstream.release_initial_headers();
    f.upstream.release_initial_streams();
    for t in tasks {
        let (status, body) = t.await.unwrap().unwrap();
        assert_eq!(status, 200);
        assert_eq!(body.matches("response.completed").count(), 1);
    }
    f.wait_reports(17).await;
    assert_eq!(f.host.reports.lock().unwrap().len(), 17);
    assert!(f.host.reports.lock().unwrap().iter().all(|r| r.success));
    assert_eq!(f.upstream.large_seen.load(Ordering::Acquire), 16);
    assert_eq!(f.upstream.records.lock().unwrap().len(), 17);
    assert_eq!(f.handle.upload_counters(), (0, 0, before + 16));
    assert_eq!(f.handle.upload_waiting_bytes(), 0);
    println!(
        "MW15_WIRE {}",
        json!({"upstream_peak_before_headers":15,"initial_15_reached_ms":filled_ms,"light_ms":light_ms,"elapsed_ms":start.elapsed().as_millis(),"completed":17,"manual_caps":[15,10,6]})
    );
    f.finish().await;
}
