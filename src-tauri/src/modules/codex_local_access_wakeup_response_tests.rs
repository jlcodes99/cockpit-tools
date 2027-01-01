use super::*;
use std::io::Write;

fn response(status: u16, encoding: &str, bytes: Vec<u8>) -> reqwest::Response {
    let response = axum::http::Response::builder()
        .status(status)
        .header("content-encoding", encoding)
        .body(reqwest::Body::from(bytes))
        .unwrap();
    reqwest::Response::from(response)
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

#[tokio::test]
async fn wakeup_decodes_error_before_extracting_message() {
    let body = br#"{"error":{"message":"access denied"}}"#;
    let mut zlib = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    zlib.write_all(body).unwrap();
    let mut br = Vec::new();
    {
        let mut writer = brotli::CompressorWriter::new(&mut br, 4096, 4, 20);
        writer.write_all(body).unwrap();
    }
    for (encoding, bytes) in [
        ("identity", body.to_vec()),
        ("gzip", gzip(body)),
        ("deflate", zlib.finish().unwrap()),
        ("br", br),
        ("zstd", zstd::stream::encode_all(&body[..], 1).unwrap()),
    ] {
        let text = read_wakeup_response(response(403, encoding, bytes))
            .await
            .unwrap();
        assert_eq!(
            extract_upstream_error_message(&text).as_deref(),
            Some("access denied")
        );
    }
}

#[tokio::test]
async fn wakeup_decodes_task_error_before_recovery_check() {
    let bytes = gzip(br#"{"error":{"code":"task_expired"}}"#);
    let text = read_wakeup_response(response(401, "gzip", bytes))
        .await
        .unwrap();
    assert!(codex_agent_identity::is_task_invalid_response(
        StatusCode::UNAUTHORIZED,
        &text
    ));
}

#[tokio::test]
async fn wakeup_parses_compressed_json_and_sse() {
    let json = serde_json::json!({
        "id": "resp_mock",
        "status": "completed",
        "output": [{
            "type": "message",
            "content": [{"type": "output_text", "text": "ok"}]
        }]
    })
    .to_string();
    let sse = format!("data: {{\"type\":\"response.completed\",\"response\":{json}}}\n\n");
    for body in [json.as_str(), sse.as_str()] {
        let bytes = gzip(body.as_bytes());
        let text = read_wakeup_response(response(200, "gzip", bytes))
            .await
            .unwrap();
        let parsed = parse_responses_payload_from_upstream(text.as_bytes()).unwrap();
        assert_eq!(extract_output_text_from_response(&parsed), "ok");
    }
}

#[tokio::test]
async fn wakeup_decode_errors_keep_status_without_raw_bytes() {
    for encoding in ["gzip", "unsupported"] {
        let bytes = b"not-compressed".to_vec();
        let error = read_wakeup_response(response(403, encoding, bytes))
            .await
            .unwrap_err();
        assert_eq!(error, "CODEX_WAKEUP_RESPONSE_DECODE (HTTP 403)");
        assert!(!error.contains("not-compressed"));
    }
}
