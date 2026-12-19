use super::*;
use crate::utils::protobuf::encode_varint_field;

#[test]
fn started_callback_accepts_http_only_but_not_lsp_or_invalid_ports() {
    let http = encode_varint_field(5, 51420);
    for mut body in [vec![], encode_varint_field(1, 0)] {
        body.extend_from_slice(&http);
        let info = parse_official_ls_started_request(&body).unwrap();
        assert_eq!(info.http_port, 51420);
        assert_eq!(info.base_url(), "http://127.0.0.1:51420");
    }
    for body in [
        vec![],
        encode_varint_field(2, 51420),
        encode_varint_field(1, 0),
        encode_varint_field(5, 0),
        encode_varint_field(5, 65536),
        [encode_varint_field(1, 65536), http].concat(),
    ] {
        assert!(parse_official_ls_started_request(&body).is_err());
    }
}

#[test]
fn log_readiness_accepts_http_without_confusing_lsp_with_an_rpc_port() {
    let mut progress = OfficialLsLogProgress::default();
    progress.observe_line("Language server listening on port 7000 for LSP");
    progress.observe_line("Language server listening on port 0 for HTTPS");
    assert!(progress.started_info().is_none());
    progress.observe_line("Language server listening on random port at 51420 for HTTP");
    let info = progress.started_info().unwrap();
    assert_eq!(info.http_port, 51420);
    assert_eq!(info.lsp_port, 7000);
    assert_eq!(info.base_url(), "http://127.0.0.1:51420");
    progress.observe_line("Language server listening on random port at 51421 for HTTPS");
    assert_eq!(
        progress.started_info().unwrap().base_url(),
        "https://127.0.0.1:51421"
    );
}

#[test]
fn started_callback_keeps_https_when_both_ports_are_present() {
    let https = encode_varint_field(1, 44321);
    for body in [
        https.clone(),
        [https, encode_varint_field(5, 12345)].concat(),
    ] {
        let info = parse_official_ls_started_request(&body).unwrap();
        assert_eq!(info.base_url(), "https://127.0.0.1:44321");
    }
}

#[tokio::test]
async fn log_readiness_uses_https_announced_during_the_callback_grace_period() {
    let mut progress = OfficialLsLogProgress::default();
    progress.observe_line("Language server listening on port 51420 for HTTP");
    progress.observe_line("Finished refreshing state");
    let (tx, rx) = tokio::sync::watch::channel(progress);
    let announce = async {
        tokio::task::yield_now().await;
        progress.observe_line("Language server listening on port 51421 for HTTPS");
        tx.send(progress).unwrap();
    };
    let ready = timeout(
        Duration::from_secs(3),
        wait_for_official_ls_log_readiness(rx),
    );
    let (result, ()) = tokio::join!(ready, announce);
    assert_eq!(
        result.unwrap().unwrap().base_url(),
        "https://127.0.0.1:51421"
    );
}

#[tokio::test]
async fn local_http_only_server_receives_the_cascade_request() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let info = parse_official_ls_started_request(&encode_varint_field(5, port.into())).unwrap();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let raw = read_http_request(&mut stream).await.unwrap();
        let req = parse_http_request(&raw).unwrap();
        assert_eq!(req.method, "POST");
        assert_eq!(req.target, START_CASCADE_PATH);
        assert_eq!(req.headers["x-codeium-csrf-token"], "fixture");
        let response = json_response(200, "OK", &json!({"cascadeId":"local-test"}));
        stream.write_all(&response).await.unwrap();
    });
    let client = build_official_ls_local_client(3).unwrap();
    let result =
        post_start_cascade_to_official_ls(&client, &info.base_url(), "fixture", &json!({}))
            .await
            .unwrap();
    server.await.unwrap();
    assert_eq!(result["cascadeId"], "local-test");
}

#[tokio::test]
async fn local_ls_client_does_not_follow_redirects() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        read_http_request(&mut stream).await.unwrap();
        stream
            .write_all(b"HTTP/1.1 307 Temporary Redirect\r\nLocation: /other\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
    });
    let response = build_official_ls_local_client(3)
        .unwrap()
        .post(format!("http://{address}{START_CASCADE_PATH}"))
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    server.await.unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::TEMPORARY_REDIRECT);
}
